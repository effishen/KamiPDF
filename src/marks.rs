use super::*;
use std::{fs, path::Path};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Mark {
    pub name: String,
    pub text: String,
    pub ink: Vec<Vec<[f32; 2]>>,
    pub color: [u8; 3],
    pub size: f32,
    pub stamp: bool,
}
impl Default for Mark {
    fn default() -> Self {
        Self {
            name: String::new(),
            text: String::new(),
            ink: vec![],
            color: [18, 59, 141],
            size: 24.,
            stamp: false,
        }
    }
}
impl Mark {
    fn check(&self) -> Result<()> {
        ensure!(
            (6.0..=144.).contains(&self.size) && self.name.len() <= 120,
            "Check the size and name."
        );
        if self.ink.is_empty() {
            ensure!(
                !self.text.trim().is_empty()
                    && self.text.len() <= 150
                    && self.text.bytes().all(|b| (32..127).contains(&b)),
                "Enter 1 to 150 standard English characters."
            );
        } else {
            ensure!(
                self.ink.len() <= 200
                    && self.ink.iter().all(|s| s.len() >= 2)
                    && self.ink.iter().map(Vec::len).sum::<usize>() <= 40000
                    && self
                        .ink
                        .iter()
                        .flatten()
                        .flatten()
                        .all(|p| (0.0..=1.).contains(p)),
                "Draw a shorter signature."
            );
        }
        Ok(())
    }
    pub fn save(&self, dir: &Path) -> Result<PathBuf> {
        self.check()?;
        ensure!(
            !self.name.trim().is_empty(),
            "Enter a name for the saved mark."
        );
        fs::create_dir_all(dir)?;
        let path = dir.join(format!("mark-{:016x}.json", rand::random::<u64>()));
        network::write_new(&path, &serde_json::to_vec(self)?)?;
        Ok(path)
    }
    pub fn load(dir: &Path) -> Result<Vec<(PathBuf, Self)>> {
        let mut out = vec![];
        if !dir.try_exists()? {
            return Ok(out);
        }
        for f in fs::read_dir(dir)? {
            let f = f?;
            let name = f.file_name();
            let name = name.to_string_lossy();
            if !name.starts_with("mark-")
                || !name.ends_with(".json")
                || name.len() != 26
                || !f.file_type()?.is_file()
                || f.metadata()?.len() > 2_000_000
            {
                continue;
            }
            if let Ok(m) = serde_json::from_slice::<Self>(&fs::read(f.path())?) {
                if m.check().is_ok() {
                    out.push((f.path(), m))
                }
            }
        }
        out.sort_by(|a, b| a.1.name.cmp(&b.1.name));
        Ok(out)
    }
    pub fn lines(&self, [l, t, r, b]: [f32; 4]) -> Vec<Vec<[f32; 2]>> {
        let mut bounds = [1f32, 1., 0., 0.];
        for &[x, y] in self.ink.iter().flatten() {
            bounds = [
                bounds[0].min(x),
                bounds[1].min(y),
                bounds[2].max(x),
                bounds[3].max(y),
            ];
        }
        let [x, y, u, v] = bounds;
        self.ink
            .iter()
            .map(|s| {
                s.iter()
                    .map(|p| {
                        [
                            l + (r - l) * (p[0] - x) / (u - x).max(0.001),
                            t + (b - t) * (p[1] - y) / (v - y).max(0.001),
                        ]
                    })
                    .collect()
            })
            .collect()
    }
    pub fn place(
        &self,
        doc: &mut lopdf::Document,
        id: lopdf::ObjectId,
        area: [f32; 4],
    ) -> Result<()> {
        self.check()?;
        ensure!(
            !self.ink.is_empty() && area[2] - area[0] > 0.002 && area[3] - area[1] > 0.002,
            "Drag a larger box for the signature."
        );
        for line in self.lines(area) {
            pdf::mark(doc, id, "Sign", &line, "", self.size, self.color)?;
        }
        Ok(())
    }
}
pub(super) struct Pad {
    pub draft: Mark,
    root: PathBuf,
    saved: Vec<(PathBuf, Mark)>,
    remove: Option<usize>,
    message: String,
}
impl Pad {
    pub fn new(stamp: bool) -> Result<Self> {
        let root = std::env::current_exe()?.parent().unwrap().join("Data");
        let saved = Mark::load(&root)?;
        Ok(Self {
            draft: Mark {
                stamp,
                ..Default::default()
            },
            root,
            saved,
            remove: None,
            message: String::new(),
        })
    }
    fn draw(&mut self, ui: &mut Ui) {
        let m = &mut self.draft;
        ui.horizontal(|ui| {
            ui.selectable_value(&mut m.stamp, false, "Signature");
            ui.selectable_value(&mut m.stamp, true, "Stamp");
            ui.separator();
            ui.color_edit_button_srgb(&mut m.color);
            if ui.button("Undo stroke").clicked() {
                m.ink.pop();
            }
            if ui.button("Clear").clicked() {
                m.ink.clear();
                m.text.clear();
            }
        });
        ui.add_space(6.);
        if m.stamp {
            ui.horizontal(|ui| {
                for (text, color) in [
                    ("APPROVED", [10, 120, 85]),
                    ("DRAFT", [178, 67, 19]),
                    ("CONFIDENTIAL", [178, 27, 50]),
                    ("REVIEWED", [21, 78, 155]),
                ] {
                    if ui.button(text).clicked() {
                        m.ink.clear();
                        m.text = text.into();
                        m.color = color;
                    }
                }
            });
        }
        ui.horizontal(|ui| {
            ui.add_enabled(
                m.ink.is_empty(),
                TextEdit::singleline(&mut m.text)
                    .hint_text("Type here or draw below")
                    .desired_width(305.),
            );
            ui.add(DragValue::new(&mut m.size).range(6.0..=144.0).suffix(" pt"));
        });
        let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 145.), Sense::drag());
        let p = ui.painter_at(r);
        p.rect_filled(r, 6, C::WHITE);
        p.rect_stroke(r, 6, Stroke::new(1., C::LIGHT_GRAY), StrokeKind::Inside);
        let point = |p: Pos2| -> [f32; 2] {
            ((p - r.min) / r.size())
                .clamp(Vec2::ZERO, Vec2::splat(1.))
                .into()
        };
        if res.drag_started() {
            if let Some(start) = ui.input(|i| i.pointer.press_origin()) {
                m.text.clear();
                m.ink.push(vec![point(start), point(start)]);
            }
        }
        if res.dragged() || res.drag_stopped() {
            if let (Some(pos), Some(s)) = (res.interact_pointer_pos(), m.ink.last_mut()) {
                let xy = point(pos);
                if s.last() != Some(&xy) {
                    s.push(xy)
                }
            }
        }
        let c = C::from_rgb(m.color[0], m.color[1], m.color[2]);
        if m.ink.is_empty() {
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                &m.text,
                FontId::proportional(m.size.min(68.)),
                c,
            );
        }
        for s in &m.ink {
            p.add(Shape::line(
                s.iter()
                    .map(|v| r.min + vec2(v[0], v[1]) * r.size())
                    .collect(),
                Stroke::new(2., c),
            ));
        }
    }
    pub fn show(&mut self, ctx: &eg::Context) -> Option<bool> {
        let mut result = None;
        Modal::new(Id::new("signature pad")).show(ctx,|ui|{
            ui.set_width(460f32.min(ctx.screen_rect().width()-50.));
            ScrollArea::vertical().max_height(ctx.screen_rect().height()-64.).show(ui,|ui|{
                ui.heading("Signatures and stamps");
                ui.add_space(8.);
                self.draw(ui);
                ui.add_space(6.);
                ui.horizontal(|ui|{
                    if ui.add(Button::new(RichText::new("Use on page").color(C::WHITE).strong()).fill(BLUE)).clicked(){match self.draft.check(){Ok(())=>result=Some(true),Err(e)=>self.message=e.to_string()}}
                    if ui.button("Cancel").clicked(){result=Some(false)}
                });
                ui.separator();
                ui.label("Save only on a private drive. Anyone with access to Data can reuse these marks.");
                ui.horizontal(|ui|{
                    ui.add(TextEdit::singleline(&mut self.draft.name).hint_text("Name for this mark").desired_width(205.));
                    if ui.button("Save unencrypted copy").clicked(){
                        match self.draft.save(&self.root){Ok(path)=>{self.saved.push((path,self.draft.clone()));self.message="Saved in Data.".into()},Err(e)=>self.message=e.to_string()}
                    }
                });
                if !self.message.is_empty(){ui.label(&self.message);}
                let mut remove=None;
                for (i,(_,v)) in self.saved.iter().enumerate(){
                    ui.horizontal(|ui|{
                        if ui.button("Load").clicked(){self.draft=v.clone();self.message.clear();self.remove=None;}
                        if self.remove==Some(i){
                            if ui.button("Confirm delete").clicked(){remove=Some(i)}
                            if ui.button("Keep").clicked(){self.remove=None;}
                        }else if ui.button("Delete").clicked(){self.remove=Some(i)}
                        ui.label(&v.name);
                    });
                }
                if let Some(i)=remove{
                    match fs::remove_file(&self.saved[i].0){Ok(())=>{self.saved.remove(i);self.message="Removed.".into()},Err(e)=>self.message=e.to_string()}
                    self.remove=None;
                }
            });
        });
        result
    }
}
