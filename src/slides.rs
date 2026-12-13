// Office Open XML slide geometry is in English Metric Units (12,700 per PDF point).
use crate::{pdf, tools};
use anyhow::{Context, Result, ensure};
use lopdf::dictionary;
use roxmltree::{Document, Node};
use std::{
    collections::HashMap,
    io::{Cursor, Read},
};
use zip::ZipArchive;

type Archive<'a> = ZipArchive<Cursor<&'a [u8]>>;
pub(crate) fn entry(z: &mut Archive, name: &str, left: &mut usize) -> Result<Vec<u8>> {
    let mut data = vec![];
    z.by_name(name)?
        .take(*left as u64 + 1)
        .read_to_end(&mut data)?;
    *left = left
        .checked_sub(data.len())
        .context("Slide deck exceeds the import limit.")?;
    Ok(data)
}
pub(crate) fn links(
    z: &mut Archive,
    name: &str,
    left: &mut usize,
) -> Result<HashMap<String, String>> {
    if !z.file_names().any(|s| s == name) {
        return Ok(HashMap::new());
    }
    let bytes = entry(z, name, left)?;
    let tree = Document::parse(std::str::from_utf8(&bytes)?)?;
    Ok(tree
        .descendants()
        .filter(|n| {
            n.tag_name().name() == "Relationship" && n.attribute("TargetMode") != Some("External")
        })
        .filter_map(|n| {
            Some((
                n.attribute("Id")?.to_string(),
                n.attribute("Target")?.to_string(),
            ))
        })
        .collect())
}
pub(crate) fn attr<'a>(node: Node<'a, '_>, key: &str) -> Option<&'a str> {
    node.attributes()
        .find(|a| a.name() == key)
        .map(|a| a.value())
}
pub(crate) fn number(n: Node, key: &str) -> Option<f32> {
    let v = attr(n, key)?.parse::<f32>().ok()? / 12700.;
    v.is_finite().then_some(v)
}
fn rect(n: Node) -> Option<[f32; 4]> {
    let x = n.descendants().find(|a| a.tag_name().name() == "xfrm")?;
    let off = x.children().find(|v| v.tag_name().name() == "off")?;
    let size = x.children().find(|v| v.tag_name().name() == "ext")?;
    Some([
        number(off, "x")?,
        number(off, "y")?,
        number(size, "cx")?,
        number(size, "cy")?,
    ])
}
pub fn import(data: &[u8]) -> Result<pdf::Bytes> {
    let mut z = ZipArchive::new(Cursor::new(data))?;
    let mut left = 130_000_000;
    let presentation = entry(&mut z, "ppt/presentation.xml", &mut left)?;
    let tree = Document::parse(std::str::from_utf8(&presentation)?)?;
    let size = tree.descendants().find(|n| n.tag_name().name() == "sldSz");
    let w = size.and_then(|n| number(n, "cx")).unwrap_or(720.);
    let h = size.and_then(|n| number(n, "cy")).unwrap_or(540.);
    ensure!(
        (1.0..=14400.).contains(&w) && (1.0..=14400.).contains(&h),
        "Invalid slide size."
    );
    let map = links(&mut z, "ppt/_rels/presentation.xml.rels", &mut left)?;
    let mut doc = pdf::blank();
    let mut pages = vec![];
    for slide in tree
        .descendants()
        .filter(|n| n.tag_name().name() == "sldId")
    {
        ensure!(pages.len() < 500, "Select a deck with at most 500 slides.");
        let file = slide
            .attributes()
            .find(|a| a.name() == "id" && a.namespace().is_some())
            .and_then(|a| map.get(a.value()))
            .context("Slide missing.")?;
        let file = file
            .trim_start_matches("/ppt/")
            .strip_prefix("slides/")
            .context("Unknown slide path.")?;
        ensure!(!file.contains('/'), "Unsupported slide file.");
        let rels = links(&mut z, &format!("ppt/slides/_rels/{file}.rels"), &mut left)?;
        let slide = entry(&mut z, &format!("ppt/slides/{file}"), &mut left)?;
        let xml = Document::parse(std::str::from_utf8(&slide)?)?;
        let id=doc.add_object(dictionary!{"Type"=>"Page","MediaBox"=>vec![0.into(),0.into(),w.into(),h.into()],"Resources"=>dictionary!{}});
        pages.push(id);
        let mut fallback = 0.05;
        for shape in xml
            .descendants()
            .filter(|n| matches!(n.tag_name().name(), "pic" | "sp"))
        {
            if shape.tag_name().name() == "pic" {
                let img = shape
                    .descendants()
                    .find(|n| n.tag_name().name() == "blip")
                    .and_then(|n| attr(n, "embed"))
                    .and_then(|id| rels.get(id))
                    .context("Unsupported linked image.")?;
                let name = img
                    .strip_prefix("../media/")
                    .or_else(|| img.strip_prefix("/ppt/media/"))
                    .context("Unsupported picture format.")?;
                ensure!(!name.contains('/'), "Unsupported image file.");
                let data = entry(&mut z, &format!("ppt/media/{name}"), &mut left)?;
                let mut reader =
                    image::ImageReader::new(Cursor::new(data)).with_guessed_format()?;
                let mut limits = image::Limits::default();
                limits.max_alloc = Some(120_000_000);
                reader.limits(limits);
                let img = reader.decode()?;
                let [x, y, cx, cy] = rect(shape).unwrap_or([0., 0., w, h]);
                ensure!(
                    cx > 0. && cy > 0. && cx <= 14400. && cy <= 14400.,
                    "Invalid image size."
                );
                pdf::put_image(&mut doc, id, img, x, h - y - cy, cx, cy)?;
            } else {
                let text = shape
                    .descendants()
                    .filter(|n| n.tag_name().name() == "p")
                    .map(|n| {
                        n.descendants()
                            .filter(|v| v.tag_name().name() == "t")
                            .filter_map(|v| v.text())
                            .collect::<String>()
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                if text.trim().is_empty() {
                    continue;
                }
                let [x, y, cx, cy] =
                    rect(shape).unwrap_or([0.05 * w, fallback * h, 0.9 * w, 0.2 * h]);
                fallback += 0.22;
                let pts = [[x / w, y / h], [(x + cx) / w, (y + cy) / h]];
                let mut font_size = shape
                    .descendants()
                    .find_map(|n| n.attribute("sz").and_then(|v| v.parse::<u32>().ok()))
                    .map_or(18., |v| v as f32 / 100.)
                    .clamp(6., 100.);
                loop {
                    match tools::paragraph(&mut doc, id, &pts, &text, 0, font_size, [20, 30, 40]) {
                        Ok(()) => break,
                        Err(e) if font_size <= 6. || !text.is_ascii() => {
                            return Err(e).context("Cannot fit the slide text.");
                        }
                        _ => font_size = (font_size * 0.85).max(6.),
                    }
                }
            }
        }
        ensure!(
            doc.objects
                .values()
                .filter_map(|o| o.as_stream().ok())
                .map(|s| s.content.len())
                .sum::<usize>()
                < 280_000_000,
            "Select a smaller presentation."
        );
    }
    pdf::tree(&mut doc, &pages)?;
    pdf::encode(doc)
}
