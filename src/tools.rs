use crate::pdf::*;
use anyhow::{Context, Result, bail, ensure};
use lopdf::{
    Dictionary, Document, Object, ObjectId, Stream, decode_text_string, dictionary, text_string,
};
use std::collections::HashSet;

pub fn range(s: &str, n: usize, current: usize) -> Result<Vec<usize>> {
    ensure!(n > 0 && current < n, "No current page.");
    if s.trim().is_empty() {
        return Ok(vec![current]);
    }
    if s.trim().eq_ignore_ascii_case("all") {
        return Ok((0..n).collect());
    }
    let parse = |p: &str| -> Result<usize> {
        let k = p
            .trim()
            .parse::<usize>()
            .context("Use page numbers, such as 1, 3-5.")?;
        ensure!(k > 0 && k <= n, "Choose a page from 1 to {n}.");
        Ok(k - 1)
    };
    let mut out = vec![];
    let mut seen = HashSet::new();
    for part in s.split(',') {
        let (a, b) = part.split_once('-').unwrap_or((part, part));
        let (a, b) = (parse(a)?, parse(b)?);
        ensure!(b >= a, "Put the lower page number first.");
        for p in a..=b {
            if seen.insert(p) {
                out.push(p)
            }
        }
    }
    Ok(out)
}
pub fn subset(b: &Bytes, selected: &[usize]) -> Result<Bytes> {
    let mut d = Document::load_mem(b)?;
    let ids = flatten(&mut d)?;
    let keep = selected
        .iter()
        .map(|&i| ids.get(i).copied().context("Invalid page."))
        .collect::<Result<Vec<_>>>()?;
    crate::pages::retain(&mut d, &keep, true)?;
    encode(d)
}
pub fn batch(
    d: &mut Document,
    i: usize,
    cmd: &str,
    pages: &[usize],
    label: &str,
    size: f32,
    color: [u8; 3],
    start: usize,
) -> Result<usize> {
    let mut ids = flatten(d)?;
    if cmd == "Delete range" {
        let keep = pages.iter().map(|&p| ids[p]).collect::<HashSet<_>>();
        ids.retain(|id| !keep.contains(id));
        crate::pages::retain(d, &ids, false)?;
        return Ok(i.min(ids.len() - 1));
    }
    for (k, &j) in pages.iter().enumerate() {
        let id = ids[j];
        match cmd {
            "Turn left" | "Turn right" => rotate(d, id, if cmd == "Turn left" { -90 } else { 90 })?,
            "Watermark" | "Header" | "Footer" => {
                let text = label
                    .replace("{page}", &(start + k).to_string())
                    .replace("{total}", &ids.len().to_string());
                ensure!(!text.trim().is_empty(), "Enter the text first.");
                let pos = match cmd {
                    "Header" => [0.07, 0.055],
                    "Footer" => [0.07, 0.965],
                    _ => [0.21, 0.52],
                };
                mark(d, id, "Text", &[pos], &text, size, color)?;
                let last = *d.get_page_contents(id).last().context("Missing text.")?;
                d.get_object_mut(last)?
                    .as_stream_mut()?
                    .dict
                    .set("KamiLayer", cmd);
                if cmd == "Watermark" {
                    let state = resource(
                        d,
                        id,
                        "ExtGState",
                        dictionary! {"Type"=>"ExtGState","ca"=>0.24f32}.into(),
                    )?;
                    let stream = d.get_object_mut(last)?.as_stream_mut()?;
                    stream.set_content(
                        String::from_utf8(stream.content.clone())?
                            .replace("BT ", &format!("/{state} gs BT "))
                            .into_bytes(),
                    );
                }
            }
            "Remove layers" => {
                let keep = d
                    .get_page_contents(id)
                    .into_iter()
                    .filter(|&x| {
                        !d.get_object(x)
                            .ok()
                            .and_then(|o| o.as_stream().ok())
                            .is_some_and(|s| s.dict.has(b"KamiLayer"))
                    })
                    .map(Object::Reference)
                    .collect::<Vec<_>>();
                // Preserve the graphics state pairs that wrap each prior content stream.
                let old = d.get_page_contents(id);
                let mut new = Vec::<Object>::new();
                for x in old {
                    if keep.contains(&Object::Reference(x)) {
                        new.push(x.into())
                    } else {
                        new.push(
                            d.add_object(Stream::new(dictionary! {}, b"\nQ\n".to_vec()))
                                .into(),
                        )
                    }
                }
                d.get_dictionary_mut(id)?.set("Contents", new);
            }
            _ => bail!("Unknown operation."),
        }
    }
    Ok(i)
}
pub const INFO: [&str; 4] = ["Title", "Author", "Subject", "Keywords"];
pub fn properties(d: &Document) -> [String; 4] {
    INFO.map(|key| {
        d.trailer
            .get_deref(b"Info", d)
            .and_then(Object::as_dict)
            .and_then(|v| v.get_deref(key.as_bytes(), d))
            .and_then(decode_text_string)
            .unwrap_or_default()
    })
}
pub fn set_properties(d: &mut Document, fields: &[String; 4]) {
    let mut info = d
        .trailer
        .get_deref(b"Info", d)
        .and_then(Object::as_dict)
        .cloned()
        .unwrap_or_default();
    for (k, v) in INFO.iter().zip(fields) {
        info.set(*k, text_string(v))
    }
    let id = d.add_object(info);
    d.trailer.set("Info", id);
}
pub fn area(d: &Document, id: ObjectId, pts: &[[f32; 2]]) -> Result<[f32; 4]> {
    ensure!(pts.len() >= 2, "Drag to select an area.");
    let [l, b, r, t] = bounds(d, id)?;
    let xy = |[x, y]: [f32; 2]| match rotation(d, id) {
        90 => (l + y * (r - l), b + x * (t - b)),
        180 => (r - x * (r - l), b + y * (t - b)),
        270 => (r - y * (r - l), t - x * (t - b)),
        _ => (l + x * (r - l), t - y * (t - b)),
    };
    let (x, y) = xy(pts[0]);
    let (a, c) = xy(*pts.last().unwrap());
    ensure!(
        (x - a).abs() > 1. && (y - c).abs() > 1.,
        "Select a larger area."
    );
    Ok([x.min(a), y.min(c), x.max(a), y.max(c)])
}
fn entries(d: &Document, page: ObjectId) -> Vec<Object> {
    d.get_dictionary(page)
        .and_then(|p| p.get_deref(b"Annots", d))
        .and_then(Object::as_array)
        .cloned()
        .unwrap_or_default()
}
pub(crate) fn attach(d: &mut Document, page: ObjectId, mut obj: Dictionary) -> Result<()> {
    let mut list = entries(d, page);
    obj.set("P", page);
    list.push(d.add_object(obj).into());
    d.get_dictionary_mut(page)?.set("Annots", list);
    Ok(())
}
fn appearance(d: &mut Document, w: f32, h: f32, ops: String) -> ObjectId {
    let f=d.add_object(dictionary!{"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Helvetica","Encoding"=>"WinAnsiEncoding"});
    d.add_object(Stream::new(dictionary!{"Type"=>"XObject","Subtype"=>"Form","BBox"=>vec![0.into(),0.into(),w.into(),h.into()],"Resources"=>dictionary!{"Font"=>dictionary!{"Helv"=>f},"ExtGState"=>dictionary!{"Tint"=>dictionary!{"ca"=>0.4f32,"BM"=>"Multiply"}}}},ops.into_bytes()))
}
fn line(s: &str, h: f32) -> Result<String> {
    ensure!(
        s.bytes().all(|c| (32..127).contains(&c)),
        "Use standard English characters in this field."
    );
    let hex = s.bytes().map(|c| format!("{c:02X}")).collect::<String>();
    let size = (h * 0.65).clamp(5., 14.);
    Ok(format!(
        "BT /Helv {size} Tf 0 g 2 {} Td <{hex}> Tj ET",
        ((h - size) * 0.5).max(1.)
    ))
}
pub fn annotation(
    d: &mut Document,
    id: ObjectId,
    cmd: &str,
    pts: &[[f32; 2]],
    label: &str,
    color: [u8; 3],
) -> Result<()> {
    let rect = area(d, id, pts)?;
    let [x, y, r, t] = rect;
    let (w, h) = (r - x, t - y);
    let [a, b, c] = color.map(|v| v as f32 / 255.);
    let mut obj = dictionary! {"Type"=>"Annot","Subtype"=>cmd,"Rect"=>rect.map(Object::from).to_vec(),"F"=>4,"C"=>vec![a.into(),b.into(),c.into()]};
    let ops = match cmd {
        "Link" => {
            let target = label.trim();
            if let Ok(p) = target.parse::<usize>() {
                let dest = d
                    .page_iter()
                    .nth(p.checked_sub(1).context("Enter a page number.")?)
                    .context("Page not found.")?;
                obj.set(
                    "Dest",
                    vec![
                        dest.into(),
                        "XYZ".into(),
                        0.into(),
                        bounds(d, dest)?[3].into(),
                        0.into(),
                    ],
                );
            } else {
                let u = url::Url::parse(target).context("Enter an HTTPS URL or page number.")?;
                ensure!(
                    matches!(u.scheme(), "https" | "http"),
                    "Enter an HTTP or HTTPS address."
                );
                obj.set(
                    "A",
                    dictionary! {"S"=>"URI","URI"=>Object::string_literal(u.as_str())},
                );
            }
            obj.set("Contents", text_string(target));
            format!("{a} {b} {c} RG 0 1 m {w} 1 l S")
        }
        "Note" => {
            ensure!(!label.trim().is_empty(), "Enter a comment.");
            obj.set("Subtype", "Text");
            obj.set("Contents", text_string(label));
            obj.set("Name", "Comment");
            format!(
                "1 0.8 0.12 rg 0 0 {w} {h} re f 0.3 G 2 {} m {} {} l S",
                h * 0.5,
                w - 2.,
                h * 0.5
            )
        }
        "Highlight" | "Underline" | "Strikeout" => {
            let z = if cmd == "Underline" { 1. } else { h / 2. };
            obj.set(
                "QuadPoints",
                vec![
                    x.into(),
                    t.into(),
                    r.into(),
                    t.into(),
                    x.into(),
                    y.into(),
                    r.into(),
                    y.into(),
                ],
            );
            if cmd == "Highlight" {
                obj.set("C", vec![1.into(), 0.85f32.into(), 0.into()]);
                format!("/Tint gs 1 0.85 0 rg 0 0 {w} {h} re f")
            } else {
                if cmd == "Strikeout" {
                    obj.set("Subtype", "StrikeOut")
                }
                format!("{a} {b} {c} RG 1.5 w 0 {z} m {w} {z} l S")
            }
        }
        "Text field" | "Check box" => {
            ensure!(!label.trim().is_empty(), "Enter a field name.");
            ensure!(rotation(d, id) == 0, "Add fields to an upright page.");
            obj.set("Subtype", "Widget");
            obj.set("T", text_string(label));
            obj.set("FT", if cmd == "Text field" { "Tx" } else { "Btn" });
            let mut form = d
                .catalog()?
                .get_deref(b"AcroForm", d)
                .and_then(Object::as_dict)
                .cloned()
                .unwrap_or_default();
            let mut fields = form
                .get_deref(b"Fields", d)
                .and_then(Object::as_array)
                .cloned()
                .unwrap_or_default();
            ensure!(
                !fields.iter().any(|o| d
                    .dereference(o)
                    .and_then(|v| v.1.as_dict())
                    .and_then(|v| v.get(b"T"))
                    .and_then(decode_text_string)
                    .is_ok_and(|s| s == label)),
                "Choose a unique name."
            );
            let font = d.add_object(
                dictionary! {"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Helvetica"},
            );
            let mut dr = form
                .get_deref(b"DR", d)
                .and_then(Object::as_dict)
                .cloned()
                .unwrap_or_default();
            let mut fonts = dr
                .get_deref(b"Font", d)
                .and_then(Object::as_dict)
                .cloned()
                .unwrap_or_default();
            fonts.set("KamiFont", font);
            dr.set("Font", fonts);
            form.set("DR", dr);
            let base = format!("0.94 0.96 1 rg 0 0 {w} {h} re f 0.45 G 0 0 {w} {h} re S");
            let off = appearance(d, w, h, base.clone());
            if cmd == "Text field" {
                obj.set("DA", Object::string_literal("/KamiFont 12 Tf 0 g"));
                obj.set("V", text_string(""));
                obj.set("AP", dictionary! {"N"=>off});
            } else {
                let on = appearance(
                    d,
                    w,
                    h,
                    format!("{base} 0 G 1.5 w 1 1 m {w} {h} l 1 {h} m {w} 1 l S"),
                );
                obj.set("V", "Off");
                obj.set("AS", "Off");
                obj.set("AP", dictionary! {"N"=>dictionary!{"Off"=>off,"Yes"=>on}});
            }
            obj.set("P", id);
            let oid = d.add_object(obj);
            let mut list = entries(d, id);
            list.push(oid.into());
            d.get_dictionary_mut(id)?.set("Annots", list);
            fields.push(oid.into());
            form.set("Fields", fields);
            d.catalog_mut()?.set("AcroForm", form);
            return Ok(());
        }
        _ => bail!("Unknown annotation."),
    };
    obj.set("M", crate::drawing::date()?);
    let ap = appearance(d, w, h, ops);
    obj.set("AP", dictionary! {"N"=>ap});
    attach(d, id, obj)
}
#[derive(Clone)]
pub struct Entry {
    pub id: ObjectId,
    pub kind: String,
    pub name: String,
    pub value: String,
    pub options: Vec<String>,
    pub drawing: Option<(crate::drawing::Style, [u8; 3])>,
}
pub fn annotations(d: &Document, page: ObjectId) -> Vec<Entry> {
    entries(d, page)
        .iter()
        .filter_map(|o| {
            let id = o.as_reference().ok()?;
            let a = d.get_dictionary(id).ok()?;
            let get = |k| direct(d, inherit(d, id, k));
            let kind = String::from_utf8_lossy(a.get(b"Subtype").ok()?.as_name().ok()?).to_string();
            let mut item = Entry {
                id,
                kind: kind.clone(),
                drawing: crate::drawing::read(a),
                name: a.get(b"T").and_then(decode_text_string).unwrap_or_default(),
                value: a
                    .get(b"Contents")
                    .and_then(decode_text_string)
                    .unwrap_or_default(),
                options: vec![],
            };
            if kind == "Widget" {
                item.name = get(b"T")
                    .and_then(|o| decode_text_string(&o).ok())
                    .unwrap_or_default();
                item.kind = match get(b"FT")?.as_name().ok()? {
                    b"Tx" => "Text field",
                    b"Btn" => "Button",
                    b"Ch" => "Choice",
                    b"Sig" => "Signature",
                    _ => "Widget",
                }
                .into();
                item.value = get(b"V")
                    .and_then(|o| {
                        decode_text_string(&o).ok().or_else(|| {
                            o.as_name()
                                .ok()
                                .map(|v| String::from_utf8_lossy(v).to_string())
                        })
                    })
                    .unwrap_or_default();
                if let Some(Object::Array(options)) = get(b"Opt") {
                    item.options = options
                        .iter()
                        .filter_map(|v| {
                            decode_text_string(
                                v.as_array().ok().and_then(|a| a.first()).unwrap_or(v),
                            )
                            .ok()
                        })
                        .collect();
                }
                if item.kind == "Button" {
                    if let Some(Object::Name(state)) = a.get(b"AS").ok() {
                        item.value = String::from_utf8_lossy(state).to_string();
                    }
                    if let Ok(n) = a
                        .get_deref(b"AP", d)
                        .and_then(Object::as_dict)
                        .and_then(|a| a.get_deref(b"N", d))
                        .and_then(Object::as_dict)
                    {
                        item.options = n
                            .iter()
                            .map(|(k, _)| String::from_utf8_lossy(k).into())
                            .collect()
                    }
                }
            }
            Some(item)
        })
        .collect()
}
pub fn amend(
    d: &mut Document,
    page: ObjectId,
    item: &Entry,
    action: &str,
    value: &str,
) -> Result<()> {
    let id = item.id;
    let a = d.get_dictionary(id)?.clone();
    ensure!(
        entries(d, page)
            .iter()
            .any(|o| o.as_reference().ok() == Some(id)),
        "Select the entry again."
    );
    if a.get(b"Subtype")?.as_name()? == b"Widget" {
        ensure!(action == "Apply", "Only annotation removal is available.");
        let flags = inherit(d, id, b"Ff")
            .and_then(|v| v.as_i64().ok())
            .unwrap_or(0);
        ensure!(
            flags & 1 == 0 && flags & 8192 == 0,
            "This field is read-only or protected."
        );
        let owner = if a.has(b"FT") || a.has(b"T") {
            id
        } else {
            a.get(b"Parent")
                .and_then(Object::as_reference)
                .unwrap_or(id)
        };
        let widgets = if owner == id {
            vec![id]
        } else {
            let members = d.get_dictionary(owner)?.get_deref(b"Kids", d)?.as_array()?;
            ensure!(members.len() <= 1000, "Too many linked fields.");
            let mut members = members
                .iter()
                .map(Object::as_reference)
                .collect::<lopdf::Result<Vec<_>>>()?;
            members.sort_unstable();
            members.dedup();
            ensure!(members.contains(&id), "Incomplete widget group.");
            for &kid in &members {
                let obj = d.get_dictionary(kid)?;
                ensure!(
                    obj.get(b"Subtype")?.as_name()? == b"Widget"
                        && obj.get(b"Parent")?.as_reference()? == owner
                        && !obj.has(b"T")
                        && !obj.has(b"FT"),
                    "Mixed field types in this group."
                );
            }
            members
        };
        if item.kind == "Button" {
            ensure!(flags & 65536 == 0, "Push buttons cannot store values.");
            ensure!(
                item.options.iter().any(|s| s == value),
                "Select an available state."
            );
            let radio = flags & 32768 != 0;
            ensure!(
                !radio || value != "Off" || flags & 16384 == 0,
                "Select another radio button to change this choice."
            );
            let mut updates = vec![];
            for &kid in &widgets {
                let states = d
                    .get_dictionary(kid)?
                    .get_deref(b"AP", d)?
                    .as_dict()?
                    .get_deref(b"N", d)?
                    .as_dict()?;
                let state = if states.has(value.as_bytes())
                    && (!radio || kid == id || flags & 33554432 != 0)
                {
                    value
                } else {
                    "Off"
                };
                ensure!(states.has(state.as_bytes()), "Missing button appearance.");
                updates.push((kid, Object::Name(state.as_bytes().to_vec())));
            }
            d.get_dictionary_mut(owner)?
                .set("V", Object::Name(value.as_bytes().to_vec()));
            for (kid, state) in updates {
                d.get_dictionary_mut(kid)?.set("AS", state);
            }
        } else {
            ensure!(
                matches!(item.kind.as_str(), "Text field" | "Choice"),
                "Unsupported field."
            );
            ensure!(
                item.options.is_empty() || item.options.iter().any(|s| s == value),
                "Select an available value."
            );
            if let Some(limit) = inherit(d, id, b"MaxLen").and_then(|v| v.as_i64().ok()) {
                ensure!(
                    value.chars().count() as i64 <= limit,
                    "The field accepts up to {limit} characters."
                );
            }
            for kid in widgets {
                let r = d.get_dictionary(kid)?.get_deref(b"Rect", d)?.as_array()?;
                ensure!(r.len() == 4, "Invalid field dimensions.");
                let (w, h) = (
                    (r[2].as_float()? - r[0].as_float()?).abs(),
                    (r[3].as_float()? - r[1].as_float()?).abs(),
                );
                let ap = appearance(
                    d,
                    w,
                    h,
                    format!("0.95 0.97 1 rg 0 0 {w} {h} re f {}", line(value, h)?),
                );
                d.get_dictionary_mut(kid)?.set("AP", dictionary! {"N"=>ap});
            }
            d.get_dictionary_mut(owner)?.set("V", text_string(value));
            d.get_dictionary_mut(owner)?.remove(b"I");
        }
    } else if action == "Remove" {
        let mut list = entries(d, page);
        list.retain(|o| {
            o.as_reference().ok() != Some(id)
                && !d.dereference(o).and_then(|v| v.1.as_dict()).is_ok_and(|v| {
                    [b"IRT".as_slice(), b"Parent"]
                        .iter()
                        .any(|k| v.get(k).and_then(Object::as_reference).ok() == Some(id))
                })
        });
        d.get_dictionary_mut(page)?.set("Annots", list);
    } else if action == "Reply" {
        ensure!(!value.trim().is_empty(), "Enter a reply.");
        attach(
            d,
            page,
            dictionary! {"Type"=>"Annot","Subtype"=>"Text","Rect"=>a.get(b"Rect")?.clone(),"IRT"=>id,"RT"=>"R","Contents"=>text_string(value)},
        )?;
    } else {
        ensure!(item.kind == "Text", "Only comments support text changes.");
        d.get_dictionary_mut(id)?.set("M", crate::drawing::date()?);
        d.get_dictionary_mut(id)?
            .set("Contents", text_string(value));
    }
    Ok(())
}
pub(crate) fn destination(d: &Document, v: &Object) -> Option<ObjectId> {
    fn page(d: &Document, v: &Object) -> Option<ObjectId> {
        let direct = d.dereference(v).ok()?.1;
        let arr = if let Ok(dict) = direct.as_dict() {
            dict.get_deref(b"D", d).ok()?
        } else {
            direct
        };
        arr.as_array().ok()?.first()?.as_reference().ok()
    }
    if let Some(id) = page(d, v) {
        return Some(id);
    }
    let key = v.as_str().or_else(|_| v.as_name()).ok()?;
    let cat = d.catalog().ok()?;
    if let Ok(old) = cat
        .get_deref(b"Dests", d)
        .and_then(Object::as_dict)
        .and_then(|a| a.get(key))
    {
        return page(d, old);
    }
    let root = cat
        .get_deref(b"Names", d)
        .ok()?
        .as_dict()
        .ok()?
        .get(b"Dests")
        .ok()?;
    let mut visited = HashSet::new();
    let mut stack = vec![root];
    for _ in 0..10000 {
        let node = stack.pop()?;
        if let Ok(id) = node.as_reference() {
            if !visited.insert(id) {
                continue;
            }
        }
        let dict = d.dereference(node).ok()?.1.as_dict().ok()?;
        if let Ok(values) = dict.get_deref(b"Names", d).and_then(Object::as_array) {
            for pair in values.chunks_exact(2) {
                if pair[0].as_str().ok() == Some(key) {
                    return page(d, &pair[1]);
                }
            }
        }
        if let Ok(kids) = dict.get_deref(b"Kids", d).and_then(Object::as_array) {
            if kids.len() + stack.len() > 10000 {
                return None;
            }
            stack.extend(kids);
        }
    }
    None
}
pub fn bookmarks(d: &Document) -> Vec<(ObjectId, String, Option<usize>)> {
    let lookup = d
        .page_iter()
        .enumerate()
        .map(|(i, id)| (id, i))
        .collect::<std::collections::HashMap<_, _>>();
    let mut stack = vec![];
    let mut out = vec![];
    let mut seen = HashSet::new();
    if let Ok(first) = d
        .catalog()
        .and_then(|c| c.get_deref(b"Outlines", d))
        .and_then(Object::as_dict)
        .and_then(|o| o.get(b"First"))
        .and_then(Object::as_reference)
    {
        stack.push((first, 0usize))
    }
    while let Some((id, depth)) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Ok(a) = d.get_dictionary(id) else {
            continue;
        };
        let title = a
            .get(b"Title")
            .and_then(decode_text_string)
            .unwrap_or_default();
        let page = a
            .get_deref(b"Dest", d)
            .or_else(|_| a.get_deref(b"A", d)?.as_dict()?.get_deref(b"D", d))
            .ok()
            .and_then(|o| destination(d, o))
            .and_then(|x| lookup.get(&x).copied());
        out.push((id, format!("{}{title}", "  ".repeat(depth.min(12))), page));
        for (k, h) in [("Next", depth), ("First", depth + 1)] {
            if let Ok(x) = a.get(k.as_bytes()).and_then(Object::as_reference) {
                stack.push((x, h))
            }
        }
    }
    out
}
pub fn bookmark(
    d: &mut Document,
    page: ObjectId,
    title: &str,
    remove: Option<ObjectId>,
) -> Result<()> {
    if let Some(id) = remove {
        let item = d.get_dictionary(id)?;
        ensure!(!item.has(b"First"), "Remove the child bookmarks first.");
        let parent = item.get(b"Parent")?.as_reference()?;
        let prev = item.get(b"Prev").and_then(Object::as_reference).ok();
        let next = item.get(b"Next").and_then(Object::as_reference).ok();
        for (x, k, target) in [
            (
                prev.unwrap_or(parent),
                if prev.is_some() { "Next" } else { "First" },
                next,
            ),
            (
                next.unwrap_or(parent),
                if next.is_some() { "Prev" } else { "Last" },
                prev,
            ),
        ] {
            let obj = d.get_dictionary_mut(x)?;
            if let Some(v) = target {
                obj.set(k, v)
            } else {
                obj.remove(k.as_bytes());
            }
        }
        let mut node = parent;
        for _ in 0..64 {
            let o = d.get_dictionary_mut(node)?;
            let n = o.get(b"Count").and_then(Object::as_i64).unwrap_or(0);
            if n != 0 {
                o.set("Count", n - n.signum())
            }
            if n <= 0 {
                break;
            }
            let Ok(p) = o.get(b"Parent").and_then(Object::as_reference) else {
                break;
            };
            node = p;
        }
    } else {
        ensure!(!title.trim().is_empty(), "Enter a bookmark name.");
        let root = if d.catalog()?.has(b"Outlines") {
            d.catalog()?.get(b"Outlines")?.as_reference()?
        } else {
            let r = d.add_object(dictionary! {"Type"=>"Outlines"});
            d.catalog_mut()?.set("Outlines", r);
            r
        };
        let mut obj = dictionary! {"Title"=>text_string(title),"Parent"=>root,"Dest"=>vec![page.into(),"Fit".into()]};
        let last = d
            .get_dictionary(root)?
            .get(b"Last")
            .and_then(Object::as_reference)
            .ok();
        if let Some(p) = last {
            obj.set("Prev", p)
        }
        let id = d.add_object(obj);
        if let Some(p) = last {
            d.get_dictionary_mut(p)?.set("Next", id)
        } else {
            d.get_dictionary_mut(root)?.set("First", id)
        }
        let o = d.get_dictionary_mut(root)?;
        o.set("Last", id);
        let count = o.get(b"Count").and_then(Object::as_i64).unwrap_or(0);
        o.set("Count", count.saturating_add(1))
    }
    Ok(())
}
pub fn raster(b: &Bytes, pages: &[usize], mode: &str, quality: u8) -> Result<Bytes> {
    let dims = crate::reader::dimensions(b)?;
    let mut d = blank();
    let mut ids = vec![];
    for &i in pages {
        let [w, h] = dims[i];
        let id=d.add_object(dictionary!{"Type"=>"Page","MediaBox"=>vec![0.into(),0.into(),w.into(),h.into()],"Resources"=>dictionary!{}});
        ids.push(id);
        let img = image::DynamicImage::ImageRgba8(render(
            b,
            i,
            if quality > 75 { 2100. } else { 1400. },
        )?);
        let img = if mode == "Clean scan" {
            img.grayscale().adjust_contrast(42.0)
        } else {
            img
        };
        let mut raw = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut raw, quality)
            .encode_image(&img.to_rgb8())?;
        let name=resource(&mut d,id,"XObject",Stream::new(dictionary!{"Type"=>"XObject","Subtype"=>"Image","Width"=>img.width() as i64,"Height"=>img.height() as i64,"ColorSpace"=>"DeviceRGB","BitsPerComponent"=>8,"Filter"=>"DCTDecode"},raw).into())?;
        overlay(&mut d, id, format!("{w} 0 0 {h} 0 0 cm /{name} Do"))?;
    }
    tree(&mut d, &ids)?;
    encode(d)
}

// Arrange whole pages as PDF Form XObjects. The source streams retain their fonts and paths.
pub fn impose(b: &Bytes, pages: &[usize], mode: &str) -> Result<Bytes> {
    let mut d = Document::load_mem(b)?;
    let source = flatten(&mut d)?;
    let (sw, sh, cols, rows): (f32, f32, usize, usize) = match mode {
        "Booklet" | "2 per sheet" => (842., 595., 2usize, 1usize),
        "4 per sheet" => (595., 842., 2, 2),
        "Letter" => (612., 792., 1, 1),
        "A3" => (842., 1191., 1, 1),
        "A4" | "Poster" => (595., 842., 1, 1),
        _ => bail!("Select a paper size."),
    };
    let mut order = vec![];
    if mode == "Booklet" {
        let n = pages.len().next_multiple_of(4);
        for k in (0..n / 2).step_by(2) {
            for p in [n - 1 - k, k, k + 1, n - 2 - k] {
                order.push(pages.get(p).copied())
            }
        }
    } else if mode == "Poster" {
        for &p in pages {
            order.extend([Some(p); 4]);
        }
    } else {
        order.extend(pages.iter().copied().map(Some));
    }
    let mut result = vec![];
    for (sheet, chunk) in order.chunks(cols * rows).enumerate() {
        let output=d.add_object(dictionary!{"Type"=>"Page","MediaBox"=>vec![0.into(),0.into(),sw.into(),sh.into()],"Resources"=>dictionary!{}});
        result.push(output);
        for (cell, p) in chunk.iter().enumerate() {
            let Some(index) = p else { continue };
            let id = source[*index];
            ensure!(
                entries(&d, id).is_empty(),
                "This page has annotations or fields. Flatten a copy first to keep the visible marks."
            );
            let [l, b, r, t] = bounds(&d, id)?;
            let (w, h) = (r - l, t - b);
            ensure!(w > 0. && h > 0., "Invalid page dimensions.");
            let (w, h, m) = match rotation(&d, id) {
                90 => (h, w, format!("0 -1 1 0 {} {r}", -b)),
                180 => (w, h, format!("-1 0 0 -1 {r} {t}")),
                270 => (h, w, format!("0 1 -1 0 {t} {}", -l)),
                _ => (w, h, format!("1 0 0 1 {} {}", -l, -b)),
            };
            let (cw, ch) = (sw / cols as f32, sh / rows as f32);
            let (mut x, mut y) = (
                (cell % cols) as f32 * cw,
                (rows - 1 - cell / cols) as f32 * ch,
            );
            let mut k = (cw / w).min(ch / h);
            x += (cw - w * k) / 2.;
            y += (ch - h * k) / 2.;
            if mode == "Poster" {
                k *= 2.;
                x = 2. * x - (sheet % 2) as f32 * sw;
                y = 2. * y - (1 - (sheet / 2) % 2) as f32 * sh;
            }
            let res = inherit(&d, id, b"Resources").unwrap_or_else(|| dictionary! {}.into());
            let mut stream = Stream::new(
                dictionary! {"Type"=>"XObject","Subtype"=>"Form","BBox"=>vec![l.into(),b.into(),r.into(),t.into()],"Resources"=>res},
                d.get_page_content_with_limit(id, 100_000_000)?,
            );
            stream.compress()?;
            let name = resource(&mut d, output, "XObject", stream.into())?;
            overlay(
                &mut d,
                output,
                format!("{k:.7} 0 0 {k:.7} {x:.4} {y:.4} cm {m} cm /{name} Do"),
            )?;
        }
    }
    let root = d.add_object(dictionary! {"Type"=>"Catalog"});
    d.trailer.set("Root", root);
    tree(&mut d, &result)?;
    encode(d)
}

pub fn attachment_list(d: &Document) -> Result<Vec<(String, Object)>> {
    let cat = d.catalog()?;
    if !cat.has(b"Names") {
        return Ok(vec![]);
    }
    let names = cat.get_deref(b"Names", d)?.as_dict()?;
    if !names.has(b"EmbeddedFiles") {
        return Ok(vec![]);
    }
    let mut todo = vec![names.get_deref(b"EmbeddedFiles", d)?.as_dict()?];
    let mut seen = HashSet::new();
    let mut out = vec![];
    while let Some(node) = todo.pop() {
        ensure!(
            seen.insert(node as *const Dictionary),
            "Invalid attachment index."
        );
        if node.has(b"Kids") {
            for obj in node.get_deref(b"Kids", d)?.as_array()? {
                todo.push(d.dereference(obj)?.1.as_dict()?)
            }
        }
        if node.has(b"Names") {
            let items = node.get_deref(b"Names", d)?.as_array()?;
            ensure!(items.len() % 2 == 0, "Invalid attachment name.");
            for pair in items.chunks_exact(2) {
                out.push((decode_text_string(&pair[0])?, pair[1].clone()));
            }
        }
    }
    Ok(out)
}
pub fn extract_attachment(d: &Document, n: usize) -> Result<Vec<u8>> {
    let files = attachment_list(d)?;
    let spec = d
        .dereference(&files.get(n).context("Select a file.")?.1)?
        .1
        .as_dict()?;
    let ef = spec.get_deref(b"EF", d)?.as_dict()?;
    Ok(ef
        .get_deref(b"UF", d)
        .or_else(|_| ef.get_deref(b"F", d))?
        .as_stream()?
        .decompressed_content_with_limit(100_000_000)?)
}
pub fn attachment(d: &mut Document, add: Option<(&str, Vec<u8>)>, index: usize) -> Result<()> {
    let mut current = attachment_list(d)?;
    if let Some((name, data)) = add {
        ensure!(
            !current.iter().any(|(n, _)| n == name),
            "An attachment already has this name."
        );
        let mut stream = Stream::new(dictionary! {"Type"=>"EmbeddedFile"}, data);
        stream.compress()?;
        let id = d.add_object(stream);
        let f=d.add_object(dictionary!{"Type"=>"Filespec","F"=>text_string(name),"UF"=>text_string(name),"EF"=>dictionary!{"F"=>id,"UF"=>id}});
        current.push((name.into(), f.into()));
    } else {
        ensure!(index < current.len(), "Select an attachment.");
        current.remove(index);
    }
    current.sort_by_cached_key(|(n, _)| text_string(n).as_str().unwrap_or_default().to_vec());
    let mut names = d
        .catalog()?
        .get_deref(b"Names", d)
        .and_then(Object::as_dict)
        .cloned()
        .unwrap_or_default();
    if current.is_empty() {
        names.remove(b"EmbeddedFiles");
    } else {
        let arr = current
            .into_iter()
            .flat_map(|(n, v)| [text_string(&n), v])
            .collect::<Vec<_>>();
        names.set("EmbeddedFiles", d.add_object(dictionary! {"Names"=>arr}));
    }
    d.catalog_mut()?.set("Names", names);
    d.prune_objects();
    Ok(())
}

fn image_ops(
    d: &Document,
    page: ObjectId,
) -> Result<(
    lopdf::content::Content<Vec<lopdf::content::Operation>>,
    Vec<(usize, ObjectId)>,
)> {
    let ops = lopdf::content::Content::decode(&d.get_page_content_with_limit(page, 80_000_000)?)?;
    let Some(res) = direct(d, inherit(d, page, b"Resources")) else {
        return Ok((ops, vec![]));
    };
    let Ok(objects) = res
        .as_dict()?
        .get_deref(b"XObject", d)
        .and_then(Object::as_dict)
    else {
        return Ok((ops, vec![]));
    };
    let mut images = vec![];
    for (i, op) in ops.operations.iter().enumerate() {
        if op.operator != "Do" {
            continue;
        }
        let name = op
            .operands
            .first()
            .context("Missing image name.")?
            .as_name()?;
        if let Ok(id) = objects.get(name).and_then(Object::as_reference) {
            let st = d.get_object(id)?.as_stream()?;
            if st
                .dict
                .get(b"Subtype")
                .and_then(Object::as_name)
                .is_ok_and(|v| v == b"Image")
            {
                images.push((i, id));
            }
        }
    }
    Ok((ops, images))
}
pub fn image_list(d: &Document, page: ObjectId) -> Result<Vec<String>> {
    image_ops(d, page)?
        .1
        .iter()
        .enumerate()
        .map(|(n, (_, id))| {
            let stream = &d.get_object(*id)?.as_stream()?.dict;
            Ok(format!(
                "Image {}     {} × {}",
                n + 1,
                stream.get(b"Width")?.as_i64()?,
                stream.get(b"Height")?.as_i64()?
            ))
        })
        .collect()
}
pub fn export_image(d: &Document, page: ObjectId, n: usize) -> Result<image::DynamicImage> {
    let images = image_ops(d, page)?.1;
    let (_, id) = images.get(n).context("Select an image.")?;
    let stream = d.get_object(*id)?.as_stream()?;
    let dict = &stream.dict;
    if dict
        .get(b"Filter")
        .and_then(Object::as_name)
        .is_ok_and(|v| v == b"DCTDecode")
    {
        return Ok(image::load_from_memory(&stream.content)?);
    }
    ensure!(
        dict.get(b"BitsPerComponent")?.as_i64()? == 8
            && dict.get(b"ColorSpace")?.as_name()? == b"DeviceRGB",
        "Only RGB and JPEG images can be extracted."
    );
    let (w, h) = (
        dict.get(b"Width")?.as_i64()?.try_into()?,
        dict.get(b"Height")?.as_i64()?.try_into()?,
    );
    let rgb = image::RgbImage::from_raw(w, h, stream.decompressed_content_with_limit(140_000_000)?)
        .context("Cannot decode image.")?;
    if let Ok(s) = dict.get_deref(b"SMask", d).and_then(Object::as_stream) {
        let mask = s.decompressed_content_with_limit(60_000_000)?;
        ensure!(
            mask.len() == w as usize * h as usize,
            "Unsupported transparency mask."
        );
        let mut rgba = image::DynamicImage::ImageRgb8(rgb).into_rgba8();
        for (p, a) in rgba.pixels_mut().zip(mask) {
            p[3] = a;
        }
        Ok(rgba.into())
    } else {
        Ok(rgb.into())
    }
}
pub fn edit_image(
    d: &mut Document,
    page: ObjectId,
    n: usize,
    cmd: &str,
    img: Option<image::DynamicImage>,
    pts: &[[f32; 2]],
) -> Result<()> {
    use lopdf::content::Operation;
    let (mut ops, images) = image_ops(d, page)?;
    let &(at, oid) = images.get(n).context("Select an image.")?;
    let op = ops.operations.remove(at);
    match cmd {
        "Remove image" => {}
        "Replace image" => {
            let name = crate::pdf::image_resource(d, page, img.context("Select a replacement.")?)?;
            ops.operations.insert(
                at,
                Operation::new("Do", vec![Object::Name(name.into_bytes())]),
            );
        }
        "Rotate image" => {
            ops.operations.splice(
                at..at,
                [
                    Operation::new("q", vec![]),
                    Operation::new(
                        "cm",
                        vec![
                            0.into(),
                            (-1).into(),
                            1.into(),
                            0.into(),
                            0.into(),
                            1.into(),
                        ],
                    ),
                    op,
                    Operation::new("Q", vec![]),
                ],
            );
        }
        "Move image" => {
            let [x, y, r, t] = area(d, page, pts)?;
            let name = resource(d, page, "XObject", d.get_object(oid)?.clone())?;
            let stream = d.add_object(Stream::new(dictionary! {}, ops.encode()?));
            d.get_dictionary_mut(page)?.set("Contents", stream);
            return overlay(
                d,
                page,
                format!("{} 0 0 {} {x} {y} cm /{name} Do", r - x, t - y),
            );
        }
        _ => bail!("Unknown image action."),
    }
    let stream = d.add_object(Stream::new(dictionary! {}, ops.encode()?));
    d.get_dictionary_mut(page)?.set("Contents", stream);
    Ok(())
}

pub enum Target {
    Page(usize),
    Web(String),
    Item(Entry),
}
pub fn hit(d: &Document, page: ObjectId, point: [f32; 2]) -> Result<Option<Target>> {
    let [l, b, r, t] = bounds(d, page)?;
    let [x, y] = point;
    let (x, y) = match rotation(d, page) {
        90 => (l + y * (r - l), b + x * (t - b)),
        180 => (r - x * (r - l), b + y * (t - b)),
        270 => (r - y * (r - l), t - x * (t - b)),
        _ => (l + x * (r - l), t - y * (t - b)),
    };
    for item in annotations(d, page).into_iter().rev() {
        let obj = d.get_dictionary(item.id)?;
        if obj.get(b"F").and_then(Object::as_i64).unwrap_or(0) & 35 != 0 {
            continue;
        }
        let Ok(bounds) = obj.get_deref(b"Rect", d).and_then(Object::as_array) else {
            continue;
        };
        let [a, c, e, f] = bounds.as_slice() else {
            continue;
        };
        let (a, c, e, f) = (a.as_float()?, c.as_float()?, e.as_float()?, f.as_float()?);
        if x < a.min(e) || x > a.max(e) || y < c.min(f) || y > c.max(f) {
            continue;
        }
        if item.kind == "Link" {
            let action = obj.get_deref(b"A", d).and_then(Object::as_dict).ok();
            if let Some(dict) = action {
                if dict
                    .get(b"S")
                    .and_then(Object::as_name)
                    .is_ok_and(|n| n == b"URI")
                {
                    let s = decode_text_string(dict.get(b"URI")?)?;
                    let u = url::Url::parse(&s)?;
                    ensure!(
                        matches!(u.scheme(), "https" | "http")
                            && u.username().is_empty()
                            && u.password().is_none(),
                        "Unsupported address."
                    );
                    return Ok(Some(Target::Web(u.into())));
                }
            }
            if let Some(id) = obj
                .get_deref(b"Dest", d)
                .ok()
                .or_else(|| action?.get_deref(b"D", d).ok())
                .and_then(|v| destination(d, v))
            {
                if let Some(i) = d.page_iter().position(|p| p == id) {
                    return Ok(Some(Target::Page(i)));
                }
            }
        }
        return Ok(Some(Target::Item(item)));
    }
    Ok(None)
}

pub fn move_page(doc: &mut Document, from: usize, to: usize) -> Result<usize> {
    let mut ids = flatten(doc)?;
    ensure!(
        from < ids.len() && to < ids.len(),
        "Select two valid pages."
    );
    let labels = crate::pages::labels(doc, &ids)?;
    let moved = ids.remove(from);
    ids.insert(to, moved);
    crate::pages::apply_labels(doc, &ids, labels)?;
    tree(doc, &ids)?;
    Ok(to)
}

pub fn paragraph(
    d: &mut Document,
    page: ObjectId,
    pts: &[[f32; 2]],
    s: &str,
    style: usize,
    size: f32,
    color: [u8; 3],
) -> Result<()> {
    ensure!(
        !s.trim().is_empty()
            && s.bytes()
                .all(|c| (32..127).contains(&c) || matches!(c, 9 | 10 | 13)),
        "Enter English text."
    );
    let [x, y, a, c] = area(d, page, pts)?;
    let (w, h, m) = match rotation(d, page) {
        90 => (c - y, a - x, format!("0 1 -1 0 {x} {y}")),
        180 => (a - x, c - y, format!("-1 0 0 -1 {a} {y}")),
        270 => (c - y, a - x, format!("0 -1 1 0 {a} {c}")),
        _ => (a - x, c - y, format!("1 0 0 1 {x} {c}")),
    };
    let font = [
        "Helvetica",
        "Helvetica-Bold",
        "Times-Roman",
        "Times-Italic",
        "Courier",
    ][style.min(4)];
    let name=resource(d,page,"Font",dictionary!{"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>font,"Encoding"=>"WinAnsiEncoding"}.into())?;
    let [r, g, b] = color.map(|v| v as f32 / 255.);
    let mut ops = format!(
        "{m} cm BT /{name} {size} Tf {r:.4} {g:.4} {b:.4} rg 0 -{size} Td {} TL ",
        size * 1.25
    );
    let mut lines = vec![];
    let width = |ch: char| -> f32 {
        size * if style == 4 {
            0.60
        } else {
            match ch {
                'i' | 'l' | ' ' | '.' | ',' | '!' | ':' | ';' | '\'' | '|' => 0.34,
                'I' | 'f' | 'j' | 'r' | 't' | '(' | ')' => 0.45,
                'w' | 'm' | 'M' | 'W' | '@' | '%' => 1.04,
                'a'..='z' | '0'..='9' => 0.63,
                _ => 0.86,
            }
        }
    };
    for para in s.lines() {
        let mut line = String::new();
        let mut used = 0.;
        for word in para.split_whitespace() {
            let len: f32 = word.chars().map(width).sum();
            if !line.is_empty() {
                if used + width(' ') + len > w {
                    lines.push(std::mem::take(&mut line));
                    used = 0.;
                } else {
                    line.push(' ');
                    used += width(' ')
                }
            }
            for ch in word.chars() {
                ensure!(width(ch) <= w, "Make the text box wider.");
                if used + width(ch) > w {
                    lines.push(std::mem::take(&mut line));
                    used = 0.;
                }
                line.push(ch);
                used += width(ch);
            }
        }
        lines.push(line);
    }
    ensure!(
        lines.len() as f32 * size * 1.25 <= h,
        "Text does not fit. Draw a larger box or decrease the font size."
    );
    for line in lines {
        let hex = line.bytes().map(|v| format!("{v:02X}")).collect::<String>();
        ops += &format!("<{hex}> Tj T* ");
    }
    overlay(d, page, ops + "ET")
}

#[cfg(any(windows, test))]
pub fn print_order(counts: &[usize], first: usize, last: usize) -> Result<Vec<(usize, usize)>> {
    let total = counts
        .iter()
        .try_fold(0usize, |sum, n| sum.checked_add(*n))
        .context("Too many pages.")?;
    ensure!(
        total <= 65535 && first >= 1 && last >= first && last <= total,
        "Invalid print range."
    );
    Ok(counts
        .iter()
        .enumerate()
        .flat_map(|(doc, n)| (0..*n).map(move |page| (doc, page)))
        .skip(first - 1)
        .take(last - first + 1)
        .collect())
}
