#[path = "editor.rs"]
mod editor;
#[path = "marks.rs"]
mod marks;
use crate::{convert, design::*, reader, tools};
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
const PAPERS: [(&str, i32, i32); 8] = [
    ("A4", 595, 842),
    ("A3", 842, 1191),
    ("A5", 420, 595),
    ("A6", 298, 420),
    ("Letter", 612, 792),
    ("Legal", 612, 1008),
    ("Tabloid", 792, 1224),
    ("B5", 499, 709),
];
const BATCH: [&str; 10] = [
    "Compress",
    "Word",
    "Excel",
    "PowerPoint",
    "Text file",
    "PNG",
    "JPEG",
    "RTF",
    "HTML",
    "XML",
];
const SHEETS: [&str; 7] = [
    "2 per sheet",
    "4 per sheet",
    "Booklet",
    "Poster",
    "A3",
    "A4",
    "Letter",
];
const VERSION: &str = env!("CARGO_PKG_VERSION");
const TABS: [&str; 8] = [
    "Home",
    "Edit",
    "Annotate",
    "Pages",
    "Convert",
    "Protect & Sign",
    "AI",
    "Forms",
];
#[cfg(windows)]
fn choose(ext: &str) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut file = [0u16; 32768];
    let filter = if ext == "picture" {
        "Images\0*.png;*.jpg;*.jpeg;*.bmp\0\0".to_owned()
    } else if ext == "certificate" {
        "Certificate or key\0*.pem;*.crt;*.cer;*.key;*.der\0All files\0*.*\0\0".to_owned()
    } else if ext.is_empty() {
        "Documents\0*.pdf;*.png;*.jpg;*.jpeg;*.bmp;*.txt;*.docx;*.xlsx;*.pptx\0All files\0*.*\0\0"
            .to_owned()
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
        let ok = if ext.is_empty() || matches!(ext, "certificate" | "picture") {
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

fn recovery_dir() -> Result<PathBuf> {
    Ok(std::env::current_exe()?
        .parent()
        .context("Cannot find the program folder.")?
        .join("Recovery"))
}
fn recovery_files() -> Result<Vec<PathBuf>> {
    let dir = recovery_dir()?;
    if !dir.try_exists()? {
        return Ok(vec![]);
    }
    let mut paths = vec![];
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        let name = e.file_name();
        let name = name.to_string_lossy();
        if e.file_type()?.is_file()
            && name
                .strip_prefix("Kami-")
                .and_then(|v| v.strip_suffix(".pdf"))
                .is_some_and(|v| v.len() == 32 && v.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            paths.push(e.path())
        }
    }
    paths.sort_by_key(|p| std::cmp::Reverse(p.metadata().and_then(|m| m.modified()).ok()));
    Ok(paths)
}
struct Tab {
    recovery: bool,
    backup: Option<(PathBuf, Bytes)>,
    saved_at: Option<std::time::Instant>,

    name: String,
    bytes: Bytes,
    index: usize,
    n: usize,
    dirty: bool,
    undo: Vec<(Bytes, usize)>,
    redo: Vec<(Bytes, usize)>,
    rendering: Vec<(usize, bool, Receiver<Result<image::RgbaImage>>)>,
    failures: std::collections::HashSet<(usize, bool)>,
    images: std::collections::HashMap<usize, TextureHandle>,
    dims: Vec<[f32; 2]>,
    scroll_page: Option<usize>,
    hits: Vec<reader::Area>,
    search: Option<(String, usize, usize)>,
    records: Option<(usize, Vec<tools::Entry>)>,
    marks: Option<Vec<(lopdf::ObjectId, String, Option<usize>)>>,
    thumbs: std::collections::HashMap<usize, TextureHandle>,
}
impl Tab {
    fn new(name: String, bytes: Bytes) -> Result<Self> {
        let n = pdf::count(&bytes)?;
        Ok(Self {
            name,
            dims: reader::dimensions(&bytes)?,
            recovery: false,
            backup: None,
            saved_at: None,
            bytes,
            n,
            index: 0,
            dirty: false,
            undo: vec![],
            redo: vec![],
            rendering: vec![],
            failures: Default::default(),
            images: Default::default(),
            scroll_page: None,
            hits: vec![],
            search: None,
            records: None,
            marks: None,
            thumbs: Default::default(),
        })
    }
    fn clean_backup(&mut self) -> Result<()> {
        if let Some((path, _)) = &self.backup {
            if let Err(e) = std::fs::remove_file(path) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    return Err(e).context("Cannot remove the recovery copy.");
                }
            }
            self.backup = None;
        }
        Ok(())
    }
    fn backup_now(&mut self) -> Result<()> {
        if !self.recovery
            || !self.dirty
            || self
                .backup
                .as_ref()
                .is_some_and(|(_, b)| Arc::ptr_eq(b, &self.bytes))
        {
            return Ok(());
        }
        let dir = recovery_dir()?;
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("Kami-{:032x}.pdf", rand::random::<u128>()));
        network::write_new(&path, &self.bytes)?;
        let old = self.backup.replace((path, self.bytes.clone()));
        self.saved_at = Some(std::time::Instant::now());
        if let Some((previous, _)) = old {
            std::fs::remove_file(previous).context("Cannot remove an older recovery copy.")?;
        }
        Ok(())
    }
    fn update(&mut self, data: Bytes, index: usize) -> Result<()> {
        let dims = reader::dimensions(&data)?;
        self.n = pdf::count(&data)?;
        self.dims = dims;
        self.bytes = data;
        self.index = index.min(self.n - 1);
        self.dirty = true;
        self.rendering.clear();
        self.failures.clear();
        self.images.clear();
        self.hits.clear();
        self.search = None;
        self.records = None;
        self.marks = None;
        self.scroll_page = None;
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
    fn request_image(&mut self, ctx: &eg::Context, i: usize, thumb: bool, w: f32) {
        if self.rendering.iter().any(|v| v.0 == i && v.1 == thumb)
            || self.failures.contains(&(i, thumb))
        {
            return;
        }
        if self.rendering.iter().filter(|v| v.1 == thumb).count() >= if thumb { 1 } else { 2 } {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.rendering.push((i, thumb, rx));
        let data = self.bytes.clone();
        let ctx = ctx.clone();
        let limit = ctx.input(|i| i.max_texture_side.min(4096)) as f32;
        std::thread::spawn(move || {
            let im = std::panic::catch_unwind(|| pdf::render_limit(&data, i, w, limit))
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Cannot draw this page.")));
            let _ = tx.send(im);
            ctx.request_repaint();
        });
    }
    fn receive_images(&mut self, ctx: &eg::Context) -> Result<()> {
        for j in (0..self.rendering.len()).rev() {
            let v = match self.rendering[j].2.try_recv() {
                Err(mpsc::TryRecvError::Empty) => continue,
                v => v,
            };
            let (i, thumb, _) = self.rendering.swap_remove(j);
            let im = match v? {
                Ok(v) => v,
                Err(e) => {
                    self.failures.insert((i, thumb));
                    return Err(e);
                }
            };
            let tex = ctx.load_texture(
                "page",
                ColorImage::from_rgba_unmultiplied([im.width() as _, im.height() as _], &im),
                TextureOptions::LINEAR,
            );
            if thumb {
                self.thumbs.insert(i, tex);
            } else {
                self.images.insert(i, tex);
            }
        }
        if !self.rendering.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        Ok(())
    }
}
enum Job {
    #[cfg(windows)]
    Done(&'static str),
    Export(PathBuf, Vec<u8>),
    Copy(Bytes, &'static str),
    Scanned(Bytes, String),
    Answer(String),
    Chat(String, String, Vec<usize>),
    ReviewSummary(crate::passages::Summary),
    Matches(String, Vec<crate::passages::Passage>),
    Proposal(String, usize),
    Checked(Option<Release>),
    Install(Release, Vec<u8>),
}
#[derive(Default)]
struct SignerForm {
    verify: bool,
    certificate: String,
    key: String,
    password: zeroize::Zeroizing<String>,
    output: String,
}
#[derive(Default)]
pub struct App {
    word_pages: bool,
    excel_mode: usize,
    style: crate::drawing::Style,
    author: String,
    signer: Option<SignerForm>,
    summary: Option<(crate::passages::Summary, Bytes, usize)>,
    summary_progress: Option<(Arc<std::sync::atomic::AtomicUsize>, usize)>,
    matches: Option<(String, Vec<crate::passages::Passage>, Bytes)>,
    citations: Vec<usize>,
    citation_source: Option<Bytes>,
    block_list: Option<Vec<crate::reflow::Block>>,
    reflow: Option<(Bytes, usize, crate::reflow::Block)>,
    simple_ribbon: bool,
    paper: usize,
    landscape: bool,
    pad: Option<marks::Pad>,
    mark: marks::Mark,
    mark_range: String,
    settings: bool,
    #[cfg(windows)]
    speech: Option<mpsc::Sender<()>>,
    web_target: Option<String>,
    page_drag: Option<usize>,
    properties: bool,
    restores: Vec<PathBuf>,
    attachments: Option<Vec<String>>,
    attachment_index: usize,
    image_menu: Option<Vec<String>>,
    image_index: usize,
    history: Vec<(String, String)>,
    share_history: bool,
    proposal: Option<(&'static str, usize, Bytes)>,
    batch_format: usize,
    layout_mode: usize,

    metadata: [String; 4],
    recent: Vec<PathBuf>,
    welcome: usize,
    sidebar: usize,
    range: String,
    start: usize,
    quality: u8,
    lossy: bool,
    share: bool,
    entry_value: String,
    entry_id: Option<lopdf::ObjectId>,
    continuous: bool,
    double: bool,
    presentation: bool,
    fullscreen: bool,
    auto: f32,
    fit_scale: f32,
    placement: Option<image::DynamicImage>,
    pending: Option<PathBuf>,
    unlock: zeroize::Zeroizing<String>,
    pending_append: Option<Bytes>,
    waiting: std::collections::VecDeque<PathBuf>,
    quick: Option<&'static str>,
    answer_tab: Option<Bytes>,
    focus_find: bool,
    home_view: bool,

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
    owner: String,
    deny: [bool; 4],
    font_size: f32,
    paragraph_style: usize,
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
        #[cfg(windows)]
        if let Some(tx) = self.speech.take() {
            let _ = tx.send(());
            self.job = None;
        }
        self.stop_summary();
        self.summary = None;
        self.active = i;
        self.page_drag = None;
        self.web_target = None;
        self.home_view = false;
        self.entry_id = None;
        self.range.clear();
        self.placement = None;
        self.mark_range.clear();
        self.properties = false;
        self.attachments = None;
        self.image_menu = None;
        self.block_list = None;
        self.reflow = None;
        zeroize::Zeroize::zeroize(&mut self.password);
        zeroize::Zeroize::zeroize(&mut self.owner);
        self.deny = [false; 4];
        self.history.clear();
        self.matches = None;
        self.citations.clear();
        self.citation_source = None;
        self.proposal = None;
        self.share_history = false;
        self.label.clear();
        self.find.clear();
        self.replace.clear();
        self.presentation = false;
        self.points.clear();
        self.tool = "";
        self.panel = false;
        self.response.clear();
        self.page_num.clear();
    }
    pub fn open(&mut self, path: PathBuf) {
        if self.pending.is_some() {
            self.waiting.push_back(path);
            return;
        }
        let pw = std::mem::take(&mut self.unlock);
        let r = pdf::read(&path, &pw).and_then(|b| {
            self.add(
                path.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into(),
                b,
            )?;
            self.recent.retain(|p| p != &path);
            self.recent.insert(0, path.clone());
            self.recent.truncate(15);
            self.pending = None;
            Ok(())
        });
        if let Err(e) = &r {
            if e.to_string().to_lowercase().contains("password") {
                self.pending = Some(path);
            }
        }
        self.handle(r);
    }
    fn finish_unlock(&mut self, accept: bool) {
        let Some(path) = self.pending.take() else {
            return;
        };
        if !accept {
            self.unlock = Default::default();
            self.pending_append = None;
            self.say("Open cancelled.");
        } else if self.pending_append.is_some() {
            let result = self.file("Append", path);
            self.handle(result);
        } else {
            self.open(path);
        }
        self.unlock = Default::default();
        while self.pending.is_none() {
            let Some(path) = self.waiting.pop_front() else {
                break;
            };
            self.open(path);
        }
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
        self.answer_tab = self.docs.get(self.active).map(|d| d.bytes.clone());
        self.say(label);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(f());
            ctx.request_repaint();
        });
        Ok(())
    }
    fn stop_summary(&mut self) {
        if let Some((progress, _)) = self.summary_progress.take() {
            progress.store(usize::MAX, std::sync::atomic::Ordering::SeqCst);
            self.job = None;
        }
    }
    fn check_task(&mut self, ctx: &eg::Context) -> Result<()> {
        if let Some((progress, total)) = &self.summary_progress {
            self.status = format!(
                "Summary request {} of {total}.",
                progress.load(std::sync::atomic::Ordering::SeqCst)
            );
        }
        let Some(rx) = &self.job else { return Ok(()) };
        let item = match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(200));
                return Ok(());
            }
            v => v,
        };
        self.job = None;
        self.summary_progress = None;
        #[cfg(windows)]
        {
            self.speech = None;
        }
        match item?? {
            #[cfg(windows)]
            Job::Done(message) => self.say(message),
            Job::Export(path, data) => {
                network::write_new(&path, &data)?;
                self.say(format!("Saved {} bytes to {}", data.len(), path.display()));
            }
            Job::Copy(b, name) => {
                self.add(name.into(), b)?;
                self.doc()?.dirty = true;
                self.say("The copy is ready. Check the pages before you print or save.");
            }
            Job::Scanned(b, s) => {
                self.add("Searchable.pdf".into(), b)?;
                self.doc()?.dirty = true;
                self.citations.clear();
                self.response = s;
                self.panel = true;
                self.say("Check the text in the new searchable copy.");
            }
            Job::Proposal(raw, index) => {
                let b = self
                    .answer_tab
                    .clone()
                    .context("Missing source document.")?;
                let doc = self.doc()?;
                ensure!(
                    Arc::ptr_eq(&doc.bytes, &b) && doc.index == index,
                    "The source page changed. Try again."
                );
                let action = network::parse_command(&raw)?;
                self.proposal = Some((action, index, b));
                self.say("Review the proposed action.");
            }
            Job::ReviewSummary(plan) => {
                let b = self.answer_tab.clone().context("Missing document.")?;
                ensure!(
                    Arc::ptr_eq(&b, &self.doc()?.bytes),
                    "The document changed. Prepare the summary again."
                );
                self.summary = Some((plan, b, 0));
                self.say("Review the text. No request has been sent.");
            }
            Job::Matches(question, items) => {
                let bytes = self.answer_tab.clone().context("Missing document.")?;
                ensure!(
                    Arc::ptr_eq(&bytes, &self.doc()?.bytes),
                    "The document changed. Search again."
                );
                self.matches = Some((question, items, bytes));
                self.say("Review the matching text. No request has been sent.");
            }
            Job::Chat(q, a, pages) => {
                ensure!(
                    self.docs
                        .get(self.active)
                        .zip(self.answer_tab.as_ref())
                        .is_some_and(|(a, b)| Arc::ptr_eq(&a.bytes, b)),
                    "The source document changed."
                );
                self.citations = crate::passages::citations(&a, &pages);
                self.citation_source = self.answer_tab.clone();
                self.history.push((q, a));
                if self.history.len() > 12 {
                    self.history.remove(0);
                }
                self.response = self
                    .history
                    .iter()
                    .rev()
                    .map(|(q, a)| format!("{q}\n\n{a}"))
                    .collect::<Vec<_>>()
                    .join("\n\n────────────\n\n");
                self.panel = true;
                self.say("Answer received.");
            }
            Job::Answer(s) => {
                ensure!(
                    self.docs
                        .get(self.active)
                        .zip(self.answer_tab.as_ref())
                        .is_some_and(|(a, b)| Arc::ptr_eq(&a.bytes, b)),
                    "The document changed. Run the request again."
                );
                self.citations.clear();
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
        let r = self.docs[self.active].clean_backup();
        if r.is_err() {
            self.handle(r);
            return;
        }
        self.docs.remove(self.active);
        self.select(self.active.min(self.docs.len().saturating_sub(1)));
        self.section = 0;
        self.say("Closed.");
    }
    fn office_mode(&self, command: &'static str) -> &'static str {
        match command {
            "Excel" => ["Excel", "Excel sheets", "Excel tables"][self.excel_mode],
            "Word" if self.word_pages => "Word pages",
            _ => command,
        }
    }
    fn file(&mut self, what: &'static str, path: PathBuf) -> Result<()> {
        if what == "Open" {
            self.open(path);
            return Ok(());
        }
        if matches!(what, "Image" | "Image sign") {
            ensure!(
                path.metadata()?.len() < 50_000_000,
                "Use an image smaller than 50 MB."
            );
            self.placement = Some(image::open(path)?);
            self.tool = what;
            self.mark_range.clear();
            self.say("Drag on the page to place the image.");
            return Ok(());
        }
        if what == "Save image" {
            let n = self.image_index;
            let d = self.doc()?;
            let file = lopdf::Document::load_mem(&d.bytes)?;
            let page = file.page_iter().nth(d.index).context("Missing page.")?;
            let img = tools::export_image(&file, page, n)?;
            let mut buf = std::io::Cursor::new(vec![]);
            img.write_to(&mut buf, image::ImageFormat::Png)?;
            network::write_new(&path, &buf.into_inner())?;
            self.say("Image saved.");
            return Ok(());
        }
        if what == "Replace image" {
            let n = self.image_index;
            ensure!(
                path.metadata()?.len() < 50_000_000,
                "Use an image smaller than 50 MB."
            );
            let img = image::open(path)?;
            self.doc()?.edit(|d, i, id| {
                tools::edit_image(d, id, n, what, Some(img), &[])?;
                Ok(i)
            })?;
            self.say("Image replaced.");
            return Ok(());
        }
        if what == "Batch ZIP" {
            let docs = self
                .docs
                .iter()
                .map(|d| (d.name.clone(), d.bytes.clone()))
                .collect::<Vec<_>>();
            let raw = convert::batch(
                &docs,
                self.office_mode(BATCH[self.batch_format]),
                &self.range,
                (self.lossy || BATCH[self.batch_format] == "JPEG").then_some(self.quality),
            )?;
            network::write_new(&path, &raw)?;
            self.say(format!("Saved {} documents to a ZIP file.", docs.len()));
            return Ok(());
        }
        if what == "Add file" {
            ensure!(
                path.metadata()?.len() < 100_000_000,
                "Select a file smaller than 100 MB."
            );
            let name = path
                .file_name()
                .context("Select a file.")?
                .to_string_lossy();
            let data = std::fs::read(&path)?;
            self.doc()?.edit(|d, i, _| {
                tools::attachment(d, Some((&name, data)), 0)?;
                Ok(i)
            })?;
            self.say("File attached.");
            return Ok(());
        }
        if what == "Save file" {
            let data = tools::extract_attachment(
                &lopdf::Document::load_mem(&self.doc()?.bytes)?,
                self.attachment_index,
            )?;
            network::write_new(&path, &data)?;
            self.say("Attachment saved.");
            return Ok(());
        }
        if what == "Append" {
            let target = self.doc()?.bytes.clone();
            if let Some(before) = self.pending_append.take() {
                ensure!(
                    Arc::ptr_eq(&before, &target),
                    "The active PDF changed. Select Append again."
                );
            }
            let pw = std::mem::take(&mut self.unlock);
            let other = match pdf::read(&path, &pw) {
                Ok(b) => b,
                Err(e) => {
                    if e.to_string().to_lowercase().contains("password") {
                        self.pending_append = Some(target);
                        self.pending = Some(path);
                    }
                    return Err(e);
                }
            };
            self.doc()?
                .edit(|d, i, _| pdf::arrange(d, i, what, Some(other)))?;
            self.say("Added the pages.");
            return Ok(());
        }
        let exported = self.office_mode(what);
        let jpeg_quality = self.quality.clamp(30, 98);
        let pw = zeroize::Zeroizing::new(std::mem::take(&mut self.password));
        let range = self.range.clone();
        let owner = zeroize::Zeroizing::new(std::mem::take(&mut self.owner));
        let quality = self.lossy.then_some(self.quality);
        let allow = self.deny.map(|v| !v);
        let doc = self.doc()?;
        let bytes = doc.bytes.clone();
        let i = doc.index;
        let output = match what {
            "Save as" => bytes,
            "Text file" | "Word" | "Excel" | "PowerPoint" | "RTF" | "HTML" | "XML" => {
                let pages = tools::range(
                    if range.trim().is_empty() {
                        "all"
                    } else {
                        &range
                    },
                    doc.n,
                    i,
                )?;
                Arc::new(convert::export(&bytes, exported, &pages)?)
            }
            "PNG" | "JPEG" => {
                let mut buf = std::io::Cursor::new(vec![]);
                let image = image::DynamicImage::ImageRgba8(pdf::render(&bytes, i, 1800.)?);
                if what == "PNG" {
                    image.write_to(&mut buf, image::ImageFormat::Png)?
                } else {
                    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, jpeg_quality)
                        .encode_image(&image.to_rgb8())?
                }
                Arc::new(buf.into_inner())
            }
            "Extract" => tools::subset(&bytes, &tools::range(&range, doc.n, i)?)?,
            "Split" => {
                let pages = tools::range(
                    if range.trim().is_empty() {
                        "all"
                    } else {
                        &range
                    },
                    doc.n,
                    i,
                )?;
                let base = path
                    .file_stem()
                    .context("Enter a file name.")?
                    .to_string_lossy();
                let files = pages
                    .iter()
                    .map(|p| path.with_file_name(format!("{base}-{:04}.pdf", p + 1)))
                    .collect::<Vec<_>>();
                for file in &files {
                    ensure!(
                        !file.try_exists()?,
                        "One of the output names is in use. Choose a new name."
                    )
                }
                for (j, (&p, file)) in pages.iter().zip(&files).enumerate() {
                    network::write_new(file, &tools::subset(&bytes, &[p])?).with_context(|| {
                        format!("Saved {j} files. Could not save page {}.", p + 1)
                    })?;
                }
                self.say(format!("Saved {} files.", files.len()));
                return Ok(());
            }
            "Compress" => convert::compress(&bytes, quality)?,
            "Mail draft" => Arc::new(convert::email(&bytes, &doc.name)?),
            "Encrypt copy" => pdf::protect(lopdf::Document::load_mem(&bytes)?, &pw, &owner, allow)?,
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
            doc.clean_backup()?;
        }
        self.say(format!(
            "Saved {} bytes to {}",
            output.len(),
            path.display()
        ));
        Ok(())
    }
    fn export_job(&mut self, ctx: &eg::Context, cmd: &'static str, path: PathBuf) -> Result<()> {
        let docs = self
            .docs
            .iter()
            .map(|d| (d.name.clone(), d.bytes.clone()))
            .collect::<Vec<_>>();
        let fmt = self.office_mode(BATCH[self.batch_format]);
        let cmd = self.office_mode(cmd);
        let s = self.range.clone();
        let quality = (self.lossy || (cmd == "Batch ZIP" && fmt == "JPEG")).then_some(self.quality);
        let d = self.doc()?;
        let (b, n, index) = (d.bytes.clone(), d.n, d.index);
        self.task(ctx, "Preparing output…", move || {
            let data = match cmd {
                "Batch ZIP" => convert::batch(&docs, fmt, &s, quality)?,
                "Compress" => convert::compress(&b, quality)?.as_ref().clone(),
                _ => convert::export(
                    &b,
                    cmd,
                    &tools::range(if s.trim().is_empty() { "all" } else { &s }, n, index)?,
                )?,
            };
            Ok(Job::Export(path, data))
        })
    }
    fn action(&mut self, ctx: &eg::Context, cmd: &'static str) -> Result<()> {
        match cmd {
            "Mail draft" | "Save image" | "Replace image" | "Add file" | "Save file"
            | "Batch ZIP" | "Word" | "Excel" | "PowerPoint" | "HTML" | "XML" | "RTF" | "Image"
            | "Image sign" | "Split" | "Open" | "Append" | "Save as" | "Text file" | "PNG"
            | "JPEG" | "Extract" | "Compress" | "Encrypt copy" => {
                if cmd != "Open" {
                    self.doc()?;
                }
                let ext = match cmd {
                    "Open" | "Append" | "Image" | "Image sign" | "Add file" | "Replace image" => "",
                    "Save image" => "png",
                    "Batch ZIP" => "zip",
                    "Mail draft" => "eml",
                    "Save file" => "bin",
                    "Word" => "docx",
                    "Excel" => "xlsx",
                    "PowerPoint" => "pptx",
                    "HTML" => "html",
                    "XML" => "xml",
                    "RTF" => "rtf",
                    "PNG" => "png",
                    "JPEG" => "jpg",
                    "Text file" => "txt",
                    _ => "pdf",
                };
                if cfg!(windows) {
                    if let Some(path) = choose(ext) {
                        if matches!(
                            cmd,
                            "Batch ZIP"
                                | "Compress"
                                | "Word"
                                | "PowerPoint"
                                | "Excel"
                                | "Text file"
                                | "RTF"
                                | "HTML"
                                | "XML"
                        ) {
                            self.export_job(ctx, cmd, path)?
                        } else {
                            self.file(cmd, path)?
                        }
                    }
                } else {
                    self.path.clear();
                    self.dialog = Some(cmd);
                }
            }
            #[cfg(windows)]
            "From scanner" => {
                if let Some(path) = choose("png") {
                    self.task(
                        ctx,
                        "Use the scanner dialog. The original images stay in the selected folder.",
                        move || {
                            let files = crate::native::acquire(&path)?;
                            let mut files = files.into_iter();
                            let Some(first) = files.next() else {
                                return Ok(Job::Done("Scan cancelled."));
                            };
                            let mut doc = lopdf::Document::load_mem(&pdf::read(&first, "")?)?;
                            for file in files {
                                pdf::arrange(&mut doc, 0, "Append", Some(pdf::read(&file, "")?))?;
                            }
                            Ok(Job::Copy(pdf::encode(doc)?, "Scanned.pdf"))
                        },
                    )?;
                }
            }
            #[cfg(windows)]
            "Read aloud" => {
                let d = self.doc()?;
                let text = pdf::text(&d.bytes, Some(d.index))?;
                let (tx, rx) = mpsc::channel();
                self.task(
                    ctx,
                    "Reading this page. Select Cancel task to stop.",
                    move || {
                        crate::native::speak(&text, rx)?;
                        Ok(Job::Done("Finished reading."))
                    },
                )?;
                self.speech = Some(tx);
            }
            "New" => self.add("Untitled.pdf".into(), self.new_sheet()?)?,
            "Close" => self.close(false),
            #[cfg(windows)]
            "Print" | "Print all tabs" => {
                let (docs, index) = if cmd == "Print" {
                    let d = self.doc()?;
                    (vec![(d.bytes.clone(), d.n)], d.index)
                } else {
                    (
                        self.docs.iter().map(|d| (d.bytes.clone(), d.n)).collect(),
                        0,
                    )
                };
                if crate::print::send(&docs, index)? {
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
                d.hits.clear();
                d.search = None;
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
                let sheet = if cmd == "Insert blank" {
                    Some(self.new_sheet()?)
                } else {
                    None
                };
                self.doc()?.edit(|d, i, _| pdf::arrange(d, i, cmd, sheet))?;
                self.say("Page list updated.");
            }
            "Certificate" | "Verify signature" => {
                self.doc()?;
                ensure!(self.job.is_none(), "Wait until the current task finishes.");
                self.signer = Some(SignerForm {
                    verify: cmd == "Verify signature",
                    ..Default::default()
                });
            }
            "Run certificate" => {
                let bytes = self.doc()?.bytes.clone();
                let form = self
                    .signer
                    .take()
                    .context("Select the signing certificate.")?;
                self.task(
                    ctx,
                    "Checking the PDF and certificate offline…",
                    move || {
                        let certificate = PathBuf::from(form.certificate);
                        if form.verify {
                            Ok(Job::Answer(crate::certificate::verify(
                                &bytes,
                                &certificate,
                            )?))
                        } else {
                            let output = PathBuf::from(form.output);
                            ensure!(!output.try_exists()?, "Choose a new PDF name.");
                            let data = crate::certificate::sign(
                                &bytes,
                                &certificate,
                                &PathBuf::from(form.key),
                                &form.password,
                            )?;
                            Ok(Job::Export(output, data))
                        }
                    },
                )?;
            }
            "Edit text" => {
                let d = self.doc()?;
                self.block_list = Some(crate::reflow::list(&d.bytes, d.index)?);
            }
            "Mark highlight" | "Mark underline" | "Mark strikeout" => {
                let color = self.color;
                let mode = match cmd {
                    "Mark highlight" => "Highlight",
                    "Mark underline" => "Underline",
                    _ => "Strikeout",
                };
                let d = self.doc()?;
                let hits = d.hits.clone();
                d.edit(|doc, i, id| {
                    crate::reflow::markup(doc, id, &hits, mode, color)?;
                    Ok(i)
                })?;
                self.say("Marked the selected text.");
            }
            "Find" => {
                self.section = 1;
                self.focus_find = true;
                self.tool = "";
            }
            "Find next" => {
                let q = self.find.trim().to_lowercase();
                ensure!(!q.is_empty(), "Enter the text to find.");
                let d = self.doc()?;
                let skip = d
                    .search
                    .as_ref()
                    .filter(|(v, p, _)| *p == d.index && v == &q)
                    .map_or(0, |(_, _, i)| i + 1);
                let mut found = None;
                for off in 0..=d.n {
                    let p = (d.index + off) % d.n;
                    let hits = reader::TextMap::read(&d.bytes, p)?.find(&q);
                    let k = if off == 0 { skip } else { 0 };
                    if let Some(h) = hits.get(k) {
                        found = Some((p, k, h.clone()));
                        break;
                    }
                }
                if found.is_none() {
                    let file = lopdf::Document::load_mem(&d.bytes)?;
                    if let Some(p) = (0..d.n).map(|n| (n + d.index) % d.n).find(|&p| {
                        file.extract_text(&[p as u32 + 1])
                            .is_ok_and(|s| s.to_lowercase().contains(&q))
                    }) {
                        found = Some((p, 0, vec![]))
                    }
                }
                let (p, k, h) = found.context("Cannot find that text.")?;
                d.index = p;
                d.hits = h;
                d.search = Some((q, p, k));
                d.scroll_page = None;
                self.say(format!("Match {} on page {}.", k + 1, p + 1));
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
                self.citations.clear();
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
            "Suggest action" => {
                let i = self.doc()?.index;
                let (u, m, k, q) = (
                    self.endpoint.clone(),
                    self.model.clone(),
                    self.key.clone(),
                    self.prompt.clone(),
                );
                self.task(ctx,"Requesting a page action…",move||{
                    let suggestion=network::ask(&u,&m,&k,"Select one command from the list for the user's request. Return only the exact command, or None if unsure.",&format!("Allowed commands: Rotate right, Rotate left, Duplicate, Insert blank, Earlier, Later, None. User request: {q}"))?;
                    Ok(Job::Proposal(suggestion,i))
                })?;
            }
            "Send matches" => {
                let (q, items, bytes) = self
                    .matches
                    .as_ref()
                    .context("Find matching passages first.")?;
                ensure!(
                    self.docs
                        .get(self.active)
                        .is_some_and(|d| Arc::ptr_eq(&d.bytes, bytes)),
                    "The document changed. Search again."
                );
                let (text, ids) = crate::passages::prepare(items)?;
                let (u, m, k, q) = (
                    self.endpoint.clone(),
                    self.model.clone(),
                    self.key.clone(),
                    q.clone(),
                );
                self.task(ctx, "Waiting for the AI server…", move || {
                    let answer = network::ask(&u, &m, &k, &crate::passages::question(&q), &text)?;
                    Ok(Job::Chat(q, answer, ids))
                })?;
                self.matches = None;
            }
            "Send summary" => {
                ensure!(self.job.is_none(), "Wait for the current task to finish.");
                ensure!(!self.model.trim().is_empty(), "Select a model first.");
                let (plan, bytes, _) = self.summary.take().context("Prepare the summary first.")?;
                ensure!(
                    Arc::ptr_eq(&bytes, &self.doc()?.bytes),
                    "The document changed. Prepare the summary again."
                );
                let (u, m, k) = (self.endpoint.clone(), self.model.clone(), self.key.clone());
                let total = plan.requests;
                let progress = Arc::new(std::sync::atomic::AtomicUsize::new(0));
                let worker = progress.clone();
                self.task(ctx, "Preparing summary…", move || {
                    use std::sync::atomic::Ordering::SeqCst;
                    let (answer, pages) = plan.run(|prompt, data| {
                        ensure!(
                            worker
                                .fetch_update(SeqCst, SeqCst, |n| n.checked_add(1))
                                .is_ok(),
                            "Summary cancelled."
                        );
                        network::ask(&u, &m, &k, prompt, data)
                    })?;
                    Ok(Job::Chat("Document summary".into(), answer, pages))
                })?;
                self.summary_progress = Some((progress, total));
            }
            "Send page" | "Send range" | "Find passages" | "Summarize" => {
                let d = self.doc()?;
                let (b, i) = (d.bytes.clone(), d.index);
                let selected = tools::range(
                    if cmd == "Send page" {
                        ""
                    } else if self.range.trim().is_empty() {
                        "all"
                    } else {
                        &self.range
                    },
                    pdf::count(&b)?,
                    i,
                )?;
                let (u, m, k, q) = (
                    self.endpoint.clone(),
                    self.model.clone(),
                    self.key.clone(),
                    self.prompt.clone(),
                );
                if cmd == "Summarize" {
                    ensure!(!m.trim().is_empty(), "Enter a model name first.");
                    self.task(ctx, "Preparing a local review…", move || {
                        Ok(Job::ReviewSummary(crate::passages::Summary::prepare(
                            &b, &selected,
                        )?))
                    })?;
                    return Ok(());
                }
                if cmd == "Find passages" {
                    self.task(ctx, "Searching the PDF on this computer…", move || {
                        let items = crate::passages::search(&b, &q, &selected)?;
                        Ok(Job::Matches(q, items))
                    })?;
                    return Ok(());
                }
                let history = if self.share_history {
                    self.history.clone()
                } else {
                    vec![]
                };
                self.task(ctx, "Waiting for the AI server…", move || {
                    let doc = lopdf::Document::load_mem(&b)?;
                    let mut text = String::new();
                    let mut has_text = false;
                    for &page in &selected {
                        let part = doc.extract_text_with_limit(&[page as u32 + 1], 16_000_000)?;
                        has_text |= !part.trim().is_empty();
                        text += &format!("Page {}\n{}\n", page + 1, part);
                        ensure!(text.len() < 500_000, "Choose fewer pages.");
                    }
                    ensure!(has_text, "No page text. Use OCR first.");
                    let mut ask = String::new();
                    for (question, answer) in history {
                        ask +=
                            &format!("Previous question: {question}\nPrevious answer: {answer}\n");
                    }
                    ask += &q;
                    ensure!(
                        ask.len() <= 200_000 && !q.trim().is_empty(),
                        "Enter a question or clear the history."
                    );
                    let answer = network::ask(&u, &m, &k, &crate::passages::question(&ask), &text)?;
                    Ok(Job::Chat(q, answer, selected))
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
            "Continuous" => {
                self.continuous = !self.continuous;
                self.auto = 0.;
                self.doc()?.scroll_page = None
            }
            "Two pages" => self.double = !self.double,
            "Auto scroll" => {
                self.continuous = true;
                self.auto = if self.auto > 0. { 0. } else { 40. }
            }
            "Full screen" | "Slide show" => {
                self.fullscreen = !self.fullscreen;
                self.presentation = cmd == "Slide show" && self.fullscreen;
                if self.presentation {
                    self.zoom = 0.;
                    self.double = false;
                    self.continuous = false;
                    self.auto = 0.;
                    self.tool = "";
                }
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.fullscreen));
            }
            "My marks" => self.pad = Some(marks::Pad::new(self.section == 2)?),
            "Settings" => self.settings = true,
            "Share" => self.share = true,
            "Edit images" => {
                let d = self.doc()?;
                let file = lopdf::Document::load_mem(&d.bytes)?;
                let page = file.page_iter().nth(d.index).context("Missing page.")?;
                self.image_menu = Some(tools::image_list(&file, page)?);
            }
            "Remove image" | "Rotate image" => {
                let n = self.image_index;
                self.doc()?.edit(|doc, i, id| {
                    tools::edit_image(doc, id, n, cmd, None, &[])?;
                    Ok(i)
                })?;
                self.say("Image updated.");
            }

            "Attachments" => {
                let list = tools::attachment_list(&lopdf::Document::load_mem(&self.doc()?.bytes)?)?;
                self.attachments = Some(list.into_iter().map(|(s, _)| s).collect());
            }
            "Delete file" => {
                let n = self.attachment_index;
                self.doc()?.edit(|d, i, _| {
                    tools::attachment(d, None, n)?;
                    Ok(i)
                })?;
                self.say("Attachment removed.");
            }
            "Make sheets" => {
                let selected = if self.range.trim().is_empty() {
                    "all".into()
                } else {
                    self.range.clone()
                };
                let mode = SHEETS[self.layout_mode];
                let d = self.doc()?;
                let pages = tools::range(&selected, d.n, d.index)?;
                let bytes = d.bytes.clone();
                self.task(ctx, "Creating the print layout…", move || {
                    Ok(Job::Copy(
                        tools::impose(&bytes, &pages, mode)?,
                        "Print layout.pdf",
                    ))
                })?;
            }

            "Properties" => {
                self.metadata = tools::properties(&lopdf::Document::load_mem(&self.doc()?.bytes)?);
                self.properties = true;
            }
            "Bookmarks" | "Comments" | "Pages" | "Forms" => {
                self.sidebar = match cmd {
                    "Pages" => 0,
                    "Bookmarks" => 1,
                    "Comments" => 2,
                    _ => 3,
                }
            }
            "Ask AI" => self.section = 6,
            "Turn left" | "Turn right" | "Delete range" | "Watermark" | "Header" | "Footer"
            | "Remove layers" => {
                let (s, label, size, color, start) = (
                    self.range.clone(),
                    self.label.clone(),
                    self.font_size,
                    self.color,
                    self.start,
                );
                let d = self.doc()?;
                let selected = tools::range(&s, d.n, d.index)?;
                d.edit(|doc, i, _| {
                    tools::batch(doc, i, cmd, &selected, &label, size, color, start)
                })?;
                self.say("Page changes applied.");
            }
            "Flatten" | "Clean scan" => {
                let s = self.range.clone();
                let q = self.quality.clamp(30, 98);
                let d = self.doc()?;
                let selected =
                    tools::range(if s.trim().is_empty() { "all" } else { &s }, d.n, d.index)?;
                let b = d.bytes.clone();
                self.task(ctx, "Creating image pages…", move || {
                    Ok(Job::Copy(
                        tools::raster(&b, &selected, cmd, q)?,
                        "Image pages.pdf",
                    ))
                })?;
            }
            "OCR range" => {
                let s = self.range.clone();
                let d = self.doc()?;
                let pages =
                    tools::range(if s.trim().is_empty() { "all" } else { &s }, d.n, d.index)?;
                let mut b = d.bytes.clone();
                self.task(ctx, "Reading the selected pages…", move || {
                    let mut result = String::new();
                    for i in pages {
                        let (t, new) = pdf::ocr(&b, i, true)
                            .with_context(|| format!("Check page {}.", i + 1))?;
                        b = new.context("Missing OCR output.")?;
                        result += &format!("Page {}\n{t}\n", i + 1)
                    }
                    Ok(Job::Scanned(b, result))
                })?;
            }
            "Merge all" => {
                ensure!(
                    self.docs.len() > 1,
                    "Open the files in the required order first."
                );
                let mut d = lopdf::Document::load_mem(&self.docs[0].bytes)?;
                for doc in &self.docs[1..] {
                    pdf::arrange(&mut d, 0, "Append", Some(doc.bytes.clone()))?;
                }
                self.add("Merged.pdf".into(), pdf::encode(d)?)?;
                self.doc()?.dirty = true;
            }
            "Dark mode" => self.dark = !self.dark,
            "First" => {
                let d = self.doc()?;
                d.hits.clear();
                d.search = None;
                d.index = 0;
                self.page_num.clear();
            }
            "Last" => {
                let doc = self.doc()?;
                doc.hits.clear();
                doc.search = None;
                doc.index = doc.n - 1;
                self.page_num.clear();
            }
            "Previous tab" | "Next tab" => {
                if !self.docs.is_empty() {
                    let n = self.docs.len();
                    self.select((self.active + if cmd == "Next tab" { 1 } else { n - 1 }) % n);
                }
            }
            "Fit width" => self.zoom = -1.,
            "Fit page" => self.zoom = 0.,
            "Zoom in" => self.zoom = (self.fit_scale.max(0.1) + 0.15).min(4.),
            "Zoom out" => self.zoom = (self.fit_scale.max(0.1) - 0.15).max(0.1),
            "Cancel task" => {
                self.stop_summary();
                #[cfg(windows)]
                if let Some(tx) = self.speech.take() {
                    let _ = tx.send(());
                    self.job = None;
                    self.say("Reading stopped.");
                    return Ok(());
                }
                self.job = None;
                self.say("The result will be ignored. A request already sent can still finish.");
            }
            "Select" => {
                self.tool = "";
                self.doc()?.hits.clear();
                self.say("Drag over text to select and copy it.");
            }
            _ => {
                self.tool = cmd;
                self.mark_range.clear();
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
    // Editor controls
    fn new_sheet(&self) -> Result<Bytes> {
        let (_, mut w, mut h) = PAPERS[self.paper];
        if self.landscape {
            std::mem::swap(&mut w, &mut h)
        }
        let mut d = pdf::blank();
        let id = d.page_iter().next().context("Missing blank page.")?;
        d.get_dictionary_mut(id)?
            .set("MediaBox", vec![0.into(), 0.into(), w.into(), h.into()]);
        pdf::encode(d)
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
                    &serde_json::json!({"dark":self.dark,"endpoint":self.endpoint,"model":self.model,"compact":self.simple_ribbon,"paper":PAPERS[self.paper].0,"landscape":self.landscape}),
                )?,
            )?;
            self.say("Saved the theme, server and model. The API key stays in memory.");
        } else if path.try_exists()? {
            let j: serde_json::Value = serde_json::from_slice(&std::fs::read(path)?)?;
            self.paper = PAPERS
                .iter()
                .position(|p| Some(p.0) == j["paper"].as_str())
                .unwrap_or(0);
            self.landscape = j["landscape"].as_bool().unwrap_or(false);
            self.simple_ribbon = j["compact"].as_bool().unwrap_or(false);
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
            self.restores = recovery_files().unwrap_or_default();
            self.font_size = 18.;
            self.color = [30, 70, 162];
            self.endpoint = "http://127.0.0.1:8000/v1".into();
            self.prompt = "Summarize this page.".into();
            let r = self.preferences(false);
            self.handle(r);
            self.quality = 85;
            self.start = 1;
            theme(ctx, self.dark);
        }
        let r = self.check_task(ctx);
        self.handle(r);
        if ctx.style().visuals.dark_mode != self.dark {
            theme(ctx, self.dark);
        }
        if ctx.input(|i| i.viewport().close_requested()) && self.docs.iter().any(|d| d.dirty) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.confirm = Some("Exit");
        }
        if self.confirm.is_none()
            && self.dialog.is_none()
            && self.signer.is_none()
            && !self.settings
            && self.pad.is_none()
            && !self.share
            && self.image_menu.is_none()
            && self.block_list.is_none()
            && self.summary.is_none()
            && self.matches.is_none()
            && self.web_target.is_none()
            && self.proposal.is_none()
            && self.attachments.is_none()
            && !self.properties
            && self.pending.is_none()
        {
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
                if !self.docs.is_empty() {
                    if ctx
                        .input_mut(|i| i.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab))
                    {
                        self.run(ctx, "Previous tab")
                    } else if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Tab)) {
                        self.run(ctx, "Next tab")
                    }
                    if ctx.input(|i| i.key_pressed(Key::Home)) {
                        self.run(ctx, "First")
                    }
                    if ctx.input(|i| i.key_pressed(Key::End)) {
                        self.run(ctx, "Last")
                    }
                }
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
                    self.run(ctx, "Find");
                }
                if ctx.input(|i| i.key_pressed(Key::PageDown)) {
                    self.run(ctx, "Next")
                }
                if ctx.input(|i| i.key_pressed(Key::PageUp)) {
                    self.run(ctx, "Previous")
                }
                if self.presentation
                    && ctx.input(|i| i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::Space))
                {
                    self.run(ctx, "Next")
                }
                if self.presentation && ctx.input(|i| i.key_pressed(Key::ArrowLeft)) {
                    self.run(ctx, "Previous")
                }
                if ctx.input(|i| i.key_pressed(Key::F11)) {
                    self.run(ctx, "Full screen")
                }
                if ctx.input(|i| i.key_pressed(Key::Escape)) {
                    if self.fullscreen {
                        self.run(ctx, "Full screen")
                    }
                    self.auto = 0.;
                    if let Ok(d) = self.doc() {
                        d.hits.clear()
                    }
                    self.points.clear();
                    self.tool = "";
                    self.panel = false;
                }
            }
        }
        if let Ok(d) = self.doc() {
            let r = d.receive_images(ctx);
            self.handle(r);
        }
        for d in &mut self.docs {
            if !d.recovery || !d.dirty {
                continue;
            }
            let elapsed = d
                .saved_at
                .map(|t| t.elapsed())
                .unwrap_or(Duration::from_secs(30));
            if elapsed >= Duration::from_secs(30) {
                if let Err(e) = d.backup_now() {
                    d.recovery = false;
                    self.status = format!("Recovery stopped. {e:#}");
                    self.error = true;
                }
                d.saved_at = Some(std::time::Instant::now());
            }
            ctx.request_repaint_after(
                Duration::from_secs(30)
                    .saturating_sub(d.saved_at.map(|v| v.elapsed()).unwrap_or_default()),
            );
        }
        self.layout(ctx);
        if let Some(cmd) = self.dialog {
            Modal::new(Id::new("path")).show(ctx, |ui| {
                ui.heading(cmd);
                ui.label("Enter the full file path.");
                ui.text_edit_singleline(&mut self.path);
                if ui.button("Continue").clicked() {
                    let path = self.path.clone().into();
                    let r = if matches!(
                        cmd,
                        "Batch ZIP"
                            | "Compress"
                            | "Word"
                            | "PowerPoint"
                            | "Excel"
                            | "Text file"
                            | "RTF"
                            | "HTML"
                            | "XML"
                    ) {
                        self.export_job(ctx, cmd, path)
                    } else {
                        self.file(cmd, path)
                    };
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
                        if let Err(e) = self.docs.iter_mut().try_for_each(Tab::clean_backup) {
                            self.handle(Err(e));
                            return;
                        }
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
