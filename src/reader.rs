use crate::pdf::Bytes;
use anyhow::{Result, ensure};
use hayro::hayro_interpret::{font::Glyph, hayro_cmap::BfString, hayro_syntax::Pdf, *};
use kurbo::{Affine, BezPath, Rect};
pub type Area = [f32; 4];

#[derive(Default)]
pub struct TextMap {
    pub spans: Vec<(String, Area)>,
}
impl Device<'_> for TextMap {
    fn set_soft_mask(&mut self, _: Option<SoftMask<'_>>) {}
    fn set_blend_mode(&mut self, _: BlendMode) {}
    fn draw_path(&mut self, _: &BezPath, _: Affine, _: &Paint<'_>, _: &PathDrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'_>>, _: BlendMode) {}
    fn draw_image(&mut self, _: Image<'_, '_>, _: Affine) {}
    fn pop_clip_path(&mut self) {}
    fn pop_transparency_group(&mut self) {}
    fn draw_glyph(
        &mut self,
        g: &Glyph<'_>,
        t: Affine,
        f: Affine,
        _: &Paint<'_>,
        _: &GlyphDrawMode,
    ) {
        if self.spans.len() >= 500_000 {
            return;
        }
        let s = match g.as_unicode() {
            Some(BfString::Char(c)) => c.to_string(),
            Some(BfString::String(s)) => s,
            None => return,
        };
        let r = (t * f).transform_rect_bbox(Rect::new(0., -190., 510., 810.));
        if r.is_finite() {
            self.spans
                .push((s, [r.x0 as _, r.y0 as _, r.x1 as _, r.y1 as _]))
        }
    }
}
impl TextMap {
    pub fn read(b: &Bytes, index: usize) -> Result<Self> {
        let pdf = Pdf::new(b.clone()).map_err(|_| anyhow::anyhow!("Cannot read the page."))?;
        let p = pdf
            .pages()
            .iter()
            .nth(index)
            .ok_or_else(|| anyhow::anyhow!("Missing page."))?;
        let (w, h) = p.render_dimensions();
        ensure!(w > 0. && h > 0., "Invalid page dimensions.");
        let cache = InterpreterCache::new();
        let mut ctx = Context::new(
            p.initial_transform(true).to_kurbo(),
            Rect::new(0., 0., w as _, h as _),
            &cache,
            p.xref(),
            Default::default(),
        );
        let mut out = Self::default();
        interpret_page(p, &mut ctx, &mut out);
        for (_, r) in &mut out.spans {
            r[0] /= w;
            r[2] /= w;
            r[1] /= h;
            r[3] /= h;
        }
        Ok(out)
    }
    pub fn select(&self, [x, y, w, h]: Area) -> (String, Vec<Area>) {
        let mut s = String::new();
        let mut rects = vec![];
        let mut prev: Option<Area> = None;
        for (v, r) in &self.spans {
            let cx = (r[0] + r[2]) * 0.5;
            let cy = (r[1] + r[3]) * 0.5;
            if cx < x || cx > w || cy < y || cy > h {
                continue;
            }
            if let Some(a) = prev {
                if (r[1] - a[1]).abs() > (a[3] - a[1]) * 0.6 {
                    s.push('\n')
                } else if r[0] - a[2] > (a[2] - a[0]) * 0.8 && !s.ends_with(' ') {
                    s.push(' ')
                }
            }
            s += v;
            rects.push(*r);
            prev = Some(*r);
        }
        (s, rects)
    }
    pub fn find(&self, query: &str) -> Vec<Vec<Area>> {
        let mut s = String::new();
        let mut map = vec![];
        for (i, (v, _)) in self.spans.iter().enumerate() {
            s += &v.to_lowercase();
            map.resize(s.len(), i);
        }
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return vec![];
        }
        s.match_indices(&q)
            .take(5000)
            .map(|(i, _)| {
                self.spans[map[i]..=map[i + q.len() - 1]]
                    .iter()
                    .map(|s| s.1)
                    .collect()
            })
            .collect()
    }
}
pub fn dimensions(b: &Bytes) -> Result<Vec<[f32; 2]>> {
    let pdf = Pdf::new(b.clone()).map_err(|_| anyhow::anyhow!("Cannot read the page tree."))?;
    pdf.pages()
        .iter()
        .map(|p| {
            let (w, h) = p.render_dimensions();
            ensure!(
                w.is_finite() && h.is_finite() && w > 0. && h > 0.,
                "Invalid page size."
            );
            Ok([w, h])
        })
        .collect()
}

// Coalesce adjacent glyphs so a search match has a single, even highlight.
pub fn bands(hits: &[Area]) -> Vec<Area> {
    let mut out: Vec<Area> = Vec::new();
    for &r in hits {
        if let Some(a) = out.last_mut() {
            let h = a[3] - a[1];
            let w = a[2] - a[0];
            let along = (r[1] - a[1]).abs() < h * 0.3
                && (r[3] - a[3]).abs() < h * 0.3
                && r[0] <= a[2] + h
                && r[2] >= a[0] - h;
            let down = (r[0] - a[0]).abs() < w * 0.3
                && (r[2] - a[2]).abs() < w * 0.3
                && r[1] <= a[3] + w
                && r[3] >= a[1] - w;
            if along || down {
                *a = [
                    a[0].min(r[0]),
                    a[1].min(r[1]),
                    a[2].max(r[2]),
                    a[3].max(r[3]),
                ];
                continue;
            }
        }
        out.push(r)
    }
    out
}
impl TextMap {
    // Infer columns from repeated left edges of runs on horizontal baselines.
    pub fn table(&self) -> Vec<Vec<String>> {
        let mut glyphs = self
            .spans
            .iter()
            .filter(|(s, _)| !s.is_empty())
            .collect::<Vec<_>>();
        glyphs.sort_by(|a, b| a.1[3].total_cmp(&b.1[3]));
        let mut rows: Vec<Vec<_>> = vec![];
        let mut line = -10.;
        for g in glyphs {
            let [_, top, _, base] = g.1;
            if rows.is_empty() || base - line > (base - top) * 0.35 {
                rows.push(vec![]);
                line = base;
            }
            rows.last_mut().unwrap().push(g);
        }
        let mut cells = Vec::new();
        let mut starts = Vec::<f32>::new();
        for mut r in rows {
            r.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
            let mut record = Vec::<(f32, String)>::new();
            let mut end = -1.;
            for (s, coords) in r {
                let left = coords[0];
                if record.is_empty() || left - end > 0.024 {
                    record.push((left, String::new()));
                    if !starts.iter().any(|x| (x - left).abs() < 0.015) {
                        if starts.len() == 128 {
                            return vec![];
                        }
                        starts.push(left);
                    }
                }
                record.last_mut().unwrap().1.push_str(s);
                end = coords[2];
            }
            cells.push(record)
        }
        starts.sort_by(f32::total_cmp);
        if starts.len().saturating_mul(cells.len()) > 2_000_000 {
            return vec![];
        }
        cells
            .into_iter()
            .map(|row| {
                let mut out = vec![String::new(); starts.len()];
                for (x, text) in row {
                    if let Some(i) = starts.iter().position(|v| (x - v).abs() < 0.015) {
                        out[i].push_str(text.trim());
                    }
                }
                out
            })
            .collect()
    }
}
