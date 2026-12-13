use crate::pdf;
use anyhow::{Context, Result, bail, ensure};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary, text_string};

#[derive(Clone, Copy)]
pub struct Style {
    pub width: f32,
    pub fill: bool,
    pub inside: [u8; 3],
    pub opacity: u8,
    pub dashed: bool,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            width: 1.8,
            fill: false,
            inside: [160, 205, 255],
            opacity: 100,
            dashed: false,
        }
    }
}
pub fn date() -> Result<Object> {
    let t = der::DateTime::from_system_time(std::time::SystemTime::now())?;
    Ok(Object::string_literal(format!(
        "D:{:04}{:02}{:02}{:02}{:02}{:02}Z",
        t.year(),
        t.month(),
        t.day(),
        t.hour(),
        t.minutes(),
        t.seconds()
    )))
}
fn values(data: &[f32]) -> Object {
    Object::Array(data.iter().map(|&v| Object::Real(v.into())).collect())
}
pub fn create(
    doc: &mut Document,
    page: ObjectId,
    mode: &str,
    points: &[[f32; 2]],
    style: Style,
    color: [u8; 3],
    author: &str,
) -> Result<()> {
    ensure!(
        points.len() >= 2 && points.len() <= 100000,
        "Draw a shorter path."
    );
    let [l, b, r, t] = pdf::bounds(doc, page)?;
    let rotation = pdf::rotation(doc, page);
    let xy = |[x, y]: [f32; 2]| match rotation {
        90 => [l + y * (r - l), b + x * (t - b)],
        180 => [r - x * (r - l), b + y * (t - b)],
        270 => [r - y * (r - l), t - x * (t - b)],
        _ => [l + x * (r - l), t - y * (t - b)],
    };
    let mut obj = dictionary! {"Type"=>"Annot","F"=>4,"CreationDate"=>date()?};
    if !author.trim().is_empty() {
        obj.set("T", text_string(author));
    }
    let ends = [xy(points[0]), xy(*points.last().unwrap())];
    let (kind, data) = match mode {
        "Pen" => ("Ink", points.iter().copied().map(xy).collect()),
        "Line" | "Arrow" => ("Line", ends.to_vec()),
        "Box" => ("Square", ends.to_vec()),
        "Ellipse" => ("Circle", ends.to_vec()),
        _ => bail!("Choose a drawing tool."),
    };
    obj.set("Subtype", kind);
    obj.set("KamiShape", mode);
    if mode == "Arrow" {
        obj.set(
            "LE",
            vec![
                Object::Name(b"None".to_vec()),
                Object::Name(b"OpenArrow".to_vec()),
            ],
        );
    }
    let coords = data.into_iter().flatten().collect::<Vec<_>>();
    if kind == "Line" {
        obj.set("L", values(&coords));
    }
    if kind == "Ink" {
        obj.set("InkList", vec![values(&coords)]);
    }
    obj.set("KamiPoints", values(&coords));
    appearance(doc, &mut obj, style, color)?;
    crate::tools::attach(doc, page, obj)
}
pub fn change(doc: &mut Document, id: ObjectId, style: Style, color: [u8; 3]) -> Result<()> {
    let mut obj = doc.get_dictionary(id)?.clone();
    appearance(doc, &mut obj, style, color)?;
    *doc.get_dictionary_mut(id)? = obj;
    Ok(())
}
fn appearance(
    doc: &mut Document,
    obj: &mut Dictionary,
    style: Style,
    color: [u8; 3],
) -> Result<()> {
    let kind = obj.get(b"KamiShape")?.as_name()?.to_vec();
    let raw = obj.get(b"KamiPoints")?.as_array()?;
    ensure!(
        raw.len() >= 4 && raw.len() <= 200000 && raw.len() % 2 == 0,
        "Invalid shape."
    );
    let points = raw
        .chunks_exact(2)
        .map(|p| Ok([p[0].as_float()?, p[1].as_float()?]))
        .collect::<Result<Vec<_>>>()?;
    let mut min = [f32::MAX; 2];
    let mut max = [f32::MIN; 2];
    for v in &points {
        for i in 0..2 {
            ensure!(v[i].is_finite() && v[i].abs() < 1e7, "Invalid point.");
            min[i] = min[i].min(v[i]);
            max[i] = max[i].max(v[i]);
        }
    }
    let line = style.width.clamp(0.5, 24.);
    let tip = (line * 3.).max(9.);
    let pad = line + if kind == b"Arrow" { tip } else { 0. };
    let [x, y] = [min[0] - pad, min[1] - pad];
    let (w, h) = (max[0] - min[0], max[1] - min[1]);
    let fill = style.fill && matches!(kind.as_slice(), b"Box" | b"Ellipse");
    let alpha = style.opacity.clamp(5, 100) as f32 / 100.;
    let edge = color.map(|v| v as f32 / 255.);
    let center = style.inside.map(|v| v as f32 / 255.);
    let [r, g, b] = edge;
    let [fr, fg, fb] = center;
    obj.set("M", date()?);
    obj.set("Rect", values(&[x, y, max[0] + pad, max[1] + pad]));
    obj.set("C", values(&edge));
    obj.set("CA", alpha);
    if fill {
        obj.set("IC", values(&center));
    } else {
        obj.remove(b"IC");
    }
    let mut border = dictionary! {"W"=>line,"S"=>if style.dashed{"D"}else{"S"}};
    if style.dashed {
        border.set("D", values(&[line * 3., line * 2.]));
    }
    obj.set("BS", border);
    let mut ops = format!("q /GS gs {r} {g} {b} RG {fr} {fg} {fb} rg {line} w 1 J 1 j ");
    if style.dashed {
        ops += &format!("[{} {}] 0 d ", line * 3., line * 2.)
    }
    match kind.as_slice() {
        b"Pen" | b"Line" | b"Arrow" => {
            for (i, [u, v]) in points.iter().enumerate() {
                ops += &format!(
                    "{:.4} {:.4} {} ",
                    u - x,
                    v - y,
                    if i == 0 { "m" } else { "l" }
                )
            }
            if kind == b"Arrow" {
                let [ax, ay] = points[0];
                let [bx, by] = *points.last().context("Missing arrow.")?;
                let theta = (by - ay).atan2(bx - ax);
                ops += "S [] 0 d ";
                for offset in [-0.45, 0.45] {
                    ops += &format!(
                        "{} {} m {} {} l ",
                        bx - x,
                        by - y,
                        bx - x - tip * (theta + offset).cos(),
                        by - y - tip * (theta + offset).sin()
                    );
                }
            }
        }
        b"Box" => ops += &format!("{pad} {pad} {w} {h} re "),
        b"Ellipse" => {
            for n in 0..80 {
                let theta = n as f32 * std::f32::consts::TAU / 80.;
                ops += &format!(
                    "{:.4} {:.4} {} ",
                    pad + w * (1. + theta.cos()) / 2.,
                    pad + h * (1. + theta.sin()) / 2.,
                    if n == 0 { "m" } else { "l" }
                )
            }
            ops += "h ";
        }
        _ => bail!("Unsupported drawing."),
    }
    ops += if fill { "B Q" } else { "S Q" };
    let stream = Stream::new(
        dictionary! {"Type"=>"XObject","Subtype"=>"Form","BBox"=>values(&[0.,0.,w+2.*pad,h+2.*pad]),"Resources"=>dictionary!{"ExtGState"=>dictionary!{"GS"=>dictionary!{"CA"=>alpha,"ca"=>alpha}}}},
        ops.into_bytes(),
    );
    let ap = doc.add_object(stream);
    obj.set("AP", dictionary! {"N"=>ap});
    Ok(())
}
pub fn read(obj: &Dictionary) -> Option<(Style, [u8; 3])> {
    obj.get(b"KamiShape").ok()?;
    let rgb = |name: &[u8]| -> Option<[u8; 3]> {
        let arr = obj.get(name).ok()?.as_array().ok()?;
        let mut c = [0; 3];
        for i in 0..3 {
            c[i] = (arr.get(i)?.as_float().ok()? * 255.).round() as u8
        }
        Some(c)
    };
    let edge = rgb(b"C")?;
    let inside = rgb(b"IC");
    let border = obj.get(b"BS").ok()?.as_dict().ok()?;
    let style = Style {
        width: border.get(b"W").ok()?.as_float().ok()?.clamp(0.5, 24.),
        fill: inside.is_some(),
        inside: inside.unwrap_or([160, 205, 255]),
        opacity: (obj.get(b"CA").ok()?.as_float().ok()? * 100.).round() as u8,
        dashed: border.has(b"D"),
    };
    Some((style, edge))
}
