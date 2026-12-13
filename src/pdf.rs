use anyhow::{Context, Result, bail, ensure};
use hayro::hayro_syntax::Pdf;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};
use std::{path::Path, sync::Arc};
pub type Bytes = Arc<Vec<u8>>;
pub fn read(path: &Path, password: &str) -> Result<Bytes> {
    ensure!(
        path.metadata()?.len() <= 300_000_000,
        "Select a file smaller than 300 MB."
    );
    let data = std::fs::read(path)?;
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    if matches!(ext.as_str(), "docx" | "xlsx" | "pptx" | "txt") && !data.starts_with(b"%PDF") {
        return crate::convert::import(&data, &ext);
    }
    if data.starts_with(b"\x89PNG") || data.starts_with(b"\xff\xd8") || data.starts_with(b"BM") {
        let mut d = blank();
        let id = d.page_iter().next().unwrap();
        let img = image::load_from_memory(&data)?;
        let (w, h) = (img.width() as f32, img.height() as f32);
        let k = 800. / w.max(h);
        let (w, h) = (k * w, k * h);
        d.get_dictionary_mut(id)?
            .set("MediaBox", vec![0.into(), 0.into(), w.into(), h.into()]);
        put_image(&mut d, id, img, 0., 0., w, h)?;
        return encode(d);
    }
    let d =
        match Document::load_mem_with_options(&data, lopdf::LoadOptions::with_password(password)) {
            Ok(doc) => doc,
            Err(lopdf::Error::InvalidPassword) => {
                // Some writers embed the encryption dictionary directly in the trailer.
                // Convert that one dictionary to a reference before normal password validation.
                let doc = Document::load_mem(&data)?;
                let direct = doc
                    .trailer
                    .get(b"Encrypt")?
                    .as_dict()
                    .context("Check the PDF password.")?
                    .clone();
                ensure!(doc.max_id < 10_000_000, "Too many PDF objects.");
                let mut update = lopdf::IncrementalDocument::create_from(data, doc);
                let id = update.new_document.add_object(direct);
                update.new_document.trailer.set("Encrypt", id);
                let mut normalized = Vec::new();
                update.save_to(&mut normalized)?;
                let mut decoded = Document::load_mem_with_options(
                    &normalized,
                    lopdf::LoadOptions::with_password(password),
                )
                .context("Cannot open the protected PDF. Check the password.")?;
                decoded.trailer.remove(b"Prev");
                ensure!(
                    decoded.encryption_state.is_some()
                        && !decoded.trailer.has(b"Encrypt")
                        && decoded.page_iter().next().is_some(),
                    "Cannot read the protected pages."
                );
                return encode(decoded);
            }
            Err(error) => return Err(error).context("Cannot open this PDF."),
        };
    ensure!(
        !d.trailer.has(b"Encrypt"),
        "Enter the password in Protect & Sign."
    );
    if d.encryption_state.is_some() {
        ensure!(
            d.page_iter().next().is_some(),
            "Cannot read the protected pages."
        );
        return encode(d);
    }
    Ok(Arc::new(data))
}
pub fn blank() -> Document {
    let mut d = Document::with_version("1.7");
    let root = d.new_object_id();
    let p=d.add_object(dictionary!{"Type"=>"Page","Parent"=>root,"Resources"=>dictionary!{},"MediaBox"=>vec![0.into(),0.into(),595.into(),842.into()]});
    d.objects.insert(
        root,
        dictionary! {"Type"=>"Pages","Count"=>1,"Kids"=>vec![p.into()]}.into(),
    );
    let c = d.add_object(dictionary! {"Type"=>"Catalog","Pages"=>root});
    d.trailer.set("Root", c);
    d
}
pub fn encode(mut d: Document) -> Result<Bytes> {
    let mut bytes = Vec::new();
    d.save_to(&mut bytes)?;
    Ok(Arc::new(bytes))
}
pub fn count(b: &Bytes) -> Result<usize> {
    let p =
        Pdf::new(b.clone()).map_err(|e| anyhow::anyhow!("Cannot read the PDF page tree. {e:?}"))?;
    let n = p.pages().iter().count();
    ensure!(n > 0, "The file has no pages.");
    Ok(n)
}
pub fn render(b: &Bytes, index: usize, pixels: f32) -> Result<image::RgbaImage> {
    render_limit(b, index, pixels, 4096.)
}
pub fn render_limit(b: &Bytes, index: usize, pixels: f32, limit: f32) -> Result<image::RgbaImage> {
    let pdf = Pdf::new(b.clone()).map_err(|_| anyhow::anyhow!("Cannot display this PDF."))?;
    let p = pdf.pages().iter().nth(index).context("Page not found.")?;
    // Resolve the selected appearance only for rendering. Preserve all field states in the PDF.
    use hayro::hayro_syntax::object::{Array, Dict};
    let prepared;
    let p = if p
        .raw()
        .get::<Array<'_>>(b"Annots")
        .is_some_and(|list| list.iter::<Dict<'_>>().any(|a| a.contains_key(b"AS")))
    {
        let mut d = Document::load_mem(b)?;
        let id = d.page_iter().nth(index).context("Missing page.")?;
        let mut list = d
            .get_dictionary(id)?
            .get_deref(b"Annots", &d)?
            .as_array()?
            .clone();
        for entry in &mut list {
            let Ok((_, obj)) = d.dereference(entry) else {
                continue;
            };
            let Ok(mut a) = obj.as_dict().cloned() else {
                continue;
            };
            let Ok(key) = a.get(b"AS").and_then(Object::as_name) else {
                continue;
            };
            let Ok(stream) = a
                .get_deref(b"AP", &d)
                .and_then(Object::as_dict)
                .and_then(|v| v.get_deref(b"N", &d))
                .and_then(Object::as_dict)
                .and_then(|v| v.get(key))
                .cloned()
            else {
                continue;
            };
            a.set("AP", dictionary! {"N"=>stream});
            *entry = d.add_object(a).into();
        }
        d.get_dictionary_mut(id)?.set("Annots", list);
        prepared = Pdf::new(encode(d)?).map_err(|_| anyhow::anyhow!("Cannot draw fields."))?;
        prepared
            .pages()
            .iter()
            .nth(index)
            .context("Missing page.")?
    } else {
        p
    };
    let (w, h) = p.render_dimensions();
    ensure!(
        w > 0. && h > 0. && w.is_finite() && h.is_finite(),
        "Invalid page size."
    );
    let s = (pixels / w).min((limit - 1.) / h).min((limit - 1.) / w);
    ensure!(
        s.is_finite() && w * s >= 1. && h * s >= 1.,
        "Invalid page size."
    );
    let pix = hayro::render(
        p,
        &Default::default(),
        &Default::default(),
        &hayro::RenderSettings {
            x_scale: s,
            y_scale: s,
            bg_color: hayro::vello_cpu::color::palette::css::WHITE,
            ..Default::default()
        },
    );
    image::RgbaImage::from_raw(
        pix.width() as u32,
        pix.height() as u32,
        pix.data_as_u8_slice().to_vec(),
    )
    .context("Cannot read the page image.")
}
pub fn text(b: &Bytes, p: Option<usize>) -> Result<String> {
    let d = Document::load_mem(b)?;
    let pages = match p {
        Some(i) => vec![i as u32 + 1],
        None => d.get_pages().into_keys().collect(),
    };
    Ok(d.extract_text(&pages)?)
}
pub(crate) fn inherit(d: &Document, mut id: ObjectId, key: &[u8]) -> Option<Object> {
    for _ in 0..64 {
        let page = d.get_dictionary(id).ok()?;
        if let Ok(o) = page.get(key) {
            return Some(o.clone());
        }
        id = page.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}
pub(crate) fn direct(d: &Document, o: Option<Object>) -> Option<Object> {
    o.and_then(|v| d.dereference(&v).ok().map(|x| x.1.clone()))
}
pub(crate) fn flatten(d: &mut Document) -> Result<Vec<ObjectId>> {
    let ids: Vec<_> = d.page_iter().collect();
    for &id in &ids {
        for k in ["Resources", "MediaBox", "CropBox", "Rotate"] {
            if let Some(v) = inherit(d, id, k.as_bytes()) {
                d.get_dictionary_mut(id)?.set(k, v);
            }
        }
    }
    Ok(ids)
}
pub(crate) fn tree(d: &mut Document, ids: &[ObjectId]) -> Result<()> {
    ensure!(!ids.is_empty(), "Keep at least one page.");
    let root=d.add_object(dictionary!{"Type"=>"Pages","Kids"=>ids.iter().map(|&x|x.into()).collect::<Vec<Object>>(),"Count"=>ids.len() as i64});
    for &id in ids {
        d.get_dictionary_mut(id)?.set("Parent", root);
    }
    d.catalog_mut()?.set("Pages", root);
    d.prune_objects();
    Ok(())
}
pub fn arrange(d: &mut Document, index: usize, cmd: &str, other: Option<Bytes>) -> Result<usize> {
    let mut ids = flatten(d)?;
    ensure!(index < ids.len(), "Page not found.");
    let mut labels = crate::pages::labels(d, &ids)?;
    let mut pos = index;
    match cmd {
        "Append" | "Insert blank" => {
            let mut src = if let Some(b) = other {
                Document::load_mem(&b)?
            } else {
                blank()
            };
            src.renumber_objects_with(d.max_id + 1);
            let more = flatten(&mut src)?;
            ensure!(!more.is_empty(), "No pages to add.");
            labels.extend(crate::pages::labels(&src, &more)?);
            let marks = crate::pages::bookmarks(&src, &more);
            crate::pages::links(&mut src, &more)?;
            d.max_id = d.max_id.max(src.max_id);
            d.objects.extend(src.objects);
            pos = if cmd == "Append" {
                ids.len()
            } else {
                index + 1
            };
            ids.splice(pos..pos, more);
            crate::pages::restore(d, marks)?;
            if cmd == "Append" {
                crate::pages::fields(d, &ids)?;
            }
        }
        "Delete" => {
            ids.remove(index);
            pos = pos.min(ids.len().saturating_sub(1));
            crate::pages::retain(d, &ids, false)?;
            return Ok(pos);
        }
        "Extract" => {
            ids = vec![ids[index]];
            pos = 0;
            crate::pages::retain(d, &ids, true)?;
            return Ok(pos);
        }
        "Duplicate" => {
            let id = crate::pages::duplicate(d, ids[index])?;
            if let Some(v) = labels.get(&ids[index]).cloned() {
                labels.insert(id, v);
            }
            pos += 1;
            ids.insert(pos, id);
            crate::pages::fields(d, &ids)?;
        }
        "Earlier" | "Later" => {
            pos = if cmd == "Earlier" {
                index.saturating_sub(1)
            } else {
                (index + 1).min(ids.len() - 1)
            };
            ids.swap(index, pos);
        }
        _ => bail!("Unknown page command."),
    }
    crate::pages::apply_labels(d, &ids, labels)?;
    tree(d, &ids)?;
    Ok(pos)
}
pub(crate) fn rotation(d: &Document, id: ObjectId) -> i64 {
    direct(d, inherit(d, id, b"Rotate"))
        .and_then(|x| x.as_i64().ok())
        .unwrap_or(0)
        .rem_euclid(360)
}
pub fn rotate(d: &mut Document, id: ObjectId, delta: i64) -> Result<()> {
    let r = (rotation(d, id) + delta).rem_euclid(360);
    d.get_dictionary_mut(id)?.set("Rotate", r);
    Ok(())
}
pub(crate) fn bounds(d: &Document, id: ObjectId) -> Result<[f32; 4]> {
    let rect = direct(
        d,
        inherit(d, id, b"CropBox").or_else(|| inherit(d, id, b"MediaBox")),
    )
    .context("Missing page dimensions.")?;
    let a = rect.as_array()?;
    ensure!(a.len() == 4, "Invalid page dimensions.");
    Ok([
        a[0].as_float()?,
        a[1].as_float()?,
        a[2].as_float()?,
        a[3].as_float()?,
    ])
}
pub(crate) fn resource(
    d: &mut Document,
    id: ObjectId,
    category: &str,
    v: Object,
) -> Result<String> {
    let mut r = direct(d, inherit(d, id, b"Resources"))
        .and_then(|o| o.as_dict().ok().cloned())
        .unwrap_or_default();
    let mut group = direct(d, r.get(category.as_bytes()).ok().cloned())
        .and_then(|o| o.as_dict().ok().cloned())
        .unwrap_or_default();
    let oid = d.add_object(v);
    let mut name = format!("Kami{}", oid.0);
    while group.has(name.as_bytes()) {
        name.push('x');
    }
    group.set(name.as_bytes(), oid);
    r.set(category, group);
    d.get_dictionary_mut(id)?.set("Resources", r);
    Ok(name)
}
pub(crate) fn overlay(d: &mut Document, id: ObjectId, ops: String) -> Result<()> {
    let streams = d.get_page_contents(id);
    let first = d.add_object(Stream::new(Dictionary::new(), b"q\n".to_vec()));
    let last = d.add_object(Stream::new(
        Dictionary::new(),
        format!("\nQ\nq\n{ops}\nQ\n").into_bytes(),
    ));
    let mut arr = vec![Object::Reference(first)];
    arr.extend(streams.into_iter().map(Object::Reference));
    arr.push(last.into());
    d.get_dictionary_mut(id)?.set("Contents", arr);
    Ok(())
}
pub fn put_image(
    d: &mut Document,
    id: ObjectId,
    img: image::DynamicImage,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) -> Result<()> {
    let name = image_resource(d, id, img)?;
    overlay(d, id, format!("{w} 0 0 {h} {x} {y} cm /{name} Do"))
}
pub fn image_resource(d: &mut Document, id: ObjectId, img: image::DynamicImage) -> Result<String> {
    let mut mask = None;
    if img.color().has_alpha() {
        let alpha: Vec<_> = img.to_rgba8().pixels().map(|p| p[3]).collect();
        if alpha.iter().any(|a| *a < 255) {
            let mut s = Stream::new(
                dictionary! {"Type"=>"XObject","Subtype"=>"Image","Width"=>img.width()as i64,"Height"=>img.height()as i64,"ColorSpace"=>"DeviceGray","BitsPerComponent"=>8},
                alpha,
            );
            s.compress()?;
            mask = Some(d.add_object(s));
        }
    }
    let mut s = Stream::new(
        dictionary! {"Type"=>"XObject","Subtype"=>"Image","Width"=>img.width() as i64,"Height"=>img.height() as i64,"ColorSpace"=>"DeviceRGB","BitsPerComponent"=>8},
        img.to_rgb8().into_raw(),
    );
    s.compress()?;
    if let Some(alpha) = mask {
        s.dict.set("SMask", alpha);
    }
    resource(d, id, "XObject", s.into())
}
pub fn mark(
    d: &mut Document,
    id: ObjectId,
    mode: &str,
    pts: &[[f32; 2]],
    label: &str,
    size: f32,
    color: [u8; 3],
) -> Result<()> {
    let [l, b, r, t] = bounds(d, id)?;
    let rot = rotation(d, id);
    let xy = |[x, y]: [f32; 2]| match rot {
        90 => (l + y * (r - l), b + x * (t - b)),
        180 => (r - x * (r - l), b + y * (t - b)),
        270 => (r - y * (r - l), t - x * (t - b)),
        _ => (l + x * (r - l), t - y * (t - b)),
    };
    let (x, y) = xy(pts[0]);
    let (a, c) = xy(*pts.last().unwrap());
    let [red, g, blue] = color.map(|n| n as f32 / 255.);
    let rgb = format!("{red:.4} {g:.4} {blue:.4}");
    let rect = format!(
        "{} {} {} {}",
        x.min(a),
        y.min(c),
        (x - a).abs(),
        (y - c).abs()
    );
    let ops = match mode {
        "Crop" => {
            ensure!(
                (x - a).abs() > 5. && (y - c).abs() > 5.,
                "Select a larger area."
            );
            d.get_dictionary_mut(id)?.set(
                "CropBox",
                vec![
                    x.min(a).into(),
                    y.min(c).into(),
                    x.max(a).into(),
                    y.max(c).into(),
                ],
            );
            return Ok(());
        }
        "Text" | "Type signature" | "Stamp" => {
            ensure!(
                !label.is_empty() && label.bytes().all(|n| (32..127).contains(&n)),
                "Enter text with standard English characters."
            );
            let font = match mode {
                "Type signature" => "Times-Italic",
                "Stamp" => "Helvetica-Bold",
                _ => "Helvetica",
            };
            let f=resource(d,id,"Font",dictionary!{"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>font,"Encoding"=>"WinAnsiEncoding"}.into())?;
            let hex = label
                .bytes()
                .map(|i| format!("{i:02X}"))
                .collect::<String>();
            let m = match rot {
                90 => "0 1 -1 0",
                180 => "-1 0 0 -1",
                270 => "0 -1 1 0",
                _ => "1 0 0 1",
            };
            format!("BT /{f} {size} Tf {rgb} rg {m} {x} {y} Tm <{hex}> Tj ET")
        }
        "Highlight" => {
            let state = resource(
                d,
                id,
                "ExtGState",
                dictionary! {"Type"=>"ExtGState","ca"=>0.5f32,"BM"=>"Multiply"}.into(),
            )?;
            format!("/{state} gs 1 0.86 0 rg {rect} re f")
        }
        "Arrow" => {
            let theta = (c - y).atan2(a - x);
            let tip = |angle: f32| format!("{} {}", a - 10. * angle.cos(), c - 10. * angle.sin());
            format!(
                "{rgb} RG 1.6 w {x} {y} m {a} {c} l {} l {a} {c} m {} l S",
                tip(theta - 0.45),
                tip(theta + 0.45)
            )
        }
        "Ellipse" => {
            let mut s = format!("{rgb} RG 1.5 w ");
            for i in 0..64 {
                let k = i as f32 * std::f32::consts::TAU / 64.;
                s += &format!(
                    "{} {} {} ",
                    (x + a + (x - a) * k.cos()) * 0.5,
                    (y + c + (y - c) * k.sin()) * 0.5,
                    if i == 0 { "m" } else { "l" }
                );
            }
            s + "h S"
        }
        "Box" => format!("{rgb} RG 1.5 w {rect} re S"),
        "Line" => format!("{rgb} RG 1.5 w {x} {y} m {a} {c} l S"),
        "Pen" | "Sign" => {
            let mut p = format!("{rgb} RG 1.8 w 1 J 1 j {x} {y} m ");
            for &pt in pts {
                let (a, c) = xy(pt);
                p += &format!("{a:.3} {c:.3} l ");
            }
            p + "S"
        }
        _ => bail!("Select a drawing tool."),
    };
    overlay(d, id, ops)
}
pub fn replace(d: &mut Document, i: usize, id: ObjectId, from: &str, to: &str) -> Result<()> {
    ensure!(
        !from.is_empty() && from != to,
        "Enter the old and new text."
    );
    let content = d.get_page_content_with_limit(id, 100_000_000)?;
    let own = d.add_object(Stream::new(dictionary! {}, content));
    d.get_dictionary_mut(id)?.set("Contents", own);
    ensure!(
        d.replace_partial_text(i as u32 + 1, from, to, None)? > 0,
        "Cannot find this text in one editable text run."
    );
    Ok(())
}
pub fn protect(mut d: Document, password: &str, owner: &str, allow: [bool; 4]) -> Result<Bytes> {
    use lopdf::{
        EncryptionState, EncryptionVersion, Permissions,
        encryption::crypt_filters::{Aes256CryptFilter, CryptFilter},
    };
    ensure!(
        (8..=100).contains(&password.len()),
        "Use 8 to 100 bytes for the password."
    );
    let mut permissions = Permissions::all();
    if !allow[0] {
        permissions.remove(Permissions::PRINTABLE | Permissions::PRINTABLE_IN_HIGH_QUALITY);
    }
    if !allow[1] {
        permissions.remove(Permissions::COPYABLE);
    }
    if !allow[2] {
        permissions.remove(Permissions::MODIFIABLE | Permissions::ASSEMBLABLE);
    }
    if !allow[3] {
        permissions.remove(Permissions::ANNOTABLE | Permissions::FILLABLE);
    }
    if !owner.is_empty() || !allow.iter().all(|v| *v) {
        ensure!(
            (8..=100).contains(&owner.len()) && owner != password,
            "Set a different owner password of 8 to 100 bytes."
        );
    }
    let key: [u8; 32] = rand::random();
    let filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
    let state = EncryptionState::try_from(EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: std::collections::BTreeMap::from([(b"StdCF".to_vec(), filter)]),
        file_encryption_key: &key,
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: if owner.is_empty() { password } else { owner },
        user_password: password,
        permissions,
    })?;
    d.version = "2.0".into();
    d.encrypt(&state)?;
    encode(d)
}
pub fn ocr(b: &Bytes, p: usize, searchable: bool) -> Result<(String, Option<Bytes>)> {
    ocr_area(b, p, searchable, None)
}
pub fn ocr_area(
    b: &Bytes,
    p: usize,
    searchable: bool,
    area: Option<[f32; 4]>,
) -> Result<(String, Option<Bytes>)> {
    use ocrs::TextItem;
    use ocrs::{ImageSource, OcrEngine, OcrEngineParams};
    let dir = std::env::current_exe()?.parent().unwrap().join("Models");
    let load = |name: &str| {
        rten::Model::load_file(dir.join(name))
            .context("Check the OCR files in Models. See README.md.")
    };
    let engine = OcrEngine::new(OcrEngineParams {
        detection_model: Some(load("text-detection.onnx")?),
        recognition_model: Some(load("text-recognition.onnx")?),
        ..Default::default()
    })?;
    let img = image::DynamicImage::ImageRgba8(render(b, p, 1600.)?).into_rgb8();
    let img = if let Some([x, y, r, t]) = area {
        ensure!(!searchable, "Use full-page OCR for a searchable copy.");
        let (w, h) = (img.width() as f32, img.height() as f32);
        let (x, y, r, t) = (
            (x * w) as u32,
            (y * h) as u32,
            (r * w) as u32,
            (t * h) as u32,
        );
        ensure!(
            r > x + 4 && t > y + 4 && r <= img.width() && t <= img.height(),
            "Select a larger area."
        );
        image::imageops::crop_imm(&img, x, y, r - x, t - y).to_image()
    } else {
        img
    };
    let input = engine.prepare_input(ImageSource::from_bytes(img.as_raw(), img.dimensions())?)?;
    let words = engine.detect_words(&input)?;
    let lines = engine.find_text_lines(&input, &words);
    let results = engine.recognize_text(&input, &lines)?;
    let text = results
        .iter()
        .flatten()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    ensure!(
        !text.trim().is_empty(),
        "OCR did not find text on this page."
    );
    if !searchable {
        return Ok((text, None));
    }
    let mut d = Document::load_mem(b)?;
    let id = d.page_iter().nth(p).context("Missing page.")?;
    let [l, b, r, t] = bounds(&d, id)?;
    let rot = rotation(&d, id);
    let f=resource(&mut d,id,"Font",dictionary!{"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Helvetica","Encoding"=>"WinAnsiEncoding"}.into())?;
    let mut ops = String::from("BT 3 Tr ");
    for line in results.iter().flatten() {
        let rect = line.bounding_rect();
        let x = rect.left() as f32 / img.width() as f32;
        let y = rect.bottom() as f32 / img.height() as f32;
        let (matrix, x, y, extent) = match rot {
            90 => ("0 1 -1 0", l + y * (r - l), b + x * (t - b), r - l),
            180 => ("-1 0 0 -1", r - x * (r - l), b + y * (t - b), t - b),
            270 => ("0 -1 1 0", r - y * (r - l), t - x * (t - b), r - l),
            _ => ("1 0 0 1", l + x * (r - l), t - y * (t - b), t - b),
        };
        let size = (rect.height() as f32 / img.height() as f32 * extent).max(1.);
        let hex = line
            .to_string()
            .bytes()
            .filter(|c| (32..127).contains(c))
            .map(|v| format!("{v:02X}"))
            .collect::<String>();
        ops += &format!("/{f} {size:.3} Tf {matrix} {x:.3} {y:.3} Tm <{hex}> Tj ");
    }
    ops += "ET";
    overlay(&mut d, id, ops)?;
    Ok((text, Some(encode(d)?)))
}

// A new image-only document contains no PDF objects from the original file.
pub fn redact_page(bytes: &Bytes, index: usize, pts: &[[f32; 2]]) -> Result<Bytes> {
    redact_document(bytes, pts, &[index], true)
}
pub fn redact_document(
    bytes: &Bytes,
    pts: &[[f32; 2]],
    pages: &[usize],
    extract: bool,
) -> Result<Bytes> {
    ensure!(
        pts.len() >= 2 && !pages.is_empty(),
        "Select an area and at least one page."
    );
    ensure!(
        pts.iter().flatten().all(|v| (0.0..=1.0).contains(v)),
        "Invalid area."
    );
    let dims = crate::reader::dimensions(bytes)?;
    let mut d = blank();
    let mut ids = vec![];
    for (index, [pw, ph]) in dims.into_iter().enumerate() {
        if extract && !pages.contains(&index) {
            continue;
        }
        let mut image = render(bytes, index, 2200.)?;
        if pages.contains(&index) {
            let [x1, y1] = pts[0];
            let [x2, y2] = *pts.last().unwrap();
            let (w, h) = (image.width() as f32, image.height() as f32);
            ensure!(
                (x2 - x1).abs() * w > 2. && (y2 - y1).abs() * h > 2.,
                "Select a larger area."
            );
            for y in (y1.min(y2) * h).floor() as u32..(y1.max(y2) * h).ceil() as u32 {
                for x in (x1.min(x2) * w).floor() as u32..(x1.max(x2) * w).ceil() as u32 {
                    image.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
                }
            }
        }
        let id=d.add_object(dictionary!{"Type"=>"Page","MediaBox"=>vec![0.into(),0.into(),pw.into(),ph.into()],"Resources"=>dictionary!{}});
        ids.push(id);
        put_image(&mut d, id, image.into(), 0., 0., pw, ph)?;
        ensure!(
            d.objects
                .values()
                .filter_map(|v| v.as_stream().ok())
                .map(|s| s.content.len())
                .sum::<usize>()
                < 280_000_000,
            "Image copy too large. Extract a smaller range first."
        );
    }
    tree(&mut d, &ids)?;
    encode(d)
}
