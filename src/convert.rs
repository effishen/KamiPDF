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
    let strings = if matches!(cmd, "Word pages" | "PowerPoint") {
        vec![]
    } else {
        let v = pages
            .iter()
            .map(|i| d.extract_text_with_limit(&[*i as u32 + 1], 16_000_000))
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
        "Excel"|"Excel sheets"|"Excel tables"=>{
            let per_page=cmd!="Excel";
            let mut workbook=format!(r#"<workbook xmlns="{NS}/spreadsheetml/2006/main" xmlns:r="{NS}/officeDocument/2006/relationships"><sheets>"#);
            let mut links=vec![];
            part("xl/workbook.xml","spreadsheetml.sheet.main");
            for sheet in 0..if per_page{pages.len()}else{1}{
                let num=sheet+1;
                let name=if per_page{format!("Page {}",pages[sheet]+1)}else{"Pages".into()};
                workbook+=&format!(r#"<sheet name="{name}" sheetId="{num}" r:id="rId{num}"/>"#);
                links.push(("worksheet",format!("worksheets/sheet{num}.xml")));
                let mut s=format!(r#"<worksheet xmlns="{NS}/spreadsheetml/2006/main">"#);
                if cmd=="Excel tables"{s+=r#"<cols><col min="1" max="128" width="22" customWidth="1"/></cols>"#}
                else{s+=r#"<cols><col min="2" max="2" width="90" customWidth="1"/></cols>"#}
                s+="<sheetData>";
                let mut row=0;
                for (k,(&i,v)) in pages.iter().zip(&strings).enumerate(){
                    if per_page&&k!=sheet{continue}
                    let table=if cmd=="Excel tables"{crate::reader::TextMap::read(b,i)?.table()}else{vec![]};
                    if !table.is_empty(){
                        for record in table{
                            row+=1;s+=&format!(r#"<row r="{row}">"#);
                            for (n,value) in record.into_iter().enumerate(){
                                ensure!(value.encode_utf16().count()<=32767,"Text exceeds the Excel cell limit.");
                                if !value.trim().is_empty(){
                                    let mut key=String::new();let mut col=n+1;
                                    while col>0{key.insert(0,(b'A'+((col-1)%26)as u8)as char);col=(col-1)/26;}
                                    s+=&format!(r#"<c r="{key}{row}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,escape(&value));
                                }
                            }
                            s+="</row>";
                        }
                    }else{
                        for line in v.lines(){
                            row+=1;
                            ensure!(row<=1048576 && line.encode_utf16().count()<=32767,"This text exceeds the Excel cell or row limit.");
                            s+=&format!(r#"<row r="{row}"><c r="A{row}"><v>{}</v></c><c r="B{row}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c></row>"#,i+1,escape(line));
                        }
                    }
                }
                let path=format!("xl/worksheets/sheet{num}.xml");
                part(&path,"spreadsheetml.worksheet");
                add(&mut z,&path,s+"</sheetData></worksheet>")?;
            }
            add(&mut z,"xl/workbook.xml",workbook+"</sheets></workbook>")?;
            add(&mut z,"xl/_rels/workbook.xml.rels",rels(&links))?;
            "xl/workbook.xml"
        }
        "Word pages"=>{
            let mut s=format!(r#"<w:document xmlns:w="{NS}/wordprocessingml/2006/main" xmlns:r="{NS}/officeDocument/2006/relationships" xmlns:wp="{NS}/drawingml/2006/wordprocessingDrawing" xmlns:a="{NS}/drawingml/2006/main" xmlns:pic="{NS}/drawingml/2006/picture"><w:body>"#);
            let mut links=vec![];
            let mut total=0;
            for (n,&page) in pages.iter().enumerate(){
                let img=pdf::render(b,page,1800.)?;
                let scale=(6_950_000./img.width() as f64).min(9_100_000./img.height() as f64);
                let (w,h)=((img.width() as f64*scale)as u32,(img.height()as f64*scale)as u32);
                let seq=n+1;
                let mut png=Cursor::new(vec![]);
                img.write_to(&mut png,image::ImageFormat::Png)?;
                total+=png.get_ref().len();
                ensure!(total<=350_000_000,"Select fewer pages.");
                add(&mut z,&format!("word/media/page{seq}.png"),png.get_ref())?;
                links.push(("image",format!("media/page{seq}.png")));
                let br=if n==0{""}else{"<w:pageBreakBefore/>"};
                s+=&format!(r#"<w:p><w:pPr>{br}<w:spacing w:before="0" w:after="0"/><w:jc w:val="center"/></w:pPr><w:r><w:drawing><wp:inline><wp:extent cx="{w}" cy="{h}"/><wp:docPr id="{seq}" name="Page {seq}"/><a:graphic><a:graphicData uri="{NS}/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{seq}" name="Page {seq}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rId{seq}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#);
            }
            part("word/document.xml","wordprocessingml.document.main");
            add(&mut z,"word/_rels/document.xml.rels",rels(&links))?;
            add(&mut z,"word/document.xml",s+r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="540" w:bottom="540" w:left="540" w:right="540" w:header="0" w:footer="0" w:gutter="0"/></w:sectPr></w:body></w:document>"#)?;
            "word/document.xml"
        }
        "PowerPoint"=>{
            let ns=format!(r#"xmlns:p="{NS}/presentationml/2006/main" xmlns:a="{NS}/drawingml/2006/main" xmlns:r="{NS}/officeDocument/2006/relationships""#);
            let master=pages.len()+1;
            let mut s=format!(r#"<p:presentation {ns}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId{master}"/></p:sldMasterIdLst><p:sldIdLst>"#);
            let blank=r#"<p:cSld name="Blank"><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld>"#;
            part("ppt/slideMasters/slideMaster1.xml","presentationml.slideMaster");
            part("ppt/slideLayouts/slideLayout1.xml","presentationml.slideLayout");
            part("ppt/theme/theme1.xml","theme");
            add(&mut z,"ppt/slideMasters/slideMaster1.xml",format!(r#"<p:sldMaster {ns}>{blank}<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst></p:sldMaster>"#))?;
            add(&mut z,"ppt/slideLayouts/slideLayout1.xml",format!(r#"<p:sldLayout {ns} type="blank" preserve="1">{blank}</p:sldLayout>"#))?;
            add(&mut z,"ppt/slideMasters/_rels/slideMaster1.xml.rels",rels(&[("slideLayout","../slideLayouts/slideLayout1.xml".into()),("theme","../theme/theme1.xml".into())]))?;
            add(&mut z,"ppt/slideLayouts/_rels/slideLayout1.xml.rels",rels(&[("slideMaster","../slideMasters/slideMaster1.xml".into())]))?;
            let colors=["dk1","lt1","dk2","lt2","accent1","accent2","accent3","accent4","accent5","accent6","hlink","folHlink"].into_iter().zip(["000000","FFFFFF","233348","EFF4FF","2852DA","0B8578","DC6050","5C7995","784AC5","FFAD53","204FDC","7745B0"]).map(|(k,c)|format!(r#"<a:{k}><a:srgbClr val="{c}"/></a:{k}>"#)).collect::<String>();
            let fonts=["majorFont","minorFont"].iter().map(|n|format!(r#"<a:{n}><a:latin typeface="Arial"/><a:ea typeface=""/><a:cs typeface=""/></a:{n}>"#)).collect::<String>();
            let fill=r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#.repeat(3);
            let lines=r#"<a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln>"#.repeat(3);
            let fx="<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3);
            add(&mut z,"ppt/theme/theme1.xml",format!(r#"<a:theme xmlns:a="{NS}/drawingml/2006/main" name="KamiPDF"><a:themeElements><a:clrScheme name="KamiPDF">{colors}</a:clrScheme><a:fontScheme name="KamiPDF">{fonts}</a:fontScheme><a:fmtScheme name="KamiPDF"><a:fillStyleLst>{fill}</a:fillStyleLst><a:lnStyleLst>{lines}</a:lnStyleLst><a:effectStyleLst>{fx}</a:effectStyleLst><a:bgFillStyleLst>{fill}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"#))?;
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
                add(&mut z,&format!("ppt/slides/_rels/slide{n}.xml.rels"),rels(&[("image",format!("../media/page{n}.png")),("slideLayout","../slideLayouts/slideLayout1.xml".into())]))?;
                add(&mut z,&format!("ppt/{slide}"),format!(r#"<p:sld {ns}><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/><p:pic><p:nvPicPr><p:cNvPr id="2" name="Page {n}"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId1"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic></p:spTree></p:cSld></p:sld>"#))?;
            }
            links.push(("slideMaster","slideMasters/slideMaster1.xml".into()));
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
    if ext == "pptx" {
        return crate::slides::import(data);
    }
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
pub fn batch(
    docs: &[(String, Bytes)],
    kind: &str,
    range: &str,
    quality: Option<u8>,
) -> Result<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let ext = match kind {
        "Word" | "Word pages" => "docx",
        "Excel" | "Excel sheets" | "Excel tables" => "xlsx",
        "RTF" => "rtf",
        "HTML" => "html",
        "XML" => "xml",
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
                    image::codecs::jpeg::JpegEncoder::new_with_quality(
                        &mut buf,
                        quality.unwrap_or(85).clamp(30, 98),
                    )
                    .encode_image(&img.to_rgb8())?
                }
                write(&format!("{prefix}-{:04}.{ext}", p + 1), buf.get_ref())?;
            }
        } else {
            let name = format!("{prefix}.{ext}");
            if kind == "Compress" {
                write(&name, &compress(b, quality)?)?;
            } else {
                write(&name, &export(b, kind, &pages)?)?;
            }
        }
    }
    Ok(zip.finish()?.into_inner())
}

// RFC 2045 MIME body. An explicit draft file keeps the mail handoff offline.
pub fn email(b: &Bytes, name: &str) -> Result<Vec<u8>> {
    ensure!(
        b.len() <= 100_000_000,
        "Select a PDF smaller than 100 MB for a draft."
    );
    let stem = std::path::Path::new(name)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .take(90)
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect::<String>();
    let filename = format!("{stem}.pdf");
    let boundary = format!("kami-{:032x}", rand::random::<u128>());
    let mut dst=format!("X-Unsent: 1\r\nSubject: {filename}\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"{boundary}\"\r\n\r\n--{boundary}\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n\r\n--{boundary}\r\nContent-Type: application/pdf; name=\"{filename}\"\r\nContent-Transfer-Encoding: base64\r\nContent-Disposition: attachment; filename=\"{filename}\"\r\n\r\n").into_bytes();
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    for line in b.chunks(57) {
        for group in line.chunks(3) {
            let [a, b, c] = [
                group[0],
                group.get(1).copied().unwrap_or(0),
                group.get(2).copied().unwrap_or(0),
            ];
            let char_at = |i: u8| ALPHABET[(i & 63) as usize];
            dst.push(char_at(a >> 2));
            dst.push(char_at((a << 4) | (b >> 4)));
            dst.push(if group.len() > 1 {
                char_at((b << 2) | (c >> 6))
            } else {
                b'='
            });
            dst.push(if group.len() > 2 { char_at(c) } else { b'=' });
        }
        dst.extend_from_slice(b"\r\n");
    }
    dst.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    Ok(dst)
}
pub fn compress(b: &Bytes, quality: Option<u8>) -> Result<Bytes> {
    let mut d = lopdf::Document::load_mem(b)?;
    d.prune_objects();
    if let Some(q) = quality {
        for obj in d.objects.values_mut() {
            let Ok(s) = obj.as_stream_mut() else { continue };
            let dict = &s.dict;
            if !dict
                .get(b"Subtype")
                .and_then(Object::as_name)
                .is_ok_and(|v| v == b"Image")
                || !dict
                    .get(b"ColorSpace")
                    .and_then(Object::as_name)
                    .is_ok_and(|v| v == b"DeviceRGB")
                || dict
                    .get(b"BitsPerComponent")
                    .and_then(Object::as_i64)
                    .unwrap_or(0)
                    != 8
                || [
                    b"SMask".as_slice(),
                    b"Mask",
                    b"Decode",
                    b"ImageMask",
                    b"Alternates",
                ]
                .iter()
                .any(|k| dict.has(k))
            {
                continue;
            }
            let (Ok(w), Ok(h)) = (
                dict.get(b"Width").and_then(Object::as_i64),
                dict.get(b"Height").and_then(Object::as_i64),
            ) else {
                continue;
            };
            if w < 64 || h < 64 || w.saturating_mul(h) > 35_000_000 {
                continue;
            }
            let (w, h) = (w as u32, h as u32);
            let pixels = if dict
                .get(b"Filter")
                .and_then(Object::as_name)
                .is_ok_and(|v| v == b"DCTDecode")
            {
                let Ok(im) = image::load_from_memory(&s.content) else {
                    continue;
                };
                if im.width() != w || im.height() != h {
                    continue;
                }
                im.to_rgb8()
            } else {
                let Ok(data) = s.decompressed_content_with_limit(3 * w as usize * h as usize + 1)
                else {
                    continue;
                };
                if data.len() != 3 * w as usize * h as usize {
                    continue;
                }
                let Some(im) = image::RgbImage::from_raw(w, h, data) else {
                    continue;
                };
                im
            };
            let mut jpeg = vec![];
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, q.clamp(30, 98))
                .encode_image(&pixels)?;
            if jpeg.len() < s.content.len() {
                s.set_content(jpeg);
                s.dict.remove(b"DecodeParms");
                s.dict.set("Filter", "DCTDecode");
            }
        }
    }
    d.compress();
    let out = pdf::encode(d)?;
    Ok(if out.len() < b.len() { out } else { b.clone() })
}
