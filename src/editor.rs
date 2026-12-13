use super::*;
fn action(ui: &mut Ui, s: &str) -> bool {
    ui.add(
        Button::new(RichText::new(s).color(C::WHITE))
            .corner_radius(6)
            .fill(BLUE)
            .min_size(vec2(90., 32.)),
    )
    .clicked()
}
fn tabs(ui: &mut Ui, labels: &[&str], active: &mut usize, height: f32) -> bool {
    let mut changed = false;
    for (i, &label) in labels.iter().enumerate() {
        let width = ui
            .painter()
            .layout_no_wrap(label.into(), FontId::proportional(14.), INK)
            .size()
            .x
            + 24.;
        let (r, res) = ui.allocate_exact_size(vec2(width, height), Sense::click());
        if res.clicked() {
            *active = i;
            changed = true
        }
        let color = if *active == i || res.hovered() {
            primary(ui)
        } else {
            ink(ui)
        };
        if res.hovered() {
            ui.painter().rect_filled(r, 5, tint(ui));
        }
        txt(
            ui.painter(),
            r.center(),
            Align2::CENTER_CENTER,
            label,
            14.,
            color,
        );
        if *active == i {
            ui.painter().rect_filled(
                Rect::from_center_size(
                    r.center_bottom() - vec2(0., 1.5),
                    vec2(r.width() - 19., 3.),
                ),
                2,
                color,
            );
        }
        res.on_hover_cursor(CursorIcon::PointingHand);
    }
    changed
}
fn drawing_style(ui: &mut Ui, s: &mut crate::drawing::Style) {
    ui.label("Width");
    ui.add(
        DragValue::new(&mut s.width)
            .range(0.5..=24.)
            .speed(0.2)
            .suffix(" pt"),
    );
    ui.label("Opacity");
    ui.add(DragValue::new(&mut s.opacity).range(5..=100).suffix("%"));
    ui.checkbox(&mut s.dashed, "Dashed");
    ui.checkbox(&mut s.fill, "Fill");
    if s.fill {
        ui.color_edit_button_srgb(&mut s.inside);
    }
}
fn shorten(s: &str, len: usize) -> String {
    if s.chars().count() > len {
        format!(
            "{}…",
            s.chars().take(len.saturating_sub(1)).collect::<String>()
        )
    } else {
        s.into()
    }
}
fn card(ui: &mut Ui, w: f32, name: &str, label: &str, hint: &str, color: C) -> bool {
    let (r, res) = ui.allocate_exact_size(vec2(w, 85.), Sense::click());
    let hover = res.hovered() || res.has_focus();
    let p = ui.painter();
    p.rect(
        r,
        10,
        if hover {
            tint(ui)
        } else {
            ui.visuals().panel_fill
        },
        Stroke::new(1., if hover { primary(ui) } else { rule(ui) }),
        StrokeKind::Inside,
    );
    let center = r.left_center() + vec2(35., 0.);
    p.rect_filled(
        Rect::from_center_size(center, Vec2::splat(42.)),
        10,
        color.gamma_multiply(if ui.visuals().dark_mode { 0.24 } else { 0.10 }),
    );
    icon(p, center, 25., name, color);
    txt(
        p,
        r.left_center() + vec2(67., -10.),
        Align2::LEFT_CENTER,
        label,
        15.,
        ink(ui),
    );
    txt(
        p,
        r.left_center() + vec2(67., 11.),
        Align2::LEFT_CENTER,
        hint,
        12.5,
        muted(ui),
    );
    res.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
impl App {
    fn compact(&mut self, ui: &mut Ui, name: &'static str) {
        if button(ui, name, name, false, true).clicked() {
            self.run(ui.ctx(), name)
        }
    }
    fn update_button(&mut self, ui: &mut Ui) {
        let label = if self.job.is_some() {
            "Cancel task"
        } else if self.release.is_some() {
            "Install"
        } else {
            "Check for updates"
        };
        if ui.button(label).clicked() {
            self.run(ui.ctx(), label)
        }
    }
    fn landing(&mut self, ctx: &eg::Context) {
        let bg = if self.dark {
            C::from_rgb(23, 29, 41)
        } else {
            C::from_rgb(242, 246, 253)
        };
        let narrow = ctx.screen_rect().width() < 960.;
        SidePanel::left("welcome panel")
            .resizable(false)
            .exact_width(if narrow { 202. } else { 242. })
            .frame(Frame::NONE.fill(bg).inner_margin(Margin::symmetric(20, 22)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(37., 40.), Sense::hover());
                    icon(ui.painter(), r.center(), 37., "KamiPDF", BLUE);
                    ui.label(RichText::new("KamiPDF").size(25.).color(ink(ui)).strong());
                });
                ui.add_space(42.);
                for (cmd, label, main) in
                    [("Open", "Open file", true), ("New", "Create PDF", false)]
                {
                    let (r, res) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 45.), Sense::click());
                    let fg = if main { C::WHITE } else { primary(ui) };
                    let fill = if main {
                        if res.hovered() {
                            C::from_rgb(28, 66, 190)
                        } else {
                            BLUE
                        }
                    } else if res.hovered() {
                        tint(ui)
                    } else {
                        ui.visuals().panel_fill
                    };
                    ui.painter().rect(
                        r,
                        8,
                        fill,
                        Stroke::new(1., if main { BLUE } else { rule(ui) }),
                        StrokeKind::Inside,
                    );
                    icon(ui.painter(), r.left_center() + vec2(23., 0.), 20., cmd, fg);
                    txt(
                        ui.painter(),
                        r.left_center() + vec2(43., 0.),
                        Align2::LEFT_CENTER,
                        label,
                        15.,
                        fg,
                    );
                    if !narrow {
                        txt(
                            ui.painter(),
                            r.right_center() - vec2(10., 0.),
                            Align2::RIGHT_CENTER,
                            if main { "Ctrl+O" } else { "Ctrl+N" },
                            12.,
                            fg,
                        );
                    }
                    if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.run(ctx, cmd)
                    }
                    ui.add_space(3.);
                }
                if !self.docs.is_empty() && ui.button("Back to document").clicked() {
                    self.home_view = false;
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.label(
                        RichText::new(format!("KamiPDF   v{VERSION}"))
                            .size(12.)
                            .color(muted(ui)),
                    );
                    self.update_button(ui);
                    ui.add_space(8.);
                    ui.separator();
                    if ui.button("Settings").clicked() {
                        self.settings = true;
                    }
                    if ui
                        .button(if self.dark { "Light mode" } else { "Dark mode" })
                        .clicked()
                    {
                        self.dark = !self.dark
                    }
                });
            });
        CentralPanel::default()
            .frame(
                Frame::NONE
                    .fill(ctx.style().visuals.panel_fill)
                    .inner_margin(if narrow { 20 } else { 34 }),
            )
            .show(ctx, |ui| {
                ScrollArea::vertical().show(ui, |ui| {
                    ui.label(RichText::new("PDF tools").size(27.).strong());
                    ui.add_space(6.);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.;
                        tabs(
                            ui,
                            &[
                                "Quick tools",
                                "Convert from PDF",
                                "Create PDF",
                                "Pages",
                                "Review",
                            ],
                            &mut self.welcome,
                            37.,
                        );
                    });
                    ui.add_space(10.);
                    let items: &[(&'static str, &str, &str, C, usize, &'static str)] =
                        match self.welcome {
                            1 => &[
                                ("Word", "PDF to Word", "Editable text", BLUE, 4, "Word"),
                                ("Excel", "PDF to Excel", "Lines and pages", TEAL, 4, "Excel"),
                                (
                                    "PowerPoint",
                                    "PowerPoint",
                                    "Image slides",
                                    ORANGE,
                                    4,
                                    "PowerPoint",
                                ),
                                ("PNG", "PDF to PNG", "Current page", VIOLET, 4, "PNG"),
                                ("JPEG", "PDF to JPEG", "Current page", ORANGE, 4, "JPEG"),
                                ("RTF", "PDF to RTF", "Rich text file", BLUE, 4, "RTF"),
                                ("HTML", "PDF to HTML", "Text by page", TEAL, 4, "HTML"),
                                (
                                    "Text file",
                                    "PDF to text",
                                    "Plain text",
                                    VIOLET,
                                    4,
                                    "Text file",
                                ),
                            ],
                            2 => &[
                                ("New", "Blank PDF", PAPERS[self.paper].0, BLUE, 0, "New"),
                                ("Image", "Image to PDF", "PNG or JPEG", TEAL, 0, ""),
                                ("Word", "Word to PDF", "DOCX text", BLUE, 0, ""),
                                ("Excel", "Excel to PDF", "XLSX cell text", TEAL, 0, ""),
                                ("PowerPoint", "Slides to PDF", "PPTX text", ORANGE, 0, ""),
                                ("Text file", "Text to PDF", "English text", VIOLET, 0, ""),
                                #[cfg(windows)]("From scanner","From scanner","Save scans first",TEAL,0,"From scanner"),
                            ],
                            3 => &[
                                ("Merge", "Merge files", "Append pages", BLUE, 3, "Append"),
                                ("Split", "Split PDF", "Separate files", ORANGE, 3, "Split"),
                                (
                                    "Extract",
                                    "Extract pages",
                                    "Selected pages",
                                    TEAL,
                                    3,
                                    "Extract",
                                ),
                                (
                                    "Rotate right",
                                    "Rotate pages",
                                    "Choose a range",
                                    VIOLET,
                                    3,
                                    "",
                                ),
                                ("Crop", "Crop a page", "Drag to trim", BLUE, 3, "Crop"),
                                (
                                    "Page numbers",
                                    "Page numbers",
                                    "Header or footer",
                                    TEAL,
                                    2,
                                    "",
                                ),
                            ],
                            4 => &[
                                (
                                    "Highlight",
                                    "Highlight",
                                    "Mark a passage",
                                    ORANGE,
                                    2,
                                    "Highlight",
                                ),
                                ("Note", "Comment", "Add a note", TEAL, 2, "Note"),
                                ("Pen", "Draw", "Use the pen", BLUE, 2, "Pen"),
                                ("Sign", "Sign PDF", "Draw offline", VIOLET, 5, "Sign"),
                                ("Forms", "Fill a form", "Edit fields", TEAL, 7, "Forms"),
                                ("Ask AI", "Ask AI", "Choose a server", VIOLET, 6, ""),
                            ],
                            _ => &[
                                ("Word", "PDF to Word", "Editable text", BLUE, 4, "Word"),
                                ("Image", "Image to PDF", "PNG or JPEG", TEAL, 0, ""),
                                (
                                    "Compress",
                                    "Compress",
                                    "Reduce file size",
                                    ORANGE,
                                    4,
                                    "Compress",
                                ),
                                ("Merge", "Merge files", "Append pages", VIOLET, 3, "Append"),
                                ("Edit", "Edit PDF", "Text and images", VIOLET, 1, ""),
                                ("Sign", "Fill & sign", "Sign offline", BLUE, 5, ""),
                                ("OCR", "Scan to text", "Offline OCR", TEAL, 4, "OCR"),
                                ("Split", "Split PDF", "Separate files", RED, 3, "Split"),
                            ],
                        };
                    let cols = ((ui.available_width() + 12.) / 208.).floor().clamp(2., 4.) as usize;
                    let w = (ui.available_width() + 12.) / cols as f32 - 12.5;
                    for row in items.chunks(cols) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.;
                            for &(ic, name, hint, color, section, cmd) in row {
                                if card(ui, w, ic, name, hint, color) {
                                    if cmd=="From scanner"{self.run(ctx,cmd);continue}
                                    if cmd == "New" {
                                        self.run(ctx, "New");
                                        continue;
                                    }
                                    let prev = self.docs.len();
                                    self.run(ctx, "Open");
                                    if self.docs.len() > prev {
                                        self.section = section;
                                        if !cmd.is_empty() {
                                            self.quick = Some(cmd)
                                        }
                                    }
                                }
                            }
                        });
                        ui.add_space(6.);
                    }
                    if !self.restores.is_empty(){
                        ui.add_space(8.);ui.heading("Recovery copies");
                        ui.weak("Open a copy and save it under a new name. The file remains in Recovery until you remove it.");
                        for path in self.restores.clone(){
                            ui.horizontal(|ui|{
                                let name=path.file_name().unwrap_or_default().to_string_lossy();
                                if ui.link(&*name).clicked(){self.open(path.clone());}
                                if let Ok(info)=path.metadata(){ui.weak(format!("{} KB",info.len().div_ceil(1024)));}
                            });
                        }
                    }
                    ui.add_space(19.);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Recent files").size(20.).strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !self.recent.is_empty() && ui.link("Clear list").clicked() {
                                self.recent.clear();
                            }
                            ui.label(RichText::new("This session").size(13.).color(muted(ui)));
                        });
                    });
                    ui.add_space(4.);
                    ui.separator();
                    if self.recent.is_empty() {
                        let (r, _) = ui.allocate_exact_size(
                            vec2(
                                ui.available_width(),
                                (ui.available_height() - 12.).clamp(145., 275.),
                            ),
                            Sense::hover(),
                        );
                        let c = r.center() - vec2(0., 31.);
                        let p = ui.painter();
                        p.circle_filled(c, 38., tint(ui));
                        icon(p, c, 39., "Open", primary(ui));
                        txt(
                            p,
                            c + vec2(0., 59.),
                            Align2::CENTER_CENTER,
                            "Drop files here to open them",
                            17.,
                            ink(ui),
                        );
                        txt(
                            p,
                            c + vec2(0., 83.),
                            Align2::CENTER_CENTER,
                            "PDF, images, text or Office documents",
                            13.,
                            muted(ui),
                        );
                    } else {
                        for path in self.recent.clone() {
                            let (r, res) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 54.),
                                Sense::click(),
                            );
                            if res.hovered() {
                                ui.painter().rect_filled(r, 6, tint(ui));
                            }
                            icon(
                                ui.painter(),
                                r.left_center() + vec2(22., 0.),
                                22.,
                                "Page text",
                                RED,
                            );
                            let c = r.left_center() + vec2(47., 0.);
                            txt(
                                ui.painter(),
                                c - vec2(0., 10.),
                                Align2::LEFT_CENTER,
                                &shorten(
                                    &path.file_name().unwrap_or_default().to_string_lossy(),
                                    55,
                                ),
                                15.,
                                ink(ui),
                            );
                            txt(
                                ui.painter(),
                                c + vec2(0., 11.),
                                Align2::LEFT_CENTER,
                                &shorten(
                                    &path.display().to_string(),
                                    (r.width() / 8.) as usize - 9,
                                ),
                                12.,
                                muted(ui),
                            );
                            if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                self.open(path)
                            }
                        }
                    }
                });
            });
    }
    fn banner(&mut self, ctx: &eg::Context) {
        TopBottomPanel::top("files")
            .frame(
                Frame::NONE
                    .inner_margin(Margin::symmetric(10, 5))
                    .fill(if self.dark {
                        C::from_rgb(19, 26, 38)
                    } else {
                        C::from_rgb(233, 239, 250)
                    }),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (r, res) = ui.allocate_exact_size(vec2(115., 31.), Sense::click());
                    icon(
                        ui.painter(),
                        r.left_center() + vec2(14., 0.),
                        25.,
                        "KamiPDF",
                        BLUE,
                    );
                    txt(
                        ui.painter(),
                        r.left_center() + vec2(33., 0.),
                        Align2::LEFT_CENTER,
                        "KamiPDF",
                        18.,
                        ink(ui),
                    );
                    if res.on_hover_text("Start page").clicked() {
                        self.home_view = true;
                    }
                    ui.allocate_ui(vec2(ui.available_width() - 119., 31.), |ui| {
                        ScrollArea::horizontal()
                            .id_salt("file tabs")
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    for i in 0..self.docs.len() {
                                        let d = &self.docs[i];
                                        let name = shorten(&d.name, 23);
                                        let (r, res) =
                                            ui.allocate_exact_size(vec2(202., 31.), Sense::click());
                                        if i == self.active || res.hovered() {
                                            ui.painter().rect_filled(r, 6, ui.visuals().panel_fill);
                                        }
                                        icon(
                                            ui.painter(),
                                            r.left_center() + vec2(15., 0.),
                                            16.,
                                            "Page text",
                                            if d.dirty { ORANGE } else { primary(ui) },
                                        );
                                        txt(
                                            &ui.painter_at(r.shrink2(vec2(23., 0.))),
                                            r.left_center() + vec2(28., 0.),
                                            Align2::LEFT_CENTER,
                                            &format!("{}{name}", if d.dirty { "* " } else { "" }),
                                            13.,
                                            ink(ui),
                                        );
                                        icon(
                                            ui.painter(),
                                            r.right_center() - vec2(14., 0.),
                                            15.,
                                            "Close",
                                            muted(ui),
                                        );
                                        let res = res.on_hover_text(&d.name);
                                        if res.clicked() || res.middle_clicked() {
                                            let close = res.middle_clicked()
                                                || res
                                                    .interact_pointer_pos()
                                                    .is_some_and(|p| p.x > r.right() - 26.);
                                            self.select(i);
                                            if close {
                                                self.close(false);
                                            }
                                            break;
                                        }
                                    }
                                });
                            });
                    });
                    self.compact(ui, "Open");
                    self.compact(ui, "Share");
                    self.compact(ui, "Settings");
                });
            });
    }
    fn ribbon(&mut self, ctx: &eg::Context) {
        TopBottomPanel::top("tools").frame(Frame::NONE.inner_margin(Margin::symmetric(10,3)).fill(ctx.style().visuals.panel_fill)).show(ctx,|ui|{
            ui.horizontal_wrapped(|ui|{
                ui.spacing_mut().item_spacing.x=1.;
                for name in ["Save as",#[cfg(windows)]"Print","Undo","Redo"]{self.compact(ui,name)}
                ui.add_space(8.);ui.separator();ui.add_space(8.);
                if tabs(ui,&TABS,&mut self.section,33.){
                    self.tool="";self.points.clear();
                    if self.section==7{self.sidebar=3}
                }
            });
            ui.add_space(-4.);ui.separator();ui.add_space(-4.);
            let names:&[&'static str]=match self.section{
                0=>&["Select","Hand","|","Fit page","Fit width","Two pages","Continuous","Auto scroll","Slide show","|","Capture","OCR","OCR area","Page text",#[cfg(windows)]"Read aloud","Find","Properties","Attachments","Full screen"],
                1=>&["Select","Edit text","Text","Paragraph","Image","Edit images","Link","|","Find next","Replace on page","|","Header","Footer","Watermark","Remove layers"],
                2=>&["Select","Highlight","Underline","Strikeout","|","Pen","Line","Arrow","Box","Ellipse","|","Note","Stamp","My marks","Comments","Page numbers"],
                3=>&["Rotate left","Rotate right","Earlier","Later","Duplicate","Insert blank","Crop","Delete","|","Append","Merge all","Split","Extract"],
                4=>&["Word","Excel","PowerPoint","|","Text file","RTF","HTML","XML","PNG","JPEG","|","Compress","Flatten","Clean scan",#[cfg(windows)]"From scanner","OCR","Searchable copy","OCR range"],
                5=>&["Open","Encrypt copy","|","Type signature","Sign","Image sign","My marks","|","Certificate","Verify signature","|","Redact page","Redact range"],
                6=>&[],
                _=>&["Select","Forms","Text field","Check box","Text","Sign","Type signature","Image sign","My marks","Flatten"],
            };
            if self.section!=6{
                ui.horizontal_wrapped(|ui|{
                    ui.spacing_mut().item_spacing=vec2(2.,2.);
                    for &cmd in names{
                        if cmd=="|"{ui.add(Separator::default().vertical().spacing(10.));continue}
                        let selected=match cmd{"Select"=>self.tool.is_empty(),"Continuous"=>self.continuous,"Two pages"=>self.double,"Auto scroll"=>self.auto>0.,"Fit page"=>self.zoom==0.,"Fit width"=>self.zoom<0.,_=>self.tool==cmd};
                        let title=match cmd{"Replace on page"=>"Replace","Searchable copy"=>"OCR copy","Page numbers"=>"Numbers","PowerPoint"=>"Slides","Remove layers"=>"Clear layers",_=>cmd};
                        if button(ui,cmd,title,selected,self.simple_ribbon||ctx.screen_rect().width()<1000.||ctx.screen_rect().height()<650.).clicked(){self.run(ctx,cmd)}
                    }
                });
            }
            if self.docs.get(self.active).is_some_and(|d|!d.hits.is_empty()&&d.search.is_none()){
                ui.horizontal_wrapped(|ui|{
                    ui.strong("Selected text");
                    for (cmd,label) in [("Mark highlight","Highlight"),("Mark underline","Underline"),("Mark strikeout","Strikeout")]{
                        if ui.button(label).clicked(){self.run(ctx,cmd)}
                    }
                    if ui.button("Clear selection").clicked(){self.docs[self.active].hits.clear();}
                });
            }
            if self.section==6{
                ui.horizontal_wrapped(|ui|{
                    ui.label("Server");ui.add(TextEdit::singleline(&mut self.endpoint).desired_width(278.));
                    ui.add(TextEdit::singleline(&mut self.model).hint_text("Model ID").desired_width(160.));
                    ui.add(TextEdit::singleline(&mut self.key).password(true).hint_text("Optional API key").desired_width(160.));
                    if ui.button("Save settings").clicked(){let r=self.preferences(true);self.handle(r);}
                    if self.endpoint.starts_with("http:"){ui.colored_label(ORANGE,"HTTP has no encryption.");}
                });
                ui.horizontal_wrapped(|ui|{
                    ui.add(TextEdit::singleline(&mut self.prompt).desired_width(295.).hint_text("Ask a question"));
                    if action(ui,"Send page"){self.run(ctx,"Send page")}
                    self.range_box(ui,"All pages");
                    if ui.button("Send range").clicked(){self.run(ctx,"Send range")}
                    if ui.button("Find passages").on_hover_text("Search locally for the terms in the question. Choose excerpts before sending.").clicked(){self.run(ctx,"Find passages")}
                    if ui.button("Summarize").on_hover_text("Review text from the page range or the whole document.").clicked(){self.run(ctx,"Summarize")}
                    if ui.button("Translate").clicked(){self.prompt="Translate the selected text into English.".into();}
                });
                ui.horizontal_wrapped(|ui|{
                    if ui.button("Suggest action").on_hover_text("Send the request only. Check the proposed page change before you apply it.").clicked(){self.run(ctx,"Suggest action")}
                    ui.checkbox(&mut self.share_history,"Include previous answers");
                    if ui.button("Clear chat").clicked(){self.history.clear();self.citations.clear();self.panel=false;self.response.clear();}
                    ui.weak("Send shares the selected page text and question. This can include hidden text.");
                });
            }else if self.section!=0{
                ui.horizontal_wrapped(|ui|{
                    if self.section==1{
                        let r=ui.add(TextEdit::singleline(&mut self.find).desired_width(128.).hint_text("Find text"));
                        if self.focus_find{r.request_focus();self.focus_find=false;}
                        if r.lost_focus()&&ui.input(|i|i.key_pressed(Key::Enter)){self.run(ctx,"Find next")}
                        ui.add(TextEdit::singleline(&mut self.replace).desired_width(121.).hint_text("Replace with"));
                        self.range_box(ui,"Current");
                        ui.label("Start");ui.add(DragValue::new(&mut self.start).range(0..=999999));
                    }
                    if self.section==3{
                        self.range_box(ui,"Current");
                        #[cfg(windows)]if ui.button("Print all tabs").on_hover_text("Print the open documents in tab order. The printer range counts all pages.").clicked(){self.run(ctx,"Print all tabs")}
                        for cmd in ["Turn left","Turn right","Delete range"]{if ui.button(cmd).clicked(){self.run(ctx,cmd)}}
                        ui.separator();
                        ComboBox::from_id_salt("sheet mode").selected_text(SHEETS[self.layout_mode]).show_ui(ui,|ui|{for (i,v) in SHEETS.iter().enumerate(){ui.selectable_value(&mut self.layout_mode,i,*v);}});
                        if ui.button("Make sheets").on_hover_text("Create a new tab for printing. An empty range uses all pages.").clicked(){self.run(ctx,"Make sheets")}
                        ui.weak("Split and Make sheets default to all pages.");
                    }
                    if self.section==4{
                        self.range_box(ui,"All pages");ui.label("Image quality");ui.add(Slider::new(&mut self.quality,30..=98));
                        {
                            ui.menu_button("Office options",|ui|{
                                ui.strong("Word");
                                ui.radio_value(&mut self.word_pages,false,"Editable paragraphs");
                                ui.radio_value(&mut self.word_pages,true,"Page pictures");
                                ui.separator();
                                ui.strong("Excel");
                                for (i,title) in ["One sheet","One sheet per page","Detect columns per page"].into_iter().enumerate(){ui.radio_value(&mut self.excel_mode,i,title);}
                                ui.weak("Check detected columns before use.");
                            });
                            ui.checkbox(&mut self.lossy,"Compress photos").on_hover_text("Allow JPEG compression of RGB images. Use the quality slider.");ui.separator();
                            ui.allocate_ui_with_layout(vec2(260.,24.),Layout::left_to_right(Align::Center),|ui|{
                            ui.label("All tabs");
                            ComboBox::from_id_salt("batch type").width(105.).selected_text(BATCH[self.batch_format]).show_ui(ui,|ui|{for (i,v) in BATCH.iter().enumerate(){ui.selectable_value(&mut self.batch_format,i,*v);}});
                            if ui.button("Batch ZIP").on_hover_text("Export all open tabs. Compress uses the complete files.").clicked(){self.run(ctx,"Batch ZIP")}
                            });
                        }
                        ui.weak("Flatten and Clean scan create image-only pages.");
                    }
                    if self.section==5{
                        ui.add(TextEdit::singleline(&mut self.password).desired_width(155.).password(true).hint_text("PDF password"));
                        ui.add(TextEdit::singleline(&mut self.owner).desired_width(144.).password(true).hint_text("Owner password"));
                        ui.label("Restrict");
                        for (flag,label) in self.deny.iter_mut().zip(["Print","Copy","Edit","Forms"]){ui.checkbox(flag,label);}
                        if self.tool=="Redact range"{self.range_box(ui,"All pages");ui.weak("Drag to mask this area on each selected page. All pages become images.");}
                        else{ui.weak("Use Certificate for digital signing. Drawn and typed marks are visual only.");}
                    }
                    if self.section==1||matches!(self.tool,"Text"|"Note"|"Type signature"|"Stamp"|"Text field"|"Check box"){
                        let hint=match self.tool{"Note"=>"Comment","Link"=>"URL or page number","Check box"|"Text field"=>"Unique field name",_=>"Text or {page} of {total}"};
                        if matches!(self.tool,"Paragraph"|"Reflow"){
                            ui.add(TextEdit::multiline(&mut self.label).desired_rows(2).desired_width(230.).hint_text("Enter a paragraph and drag a text box."));
                            let fonts=["Helvetica","Helvetica Bold","Times","Times Italic","Courier"];
                            ComboBox::from_id_salt("paragraph font").selected_text(fonts[self.paragraph_style]).show_ui(ui,|ui|{for (i,v) in fonts.iter().enumerate(){ui.selectable_value(&mut self.paragraph_style,i,*v);}});
                        }else{ui.add(TextEdit::singleline(&mut self.label).desired_width(200.).hint_text(hint));}
                        ui.add(DragValue::new(&mut self.font_size).range(6.0..=144.0).suffix(" pt"));
                    }
                    if matches!(self.tool,"Stamp"|"Type signature"|"Saved ink"|"Image sign"|"Sign"){
                        ui.label("Place on");
                        ui.add(TextEdit::singleline(&mut self.mark_range).desired_width(96.).hint_text("This page")).on_hover_text("Enter pages such as 1, 3-5 or all.");
                    }
                    if matches!(self.section,1|2|5|7){ui.color_edit_button_srgb(&mut self.color);}
                    if self.section==2{
                        if matches!(self.tool,"Pen"|"Box"|"Line"|"Arrow"|"Ellipse"){
                            drawing_style(ui,&mut self.style);
                            ui.add(TextEdit::singleline(&mut self.author).desired_width(130.).hint_text("Optional author"));
                        }else{ui.weak("Drag to mark an area. Select Comments to change a drawing or edit a note.");}
                    }
                });
            }
        });
    }
    fn range_box(&mut self, ui: &mut Ui, hint: &str) {
        ui.label("Pages");
        ui.add(
            TextEdit::singleline(&mut self.range)
                .desired_width(91.)
                .hint_text(hint),
        )
        .on_hover_text("Example   1, 3-5   or   all");
    }
    fn side(&mut self, ctx: &eg::Context) {
        SidePanel::left("rail")
            .resizable(false)
            .exact_width(44.)
            .frame(
                Frame::NONE
                    .inner_margin(6)
                    .fill(ctx.style().visuals.panel_fill),
            )
            .show(ctx, |ui| {
                for (i, cmd) in ["Pages", "Bookmarks", "Comments", "Forms"]
                    .into_iter()
                    .enumerate()
                {
                    if button(ui, cmd, cmd, self.sidebar == i, true).clicked() {
                        self.sidebar = if self.sidebar == i { 4 } else { i };
                    }
                }
            });
        if self.sidebar < 4 {
            let wide = self.sidebar > 0;
            let title = ["Pages", "Bookmarks", "Comments", "Forms"][self.sidebar];
            SidePanel::left(Id::new(("list", wide)))
                .resizable(true)
                .width_range(if wide { 201.0..=330. } else { 134.0..=245. })
                .default_width(if wide { 232. } else { 163. })
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(title).strong().size(15.));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if button(ui, "Hide", "Hide", false, true).clicked() {
                                self.sidebar = 4;
                            }
                        });
                    });
                    ui.separator();
                    if !wide {
                        let d = &mut self.docs[self.active];
                        let mut drop_at = None;
                        let w = ui.available_width() - 14.;
                        ScrollArea::vertical()
                            .id_salt(("thumbs", self.active))
                            .show_rows(ui, 164., d.n, |ui, rows| {
                                if d.thumbs.len() > 48 {
                                    d.thumbs.retain(|i, _| rows.contains(i));
                                }
                                for i in rows {
                                    let (r, res) = ui.allocate_exact_size(
                                        vec2(w, 164.),
                                        Sense::click_and_drag(),
                                    );
                                    if res.drag_started() {
                                        self.page_drag = Some(i);
                                    }
                                    if let Some(from) = self.page_drag {
                                        if ctx.pointer_hover_pos().is_some_and(|p| {
                                            r.contains(p) && ui.clip_rect().contains(p)
                                        }) && from != i
                                        {
                                            let y = if i < from { r.top() } else { r.bottom() };
                                            ui.painter().line_segment(
                                                [pos2(r.left(), y), pos2(r.right(), y)],
                                                Stroke::new(3., primary(ui)),
                                            );
                                            if ctx.input(|v| v.pointer.any_released()) {
                                                drop_at = Some((from, i));
                                            }
                                        }
                                    }
                                    let p = ui.painter();
                                    if !d.thumbs.contains_key(&i) {
                                        d.request_image(ctx, i, true, 170.);
                                    }
                                    if let Some(t) = d.thumbs.get(&i) {
                                        let s = t.size_vec2();
                                        let size = s * ((w - 16.) / s.x).min(128. / s.y);
                                        let page = Rect::from_center_size(
                                            r.center() - vec2(0., 11.),
                                            size,
                                        );
                                        p.rect_filled(
                                            page.translate(vec2(1., 2.)).expand(1.),
                                            2,
                                            C::from_black_alpha(14),
                                        );
                                        p.image(
                                            t.id(),
                                            page,
                                            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                                            C::WHITE,
                                        );
                                        p.rect_stroke(
                                            page.expand(2.),
                                            3,
                                            if i == d.index || res.hovered() {
                                                Stroke::new(2., primary(ui))
                                            } else {
                                                Stroke::new(1., rule(ui))
                                            },
                                            StrokeKind::Outside,
                                        );
                                    }
                                    txt(
                                        p,
                                        r.center_bottom() - vec2(0., 10.),
                                        Align2::CENTER_CENTER,
                                        &(i + 1).to_string(),
                                        13.,
                                        if i == d.index { primary(ui) } else { ink(ui) },
                                    );
                                    if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                        d.index = i;
                                        d.hits.clear();
                                        self.page_num.clear();
                                    }
                                }
                            });
                        if ctx.input(|v| !v.pointer.primary_down()) {
                            self.page_drag = None;
                        }
                        if let Some((from, to)) = drop_at {
                            let result = d.edit(|doc, _, _| tools::move_page(doc, from, to));
                            self.handle(result);
                        }
                    } else {
                        let r = self.details(ui);
                        self.handle(r);
                    }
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
                    ui.separator();
                    ScrollArea::vertical().show(ui, |ui| {
                        if !self.citations.is_empty()
                            && self
                                .docs
                                .get(self.active)
                                .zip(self.citation_source.as_ref())
                                .is_some_and(|(d, b)| Arc::ptr_eq(&d.bytes, b))
                        {
                            ui.label("Pages cited in the latest answer");
                            ui.horizontal_wrapped(|ui| {
                                for &i in &self.citations {
                                    if ui.link(format!("Page {}", i + 1)).clicked() {
                                        let d = &mut self.docs[self.active];
                                        d.index = i;
                                        d.scroll_page = None;
                                        d.hits.clear();
                                        self.page_num.clear();
                                    }
                                }
                            });
                            ui.weak("Check the source. The model can cite a wrong page.");
                            ui.separator();
                        }
                        ui.add(Label::new(&self.response).selectable(true).wrap());
                    });
                });
        } else if ctx.screen_rect().width() >= 990. {
            SidePanel::right("shortcuts")
                .resizable(false)
                .exact_width(48.)
                .frame(
                    Frame::NONE
                        .fill(ctx.style().visuals.panel_fill)
                        .inner_margin(8),
                )
                .show(ctx, |ui| {
                    for cmd in ["Ask AI", "Word", "Excel", "PowerPoint", "PNG", "Sign"] {
                        self.compact(ui, cmd);
                        ui.add_space(5.);
                    }
                });
        }
    }
    fn details(&mut self, ui: &mut Ui) -> Result<()> {
        let d = &mut self.docs[self.active];
        if self.sidebar == 1 {
            if d.marks.is_none() {
                d.marks = Some(tools::bookmarks(&lopdf::Document::load_mem(&d.bytes)?));
            }
            ui.add(
                TextEdit::singleline(&mut self.label)
                    .hint_text("Bookmark name")
                    .desired_width(ui.available_width()),
            );
            if ui.button("Add this page").clicked() {
                d.edit(|doc, i, id| {
                    tools::bookmark(doc, id, &self.label, None)?;
                    Ok(i)
                })?;
                self.label.clear();
                return Ok(());
            }
            let mut action = None;
            ui.small("Use the name above to rename a bookmark or add a child.");
            ScrollArea::vertical().show(ui, |ui| {
                for (id, s, page) in d.marks.as_ref().unwrap() {
                    ui.horizontal(|ui| {
                        ui.menu_button("…", |ui| {
                            for cmd in [
                                "Rename",
                                "Add child",
                                "Set to current page",
                                "Move up",
                                "Move down",
                                "Remove",
                            ] {
                                if ui.button(cmd).clicked() {
                                    action = Some((*id, cmd));
                                    ui.close_menu();
                                }
                            }
                        });
                        let depth = ((s.len() - s.trim_start().len()) / 2).min(5);
                        ui.add_space(depth as f32 * 8.);
                        let width = ui.available_width().max(20.);
                        if ui
                            .add_enabled(
                                page.is_some(),
                                Button::new(RichText::new(s.trim()).size(13.))
                                    .truncate()
                                    .frame(false)
                                    .min_size(vec2(width, 22.)),
                            )
                            .on_hover_text(s.trim())
                            .clicked()
                        {
                            if let Some(p) = page {
                                d.index = *p;
                                d.hits.clear();
                            }
                        }
                    });
                }
            });
            if let Some((id, cmd)) = action {
                d.edit(|doc, i, page| {
                    crate::pages::revise(doc, id, page, cmd, &self.label)?;
                    Ok(i)
                })?;
                if matches!(cmd, "Add child" | "Rename") {
                    self.label.clear();
                }
            }
        } else {
            if d.records.as_ref().is_none_or(|v| v.0 != d.index) {
                let file = lopdf::Document::load_mem(&d.bytes)?;
                let page = file.page_iter().nth(d.index).context("Missing page.")?;
                d.records = Some((d.index, tools::annotations(&file, page)));
                self.entry_id = None;
            }
            let forms = self.sidebar == 3;
            let mut request = None;
            ui.weak(format!("Page {} of {}", d.index + 1, d.n));
            ScrollArea::vertical().show(ui, |ui| {
                let mut count = 0;
                for item in &d.records.as_ref().unwrap().1 {
                    if forms
                        != matches!(
                            item.kind.as_str(),
                            "Button" | "Widget" | "Text field" | "Choice" | "Signature"
                        )
                    {
                        continue;
                    }
                    count += 1;
                    ui.push_id(item.id, |ui| {
                        let selected = self.entry_id == Some(item.id);
                        if ui
                            .selectable_label(selected, format!("{}  {}", item.kind, item.name))
                            .clicked()
                        {
                            self.entry_id = Some(item.id);
                            self.entry_value = item.value.clone();
                            if let Some((s, c)) = item.drawing {
                                self.style = s;
                                self.color = c;
                            }
                        }
                        ui.add(Label::new(&item.value).wrap());
                        if selected {
                            if item.drawing.is_some() {
                                ui.horizontal_wrapped(|ui| {
                                    ui.color_edit_button_srgb(&mut self.color);
                                    drawing_style(ui, &mut self.style);
                                });
                            } else if !forms && item.kind != "Text" {
                                ui.weak("Select Remove to delete this annotation.");
                            } else if item.options.is_empty() {
                                ui.add(
                                    TextEdit::singleline(&mut self.entry_value)
                                        .desired_width(ui.available_width())
                                        .hint_text("New value"),
                                );
                            } else {
                                ComboBox::from_id_salt("choices")
                                    .selected_text(&self.entry_value)
                                    .show_ui(ui, |ui| {
                                        for opt in &item.options {
                                            ui.selectable_value(
                                                &mut self.entry_value,
                                                opt.clone(),
                                                opt,
                                            );
                                        }
                                    });
                            }
                            ui.horizontal_wrapped(|ui| {
                                for &cmd in if forms {
                                    &["Apply"][..]
                                } else if item.drawing.is_some() {
                                    &["Update style", "Remove"][..]
                                } else if item.kind == "Text" {
                                    &["Apply", "Reply", "Remove"][..]
                                } else {
                                    &["Remove"]
                                } {
                                    if ui.button(cmd).clicked() {
                                        request = Some((item.clone(), cmd));
                                    }
                                }
                            });
                        }
                        ui.separator();
                    });
                }
                if count == 0 {
                    ui.weak(if forms {
                        "No fields on this page. Use Forms to add a field."
                    } else {
                        "No annotations on this page."
                    });
                }
            });
            if let Some((entry, cmd)) = request {
                d.edit(|doc, i, page| {
                    if cmd == "Update style" {
                        crate::drawing::change(doc, entry.id, self.style, self.color)?;
                    } else {
                        tools::amend(doc, page, &entry, cmd, &self.entry_value)?;
                    }
                    Ok(i)
                })?;
            }
        }
        Ok(())
    }
    fn status_bar(&mut self, ctx: &eg::Context, reading: bool) {
        TopBottomPanel::bottom("status")
            .frame(
                Frame::NONE
                    .fill(ctx.style().visuals.panel_fill)
                    .inner_margin(Margin::symmetric(10, 4)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.;
                    if reading {
                        self.compact(ui, "Previous");
                        let d = &mut self.docs[self.active];
                        let r = ui.add(
                            TextEdit::singleline(&mut self.page_num)
                                .desired_width(41.)
                                .hint_text((d.index + 1).to_string()),
                        );
                        if r.lost_focus() {
                            if let Ok(n) = self.page_num.parse::<usize>() {
                                d.index = n.clamp(1, d.n) - 1;
                                d.hits.clear();
                            }
                            self.page_num.clear();
                        }
                        ui.label(format!("/ {}", d.n));
                        self.compact(ui, "Next");
                        ui.separator();
                        self.compact(ui, "Zoom out");
                        let pct = (self.fit_scale * 100.).round() as usize;
                        if ui
                            .button(format!("{pct}%"))
                            .on_hover_text("Actual size")
                            .clicked()
                        {
                            self.zoom = 1.;
                        }
                        self.compact(ui, "Zoom in");
                        self.compact(ui, "Fit page");
                        self.compact(ui, "Fit width");
                        ui.separator();
                        if self.job.is_some() {
                            self.update_button(ui)
                        }
                    }
                    let status = if self.status.is_empty() {
                        "Ready"
                    } else {
                        &self.status
                    };
                    let text = if self.error { RED } else { muted(ui) };
                    ui.add(Label::new(RichText::new(status).color(text).size(13.)).truncate())
                        .on_hover_text(status);
                });
            });
    }
    pub(super) fn layout(&mut self, ctx: &eg::Context) {
        if let Some(cmd) = self.quick.take() {
            self.run(ctx, cmd);
        }
        let mut reading = !self.docs.is_empty() && !self.home_view;
        if !self.presentation {
            if reading {
                self.banner(ctx);
                reading = !self.docs.is_empty() && !self.home_view;
            }
            if reading {
                self.ribbon(ctx);
            }
            if self.docs.is_empty() {
                reading = false
            }
            self.status_bar(ctx, reading);
            if reading {
                self.side(ctx);
            }
        }
        if !reading {
            self.landing(ctx)
        } else {
            let bg = if self.presentation {
                C::BLACK
            } else if self.dark {
                C::from_rgb(19, 24, 33)
            } else {
                C::from_rgb(226, 232, 242)
            };
            CentralPanel::default()
                .frame(Frame::NONE.fill(bg))
                .show(ctx, |ui| {
                    let result =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.canvas(ui)))
                            .unwrap_or_else(|_| Err(anyhow::anyhow!("Cannot display this page.")));
                    self.handle(result);
                });
        }
        if let Some(form) = &mut self.signer {
            let mut run = false;
            let mut cancel = false;
            Modal::new(Id::new("certificate details")).show(ctx,|ui|{
                ui.set_width(480.);
                ui.heading(if form.verify{"Verify a PDF signature"}else{"Sign a PDF copy"});
                ui.add_space(6.);
                ui.label(if form.verify{"Choose the known signer’s P-256 certificate from a trusted source. KamiPDF checks one supported signature and the complete file. It cannot check the certificate chain or revocation."}else{"Use your P-256 certificate and a PKCS#8 PEM key. Keys stay on this computer. The new PDF is unencrypted. Signing adds an invisible field and uses this computer’s clock."});
                ui.separator();
                let path=|ui:&mut Ui,label:&str,ext:&str,target:&mut String|{
                    ui.label(label);
                    ui.horizontal(|ui|{
                        ui.add(TextEdit::singleline(target).desired_width(350.));
                        if cfg!(windows)&&ui.button("Browse…").clicked(){if let Some(p)=choose(ext){*target=p.to_string_lossy().to_string()}}
                    });
                };
                path(ui,"X.509 certificate","certificate",&mut form.certificate);
                if !form.verify{
                    path(ui,"Private key","certificate",&mut form.key);
                    ui.label("Key password");
                    ui.add(TextEdit::singleline(&mut *form.password).password(true).desired_width(350.).hint_text("Leave blank for an unencrypted key"));
                    path(ui,"New PDF file","pdf",&mut form.output);
                }
                ui.add_space(8.);
                ui.horizontal(|ui|{
                    let ready=!form.certificate.is_empty()&&(form.verify||!form.key.is_empty()&&!form.output.is_empty());
                    ui.add_enabled_ui(ready,|ui|run=action(ui,if form.verify{"Verify"}else{"Sign copy"}));
                    cancel=ui.button("Cancel").clicked();
                });
            });
            if cancel {
                self.signer = None;
            }
            if run {
                self.run(ctx, "Run certificate")
            }
        }
        if let Some((plan, _, section)) = &mut self.summary {
            let mut send = false;
            let mut cancel = false;
            Modal::new(Id::new("review summary")).show(ctx,|ui|{
                ui.set_width(560f32.min(ctx.screen_rect().width()-60.));
                ui.heading("Review the summary request");
                ui.label(format!("Server  {}   •   Model  {}",self.endpoint,self.model));
                ui.label(format!("{} pages with text. {} requests, including any follow-up summaries.",plan.pages.len(),plan.requests));
                if !plan.skipped.is_empty(){ui.colored_label(ORANGE,format!("{} pages without text will be skipped. Use OCR to include scans.",plan.skipped.len()));}
                ui.label("This sends all sections below and any intermediate summaries. The text can include hidden content. Chat history stays here.");
                if self.endpoint.starts_with("http:"){ui.colored_label(ORANGE,"HTTP has no encryption.");}
                ui.horizontal(|ui|{
                    if ui.add_enabled(*section>0,Button::new("Previous")).clicked(){*section-=1}
                    ui.label(format!("Section {} of {}",*section+1,plan.sections.len()));
                    if ui.add_enabled(*section+1<plan.sections.len(),Button::new("Next")).clicked(){*section+=1}
                });
                ScrollArea::vertical().max_height((ctx.screen_rect().height()-350.).clamp(70.,330.)).id_salt(("summary",*section)).show(ui,|ui|{ui.label(&plan.sections[*section]);});
                ui.separator();
                ui.horizontal(|ui|{send=action(ui,"Send all sections");cancel=ui.button("Cancel").clicked();});
            });
            if cancel {
                self.summary = None
            }
            if send {
                self.run(ctx, "Send summary")
            }
        }
        if let Some((q, items, _)) = &mut self.matches {
            let mut send = false;
            let mut cancel = false;
            Modal::new(Id::new("excerpt review")).show(ctx,|ui|{
                ui.set_width(540.);
                ui.heading("Review matching passages");
                ui.label(&*q);
                ui.label("Only checked passages and this question go to the server. The text can include hidden content. Chat history stays here.");
                ui.strong(&self.endpoint);
                ui.separator();
                ScrollArea::vertical().max_height(ctx.screen_rect().height()*0.45).show(ui,|ui|{
                    for (i,item) in items.iter_mut().enumerate(){ui.push_id(i,|ui|{
                        ui.checkbox(&mut item.include,format!("Page {}",item.page+1));
                        ui.add(Label::new(&item.text).wrap().selectable(true));
                        ui.separator();
                    });}
                });
                ui.horizontal(|ui|{
                    ui.add_enabled_ui(items.iter().any(|p|p.include),|ui|{send=action(ui,"Send selected");});
                    cancel=ui.button("Cancel").clicked();
                });
            });
            if cancel {
                self.matches = None;
                self.say("Search closed. Nothing sent.");
            }
            if send {
                self.run(ctx, "Send matches")
            }
        }
        if let Some(blocks) = &self.block_list {
            let mut choice = None;
            let mut close = false;
            Modal::new(Id::new("reflow text")).show(ctx,|ui|{
                ui.set_width(520.);
                ui.heading("Edit existing text");
                ui.label("Select a block. Edit the words in the toolbar. Drag a new box on the same page to replace the block.");
                ui.weak("Only supported fonts appear here. Use Redact for confidential data.");
                ui.separator();
                ScrollArea::vertical().max_height((ctx.screen_rect().height()*0.55).min(450.)).show(ui,|ui|{
                    for (i,b) in blocks.iter().enumerate(){
                        ui.push_id(i,|ui|{
                            if ui.add(Button::new(shorten(&b.text,175)).wrap().min_size(vec2(508.,38.))).clicked(){choice=Some(b.clone());}
                        });
                    }
                });
                if ui.button("Cancel").clicked(){close=true}
            });
            if let Some(b) = choice {
                self.label = b.text.clone();
                self.font_size = b.size.clamp(6., 144.);
                self.color = [20, 20, 20];
                self.paragraph_style = b.style;
                let d = &self.docs[self.active];
                self.reflow = Some((d.bytes.clone(), d.index, b));
                self.tool = "Reflow";
                self.section = 1;
                self.say("Change the text and drag a replacement box on the original page.");
                close = true;
            }
            if close {
                self.block_list = None
            }
        }
        if let Some(pad) = &mut self.pad {
            if let Some(use_mark) = pad.show(ctx) {
                self.mark_range.clear();
                let mark = self.pad.take().unwrap().draft;
                if use_mark {
                    self.color = mark.color;
                    self.font_size = mark.size;
                    if !mark.png.is_empty() {
                        match mark.picture() {
                            Ok(img) => self.placement = Some(img),
                            Err(e) => {
                                self.handle(Err(e));
                                return;
                            }
                        }
                        self.tool = "Image sign";
                        self.say("Drag on the page. Hold Shift to keep the image proportions.");
                    } else if mark.ink.is_empty() {
                        self.label = mark.text;
                        self.tool = if mark.stamp {
                            "Stamp"
                        } else {
                            "Type signature"
                        };
                        self.say("Click the page to place the mark.");
                    } else {
                        self.mark = mark;
                        self.tool = "Saved ink";
                        self.say("Drag a box on the page to place the mark.");
                    }
                }
            }
        }
        if self.settings {
            Modal::new(Id::new("options")).show(ctx,|ui|{
            ui.set_width(390.);ui.heading("Settings");ui.add_space(8.);
            ui.checkbox(&mut self.dark,"Dark mode");ui.checkbox(&mut self.simple_ribbon,"Use small toolbar icons without labels");
            ui.horizontal(|ui|{
                ui.label("Blank pages");
                ComboBox::from_id_salt("paper").width(96.).selected_text(PAPERS[self.paper].0).show_ui(ui,|ui|{
                    for(i,(name,_,_))in PAPERS.iter().enumerate(){ui.selectable_value(&mut self.paper,i,*name);}
                });
                ui.checkbox(&mut self.landscape,"Landscape");
            });
            if let Some(d)=self.docs.get_mut(self.active){
                if ui.checkbox(&mut d.recovery,"Keep a recovery copy for this tab").changed()&&!d.recovery{
                    if let Err(e)=d.clean_backup(){self.error=true;self.status=e.to_string();}
                }
                ui.label("This saves an unencrypted PDF in Recovery after a change and at 30-second intervals. Do not use it for confidential files.");
            }
            ui.label("OpenAI-compatible server");
            ui.add(TextEdit::singleline(&mut self.endpoint).desired_width(380.));
            ui.add(TextEdit::singleline(&mut self.model).hint_text("Model ID").desired_width(380.));
            ui.weak("The API key stays in memory. Save settings writes the theme, server and model to the app folder.");
            ui.separator();
            ui.horizontal(|ui|{ui.label(format!("KamiPDF {VERSION}"));self.update_button(ui);});
            ui.label(&self.status);ui.separator();
            ui.horizontal(|ui|{if action(ui,"Save settings"){let r=self.preferences(true);self.handle(r);if !self.error{self.settings=false}}if ui.button("Close").clicked(){self.settings=false;}});
        });
        }
        if self.share {
            Modal::new(Id::new("share")).show(ctx,|ui|{
                ui.set_width(390.);ui.heading("Share a copy");
                ui.label("Create a local email draft with this PDF attached. The attachment is unencrypted. Check the file before you send it.");
                ui.horizontal(|ui|{
                    if action(ui,"Save mail draft"){self.share=false;self.run(ctx,"Mail draft")}
                    if ui.button("Cancel").clicked(){self.share=false;}
                });
            });
        }
        if let Some(url) = self.web_target.clone() {
            Modal::new(Id::new("visit")).show(ctx, |ui| {
                ui.set_width(420.);
                ui.heading("External link");
                ui.label("Check the address before you open it in a browser.");
                ui.add(Label::new(&url).wrap().selectable(true));
                ui.horizontal(|ui| {
                    if action(ui, "Copy URL") {
                        ctx.copy_text(url.clone());
                        self.web_target = None;
                    }
                    if ui.button("Open in browser").clicked() {
                        ctx.open_url(OpenUrl::new_tab(url.clone()));
                        self.web_target = None;
                    }
                    if ui.button("Cancel").clicked() {
                        self.web_target = None;
                    }
                });
            });
        }
        if let Some((cmd, index, data)) = self.proposal.clone() {
            Modal::new(Id::new("review action")).show(ctx, |ui| {
                ui.heading("Review the action");
                ui.label(format!("{cmd} on page {}", index + 1));
                ui.horizontal(|ui| {
                    if action(ui, "Apply") {
                        self.proposal = None;
                        if self
                            .docs
                            .get(self.active)
                            .is_some_and(|d| Arc::ptr_eq(&d.bytes, &data) && d.index == index)
                        {
                            self.run(ctx, cmd)
                        } else {
                            self.say("Page changed. Action cancelled.");
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        self.proposal = None;
                        self.say("Action cancelled.");
                    }
                });
            });
        }
        if let Some(list) = self.image_menu.clone() {
            Modal::new(Id::new("images")).show(ctx, |ui| {
                ui.set_width(510.);
                ui.heading("Images on this page");
                ui.weak("Remove hides an image. The file can still contain its data.");
                if list.is_empty() {
                    ui.label("No direct image objects on this page.");
                }
                ScrollArea::vertical().max_height(290.).show(ui, |ui| {
                    for (i, name) in list.iter().enumerate() {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(name);
                            for (label, cmd) in [
                                ("Save", "Save image"),
                                ("Replace", "Replace image"),
                                ("Move", "Move image"),
                                ("Rotate", "Rotate image"),
                                ("Remove", "Remove image"),
                            ] {
                                if ui.button(label).clicked() {
                                    self.image_index = i;
                                    self.image_menu = None;
                                    self.run(ctx, cmd);
                                }
                            }
                        });
                    }
                });
                if ui.button("Close").clicked() {
                    self.image_menu = None;
                }
            });
        }
        if let Some(list) = self.attachments.clone() {
            Modal::new(Id::new("attached")).show(ctx, |ui| {
                ui.set_width(480.);
                ui.heading("Attachments");
                ui.weak("Save only files you trust. The default extension is .bin.");
                if list.is_empty() {
                    ui.label("This PDF has no attachments.");
                }
                ScrollArea::vertical().max_height(250.).show(ui, |ui| {
                    for (i, name) in list.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(shorten(name, 32));
                            for (cmd, text) in [("Save file", "Save"), ("Delete file", "Remove")] {
                                if ui.button(text).clicked() {
                                    self.attachments = None;
                                    self.attachment_index = i;
                                    self.run(ctx, cmd);
                                }
                            }
                        });
                    }
                });
                ui.horizontal(|ui| {
                    if action(ui, "Add file") {
                        self.attachments = None;
                        self.run(ctx, "Add file")
                    }
                    if ui.button("Close").clicked() {
                        self.attachments = None;
                    }
                });
            });
        }
        if self.properties {
            Modal::new(Id::new("properties")).show(ctx, |ui| {
                ui.set_width(390.);
                ui.heading("Document properties");
                for (key, v) in tools::INFO.iter().zip(&mut self.metadata) {
                    ui.label(*key);
                    ui.add(TextEdit::singleline(v).desired_width(380.));
                }
                ui.horizontal(|ui| {
                    if action(ui, "Apply") {
                        let fields = self.metadata.clone();
                        let r = self.doc().and_then(|d| {
                            d.edit(|doc, i, _| {
                                tools::set_properties(doc, &fields);
                                Ok(i)
                            })
                        });
                        self.handle(r);
                        self.properties = false
                    }
                    if ui.button("Cancel").clicked() {
                        self.properties = false
                    }
                });
            });
        }
        if let Some(path) = self.pending.clone() {
            Modal::new(Id::new("unlock")).show(ctx, |ui| {
                ui.set_width(340.);
                ui.heading(if self.pending_append.is_some() {
                    "Append protected PDF"
                } else {
                    "Open protected PDF"
                });
                ui.add(
                    Label::new(path.file_name().unwrap_or_default().to_string_lossy()).truncate(),
                );
                ui.label("Enter the password. Save as writes an unencrypted copy.");
                let field = ui.add(
                    TextEdit::singleline(&mut *self.unlock)
                        .password(true)
                        .desired_width(325.),
                );
                if self.error {
                    ui.colored_label(
                        RED,
                        "Cannot open the file. Check the password and file format.",
                    );
                }
                ui.horizontal(|ui| {
                    if action(ui, "Open")
                        || (field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                    {
                        self.finish_unlock(true)
                    }
                    if ui.button("Cancel").clicked() {
                        self.finish_unlock(false);
                    }
                });
            });
        }
    }
    fn canvas(&mut self, ui: &mut Ui) -> Result<()> {
        let d = &mut self.docs[self.active];
        let ctx = ui.ctx().clone();
        let cols = if self.double { 2 } else { 1 };
        let gap = if self.presentation { 0. } else { 15. };
        let available =
            (ui.available_size() - vec2(gap * (cols + 1) as f32, gap * 2.)).max(vec2(60., 60.));
        let first = d.index / cols * cols;
        let dims = &d.dims[first..(first + cols).min(d.n)];
        let max_w = dims.iter().map(|s| s[0]).fold(1., f32::max);
        let max_h = dims.iter().map(|s| s[1]).fold(1., f32::max);
        let width_fit = available.x / cols as f32 / max_w;
        let fit = if self.zoom < 0. {
            width_fit
        } else if self.zoom == 0. {
            width_fit.min(available.y / max_h)
        } else {
            self.zoom * 96. / 72.
        };
        self.fit_scale = fit * 72. / 96.;
        let z = ui.input(|i| i.zoom_delta());
        if (z - 1.).abs() > 0.0001 && ui.rect_contains_pointer(ui.max_rect()) {
            self.zoom = (self.fit_scale * z).clamp(0.1, 5.);
        }
        let mut rows = vec![];
        let mut y = gap;
        let mut width = available.x + gap * (cols + 1) as f32;
        let mut jump = gap;
        for start in (if self.continuous {
            0..d.n
        } else {
            first..first + 1
        })
        .step_by(cols)
        {
            let dims = &d.dims[start..(start + cols).min(d.n)];
            let unit = if self.continuous && self.zoom <= 0. {
                let horizontal =
                    available.x / cols as f32 / dims.iter().map(|s| s[0]).fold(1., f32::max);
                if self.zoom == 0. {
                    horizontal.min(available.y / dims.iter().map(|s| s[1]).fold(1., f32::max))
                } else {
                    horizontal
                }
            } else {
                fit
            };
            let w = dims.iter().map(|s| s[0] * unit).sum::<f32>() + gap * (dims.len() - 1) as f32;
            let h = dims.iter().map(|s| s[1] * unit).fold(0., f32::max);
            width = width.max(w + gap * 2.);
            if start == first {
                jump = y;
            }
            rows.push((start, y, w, h, unit));
            y += h + gap;
        }
        let total_h = y.max(ui.available_height());
        let center_y = (total_h - y) * 0.5;
        let mut scroll = ScrollArea::both()
            .id_salt(("paper", self.active, self.double, self.continuous))
            .auto_shrink([false, false])
            .drag_to_scroll(self.tool == "Hand");
        if d.scroll_page != Some(d.index) {
            if d.search.as_ref().is_some_and(|v| v.1 != d.index) {
                d.hits.clear();
            }
            let hit = d
                .hits
                .first()
                .map_or(0., |h| h[1] * d.dims[d.index][1] * fit);
            scroll = scroll
                .vertical_scroll_offset((jump - gap + (hit - available.y * 0.33).max(0.)).max(0.));
            d.scroll_page = Some(d.index);
        }
        let mut commit = None;
        let result = scroll.show_viewport(ui, |ui, view| -> Result<()> {
            let origin = ui.min_rect().min;
            ui.set_min_size(vec2(width, total_h));
            let mut visible = vec![];
            for (start, y, w, h, unit) in rows {
                let y = y + center_y;
                if y + h < view.top() || y > view.bottom() {
                    continue;
                }
                if self.continuous
                    && y <= view.center().y
                    && y + h >= view.center().y
                    && d.index / cols != start / cols
                {
                    d.index = start;
                    d.scroll_page = Some(start);
                    self.page_num.clear();
                    d.hits.clear();
                }
                let mut x = (width - w) / 2.;
                for i in start..(start + cols).min(d.n) {
                    let [pw, ph] = d.dims[i];
                    let size = vec2(pw, ph) * unit;
                    let rect = Rect::from_min_size(origin + vec2(x, y + (h - size.y) * 0.5), size);
                    x += size.x + gap;
                    visible.push(i);
                    let pixels = (size.x * ctx.pixels_per_point() * 1.25).clamp(800., 3200.);
                    let max_width = (ctx.input(|i| i.max_texture_side.min(4096)) as f32 - 2.)
                        * (pw / ph).min(1.);
                    if d.images
                        .get(&i)
                        .is_none_or(|t| t.size_vec2().x + 50. < pixels.min(max_width))
                    {
                        d.request_image(&ctx, i, false, pixels);
                    }
                    let p = ui.painter();
                    for k in 1..=4 {
                        p.rect_filled(
                            rect.translate(vec2(0., 2.)).expand(k as f32),
                            2,
                            C::from_black_alpha(6),
                        );
                    }
                    if let Some(tex) = d.images.get(&i) {
                        p.image(
                            tex.id(),
                            rect,
                            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                            C::WHITE,
                        );
                    } else {
                        p.rect_filled(rect, 0, C::WHITE);
                        txt(
                            p,
                            rect.center(),
                            Align2::CENTER_CENTER,
                            if d.failures.contains(&(i, false)) {
                                "Page unavailable"
                            } else {
                                "Loading page…"
                            },
                            14.,
                            SLATE,
                        );
                        continue;
                    }
                    let screen = |pt: [f32; 2]| rect.min + vec2(pt[0], pt[1]) * size;
                    if i == d.index {
                        for [a, b, c, e] in reader::bands(&d.hits) {
                            p.rect_filled(
                                Rect::from_two_pos(screen([a, b]), screen([c, e])),
                                0,
                                if d.search.is_some() {
                                    C::from_rgba_unmultiplied(245, 185, 40, 90)
                                } else {
                                    C::from_rgba_unmultiplied(42, 109, 251, 65)
                                },
                            );
                        }
                    }
                    let sense = if self.tool == "Hand" {
                        Sense::hover()
                    } else {
                        Sense::click_and_drag()
                    };
                    let r = ui.interact(rect, ui.id().with(("page", i)), sense);
                    let relative = |p: Pos2| -> [f32; 2] {
                        ((p - rect.min) / rect.size())
                            .clamp(Vec2::ZERO, Vec2::splat(1.))
                            .into()
                    };
                    if r.hovered() {
                        ctx.set_cursor_icon(match self.tool {
                            "" => CursorIcon::Text,
                            "Hand" => CursorIcon::Grab,
                            _ => CursorIcon::Crosshair,
                        });
                    }
                    if r.clicked() || r.drag_started() {
                        d.index = i;
                        d.scroll_page = Some(i);
                        d.hits.clear();
                        d.search = None;
                    }
                    if self.presentation && r.clicked() {
                        d.index = (d.index + 1).min(d.n - 1);
                        continue;
                    }
                    if r.clicked() && self.tool.is_empty() {
                        if let Some(pos) = r.interact_pointer_pos() {
                            let file = lopdf::Document::load_mem(&d.bytes)?;
                            let id = file.page_iter().nth(i).context("Missing page.")?;
                            match tools::hit(&file, id, relative(pos))? {
                                Some(tools::Target::Page(p)) => {
                                    d.index = p;
                                    d.scroll_page = None;
                                    self.page_num.clear();
                                }
                                Some(tools::Target::Web(s)) => self.web_target = Some(s),
                                Some(tools::Target::Item(item)) => {
                                    self.sidebar = if matches!(
                                        item.kind.as_str(),
                                        "Button" | "Widget" | "Choice" | "Text field" | "Signature"
                                    ) {
                                        3
                                    } else {
                                        2
                                    };
                                    self.entry_id = Some(item.id);
                                    if let Some((s, c)) = item.drawing {
                                        self.style = s;
                                        self.color = c;
                                    }
                                    self.entry_value = item.value;
                                    d.records = Some((i, tools::annotations(&file, id)));
                                }
                                None => {}
                            }
                        }
                    }
                    if matches!(self.tool, "Text" | "Stamp" | "Type signature") {
                        if let Some(pos) = r.hover_pos() {
                            txt(
                                &ui.painter_at(rect),
                                pos,
                                Align2::LEFT_BOTTOM,
                                &self.label,
                                (self.font_size * unit).clamp(6., 120.),
                                C::from_rgb(self.color[0], self.color[1], self.color[2]),
                            );
                        }
                        if r.clicked() {
                            if let Some(p) = r.interact_pointer_pos() {
                                self.points = vec![relative(p)];
                                commit = Some(i);
                            }
                        }
                    } else {
                        if r.drag_started() {
                            if let Some(pos) = ui.input(|i| i.pointer.press_origin()) {
                                self.points = vec![relative(pos)]
                            }
                        }
                        if r.dragged() || r.drag_stopped() {
                            if let Some(pos) = r.interact_pointer_pos() {
                                let mut xy = relative(pos);
                                if ui.input(|i| i.modifiers.shift)
                                    && matches!(self.tool, "Image" | "Image sign")
                                {
                                    if let (Some(img), Some(&[x, y])) =
                                        (self.placement.as_ref(), self.points.first())
                                    {
                                        let ratio = (img.width() as f32 / img.height() as f32)
                                            * rect.height()
                                            / rect.width();
                                        let dy = xy[1] - y;
                                        let dx = xy[0] - x;
                                        let h = dy.abs().min(dx.abs() / ratio);
                                        xy = [x + dx.signum() * h * ratio, y + dy.signum() * h];
                                    }
                                }
                                self.points.push(xy)
                            }
                            if self.points.len() > 1 {
                                let a = screen(self.points[0]);
                                let b = screen(*self.points.last().unwrap());
                                let area = Rect::from_two_pos(a, b);
                                let stroke = Stroke::new(
                                    if self.tool == "Sign" {
                                        1.8
                                    } else {
                                        self.style.width
                                    } * unit,
                                    C::from_rgb(self.color[0], self.color[1], self.color[2]),
                                );
                                let p = ui.painter_at(rect);
                                if self.style.fill && matches!(self.tool, "Box" | "Ellipse") {
                                    let [red, green, blue] = self.style.inside;
                                    let c = C::from_rgba_unmultiplied(
                                        red,
                                        green,
                                        blue,
                                        (self.style.opacity as f32 * 2.55) as u8,
                                    );
                                    if self.tool == "Box" {
                                        p.rect_filled(area, 0, c);
                                    } else {
                                        p.add(Shape::ellipse_filled(
                                            area.center(),
                                            area.size() * 0.5,
                                            c,
                                        ));
                                    }
                                }
                                match self.tool {
                                    "Saved ink" => {
                                        let color = self.mark.color;
                                        for line in self.mark.lines([
                                            area.left(),
                                            area.top(),
                                            area.right(),
                                            area.bottom(),
                                        ]) {
                                            p.add(Shape::line(
                                                line.into_iter().map(Pos2::from).collect(),
                                                Stroke::new(
                                                    1.8 * unit,
                                                    C::from_rgb(color[0], color[1], color[2]),
                                                ),
                                            ));
                                        }
                                    }
                                    "Pen" | "Sign" => {
                                        p.add(Shape::line(
                                            self.points.iter().copied().map(screen).collect(),
                                            stroke,
                                        ));
                                    }
                                    "" | "Highlight" | "Redact page" | "Redact range" => {
                                        p.rect_filled(
                                            area,
                                            0,
                                            match self.tool {
                                                "Highlight" => {
                                                    C::from_rgba_unmultiplied(255, 221, 15, 130)
                                                }
                                                "Redact page" | "Redact range" => C::BLACK,
                                                _ => C::from_rgba_unmultiplied(40, 100, 240, 65),
                                            },
                                        );
                                    }
                                    "Line" => {
                                        p.line_segment([a, b], stroke);
                                    }
                                    "Arrow" => p.arrow(a, b - a, stroke),
                                    "Ellipse" => {
                                        p.add(Shape::ellipse_stroke(
                                            area.center(),
                                            area.size() * 0.5,
                                            stroke,
                                        ));
                                    }
                                    _ => {
                                        p.rect_stroke(area, 0, stroke, StrokeKind::Inside);
                                    }
                                }
                                if r.drag_stopped() {
                                    commit = Some(i);
                                }
                            }
                        }
                    }
                }
            }
            if d.images.len() > visible.len() + 2 {
                d.images.retain(|i, _| visible.contains(i));
            }
            Ok(())
        });
        result.inner?;
        if self.auto > 0. {
            let mut state = result.state;
            let end = (result.content_size.y - result.inner_rect.height()).max(0.);
            state.offset.y += self.auto * ctx.input(|i| i.stable_dt.min(0.1));
            if state.offset.y >= end {
                self.auto = 0.;
            }
            state.store(&ctx, result.id);
            ctx.request_repaint();
        }
        if let Some(index) = commit {
            let pts = std::mem::take(&mut self.points);
            let [x, y] = pts[0];
            let [r, b] = *pts.last().unwrap();
            let area = [x.min(r), y.min(b), x.max(r), y.max(b)];
            d.index = index;
            match self.tool {
                "" => {
                    let (s, hits) = reader::TextMap::read(&d.bytes, index)?.select(area);
                    ensure!(
                        !s.trim().is_empty(),
                        "No selectable text. Use OCR for scanned pages."
                    );
                    d.hits = hits;
                    d.search = None;
                    ctx.copy_text(s);
                    self.say("Copied selected text.");
                }
                "Capture" => {
                    let img = pdf::render(&d.bytes, index, 2200.)?;
                    let [l, t, r, b] = area;
                    let w = img.width() as f32;
                    let h = img.height() as f32;
                    let (l, t, r, b) = (
                        (l * w) as u32,
                        (t * h) as u32,
                        (r * w) as u32,
                        (b * h) as u32,
                    );
                    ensure!(r > l && b > t, "Select a larger area.");
                    let cropped = image::imageops::crop_imm(&img, l, t, r - l, b - t).to_image();
                    ctx.copy_image(ColorImage::from_rgba_unmultiplied(
                        [cropped.width() as _, cropped.height() as _],
                        &cropped,
                    ));
                    self.say("Copied the selected image.");
                }
                "OCR area" => {
                    let b = d.bytes.clone();
                    self.task(&ctx, "Reading the selected area…", move || {
                        Ok(Job::Answer(pdf::ocr_area(&b, index, false, Some(area))?.0))
                    })?;
                }
                "Redact range" => {
                    let b = d.bytes.clone();
                    let pages = tools::range(
                        if self.range.trim().is_empty() {
                            "all"
                        } else {
                            &self.range
                        },
                        d.n,
                        index,
                    )?;
                    self.task(&ctx, "Creating an image-only document…", move || {
                        Ok(Job::Copy(
                            pdf::redact_document(&b, &pts, &pages, false)?,
                            "Redacted copy.pdf",
                        ))
                    })?;
                }
                "Redact page" => {
                    let out = pdf::redact_page(&d.bytes, index, &pts)?;
                    self.add("Redacted page.pdf".into(), out)?;
                    self.doc()?.dirty = true;
                    self.say("Check the new image-only page. Save it as a separate PDF.");
                }
                tool => {
                    if tool == "Reflow" {
                        ensure!(
                            self.reflow
                                .as_ref()
                                .is_some_and(
                                    |(bytes, p, _)| Arc::ptr_eq(bytes, &d.bytes) && *p == index
                                ),
                            "Select the original block again."
                        );
                    }
                    let chosen = if matches!(
                        tool,
                        "Stamp" | "Type signature" | "Saved ink" | "Image sign" | "Sign"
                    ) {
                        tools::range(&self.mark_range, d.n, index)?
                    } else {
                        vec![index]
                    };
                    if tool == "Image sign" {
                        let img = self.placement.as_ref().context("Select an image.")?;
                        ensure!(
                            img.as_bytes().len().saturating_mul(chosen.len()) <= 300_000_000,
                            "Use a smaller image or fewer pages."
                        );
                    }
                    let count = chosen.len();
                    d.edit(|doc, i, _| {
                        let ids = doc.page_iter().collect::<Vec<_>>();
                        for page in chosen {
                            let id = *ids.get(page).context("Missing page.")?;
                            match tool {
                                "Pen" | "Box" | "Ellipse" | "Line" | "Arrow" => {
                                    crate::drawing::create(
                                        doc,
                                        id,
                                        tool,
                                        &pts,
                                        self.style,
                                        self.color,
                                        &self.author,
                                    )?
                                }
                                "Saved ink" => self.mark.place(doc, id, area)?,
                                "Reflow" => {
                                    let (_, _, block) =
                                        self.reflow.as_ref().context("Select a text block.")?;
                                    crate::reflow::remove(doc, id, block)?;
                                    tools::paragraph(
                                        doc,
                                        id,
                                        &pts,
                                        &self.label,
                                        self.paragraph_style,
                                        self.font_size,
                                        self.color,
                                    )?;
                                }
                                "Paragraph" => tools::paragraph(
                                    doc,
                                    id,
                                    &pts,
                                    &self.label,
                                    self.paragraph_style,
                                    self.font_size,
                                    self.color,
                                )?,
                                "Move image" => {
                                    tools::edit_image(doc, id, self.image_index, tool, None, &pts)?;
                                }
                                "Image" | "Image sign" => {
                                    let [x, y, r, t] = tools::area(doc, id, &pts)?;
                                    let img = self.placement.clone().context("Select an image.")?;
                                    let img = match pdf::rotation(doc, id) {
                                        90 => img.rotate270(),
                                        180 => img.rotate180(),
                                        270 => img.rotate90(),
                                        _ => img,
                                    };
                                    pdf::put_image(doc, id, img, x, y, r - x, t - y)?;
                                }
                                "Check box" | "Text field" | "Link" | "Note" | "Highlight"
                                | "Strikeout" | "Underline" => {
                                    tools::annotation(doc, id, tool, &pts, &self.label, self.color)?
                                }
                                _ => pdf::mark(
                                    doc,
                                    id,
                                    tool,
                                    &pts,
                                    &self.label,
                                    self.font_size,
                                    self.color,
                                )?,
                            }
                        }
                        Ok(i)
                    })?;
                    if tool == "Reflow" {
                        self.reflow = None;
                        self.tool = "";
                    }
                    if tool == "Move image" {
                        self.tool = "";
                    }
                    if tool == "Note" {
                        self.sidebar = 2;
                    }
                    if count > 1 {
                        self.say(format!(
                            "Applied the mark to {count} pages. Check them before you save."
                        ));
                    } else {
                        self.say("Change applied. Select Save as to keep it.");
                    }
                }
            }
        }
        Ok(())
    }
}
