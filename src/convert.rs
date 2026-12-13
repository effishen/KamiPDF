use crate::pdf::{self, Bytes};
use anyhow::{Context, Result, bail, ensure};
use lopdf::{Object, Stream, dictionary};
use std::io::{Cursor, Read, Write};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

fn escape(s: &str) -> String {
    s.chars()
        .filter(|&c| c >= ' ' || "\t\r\n".contains(c))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
const NS: &str = "http://schemas.openxmlformats.org";
type Package = ZipWriter<Cursor<Vec<u8>>>;
fn add(z: &mut Package, name: &str, data: impl AsRef<[u8]>) -> Result<()> {
    z.start_file(name, SimpleFileOptions::default())?;
    z.write_all(data.as_ref())?;
    Ok(())
}
fn rels(list: &[(&str, String)]) -> String {
    let mut s = format!(r#"<Relationships xmlns="{NS}/package/2006/relationships">"#);
    for (i, (kind, to)) in list.iter().enumerate() {
        s += &format!(
            r#"<Relationship Id="rId{}" Type="{NS}/officeDocument/2006/relationships/{kind}" Target="{to}"/>"#,
            i + 1
        );
    }
    s + "</Relationships>"
}
pub fn export(b: &Bytes, cmd: &str, pages: &[usize]) -> Result<Vec<u8>> {
    let d = lopdf::Document::load_mem(b)?;
    let strings = if cmd == "PowerPoint" {
        vec![]
    } else {
        let v = pages
            .iter()
            .map(|i| d.extract_text(&[*i as u32 + 1]))
            .collect::<Result<Vec<_>, _>>()?;
        ensure!(
            v.iter().any(|s| !s.trim().is_empty()),
            "No text. Create a searchable copy with OCR first."
        );
        v
    };
    let mut z = ZipWriter::new(Cursor::new(vec![]));
    let mut types = format!(
        r#"<Types xmlns="{NS}/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/>"#
    );
    let mut part = |name: &str, kind: &str| {
        types += &format!(
            r#"<Override PartName="/{name}" ContentType="application/vnd.openxmlformats-officedocument.{kind}+xml"/>"#
        );
    };
    let main=match cmd {
        "Text file"=>return Ok(strings.join("\n\x0c\n").into_bytes()),
        "HTML"=>return Ok(format!("<!doctype html><meta charset=\"utf-8\"><title>KamiPDF</title><style>pre{{font:16px/1.5 sans-serif;white-space:pre-wrap;break-after:page}}</style>{}",strings.iter().map(|s|format!("<pre>{}</pre>",escape(s))).collect::<String>()).into_bytes()),
        "XML"=>return Ok(format!("<document>{}</document>",pages.iter().zip(&strings).map(|(i,s)|format!(r#"<page number="{}">{}</page>"#,i+1,escape(s))).collect::<String>()).into_bytes()),
        "RTF"=>{
            let mut s=r"{\rtf1\ansi\uc1 ".to_string();
            for (i,v) in strings.iter().enumerate(){
                if i>0{s.push_str(r"\page ")}
                for c in v.encode_utf16(){match c{10=>s+=r"\par ",13=>{},9=>s+=r"\tab ",92|123|125=>{s.push('\\');s.push(c as u8 as char)},32..=126=>s.push(c as u8 as char),_=>s+=&format!(r"\u{}?",c as i16)}}
            }
            return Ok((s+"}").into_bytes())
        }
        "Word"=>{
            let mut s=format!(r#"<w:document xmlns:w="{NS}/wordprocessingml/2006/main"><w:body>"#);
            for (i,v) in strings.iter().enumerate(){
                if i>0{s+=r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#}
                for line in v.lines(){s+=&format!(r#"<w:p><w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#,escape(line))}
            }
            part("word/document.xml","wordprocessingml.document.main");
            add(&mut z,"word/document.xml",s+"</w:body></w:document>")?;
            "word/document.xml"
        }
        "Excel"=>{
            let mut s=format!(r#"<worksheet xmlns="{NS}/spreadsheetml/2006/main"><cols><col min="2" max="2" width="90" customWidth="1"/></cols><sheetData>"#);
            let mut row=0;
            for (i,v) in pages.iter().zip(&strings){
                for line in v.lines(){
                    row+=1;
                    ensure!(row<=1048576 && line.encode_utf16().count()<=32767,"This text exceeds the Excel cell or row limit.");
                    s+=&format!(r#"<row r="{row}"><c r="A{row}"><v>{}</v></c><c r="B{row}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c></row>"#,i+1,escape(line));
                }
            }
            part("xl/workbook.xml","spreadsheetml.sheet.main");part("xl/worksheets/sheet1.xml","spreadsheetml.worksheet");
            add(&mut z,"xl/workbook.xml",format!(r#"<workbook xmlns="{NS}/spreadsheetml/2006/main" xmlns:r="{NS}/officeDocument/2006/relationships"><sheets><sheet name="Pages" sheetId="1" r:id="rId1"/></sheets></workbook>"#))?;
            add(&mut z,"xl/_rels/workbook.xml.rels",rels(&[("worksheet","worksheets/sheet1.xml".into())]))?;
            add(&mut z,"xl/worksheets/sheet1.xml",s+"</sheetData></worksheet>")?;
            "xl/workbook.xml"
        }
        "PowerPoint"=>{
            let ns=format!(r#"xmlns:p="{NS}/presentationml/2006/main" xmlns:a="{NS}/drawingml/2006/main" xmlns:r="{NS}/officeDocument/2006/relationships""#);
            let mut s=format!(r#"<p:presentation {ns}><p:sldIdLst>"#);
            let mut links=vec![];
            let (sw,sh)=(9144000.,6858000.);
            for (idx,p) in pages.iter().enumerate(){
                let n=idx+1;
                s+=&format!(r#"<p:sldId id="{}" r:id="rId{n}"/>"#,255+n);
                let img=pdf::render(b,*p,1600.)?;
                let scale=(sw/img.width() as f64).min(sh/img.height() as f64);
                let (w,h)=((scale*img.width() as f64)as u32,(scale*img.height() as f64)as u32);
                let (x,y)=((sw as u32-w)/2,(sh as u32-h)/2);
                let mut raw=Cursor::new(vec![]);img.write_to(&mut raw,image::ImageFormat::Png)?;
                add(&mut z,&format!("ppt/media/page{n}.png"),raw.into_inner())?;
                let slide=format!("slides/slide{n}.xml");links.push(("slide",slide.clone()));
                part(&format!("ppt/{slide}"),"presentationml.slide");
                add(&mut z,&format!("ppt/slides/_rels/slide{n}.xml.rels"),rels(&[("image",format!("../media/page{n}.png"))]))?;
                add(&mut z,&format!("ppt/{slide}"),format!(r#"<p:sld {ns}><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/><p:pic><p:nvPicPr><p:cNvPr id="2" name="Page {n}"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId1"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic></p:spTree></p:cSld></p:sld>"#))?;
            }
            part("ppt/presentation.xml","presentationml.presentation.main");
            add(&mut z,"ppt/_rels/presentation.xml.rels",rels(&links))?;
            add(&mut z,"ppt/presentation.xml",s+r#"</p:sldIdLst><p:sldSz cx="9144000" cy="6858000"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#)?;
            "ppt/presentation.xml"
        }
        _=>bail!("Unsupported output type."),
    };
    add(
        &mut z,
        "_rels/.rels",
        rels(&[("officeDocument", main.into())]),
    )?;
    add(&mut z, "[Content_Types].xml", types + "</Types>")?;
    Ok(z.finish()?.into_inner())
}
fn xml(z: &mut ZipArchive<Cursor<&[u8]>>, name: &str, remaining: &mut usize) -> Result<String> {
    let mut s = String::new();
    z.by_name(name)?
        .take(*remaining as u64 + 1)
        .read_to_string(&mut s)?;
    *remaining = remaining
        .checked_sub(s.len())
        .context("Office document too large.")?;
    Ok(s)
}
pub fn import(data: &[u8], ext: &str) -> Result<Bytes> {
    let mut text = String::new();
    if ext == "txt" {
        text = std::str::from_utf8(data)?.to_owned()
    } else {
        let mut z = ZipArchive::new(Cursor::new(data))?;
        let mut remaining = 24_000_000;
        let mut shared = vec![];
        if ext == "xlsx" && z.file_names().any(|n| n == "xl/sharedStrings.xml") {
            let s = xml(&mut z, "xl/sharedStrings.xml", &mut remaining)?;
            let tree = roxmltree::Document::parse(&s)?;
            for node in tree.descendants().filter(|n| n.tag_name().name() == "si") {
                shared.push(
                    node.descendants()
                        .filter(|n| n.is_text())
                        .filter_map(|n| n.text())
                        .collect::<String>(),
                );
            }
        }
        let mut names = z
            .file_names()
            .filter(|n| match ext {
                "docx" => *n == "word/document.xml",
                "xlsx" => n.starts_with("xl/worksheets/sheet") && n.ends_with(".xml"),
                _ => n.starts_with("ppt/slides/slide") && n.ends_with(".xml"),
            })
            .map(str::to_owned)
            .collect::<Vec<_>>();
        names.sort_by_key(|n| {
            n.chars()
                .filter(char::is_ascii_digit)
                .collect::<String>()
                .parse::<usize>()
                .unwrap_or(0)
        });
        for name in names {
            let s = xml(&mut z, &name, &mut remaining)?;
            let tree = roxmltree::Document::parse(&s)?;
            if !text.is_empty() {
                text.push('\x0c')
            }
            for n in tree.descendants().filter(|n| n.is_element()) {
                ensure!(text.len() < 2_000_000, "Too much text to import.");
                match n.tag_name().name() {
                    "p" | "row" => text.push('\n'),
                    "tab" | "c" => text.push_str("   "),
                    "br" => text.push(if n.attributes().any(|v| v.value() == "page") {
                        '\x0c'
                    } else {
                        '\n'
                    }),
                    "t" | "v" => {
                        if let Some(v) = n.text() {
                            if n.parent().and_then(|p| p.attribute("t")) == Some("s") {
                                text += shared
                                    .get(v.parse::<usize>()?)
                                    .context("Missing cell value.")?
                            } else {
                                text += v
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    ensure!(
        text.len() <= 2_000_000 && !text.trim().is_empty(),
        "No supported text, or the text exceeds 2 MB."
    );
    let mut d = pdf::blank();
    let mut ids = vec![];
    for page in text.split('\x0c') {
        let mut rows = vec![];
        for line in page.lines() {
            let s = line.replace('\t', "    ");
            ensure!(
                s.bytes().all(|c| (32..127).contains(&c)),
                "Text import requires standard English characters."
            );
            if s.is_empty() {
                rows.push(vec![])
            }
            rows.extend(s.as_bytes().chunks(79).map(|a| a.to_vec()));
        }
        for block in rows.chunks(52) {
            ensure!(ids.len() < 2000, "Too many pages.");
            let id=d.add_object(dictionary!{"Type"=>"Page","MediaBox"=>vec![0.into(),0.into(),595.into(),842.into()],"Resources"=>dictionary!{}});
            ids.push(id);
            let font = pdf::resource(
                &mut d,
                id,
                "Font",
                dictionary! {"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Courier"}.into(),
            )?;
            let mut ops = format!("BT /{font} 10 Tf 15 TL 42 794 Td ");
            for row in block {
                let hex = row.iter().map(|v| format!("{v:02x}")).collect::<String>();
                ops += &format!("<{hex}> Tj T* ")
            }
            let stream = d.add_object(Stream::new(dictionary! {}, (ops + "ET").into_bytes()));
            d.get_dictionary_mut(id)?
                .set("Contents", Object::Reference(stream));
        }
    }
    pdf::tree(&mut d, &ids)?;
    pdf::encode(d)
}
pub fn batch(docs: &[(String, Bytes)], kind: &str, range: &str) -> Result<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let ext = match kind {
        "Word" => "docx",
        "Excel" => "xlsx",
        "PowerPoint" => "pptx",
        "Compress" => "pdf",
        "PNG" => "png",
        "JPEG" => "jpg",
        _ => "txt",
    };
    let mut size = 0;
    for (i, (name, b)) in docs.iter().enumerate() {
        let pages = crate::tools::range(
            if range.trim().is_empty() {
                "all"
            } else {
                range
            },
            pdf::count(b)?,
            0,
        )?;
        let stem = std::path::Path::new(name)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .take(80)
            .collect::<String>();
        let prefix = format!("{:03}-{stem}", i + 1);
        let mut write = |name: &str, bytes: &[u8]| -> Result<()> {
            size += bytes.len();
            ensure!(size < 400_000_000, "Choose fewer files or pages.");
            add(&mut zip, name, bytes)
        };
        if matches!(kind, "PNG" | "JPEG") {
            for p in pages {
                let mut buf = Cursor::new(vec![]);
                let img = image::DynamicImage::ImageRgba8(pdf::render(b, p, 1800.)?);
                if kind == "PNG" {
                    img.write_to(&mut buf, image::ImageFormat::Png)?
                } else {
                    img.to_rgb8().write_to(&mut buf, image::ImageFormat::Jpeg)?
                }
                write(&format!("{prefix}-{:04}.{ext}", p + 1), buf.get_ref())?;
            }
        } else {
            let name = format!("{prefix}.{ext}");
            if kind == "Compress" {
                let mut d = lopdf::Document::load_mem(b)?;
                d.prune_objects();
                d.compress();
                let result = pdf::encode(d)?;
                write(&name, if result.len() < b.len() { &result } else { b })?;
            } else {
                write(&name, &export(b, kind, &pages)?)?;
            }
        }
    }
    Ok(zip.finish()?.into_inner())
}
