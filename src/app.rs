use crate::{
    network::{self, Release},
    pdf::{self, Bytes},
};
use anyhow::{Context, Result, bail, ensure};
use eframe::egui::{self as eg, Color32 as C, *};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{self, Receiver},
    },
    time::Duration,
};
const BLUE: C = C::from_rgb(29, 88, 210);
const NAVY: C = C::from_rgb(23, 46, 90);
const VERSION: &str = env!("CARGO_PKG_VERSION");
const TABS: [&str; 7] = [
    "Home",
    "Edit",
    "Annotate",
    "Pages",
    "Convert",
    "Protect & Sign",
    "AI",
];
#[cfg(windows)]
fn choose(ext: &str) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut file = [0u16; 32768];
    let filter = if ext.is_empty() {
        "Documents\0*.pdf;*.png;*.jpg;*.jpeg\0All files\0*.*\0\0".to_owned()
    } else {
        format!("{ext}\0*.{ext}\0\0")
    };
    let filter: Vec<u16> = filter.encode_utf16().collect();
    let end: Vec<u16> = ext.encode_utf16().chain([0]).collect();
    // The common dialog owns no buffers. They stay in scope until the call returns.
    unsafe {
        let mut dlg: OPENFILENAMEW = std::mem::zeroed();
        dlg.lStructSize = std::mem::size_of_val(&dlg) as _;
        dlg.lpstrFile = file.as_mut_ptr();
        dlg.nMaxFile = file.len() as _;
        dlg.lpstrFilter = filter.as_ptr();
        dlg.lpstrDefExt = end.as_ptr();
        dlg.Flags = OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | OFN_DONTADDTORECENT;
        let ok = if ext.is_empty() {
            dlg.Flags |= OFN_FILEMUSTEXIST;
            GetOpenFileNameW(&mut dlg)
        } else {
            GetSaveFileNameW(&mut dlg)
        };
        if ok == 0 {
            return None;
        }
    }
    Some(std::ffi::OsString::from_wide(&file[..file.iter().position(|&v| v == 0)?]).into())
}
#[cfg(not(windows))]
fn choose(_: &str) -> Option<PathBuf> {
    None
}

struct Tab {
    name: String,
    bytes: Bytes,
    index: usize,
    n: usize,
    dirty: bool,
    undo: Vec<(Bytes, usize)>,
    redo: Vec<(Bytes, usize)>,
    image: Option<(usize, TextureHandle)>,
    thumbs: std::collections::HashMap<usize, TextureHandle>,
}
impl Tab {
    fn new(name: String, bytes: Bytes) -> Result<Self> {
        let n = pdf::count(&bytes)?;
        Ok(Self {
            name,
            bytes,
            n,
            index: 0,
            dirty: false,
            undo: vec![],
            redo: vec![],
            image: None,
            thumbs: Default::default(),
        })
    }
    fn update(&mut self, data: Bytes, index: usize) -> Result<()> {
        self.n = pdf::count(&data)?;
        self.bytes = data;
        self.index = index.min(self.n - 1);
        self.dirty = true;
        self.image = None;
        self.thumbs.clear();
        Ok(())
    }
    fn edit(
        &mut self,
        f: impl FnOnce(&mut lopdf::Document, usize, lopdf::ObjectId) -> Result<usize>,
    ) -> Result<()> {
        let mut d = lopdf::Document::load_mem(&self.bytes)?;
        let id = d
            .page_iter()
            .nth(self.index)
            .context("Cannot find this page.")?;
        let pos = f(&mut d, self.index, id)?;
        let prev = (self.bytes.clone(), self.index);
        self.update(pdf::encode(d)?, pos)?;
        self.undo.push(prev);
        self.redo.clear();
        while self.undo.len() > 1
            && (self.undo.len() > 24
                || self.undo.iter().map(|v| v.0.len()).sum::<usize>() > 160_000_000)
        {
            self.undo.remove(0);
        }
        Ok(())
    }
    fn history(&mut self, undo: bool) -> Result<()> {
        let old = (self.bytes.clone(), self.index);
        let (b, i) = if undo {
            self.undo.pop()
        } else {
            self.redo.pop()
        }
        .context("No more changes.")?;
        self.update(b, i)?;
        if undo {
            self.redo.push(old)
        } else {
            self.undo.push(old)
        }
        Ok(())
    }
    fn texture(&self, ctx: &eg::Context, i: usize, w: f32) -> Result<TextureHandle> {
        let im = pdf::render_limit(
            &self.bytes,
            i,
            w,
            ctx.input(|i| i.max_texture_side.min(4096)) as f32,
        )?;
        Ok(ctx.load_texture(
            "page",
            ColorImage::from_rgba_unmultiplied([im.width() as _, im.height() as _], &im),
            TextureOptions::LINEAR,
        ))
    }
}
enum Job {
    Scanned(Bytes, String),
    Answer(String),
    Checked(Option<Release>),
    Install(Release, Vec<u8>),
}
#[derive(Default)]
pub struct App {
    docs: Vec<Tab>,
    active: usize,
    section: usize,
    tool: &'static str,
    zoom: f32,
    dark: bool,
    status: String,
    error: bool,
    label: String,
    find: String,
    replace: String,
    password: String,
    font_size: f32,
    color: [u8; 3],
    points: Vec<[f32; 2]>,
    response: String,
    panel: bool,
    page_num: String,
    endpoint: String,
    model: String,
    key: String,
    prompt: String,
    job: Option<Receiver<Result<Job>>>,
    release: Option<Release>,
    confirm: Option<&'static str>,
    dialog: Option<&'static str>,
    path: String,
    started: bool,
}
impl App {
    fn say(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.error = false;
    }
    fn handle(&mut self, r: Result<()>) {
        if let Err(e) = r {
            self.error = true;
            self.status = format!("{e:#}");
        }
    }
    fn add(&mut self, name: String, b: Bytes) -> Result<()> {
        self.docs.push(Tab::new(name, b)?);
        self.select(self.docs.len() - 1);
        self.section = 0;
        self.say("Ready");
        Ok(())
    }
    fn select(&mut self, i: usize) {
        self.active = i;
        self.points.clear();
        self.tool = "";
        self.panel = false;
        self.response.clear();
        self.page_num.clear();
    }
    pub fn open(&mut self, path: PathBuf) {
        let pw = std::mem::take(&mut self.password);
        let r = pdf::read(&path, &pw).and_then(|b| {
            self.add(
                path.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into(),
                b,
            )
        });
        self.handle(r);
    }
    fn doc(&mut self) -> Result<&mut Tab> {
        self.docs
            .get_mut(self.active)
            .context("Open a document first.")
    }
    fn task(
        &mut self,
        ctx: &eg::Context,
        label: &str,
        f: impl FnOnce() -> Result<Job> + Send + 'static,
    ) -> Result<()> {
        ensure!(self.job.is_none(), "Wait for the current task to stop.");
        let (tx, rx) = mpsc::channel();
        self.job = Some(rx);
        self.say(label);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(f());
            ctx.request_repaint();
        });
        Ok(())
    }
    fn check_task(&mut self, ctx: &eg::Context) -> Result<()> {
        let Some(rx) = &self.job else { return Ok(()) };
        let item = match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(200));
                return Ok(());
            }
            v => v,
        };
        self.job = None;
        match item?? {
            Job::Scanned(b, s) => {
                self.add("Searchable.pdf".into(), b)?;
                self.doc()?.dirty = true;
                self.response = s;
                self.panel = true;
                self.say("The new copy has a search layer on the selected page. Check the text.");
            }
            Job::Answer(s) => {
                self.response = s;
                self.panel = true;
                self.say("Text is ready.");
            }
            Job::Checked(r) => {
                self.release = r;
                if let Some(r) = &self.release {
                    self.say(format!(
                        "Version {} is available. Close all files before you install it.",
                        r.version
                    ))
                } else {
                    self.say("You have the latest version.")
                }
            }
            Job::Install(r, data) => {
                ensure!(
                    self.docs.is_empty(),
                    "Close all documents. Then select Install again."
                );
                network::install(&r, &data)?;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
        Ok(())
    }
    fn close(&mut self, force: bool) {
        if self.docs.is_empty() {
            return;
        }
        if self.docs[self.active].dirty && !force {
            self.confirm = Some("Close");
            return;
        }
        self.docs.remove(self.active);
        self.select(self.active.min(self.docs.len().saturating_sub(1)));
        self.section = 0;
        self.say("Closed.");
    }
    fn file(&mut self, what: &'static str, path: PathBuf) -> Result<()> {
        if what == "Open" {
            self.open(path);
            return Ok(());
        }
        if what == "Append" {
            let other = pdf::read(&path, "")?;
            self.doc()?
                .edit(|d, i, _| pdf::arrange(d, i, what, Some(other)))?;
            self.say("Added the pages.");
            return Ok(());
        }
        let pw = std::mem::take(&mut self.password);
        let doc = self.doc()?;
        let bytes = doc.bytes.clone();
        let i = doc.index;
        let output = match what {
            "Save as" => bytes,
            "Text file" => Arc::new(pdf::text(&bytes, None)?.into_bytes()),
            "PNG" | "JPEG" => {
                let mut buf = std::io::Cursor::new(vec![]);
                let image = image::DynamicImage::ImageRgba8(pdf::render(&bytes, i, 1800.)?);
                if what == "PNG" {
                    image.write_to(&mut buf, image::ImageFormat::Png)?
                } else {
                    image
                        .to_rgb8()
                        .write_to(&mut buf, image::ImageFormat::Jpeg)?
                }
                Arc::new(buf.into_inner())
            }
            "Extract" => {
                let mut d = lopdf::Document::load_mem(&bytes)?;
                pdf::arrange(&mut d, i, what, None)?;
                pdf::encode(d)?
            }
            "Compress" => {
                let mut d = lopdf::Document::load_mem(&bytes)?;
                d.prune_objects();
                d.compress();
                let out = pdf::encode(d)?;
                if out.len() < bytes.len() { out } else { bytes }
            }
            "Encrypt copy" => pdf::protect(lopdf::Document::load_mem(&bytes)?, &pw)?,
            _ => bail!("Unknown file command."),
        };
        network::write_new(&path, &output)?;
        if what == "Save as" {
            doc.name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into();
            doc.dirty = false;
        }
        self.say(format!(
            "Saved {} bytes to {}",
            output.len(),
            path.display()
        ));
        Ok(())
    }
    fn action(&mut self, ctx: &eg::Context, cmd: &'static str) -> Result<()> {
        match cmd {
            "Open" | "Append" | "Save as" | "Text file" | "PNG" | "JPEG" | "Extract"
            | "Compress" | "Encrypt copy" => {
                if cmd != "Open" {
                    self.doc()?;
                }
                let ext = match cmd {
                    "Open" | "Append" => "",
                    "PNG" => "png",
                    "JPEG" => "jpg",
                    "Text file" => "txt",
                    _ => "pdf",
                };
                if cfg!(windows) {
                    if let Some(path) = choose(ext) {
                        self.file(cmd, path)?
                    }
                } else {
                    self.path.clear();
                    self.dialog = Some(cmd);
                }
            }
            "New" => self.add("Untitled.pdf".into(), pdf::encode(pdf::blank())?)?,
            "Close" => self.close(false),
            #[cfg(windows)]
            "Print" => {
                let d = self.doc()?;
                if crate::print::send(&d.bytes, d.index, d.n)? {
                    self.say("Sent to the print queue.");
                } else {
                    self.say("Print cancelled.");
                }
            }
            "Undo" | "Redo" => {
                self.doc()?.history(cmd == "Undo")?;
                self.say(cmd);
            }
            "Next" | "Previous" => {
                let d = self.doc()?;
                d.index = if cmd == "Next" {
                    (d.index + 1).min(d.n - 1)
                } else {
                    d.index.saturating_sub(1)
                };
                self.page_num.clear();
            }
            "Rotate left" | "Rotate right" => {
                self.doc()?.edit(|d, i, id| {
                    pdf::rotate(d, id, if cmd == "Rotate left" { -90 } else { 90 })?;
                    Ok(i)
                })?;
                self.say("Page rotated.");
            }
            "Delete" | "Duplicate" | "Insert blank" | "Earlier" | "Later" => {
                self.doc()?.edit(|d, i, _| pdf::arrange(d, i, cmd, None))?;
                self.say("Page list updated.");
            }
            "Find next" => {
                let q = self.find.trim().to_lowercase();
                ensure!(!q.is_empty(), "Enter the text to find.");
                let d = self.doc()?;
                let pdf = lopdf::Document::load_mem(&d.bytes)?;
                let page = (1..=d.n)
                    .map(|n| (d.index + n) % d.n)
                    .find(|&p| {
                        pdf.extract_text(&[p as u32 + 1])
                            .is_ok_and(|s| s.to_lowercase().contains(&q))
                    })
                    .context("Cannot find that text.")?;
                d.index = page;
                self.say(format!("Found on page {}.", page + 1));
                self.page_num.clear();
            }
            "Replace on page" => {
                let (a, b) = (self.find.clone(), self.replace.clone());
                self.doc()?.edit(|d, i, id| {
                    pdf::replace(d, i, id, &a, &b)?;
                    Ok(i)
                })?;
                self.say("Check the new text and the spacing before you save.");
            }
            "Page text" => {
                let d = self.doc()?;
                self.response = pdf::text(&d.bytes, Some(d.index))?;
                self.panel = true;
            }
            "Page numbers" => {
                self.doc()?.edit(|d, i, _| {
                    let pages = d.get_pages();
                    for (no, id) in pages {
                        pdf::mark(
                            d,
                            id,
                            "Text",
                            &[[0.48, 0.965]],
                            &no.to_string(),
                            11.,
                            [60; 3],
                        )?;
                    }
                    Ok(i)
                })?;
                self.say("Added page numbers.");
            }
            "OCR" | "Searchable copy" => {
                let d = self.doc()?;
                let (b, i) = (d.bytes.clone(), d.index);
                self.task(ctx, "Reading the page on this computer…", move || {
                    let (text, result) = pdf::ocr(&b, i, cmd == "Searchable copy")?;
                    Ok(match result {
                        Some(out) => Job::Scanned(out, text),
                        None => Job::Answer(text),
                    })
                })?;
            }
            "Send page" => {
                let d = self.doc()?;
                let (b, i) = (d.bytes.clone(), d.index);
                let (u, m, k, q) = (
                    self.endpoint.clone(),
                    self.model.clone(),
                    self.key.clone(),
                    self.prompt.clone(),
                );
                self.task(ctx, "Waiting for the AI server…", move || {
                    Ok(Job::Answer(network::ask(
                        &u,
                        &m,
                        &k,
                        &q,
                        &pdf::text(&b, Some(i))?,
                    )?))
                })?;
            }
            "Check for updates" => {
                self.release = None;
                self.task(ctx, "Checking GitHub for a new release…", || {
                    Ok(Job::Checked(network::latest()?))
                })?;
            }
            "Install" => {
                ensure!(self.docs.is_empty(), "Close all documents first.");
                let r = self.release.clone().context("Check for updates first.")?;
                self.task(
                    ctx,
                    "Downloading the update. KamiPDF will restart automatically.",
                    move || {
                        let data = network::download(&r)?;
                        Ok(Job::Install(r, data))
                    },
                )?;
            }
            "Dark mode" => self.dark = !self.dark,
            "Fit width" => self.zoom = 1.,
            "Fit page" => self.zoom = 0.,
            "Zoom in" => self.zoom = (self.zoom.max(0.5) + 0.15).min(4.),
            "Zoom out" => self.zoom = (self.zoom.max(0.5) - 0.15).max(0.25),
            "Cancel task" => {
                self.job = None;
                self.say("The result will be ignored. A request already sent can still finish.");
            }
            "Select" => {
                self.tool = "";
                self.say("View mode");
            }
            _ => {
                self.tool = cmd;
                self.say(if matches!(cmd, "Text" | "Stamp" | "Type signature") {
                    "Enter the text. Then click the page."
                } else {
                    "Drag on the page. Press Esc to stop."
                });
            }
        }
        Ok(())
    }
    fn run(&mut self, ctx: &eg::Context, cmd: &'static str) {
        let r = self.action(ctx, cmd);
        self.handle(r);
    }
    fn btn(&mut self, ui: &mut Ui, cmd: &'static str) {
        if ui
            .add(
                Button::new(cmd)
                    .selected(cmd == self.tool)
                    .min_size(vec2(0., 29.)),
            )
            .clicked()
        {
            self.run(ui.ctx(), cmd)
        }
    }
    fn buttons(&mut self, ui: &mut Ui, list: &[&'static str]) {
        for &c in list {
            self.btn(ui, c)
        }
    }
    fn ribbon(&mut self, ui: &mut Ui) {
        let ready = !self.docs.is_empty();
        ui.horizontal(|ui| {
            for (i, &name) in TABS.iter().enumerate() {
                if ui
                    .add_enabled(
                        ready || i == 0 || i == 5,
                        Button::new(RichText::new(name).strong())
                            .selected(i == self.section)
                            .min_size(vec2(62., 29.)),
                    )
                    .clicked()
                {
                    self.section = i;
                    self.tool = "";
                    self.points.clear();
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.btn(ui, "Dark mode")
            });
        });
        ui.separator();
        ui.horizontal_wrapped(|ui| match self.section {
            0 => {
                self.buttons(ui, &["Open", "New"]);
                ui.add_enabled_ui(ready, |ui| {
                    self.buttons(
                        ui,
                        &[
                            "Save as",
                            #[cfg(windows)]
                            "Print",
                            "Undo",
                            "Redo",
                            "Fit page",
                            "Fit width",
                            "Page text",
                        ],
                    );
                });
            }
            1 => {
                self.buttons(ui, &["Select", "Text"]);
                ui.add(
                    TextEdit::singleline(&mut self.find)
                        .hint_text("Find")
                        .desired_width(125.),
                );
                self.btn(ui, "Find next");
                ui.add(
                    TextEdit::singleline(&mut self.replace)
                        .hint_text("New text")
                        .desired_width(125.),
                );
                self.btn(ui, "Replace on page");
            }
            2 => self.buttons(
                ui,
                &[
                    "Select",
                    "Highlight",
                    "Pen",
                    "Line",
                    "Box",
                    "Stamp",
                    "Page numbers",
                ],
            ),
            3 => self.buttons(
                ui,
                &[
                    "Rotate left",
                    "Rotate right",
                    "Earlier",
                    "Later",
                    "Duplicate",
                    "Insert blank",
                    "Append",
                    "Extract",
                    "Crop",
                    "Delete",
                ],
            ),
            4 => {
                self.buttons(
                    ui,
                    &[
                        "OCR",
                        "Searchable copy",
                        "Text file",
                        "PNG",
                        "JPEG",
                        "Compress",
                    ],
                );
                ui.label("Images and OCR use the current page.");
            }
            5 => {
                ui.add(
                    TextEdit::singleline(&mut self.password)
                        .password(true)
                        .hint_text("PDF password")
                        .desired_width(145.),
                );
                self.btn(ui, "Open");
                ui.add_enabled_ui(ready, |ui| {
                    self.buttons(
                        ui,
                        &["Encrypt copy", "Type signature", "Sign", "Redact page"],
                    );
                });
                ui.label("Visual signatures only.");
            }
            _ => {
                ui.label("Server");
                ui.add(TextEdit::singleline(&mut self.endpoint).desired_width(285.));
                ui.add(
                    TextEdit::singleline(&mut self.model)
                        .hint_text("Model ID")
                        .desired_width(160.),
                );
                ui.add(
                    TextEdit::singleline(&mut self.key)
                        .password(true)
                        .hint_text("API key (optional)")
                        .desired_width(135.),
                );
            }
        });
        ui.horizontal_wrapped(|ui| {
            if self.section == 6 {
                ui.add(
                    TextEdit::singleline(&mut self.prompt)
                        .hint_text("Ask a question about this page")
                        .desired_width(300.),
                );
                self.btn(ui, "Send page");
                ui.label("Sends this page’s text and your question to this server.");
                if self.endpoint.starts_with("http:") {
                    ui.colored_label(C::from_rgb(207, 100, 15), "HTTP has no encryption.");
                }
            } else if matches!(
                self.tool,
                "Text" | "Stamp" | "Type signature" | "Pen" | "Line" | "Box" | "Sign"
            ) {
                if matches!(self.tool, "Text" | "Stamp" | "Type signature") {
                    ui.add(
                        TextEdit::singleline(&mut self.label)
                            .hint_text("Text to place")
                            .desired_width(280.),
                    );
                    ui.add(
                        DragValue::new(&mut self.font_size)
                            .range(6.0..=144.0)
                            .suffix(" pt"),
                    );
                }
                ui.color_edit_button_srgb(&mut self.color);
                ui.label("Marks become part of the page. Use Undo to remove the last change.");
            } else if self.tool=="Redact page" {
                ui.label("Drag across the private text. This creates a new image-only PDF of this page.");
            } else if ready {
                ui.label(
                    "Save as writes an unencrypted copy. Use Encrypt copy if you need a password. Edits can invalidate digital signatures.",
                );
            }
        });
    }
    fn page(&mut self, ui: &mut Ui) -> Result<()> {
        let d = &mut self.docs[self.active];
        let i = d.index;
        if d.image.as_ref().is_none_or(|(p, _)| *p != i) {
            d.image = Some((i, d.texture(ui.ctx(), i, 1570.)?));
        }
        let tex = &d.image.as_ref().unwrap().1;
        let available = ui.available_size() - vec2(38., 34.);
        let aspect = tex.size_vec2().y / tex.size_vec2().x;
        let w = if self.zoom == 0. {
            available.x.min(available.y / aspect)
        } else {
            available.x * self.zoom
        }
        .max(10.);
        let mut commit = false;
        ScrollArea::both()
            .id_salt(("canvas", self.active, i))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(10.);
                ui.horizontal(|ui| {
                    ui.add_space(((ui.available_width() - w) * 0.5 - 4.).max(8.));
                    let response = ui.add(
                        eg::Image::new((tex.id(), vec2(w, w * aspect)))
                            .sense(Sense::click_and_drag()),
                    );
                    let rect = response.rect;
                    if self.tool.is_empty() {
                        return;
                    }
                    if response.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
                    }
                    let relative = |p: Pos2| {
                        ((p - rect.min) / rect.size())
                            .clamp(Vec2::ZERO, Vec2::splat(1.))
                            .into()
                    };
                    let screen = |p: [f32; 2]| rect.min + vec2(p[0], p[1]) * rect.size();
                    if matches!(self.tool, "Text" | "Type signature" | "Stamp") {
                        if let Some(p) = response.hover_pos() {
                            ui.painter().text(
                                p,
                                Align2::LEFT_BOTTOM,
                                &self.label,
                                FontId::proportional((self.font_size * w / 595.).clamp(8., 110.)),
                                C::from_rgb(self.color[0], self.color[1], self.color[2]),
                            );
                        }
                        if response.clicked() {
                            if let Some(p) = response.interact_pointer_pos() {
                                self.points = vec![relative(p)];
                                commit = true;
                            }
                        }
                    } else {
                        if response.drag_started() {
                            if let Some(p) = ui.input(|i| i.pointer.press_origin()) {
                                self.points = vec![relative(p)]
                            }
                        }
                        if response.dragged() || response.drag_stopped() {
                            if let Some(p) = response.interact_pointer_pos() {
                                self.points.push(relative(p));
                            }
                        }
                        if self.points.len() > 1 {
                            let a = screen(self.points[0]);
                            let b = screen(*self.points.last().unwrap());
                            let area = Rect::from_two_pos(a, b);
                            let stroke = Stroke::new(
                                2.,
                                C::from_rgb(self.color[0], self.color[1], self.color[2]),
                            );
                            let painter = ui.painter_at(rect);
                            match self.tool {
                                "Pen" | "Sign" => {
                                    painter.add(Shape::line(
                                        self.points.iter().copied().map(screen).collect(),
                                        stroke,
                                    ));
                                }
                                "Highlight" => {
                                    painter.rect_filled(
                                        area,
                                        0,
                                        C::from_rgba_unmultiplied(255, 221, 15, 130),
                                    );
                                }
                                "Line" => {
                                    painter.line_segment([a, b], stroke);
                                }
                                _ => {
                                    painter.rect_stroke(area, 0, stroke, StrokeKind::Inside);
                                }
                            }
                            commit = response.drag_stopped();
                        }
                    }
                });
            });
        if commit {
            let pts = std::mem::take(&mut self.points);
            if self.tool == "Redact page" {
                let out = pdf::redact_page(&d.bytes, d.index, &pts)?;
                self.add("Redacted page.pdf".into(), out)?;
                self.doc()?.dirty = true;
                self.say("Check the new image-only page. Save it as a separate PDF.");
                return Ok(());
            }
            d.edit(|doc, i, id| {
                pdf::mark(
                    doc,
                    id,
                    self.tool,
                    &pts,
                    &self.label,
                    self.font_size,
                    self.color,
                )?;
                Ok(i)
            })?;
            self.say("Change applied. Use Save as to keep it.");
        }
        Ok(())
    }
    fn home(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.18).max(16.));
            let (rect, _) = ui.allocate_exact_size(vec2(78., 86.), Sense::hover());
            let p = ui.painter();
            let xy = |x, y| rect.min + vec2(x, y);
            p.add(Shape::convex_polygon(
                vec![xy(3., 17.), xy(58., 8.), xy(69., 74.), xy(14., 84.)],
                C::from_rgb(115, 198, 233),
                Stroke::NONE,
            ));
            p.add(Shape::convex_polygon(
                vec![
                    xy(16., 1.),
                    xy(56., 1.),
                    xy(76., 21.),
                    xy(76., 73.),
                    xy(16., 73.),
                ],
                BLUE,
                Stroke::NONE,
            ));
            p.add(Shape::convex_polygon(
                vec![xy(56., 1.), xy(76., 21.), xy(56., 21.)],
                C::from_rgb(158, 192, 255),
                Stroke::NONE,
            ));
            for (x, y) in [(60., 33.), (60., 43.), (49., 53.)] {
                p.line_segment([xy(30., y), xy(x, y)], Stroke::new(3., C::WHITE));
            }
            ui.add_space(14.);
            ui.label(RichText::new("KamiPDF").size(34.).strong());
            ui.add_space(7.);
            ui.label(RichText::new("Drop a PDF, PNG or JPEG file here.").size(17.));
            ui.add_space(25.);
            if ui
                .add_sized(
                    [206., 44.],
                    Button::new(RichText::new("Open a document").size(16.).color(C::WHITE))
                        .fill(BLUE),
                )
                .clicked()
            {
                self.run(ui.ctx(), "Open");
            }
            ui.add_space(8.);
            if ui
                .add_sized([206., 38.], Button::new("Create a blank PDF"))
                .clicked()
            {
                self.run(ui.ctx(), "New");
            }
            ui.add_space(22.);
            ui.weak("Ctrl+O   Open          Ctrl+N   New          Ctrl+S   Save as");
        });
    }
    fn preferences(&mut self, save: bool) -> Result<()> {
        let exe = std::env::current_exe()?;
        let dir = exe.parent().unwrap().join("Data");
        let path = dir.join("settings.json");
        if save {
            let u = url::Url::parse(&self.endpoint)?;
            ensure!(
                u.username().is_empty()
                    && u.password().is_none()
                    && u.query().is_none()
                    && u.fragment().is_none(),
                "Remove credentials and parameters from the URL."
            );
            std::fs::create_dir_all(dir)?;
            std::fs::write(
                path,
                serde_json::to_vec_pretty(
                    &serde_json::json!({"dark":self.dark,"endpoint":self.endpoint,"model":self.model}),
                )?,
            )?;
            self.say("Saved the theme, server and model. The API key stays in memory.");
        } else if path.try_exists()? {
            let j: serde_json::Value = serde_json::from_slice(&std::fs::read(path)?)?;
            self.dark = j["dark"].as_bool().unwrap_or(false);
            if let Some(s) = j["endpoint"].as_str() {
                self.endpoint = s.into()
            }
            if let Some(s) = j["model"].as_str() {
                self.model = s.into()
            }
        }
        Ok(())
    }
    pub fn show(&mut self, ctx: &eg::Context) {
        if !self.started {
            self.started = true;
            self.font_size = 18.;
            self.color = [30, 70, 162];
            self.endpoint = "http://127.0.0.1:8000/v1".into();
            self.prompt = "Summarize this page.".into();
            let r = self.preferences(false);
            self.handle(r);
            ctx.style_mut(|s| {
                s.spacing.button_padding = vec2(10., 5.);
                s.spacing.item_spacing = vec2(7., 6.);
                s.text_styles
                    .insert(TextStyle::Button, FontId::proportional(14.));
            });
        }
        let r = self.check_task(ctx);
        self.handle(r);
        if ctx.style().visuals.dark_mode != self.dark {
            ctx.set_visuals(if self.dark {
                Visuals::dark()
            } else {
                Visuals::light()
            });
        }
        if ctx.input(|i| i.viewport().close_requested()) && self.docs.iter().any(|d| d.dirty) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.confirm = Some("Exit");
        }
        if self.confirm.is_none() && self.dialog.is_none() {
            for p in ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|f| f.path.clone())
                    .collect::<Vec<_>>()
            }) {
                self.open(p);
            }
            if !ctx.wants_keyboard_input() {
                for (k, cmd) in [
                    (Key::O, "Open"),
                    (Key::N, "New"),
                    (Key::S, "Save as"),
                    #[cfg(windows)]
                    (Key::P, "Print"),
                    (Key::W, "Close"),
                    (Key::Z, "Undo"),
                    (Key::Y, "Redo"),
                ] {
                    if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, k)) {
                        self.run(ctx, cmd)
                    }
                }
                if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::F)) {
                    self.section = 1;
                    self.tool = "";
                }
                if ctx.input(|i| i.key_pressed(Key::PageDown)) {
                    self.run(ctx, "Next")
                }
                if ctx.input(|i| i.key_pressed(Key::PageUp)) {
                    self.run(ctx, "Previous")
                }
                if ctx.input(|i| i.key_pressed(Key::Escape)) {
                    self.points.clear();
                    self.tool = "";
                    self.panel = false;
                }
            }
        }
        TopBottomPanel::top("banner")
            .frame(Frame::NONE.fill(NAVY).inner_margin(9))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("KamiPDF").size(20.).strong().color(C::WHITE));
                    ui.label(RichText::new(format!("v{VERSION}")).color(C::LIGHT_BLUE));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.job.is_some() {
                            self.btn(ui, "Cancel task")
                        } else if self.release.is_some() {
                            self.btn(ui, "Install")
                        } else {
                            self.btn(ui, "Check for updates")
                        }
                        if ui.button("Save settings").clicked() {
                            let r = self.preferences(true);
                            self.handle(r);
                        }
                    });
                });
            });
        if !self.docs.is_empty() {
            TopBottomPanel::top("files").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    self.btn(ui, "Close");
                    ScrollArea::horizontal().id_salt("files").show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for i in 0..self.docs.len() {
                                let t = &self.docs[i];
                                let name = format!(
                                    "{}{}",
                                    if t.dirty { "* " } else { "" },
                                    t.name.chars().take(36).collect::<String>()
                                );
                                if ui
                                    .selectable_label(self.active == i, name)
                                    .on_hover_text(&t.name)
                                    .clicked()
                                {
                                    self.select(i);
                                }
                            }
                        });
                    });
                });
            });
        }
        TopBottomPanel::top("tools")
            .frame(Frame::side_top_panel(&ctx.style()).inner_margin(9))
            .show(ctx, |ui| self.ribbon(ui));
        TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                if !self.docs.is_empty() {
                    self.btn(ui, "Previous");
                    let d = &mut self.docs[self.active];
                    let input = ui.add(
                        TextEdit::singleline(&mut self.page_num)
                            .hint_text((d.index + 1).to_string())
                            .desired_width(42.),
                    );
                    if input.lost_focus() {
                        if let Ok(n) = self.page_num.parse::<usize>() {
                            d.index = n.clamp(1, d.n) - 1;
                        }
                        self.page_num.clear();
                    }
                    ui.label(format!("of {}", d.n));
                    self.buttons(ui, &["Next", "Zoom out", "Zoom in"]);
                    ui.separator();
                }
                if self.error {
                    ui.colored_label(ui.visuals().error_fg_color, &self.status);
                } else {
                    ui.label(&self.status);
                }
            });
        });
        if !self.docs.is_empty() {
            SidePanel::left("pages")
                .exact_width(145.)
                .resizable(false)
                .show(ctx, |ui| {
                    let d = &mut self.docs[self.active];
                    ui.add_space(7.);
                    ui.strong(format!("Pages   {}", d.n));
                    ui.separator();
                    ScrollArea::vertical().show_rows(ui, 167., d.n, |ui, rows| {
                        if d.thumbs.len() > 42 {
                            d.thumbs.clear();
                        }
                        for i in rows {
                            ui.allocate_ui_with_layout(
                                vec2(126., 167.),
                                Layout::top_down(Align::Center),
                                |ui| {
                                    if !d.thumbs.contains_key(&i) {
                                        if let Ok(t) = d.texture(ui.ctx(), i, 125.) {
                                            d.thumbs.insert(i, t);
                                        }
                                    }
                                    if let Some(t) = d.thumbs.get(&i) {
                                        let s = t.size_vec2();
                                        let sz = s * (111. / s.x).min(131. / s.y);
                                        if ui
                                            .add(
                                                ImageButton::new((t.id(), sz))
                                                    .selected(i == d.index),
                                            )
                                            .clicked()
                                        {
                                            d.index = i;
                                            self.page_num.clear();
                                        }
                                    }
                                    if ui
                                        .selectable_label(i == d.index, format!("{}", i + 1))
                                        .clicked()
                                    {
                                        d.index = i;
                                        self.page_num.clear();
                                    }
                                },
                            );
                        }
                    });
                });
        }
        if self.panel {
            SidePanel::right("result")
                .default_width(300.)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong("Text");
                        if ui.button("Copy").clicked() {
                            ctx.copy_text(self.response.clone())
                        }
                        if ui.button("Hide").clicked() {
                            self.panel = false;
                        }
                    });
                    ScrollArea::vertical().show(ui, |ui| {
                        ui.add(Label::new(&self.response).selectable(true).wrap());
                    });
                });
        }
        CentralPanel::default()
            .frame(Frame::central_panel(&ctx.style()).fill(if self.dark {
                C::from_rgb(32, 36, 44)
            } else {
                C::from_rgb(229, 235, 245)
            }))
            .show(ctx, |ui| {
                if self.docs.is_empty() {
                    self.home(ui);
                } else {
                    let r =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.page(ui)))
                            .unwrap_or_else(|_| Err(anyhow::anyhow!("Cannot render this page.")));
                    self.handle(r);
                }
            });
        if let Some(cmd) = self.dialog {
            Modal::new(Id::new("path")).show(ctx, |ui| {
                ui.heading(cmd);
                ui.label("Enter the full file path.");
                ui.text_edit_singleline(&mut self.path);
                if ui.button("Continue").clicked() {
                    let r = self.file(cmd, self.path.clone().into());
                    self.dialog = None;
                    self.handle(r);
                }
                if ui.button("Cancel").clicked() {
                    self.dialog = None;
                }
            });
        }
        if let Some(reason) = self.confirm {
            Modal::new(Id::new("discard")).show(ctx, |ui| {
                ui.heading("Discard unsaved changes?");
                ui.label(if reason == "Exit" {
                    "This closes all documents."
                } else {
                    "This closes the current document."
                });
                if ui.button("Keep editing").clicked() {
                    self.confirm = None;
                }
                if ui.button("Discard changes").clicked() {
                    self.confirm = None;
                    if reason == "Exit" {
                        self.docs.clear();
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    } else {
                        self.close(true);
                    }
                }
            });
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &eg::Context, _: &mut eframe::Frame) {
        self.show(ctx)
    }
}
