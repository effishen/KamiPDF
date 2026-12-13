// Flow text and embedded pictures onto new pages. Never follow external relationships.
use crate::{
    pdf,
    slides::{attr, entry, links, number},
};
use anyhow::{Context, Result, ensure};
use lopdf::{Object, Stream, dictionary};
use std::{collections::HashMap, io::Cursor};
use zip::ZipArchive;

type Archive<'a> = ZipArchive<Cursor<&'a [u8]>>;
struct Layout {
    doc: lopdf::Document,
    pages: Vec<lopdf::ObjectId>,
    y: f32,
    buf: String,
    text: String,
    text_bytes: usize,
    pixels: u64,
    font: String,
}
impl Layout {
    fn new() -> Self {
        Self {
            doc: pdf::blank(),
            pages: vec![],
            y: 0.,
            buf: String::new(),
            text: String::new(),
            text_bytes: 0,
            pixels: 0,
            font: String::new(),
        }
    }
    fn room(&mut self, h: f32) -> Result<lopdf::ObjectId> {
        if self.y - h < 40. {
            self.flush()?;
            ensure!(self.pages.len() < 2000, "Too many pages.");
            let id=self.doc.add_object(dictionary!{"Type"=>"Page","MediaBox"=>vec![0.into(),0.into(),595.into(),842.into()],"Resources"=>dictionary!{}});
            self.pages.push(id);
            self.y = 800.;
            self.font = pdf::resource(
                &mut self.doc,
                id,
                "Font",
                dictionary! {"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Courier"}.into(),
            )?;
        }
        Ok(*self.pages.last().unwrap())
    }
    fn flush(&mut self) -> Result<()> {
        if !self.buf.is_empty() {
            let id = *self.pages.last().context("Missing page.")?;
            let ops = std::mem::take(&mut self.buf);
            if self.doc.get_page_contents(id).is_empty() {
                let st = self
                    .doc
                    .add_object(Stream::new(dictionary! {}, ops.into_bytes()));
                self.doc
                    .get_dictionary_mut(id)?
                    .set("Contents", Object::Reference(st));
            } else {
                pdf::overlay(&mut self.doc, id, ops)?;
            }
        }
        Ok(())
    }
    fn push(&mut self, value: &str) -> Result<()> {
        self.text_bytes += value.len();
        ensure!(self.text_bytes <= 2_000_000, "Text import exceeds 2 MB.");
        self.text.push_str(value);
        Ok(())
    }
    fn line(&mut self) -> Result<()> {
        let text = std::mem::take(&mut self.text).replace('\t', "    ");
        if text.trim().is_empty() {
            self.y -= 15.;
            return Ok(());
        }
        ensure!(
            text.bytes().all(|c| (32..127).contains(&c)),
            "Text import requires standard English characters."
        );
        for row in text.as_bytes().chunks(79) {
            self.room(15.)?;
            let hex = row.iter().map(|v| format!("{v:02x}")).collect::<String>();
            self.buf += &format!(
                "BT /{} 10 Tf 42 {} Td <{hex}> Tj ET\n",
                self.font,
                self.y - 10.
            );
            self.y -= 15.;
        }
        Ok(())
    }
    fn next(&mut self) -> Result<()> {
        if !self.text.is_empty() {
            self.line()?;
        }
        self.flush()?;
        self.y = 0.;
        Ok(())
    }
    fn image(
        &mut self,
        archive: &mut Archive,
        left: &mut usize,
        link: &str,
        folder: &str,
        cx: Option<f32>,
        cy: Option<f32>,
    ) -> Result<()> {
        let Some(file) = link
            .strip_prefix("media/")
            .or_else(|| link.strip_prefix("../media/"))
            .or_else(|| link.strip_prefix(&format!("/{folder}/media/")))
        else {
            return Ok(());
        };
        if file.contains('/') || file.contains('\\') {
            return Ok(());
        }
        let bytes = entry(archive, &format!("{folder}/media/{file}"), left)?;
        let Ok(kind) = image::guess_format(&bytes) else {
            return Ok(());
        };
        if !matches!(
            kind,
            image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::Bmp
        ) {
            return Ok(());
        }
        let (w, h) =
            image::ImageReader::with_format(Cursor::new(&bytes), kind).into_dimensions()?;
        self.pixels = self.pixels.saturating_add(w as u64 * h as u64);
        ensure!(
            w > 0 && h > 0 && self.pixels <= 50_000_000,
            "Choose a document with fewer or smaller images."
        );
        let image = image::load_from_memory_with_format(&bytes, kind)?;
        if !self.text.is_empty() {
            self.line()?
        }
        self.flush()?;
        let width = cx.filter(|v| *v > 0.).unwrap_or(w as f32 * 0.75);
        let height = cy.filter(|v| *v > 0.).unwrap_or(h as f32 * 0.75);
        let scale = (511. / width).min(750. / height).min(1.);
        let (width, height) = (width * scale, height * scale);
        let id = self.room(height)?;
        self.y -= height;
        pdf::put_image(&mut self.doc, id, image, 42., self.y, width, height)?;
        self.y -= 6.;
        Ok(())
    }
    fn finish(mut self) -> Result<pdf::Bytes> {
        self.next()?;
        ensure!(!self.pages.is_empty(), "No supported text or pictures.");
        pdf::tree(&mut self.doc, &self.pages)?;
        pdf::encode(self.doc)
    }
}
fn picture<'a>(
    node: roxmltree::Node<'_, '_>,
    rels: &'a HashMap<String, String>,
) -> Option<(&'a str, Option<f32>, Option<f32>)> {
    let id = attr(node, "embed")?;
    let link = rels.get(id)?;
    let extent = node
        .ancestors()
        .find(|n| matches!(n.tag_name().name(), "inline" | "anchor" | "pic"))
        .and_then(|n| {
            n.descendants().find(|a| {
                matches!(a.tag_name().name(), "extent" | "ext") && attr(*a, "cx").is_some()
            })
        });
    Some((
        link,
        extent.and_then(|n| number(n, "cx")),
        extent.and_then(|n| number(n, "cy")),
    ))
}
fn word(z: &mut Archive, left: &mut usize, layout: &mut Layout) -> Result<()> {
    let rels = links(z, "word/_rels/document.xml.rels", left)?;
    let data = entry(z, "word/document.xml", left)?;
    let tree = roxmltree::Document::parse(std::str::from_utf8(&data)?)?;
    for n in tree.descendants().filter(|n| n.is_element()) {
        match n.tag_name().name() {
            "p" => layout.line()?,
            "tab" => layout.push("    ")?,
            "br" if attr(n, "type") == Some("page") => layout.next()?,
            "pageBreakBefore" if !matches!(attr(n, "val"), Some("0" | "false" | "off")) => {
                layout.next()?
            }
            "br" | "cr" => layout.line()?,
            "t" => layout.push(n.text().unwrap_or_default())?,
            "blip" => {
                if let Some((path, x, y)) = picture(n, &rels) {
                    layout.image(z, left, path, "word", x, y)?
                }
            }
            _ => {}
        }
    }
    Ok(())
}
fn sheet_images(
    z: &mut Archive,
    left: &mut usize,
    layout: &mut Layout,
    file: &str,
    ids: Vec<String>,
) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let map = links(z, &format!("xl/worksheets/_rels/{file}.rels"), left)?;
    for id in ids {
        let Some(target) = map.get(&id) else { continue };
        let Some(file) = target
            .strip_prefix("../drawings/")
            .or_else(|| target.strip_prefix("/xl/drawings/"))
        else {
            continue;
        };
        if file.contains('/') {
            continue;
        }
        let rels = links(z, &format!("xl/drawings/_rels/{file}.rels"), left)?;
        let data = entry(z, &format!("xl/drawings/{file}"), left)?;
        let tree = roxmltree::Document::parse(std::str::from_utf8(&data)?)?;
        for n in tree.descendants().filter(|n| n.tag_name().name() == "blip") {
            if let Some((path, x, y)) = picture(n, &rels) {
                layout.image(z, left, path, "xl", x, y)?
            }
        }
    }
    Ok(())
}
fn excel(z: &mut Archive, left: &mut usize, layout: &mut Layout) -> Result<()> {
    let mut shared = vec![];
    if z.file_names().any(|n| n == "xl/sharedStrings.xml") {
        let data = entry(z, "xl/sharedStrings.xml", left)?;
        let tree = roxmltree::Document::parse(std::str::from_utf8(&data)?)?;
        for n in tree.descendants().filter(|n| n.tag_name().name() == "si") {
            shared.push(
                n.descendants()
                    .filter(|n| n.tag_name().name() == "t")
                    .filter_map(|n| n.text())
                    .collect::<String>(),
            );
        }
    }
    let rels = links(z, "xl/_rels/workbook.xml.rels", left)?;
    let workbook = entry(z, "xl/workbook.xml", left)?;
    let book = roxmltree::Document::parse(std::str::from_utf8(&workbook)?)?;
    for sheet in book
        .descendants()
        .filter(|n| n.tag_name().name() == "sheet")
    {
        if matches!(attr(sheet, "state"), Some("hidden" | "veryHidden")) {
            continue;
        }
        let Some(path) = attr(sheet, "id").and_then(|id| rels.get(id)) else {
            continue;
        };
        let Some(file) = path.trim_start_matches("/xl/").strip_prefix("worksheets/") else {
            continue;
        };
        if file.contains('/') {
            continue;
        }
        layout.next()?;
        let data = entry(z, &format!("xl/worksheets/{file}"), left)?;
        let tree = roxmltree::Document::parse(std::str::from_utf8(&data)?)?;
        let mut pictures = vec![];
        let mut last = 0;
        for n in tree.descendants().filter(|n| n.is_element()) {
            match n.tag_name().name() {
                "row" => {
                    layout.line()?;
                    last = 0;
                }
                "c" => {
                    let col = attr(n, "r")
                        .unwrap_or("")
                        .bytes()
                        .take_while(u8::is_ascii_uppercase)
                        .fold(0usize, |a, c| {
                            a.saturating_mul(26).saturating_add((c - b'A' + 1) as usize)
                        });
                    let blanks = col.saturating_sub(last + 1).min(20);
                    if last > 0 {
                        layout.push("   ")?
                    }
                    layout.push(&"   ".repeat(blanks))?;
                    last = if col == 0 { last + 1 } else { col.min(16384) };
                }
                "v" | "t" => {
                    let text = n.text().unwrap_or_default();
                    if n.parent().and_then(|p| p.attribute("t")) == Some("s") {
                        layout.push(
                            shared
                                .get(text.parse::<usize>()?)
                                .context("Missing cell value.")?,
                        )?
                    } else {
                        layout.push(text)?
                    }
                }
                "drawing" => {
                    if let Some(id) = attr(n, "id") {
                        pictures.push(id.to_owned())
                    }
                }
                _ => {}
            }
        }
        if !layout.text.is_empty() {
            layout.line()?
        }
        sheet_images(z, left, layout, file, pictures)?;
    }
    Ok(())
}
pub fn import(data: &[u8], ext: &str) -> Result<pdf::Bytes> {
    let mut layout = Layout::new();
    if ext == "txt" {
        ensure!(data.len() <= 2_000_000, "Text import exceeds 2 MB.");
        for page in std::str::from_utf8(data)?.split('\x0c') {
            layout.next()?;
            for line in page.lines() {
                layout.push(line)?;
                layout.line()?
            }
        }
    } else {
        let mut z = ZipArchive::new(Cursor::new(data))?;
        let mut left = 100_000_000;
        match ext {
            "docx" => word(&mut z, &mut left, &mut layout)?,
            "xlsx" => excel(&mut z, &mut left, &mut layout)?,
            _ => anyhow::bail!("Select a Word or Excel file."),
        }
    }
    layout.finish()
}
