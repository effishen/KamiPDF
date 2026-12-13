// A text block is one BT ... ET sequence, not an inferred area on the page.
// Keep non-text operations, including graphics state changes, in their original order.
use crate::{pdf, tools};
use anyhow::{Context, Result, ensure};
use lopdf::{
    Dictionary, Document, Object, ObjectId, Stream,
    content::{Content, Operation},
};
#[derive(Clone)]
pub struct Block {
    pub text: String,
    pub style: usize,
    pub size: f32,
    first: usize,
    end: usize,
}
fn font_style(d: &Document, id: ObjectId, name: &[u8]) -> Option<usize> {
    let resources = pdf::direct(d, pdf::inherit(d, id, b"Resources"))?;
    let font = resources
        .as_dict()
        .ok()?
        .get_deref(b"Font", d)
        .ok()?
        .as_dict()
        .ok()?
        .get_deref(name, d)
        .ok()?
        .as_dict()
        .ok()?;
    if font.get(b"Subtype").ok()?.as_name().ok()? != b"Type1" || font.has(b"ToUnicode") {
        return None;
    }
    if let Ok(enc) = font.get_deref(b"Encoding", d) {
        if !matches!(
            enc.as_name().ok()?,
            b"WinAnsiEncoding" | b"StandardEncoding" | b"MacRomanEncoding"
        ) {
            return None;
        }
    }
    match font.get(b"BaseFont").ok()?.as_name().ok()? {
        b"Helvetica" => Some(0),
        b"Helvetica-Bold" => Some(1),
        b"Times-Roman" => Some(2),
        b"Times-Italic" => Some(3),
        b"Courier" => Some(4),
        _ => None,
    }
}
fn append(out: &mut String, value: &Object) -> Option<()> {
    let bytes = value.as_str().ok()?;
    if !bytes.iter().all(|b| (32..127).contains(b)) {
        return None;
    }
    out.push_str(std::str::from_utf8(bytes).ok()?);
    Some(())
}
fn extract(
    ops: &[Operation],
    first: usize,
    end: usize,
    font: Option<(usize, f32)>,
) -> Option<Block> {
    let (style, size) = font?;
    if !(1.0..=144.).contains(&size) {
        return None;
    }
    let mut text = String::new();
    for op in &ops[first + 1..end] {
        let args = &op.operands;
        match op.operator.as_str() {
            "Tm" | "T*" | "TD" | "Td" => {
                if !text.is_empty() && !text.ends_with(' ') {
                    text.push(' ')
                }
            }
            "Tj" => append(&mut text, args.first()?)?,
            "TJ" => {
                for v in args.first()?.as_array().ok()? {
                    if let Ok(n) = v.as_float() {
                        if n < -160. && !text.ends_with(' ') {
                            text.push(' ')
                        }
                    } else {
                        append(&mut text, v)?
                    }
                }
            }
            "Tf" | "TL" | "Tc" | "Tw" | "Tz" | "Ts" | "rg" | "g" | "k" | "RG" | "G" | "K" => {}
            _ => return None,
        }
    }
    if text.trim().is_empty() || text.len() > 50000 {
        return None;
    }
    Some(Block {
        text: text.trim().to_string(),
        first,
        end,
        style,
        size,
    })
}
fn blocks(doc: &Document, id: ObjectId, ops: &[Operation]) -> Vec<Block> {
    let mut found = vec![];
    let mut current = None;
    let mut states = vec![];
    let mut visible = true;
    let mut begin = None;
    let mut mixed = false;
    let mut shown = None;
    for (i, op) in ops.iter().enumerate() {
        match op.operator.as_str() {
            "q" => states.push((current, visible)),
            "Q" => (current, visible) = states.pop().unwrap_or((None, true)),
            "Tr" => visible = op.operands.first().and_then(|v| v.as_i64().ok()) == Some(0),
            "Tf" => {
                current = op.operands.first().and_then(|v| {
                    Some((
                        font_style(doc, id, v.as_name().ok()?)?,
                        op.operands.get(1)?.as_float().ok()?,
                    ))
                })
            }
            "BT" => {
                begin = Some(i);
                mixed = false;
                shown = None;
            }
            "Tj" | "TJ" => {
                if shown.is_some() && shown != current || current.is_none() || !visible {
                    mixed = true
                }
                shown = current;
            }
            "ET" => {
                if let Some(first) = begin.take() {
                    if !mixed {
                        if let Some(block) = extract(ops, first, i, shown) {
                            found.push(block)
                        }
                    }
                }
            }
            _ => {}
        }
    }
    found
}
fn read(doc: &Document, id: ObjectId) -> Result<Content<Vec<Operation>>> {
    let raw = doc.get_page_content_with_limit(id, 32_000_000)?;
    let ops = Content::decode(&raw)?;
    ensure!(
        !ops.operations
            .iter()
            .any(|op| matches!(op.operator.as_str(), "BI" | "ID" | "EI")),
        "Cannot reflow a page with inline images."
    );
    Ok(ops)
}
pub fn list(bytes: &pdf::Bytes, index: usize) -> Result<Vec<Block>> {
    let doc = Document::load_mem(bytes)?;
    let id = doc.page_iter().nth(index).context("Missing page.")?;
    let items = blocks(&doc, id, &read(&doc, id)?.operations);
    ensure!(
        !items.is_empty(),
        "No supported text blocks. Reflow needs simple English text in a standard font."
    );
    Ok(items)
}
pub fn remove(doc: &mut Document, id: ObjectId, block: &Block) -> Result<()> {
    let mut content = read(doc, id)?;
    ensure!(
        blocks(doc, id, &content.operations)
            .iter()
            .any(|b| b.first == block.first && b.end == block.end && b.text == block.text),
        "The text changed. Select it again."
    );
    for op in &mut content.operations[block.first + 1..block.end] {
        if matches!(op.operator.as_str(), "TJ" | "Tj") {
            *op = Operation::new("Tj", vec![Object::string_literal("")]);
        }
    }
    let stream = doc.add_object(Stream::new(Dictionary::new(), content.encode()?));
    doc.get_dictionary_mut(id)?.set("Contents", stream);
    Ok(())
}
pub fn markup(
    doc: &mut Document,
    id: ObjectId,
    selected: &[crate::reader::Area],
    mode: &str,
    color: [u8; 3],
) -> Result<()> {
    let bands = crate::reader::bands(selected);
    ensure!(
        !bands.is_empty() && bands.len() <= 250,
        "Select up to 250 lines of text."
    );
    for [l, t, r, b] in bands {
        tools::annotation(doc, id, mode, &[[l, t], [r, b]], "", color)?;
    }
    Ok(())
}
