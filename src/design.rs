use eframe::egui::{self as eg, Color32 as C, *};
pub const BLUE: C = C::from_rgb(46, 91, 221);
pub const INK: C = C::from_rgb(31, 45, 72);
pub const SLATE: C = C::from_rgb(93, 110, 137);
pub const TEAL: C = C::from_rgb(4, 139, 126);
pub const RED: C = C::from_rgb(207, 66, 81);
pub const ORANGE: C = C::from_rgb(211, 98, 36);
pub const VIOLET: C = C::from_rgb(126, 76, 207);
pub const LIGHT: C = C::from_rgb(237, 243, 255);
pub const RULE: C = C::from_rgb(218, 225, 237);
pub fn theme(ctx: &eg::Context, dark: bool) {
    let mut v = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    if !dark {
        v.panel_fill = C::WHITE;
        v.window_fill = C::WHITE;
        v.widgets.noninteractive.fg_stroke.color = INK;
        v.widgets.noninteractive.bg_stroke.color = RULE;
        v.widgets.inactive.weak_bg_fill = C::from_rgb(244, 247, 252);
        v.widgets.inactive.fg_stroke.color = INK;
        v.widgets.inactive.bg_stroke = Stroke::new(1., RULE);
        v.widgets.hovered.weak_bg_fill = LIGHT;
        v.widgets.hovered.fg_stroke.color = BLUE;
        v.widgets.hovered.bg_stroke = Stroke::new(1., BLUE);
        v.widgets.active.weak_bg_fill = LIGHT;
        v.faint_bg_color = C::from_rgb(246, 248, 253);
        v.extreme_bg_color = C::WHITE;
    } else {
        v.widgets.noninteractive.fg_stroke.color = C::from_rgb(220, 230, 250);
        v.widgets.inactive.fg_stroke.color = C::from_rgb(218, 226, 240);
        v.panel_fill = C::from_rgb(30, 37, 51);
        v.window_fill = v.panel_fill;
        v.extreme_bg_color = C::from_rgb(16, 23, 36);
        v.widgets.inactive.weak_bg_fill = C::from_rgb(47, 58, 78);
        v.widgets.inactive.bg_stroke = Stroke::new(1., C::from_rgb(69, 85, 112));
        v.widgets.hovered.weak_bg_fill = C::from_rgb(52, 72, 108);
        v.widgets.hovered.bg_stroke = Stroke::new(1., C::from_rgb(135, 173, 255));
    }
    v.selection.bg_fill = BLUE;
    v.selection.stroke = Stroke::new(1., C::WHITE);
    v.window_corner_radius = CornerRadius::same(12);
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = vec2(7., 6.);
        s.spacing.button_padding = vec2(10., 6.);
        s.spacing.interact_size.y = 27.;
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(14.));
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(14.));
        s.text_styles
            .insert(TextStyle::Heading, FontId::proportional(21.));
    });
}
pub fn ink(ui: &Ui) -> C {
    if ui.visuals().dark_mode {
        C::from_rgb(231, 238, 251)
    } else {
        INK
    }
}
pub fn muted(ui: &Ui) -> C {
    if ui.visuals().dark_mode {
        C::from_rgb(163, 179, 202)
    } else {
        SLATE
    }
}
pub fn tint(ui: &Ui) -> C {
    if ui.visuals().dark_mode {
        C::from_rgb(48, 66, 99)
    } else {
        LIGHT
    }
}
pub fn primary(ui: &Ui) -> C {
    if ui.visuals().dark_mode {
        C::from_rgb(139, 180, 255)
    } else {
        BLUE
    }
}
pub fn rule(ui: &Ui) -> C {
    if ui.visuals().dark_mode {
        C::from_rgb(59, 70, 89)
    } else {
        RULE
    }
}
pub fn txt(p: &Painter, pos: Pos2, align: Align2, s: &str, size: f32, c: C) {
    p.text(pos, align, s, FontId::proportional(size), c);
}
pub fn icon(p: &Painter, center: Pos2, size: f32, name: &str, c: C) {
    let k = size / 24.;
    let xy = |x: f32, y: f32| center + vec2(x - 12., y - 12.) * k;
    let stroke = Stroke::new((1.65 * k).max(1.2), c);
    let path = |coords: &[(i32, i32)]| {
        p.add(Shape::line(
            coords.iter().map(|&(x, y)| xy(x as _, y as _)).collect(),
            stroke,
        ));
    };
    let rect = |x, y, a, b| {
        p.rect_stroke(
            Rect::from_min_max(xy(x, y), xy(a, b)),
            2,
            stroke,
            StrokeKind::Middle,
        );
    };
    let dot = |x, y, r| {
        p.circle_filled(xy(x, y), r * k, c);
    };
    let circle = |x, y, r| {
        p.circle_stroke(xy(x, y), r * k, stroke);
    };
    let page = || {
        path(&[
            (5, 22),
            (5, 2),
            (14, 2),
            (20, 8),
            (20, 22),
            (5, 22),
            (5, 18),
        ]);
        path(&[(14, 2), (14, 8), (20, 8)]);
    };
    let plus = |x, y| {
        p.line_segment([xy(x - 3., y), xy(x + 3., y)], stroke);
        p.line_segment([xy(x, y - 3.), xy(x, y + 3.)], stroke);
    };
    match name {
        "KamiPDF" => {
            let poly = |pts: &[(i32, i32)], col| {
                p.add(Shape::convex_polygon(
                    pts.iter().map(|&(x, y)| xy(x as _, y as _)).collect(),
                    col,
                    Stroke::NONE,
                ));
            };
            poly(
                &[(1, 5), (15, 2), (20, 20), (5, 24)],
                C::from_rgb(67, 200, 210),
            );
            poly(&[(5, 1), (16, 1), (22, 7), (22, 21), (5, 21)], c);
            poly(&[(16, 1), (16, 7), (22, 7)], C::from_rgb(156, 188, 255));
            let a = Stroke::new(2. * k, C::WHITE);
            for (x, y) in [(9., 17.), (15., 7.), (16., 17.)] {
                p.line_segment([xy(9., if x == 9. { 6. } else { 12. }), xy(x, y)], a);
            }
        }
        "Share" => {
            path(&[(7, 11), (16, 6)]);
            path(&[(7, 13), (16, 18)]);
            circle(5., 12., 2.8);
            circle(18., 5., 2.8);
            circle(18., 19., 2.8);
        }
        "Read aloud" => {
            path(&[(3, 9), (7, 9), (12, 4), (12, 20), (7, 15), (3, 15), (3, 9)]);
            path(&[(16, 9), (17, 12), (16, 15)]);
            path(&[(19, 5), (22, 12), (19, 19)]);
        }
        "From scanner" => {
            rect(2., 12., 22., 20.);
            path(&[(3, 9), (19, 3)]);
            path(&[(6, 16), (16, 16)]);
            dot(19., 16., 1.);
        }
        "Paragraph" => {
            path(&[(19, 4), (8, 4), (5, 6), (5, 11), (8, 13), (12, 13)]);
            path(&[(12, 4), (12, 21)]);
            path(&[(17, 4), (17, 21)]);
        }
        "Attachments" => {
            path(&[
                (16, 7),
                (9, 14),
                (9, 16),
                (11, 16),
                (19, 8),
                (19, 4),
                (17, 2),
                (14, 2),
                (3, 13),
                (3, 18),
                (7, 22),
                (12, 22),
                (21, 13),
            ]);
        }
        "Hand" => {
            path(&[
                (6, 13),
                (6, 6),
                (8, 5),
                (10, 6),
                (10, 3),
                (12, 2),
                (14, 3),
                (14, 5),
                (16, 4),
                (18, 5),
                (18, 8),
                (20, 7),
                (21, 8),
                (21, 16),
                (17, 22),
                (10, 22),
                (2, 13),
                (3, 11),
                (6, 13),
            ]);
            path(&[(10, 6), (10, 12)]);
            path(&[(14, 5), (14, 12)]);
            path(&[(18, 8), (18, 13)]);
        }
        "Two pages" => {
            rect(2., 4., 10., 20.);
            rect(14., 4., 22., 20.);
        }
        "Auto scroll" => {
            path(&[(12, 3), (12, 21)]);
            path(&[(6, 9), (12, 3), (18, 9)]);
            path(&[(6, 15), (12, 21), (18, 15)]);
        }
        "Stamp" => {
            path(&[
                (3, 17),
                (3, 14),
                (10, 12),
                (8, 6),
                (10, 3),
                (14, 3),
                (16, 6),
                (14, 12),
                (21, 14),
                (21, 17),
                (3, 17),
            ]);
            path(&[(4, 21), (20, 21)]);
        }
        "Open" | "Append" | "Merge" => {
            path(&[(2, 20), (2, 5), (9, 5), (11, 8), (20, 8), (20, 11)]);
            path(&[(2, 20), (5, 11), (23, 11), (20, 20), (2, 20), (3, 17)]);
            if name != "Open" {
                plus(15., 15.5)
            }
        }
        "New" | "Insert blank" | "Add" => {
            page();
            plus(12.5, 14.5)
        }
        "Save as" | "Save settings" => {
            path(&[
                (3, 21),
                (3, 3),
                (17, 3),
                (21, 7),
                (21, 21),
                (3, 21),
                (3, 17),
            ]);
            rect(7., 13., 17., 21.);
            path(&[(7, 3), (7, 9), (16, 9), (16, 3)]);
        }
        "Print" => {
            rect(2., 8., 22., 17.);
            rect(6., 2., 18., 8.);
            p.rect_filled(Rect::from_min_max(xy(6., 13.), xy(18., 22.)), 0, C::WHITE);
            rect(6., 13., 18., 22.);
            dot(18., 11., 1.)
        }
        "Close" | "Remove" | "Hide" => {
            path(&[(6, 6), (18, 18)]);
            path(&[(18, 6), (6, 18)])
        }
        "Find" | "Find next" => {
            circle(10., 10., 6.8);
            path(&[(15, 15), (21, 21)])
        }
        "Next" | "Later" => path(&[(9, 5), (16, 12), (9, 19)]),
        "Previous" | "Earlier" => path(&[(15, 5), (8, 12), (15, 19)]),
        "Zoom in" | "Zoom out" => {
            circle(12., 12., 9.);
            path(&[(8, 12), (16, 12)]);
            if name == "Zoom in" {
                path(&[(12, 8), (12, 16)])
            }
        }
        "Redo" | "Rotate right" | "Turn right" => {
            path(&[(4, 17), (5, 11), (10, 7), (20, 7), (16, 3)]);
            path(&[(20, 7), (16, 12)]);
            if name != "Redo" {
                path(&[(4, 17), (9, 21), (15, 21), (20, 17)])
            }
        }
        "Undo" | "Rotate left" | "Turn left" => {
            path(&[(20, 17), (19, 11), (14, 7), (4, 7), (8, 3)]);
            path(&[(4, 7), (8, 12)]);
            if name != "Undo" {
                path(&[(20, 17), (15, 21), (9, 21), (4, 17)])
            }
        }
        "Fit width" | "Compress" => {
            path(&[(2, 4), (2, 20)]);
            path(&[(22, 4), (22, 20)]);
            path(&[(5, 12), (19, 12)]);
            path(&[(9, 8), (5, 12), (9, 16)]);
            path(&[(15, 8), (19, 12), (15, 16)])
        }
        "Continuous" | "Pages" | "Duplicate" | "Merge all" => {
            rect(7., 2., 21., 17.);
            path(&[(3, 6), (3, 21), (17, 21)])
        }
        "Bookmarks" => path(&[
            (5, 21),
            (5, 3),
            (19, 3),
            (19, 21),
            (12, 16),
            (5, 21),
            (5, 17),
        ]),
        "Comments" | "Note" | "Reply" => {
            path(&[
                (3, 4),
                (21, 4),
                (21, 17),
                (11, 17),
                (6, 22),
                (6, 17),
                (3, 17),
                (3, 4),
                (5, 4),
            ]);
            for x in [8., 12., 16.] {
                dot(x, 10., 1.)
            }
        }
        "AI" | "Ask AI" | "Clean scan" => {
            path(&[
                (10, 3),
                (13, 10),
                (20, 13),
                (13, 16),
                (10, 23),
                (7, 16),
                (1, 13),
                (7, 10),
                (10, 3),
            ]);
            plus(19., 5.)
        }
        "PNG" | "JPEG" | "Image" | "Image to PDF" | "Image sign" => {
            rect(2., 4., 22., 20.);
            circle(8., 9., 2.);
            path(&[(2, 18), (8, 13), (11, 16), (16, 10), (22, 17)])
        }
        "Pen" | "Highlight" | "Edit" => {
            path(&[
                (3, 21),
                (5, 15),
                (17, 3),
                (21, 7),
                (9, 19),
                (3, 21),
                (4, 18),
            ]);
            path(&[(5, 15), (9, 19)]);
            if name == "Highlight" {
                path(&[(11, 21), (22, 21)])
            }
        }
        "Certificate" => {
            rect(2., 3., 21., 17.);
            path(&[(5, 7), (16, 7)]);
            path(&[(5, 11), (10, 11)]);
            circle(16., 14., 3.5);
            path(&[(14, 17), (13, 22), (16, 20), (19, 22), (18, 17)]);
        }
        "Verify signature" => {
            path(&[
                (12, 2),
                (21, 6),
                (20, 14),
                (17, 19),
                (12, 22),
                (7, 19),
                (4, 14),
                (3, 6),
                (12, 2),
            ]);
            path(&[(7, 11), (11, 15), (17, 9)]);
        }
        "Redact page" | "Redact range" => {
            if name == "Redact range" {
                rect(2., 2., 16., 17.);
            }
            p.rect_filled(
                Rect::from_min_max(xy(6., 5.), xy(22., 22.)),
                2,
                p.ctx().style().visuals.panel_fill,
            );
            rect(6., 5., 22., 22.);
            path(&[(9, 9), (19, 9)]);
            path(&[(9, 18), (17, 18)]);
            p.rect_filled(Rect::from_min_max(xy(8., 11.), xy(20., 16.)), 1, c);
        }
        "Edit text" => {
            path(&[(2, 7), (2, 3), (15, 3), (15, 7)]);
            path(&[(8, 3), (8, 18)]);
            path(&[(4, 18), (9, 18)]);
            path(&[(11, 21), (12, 16), (20, 8), (23, 11), (15, 20), (11, 21)]);
        }
        "Text field" => {
            rect(2., 5., 22., 19.);
            path(&[(6, 2), (10, 2), (10, 22), (6, 22)]);
            path(&[(10, 2), (14, 2)]);
            path(&[(10, 22), (14, 22)]);
        }
        "Slide show" => {
            rect(2., 3., 22., 17.);
            path(&[(12, 17), (12, 21)]);
            path(&[(7, 21), (17, 21)]);
            p.add(Shape::convex_polygon(
                vec![xy(10., 6.), xy(16., 10.), xy(10., 14.)],
                c,
                Stroke::NONE,
            ));
        }
        "Header" | "Footer" => {
            page();
            let y = if name == "Header" { 6 } else { 18 };
            path(&[(8, y), (if y == 6 { 13 } else { 17 }, y)]);
            path(&[(8, 11), (17, 11)]);
            path(&[(8, 14), (14, 14)]);
        }
        "Replace on page" => {
            path(&[(2, 8), (6, 8), (6, 5), (21, 5), (18, 2)]);
            path(&[(22, 16), (18, 16), (18, 20), (3, 20), (6, 23)]);
            txt(p, xy(6., 13.), Align2::CENTER_CENTER, "A", 11. * k, c);
            txt(p, xy(18., 11.), Align2::CENTER_CENTER, "B", 11. * k, c);
        }
        "Remove layers" | "Flatten" => {
            path(&[(2, 8), (12, 3), (22, 8), (12, 13), (2, 8)]);
            path(&[(2, 13), (12, 18), (22, 13)]);
            if name == "Flatten" {
                path(&[(2, 18), (12, 23), (22, 18)]);
            } else {
                path(&[(15, 16), (21, 22)]);
                path(&[(21, 16), (15, 22)]);
            }
        }
        "Extract" => {
            rect(3., 8., 16., 22.);
            path(&[(8, 15), (21, 2), (13, 2)]);
            path(&[(21, 2), (21, 10)]);
        }
        "My marks" => {
            rect(3., 3., 21., 21.);
            path(&[(3, 8), (21, 8)]);
            path(&[(7, 15), (10, 18), (17, 11)]);
        }
        "Edit images" => {
            rect(2., 3., 20., 18.);
            circle(8., 8., 2.);
            path(&[(3, 17), (9, 12), (12, 15)]);
            path(&[(12, 21), (13, 17), (20, 10), (23, 13), (16, 20), (12, 21)]);
        }
        "OCR range" | "Searchable copy" => {
            page();
            circle(12., 13., 4.);
            path(&[(15, 16), (21, 22)]);
            if name == "OCR range" {
                path(&[(2, 5), (2, 22)])
            }
        }
        "Sign" | "Type signature" | "Fill & sign" => {
            path(&[
                (2, 17),
                (6, 12),
                (10, 4),
                (7, 3),
                (4, 8),
                (4, 17),
                (9, 14),
                (12, 10),
                (11, 16),
                (16, 12),
                (18, 15),
                (22, 14),
            ]);
            path(&[(2, 21), (22, 21)])
        }
        "Text" => {
            path(&[(4, 8), (4, 4), (20, 4), (20, 8)]);
            path(&[(12, 4), (12, 20)]);
            path(&[(8, 20), (16, 20)])
        }
        "Underline" | "Strikeout" => {
            path(&[(6, 4), (6, 14), (9, 17), (15, 17), (18, 14), (18, 4)]);
            let y = if name == "Underline" { 21 } else { 11 };
            path(&[(3, y), (21, y)])
        }
        "Line" | "Arrow" => {
            path(&[(4, 20), (20, 4)]);
            if name == "Arrow" {
                path(&[(12, 4), (20, 4), (20, 12)])
            } else {
                dot(4., 20., 2.);
                dot(20., 4., 2.)
            }
        }
        "Ellipse" => circle(12., 12., 9.),
        "Box" | "Check box" | "Forms" => {
            rect(3., 3., 21., 21.);
            if name != "Box" {
                path(&[(7, 12), (11, 16), (17, 8)])
            }
        }
        "Delete" | "Delete range" => {
            path(&[(5, 6), (7, 21), (17, 21), (19, 6)]);
            path(&[(3, 6), (21, 6)]);
            path(&[(9, 6), (9, 3), (15, 3), (15, 6)]);
            path(&[(10, 10), (10, 17)]);
            path(&[(14, 10), (14, 17)])
        }
        "Crop" => {
            path(&[(6, 2), (6, 18), (22, 18)]);
            path(&[(2, 6), (18, 6), (18, 22)])
        }
        "Encrypt copy" | "Password" => {
            rect(4., 10., 20., 22.);
            path(&[(7, 10), (7, 6), (9, 3), (15, 3), (17, 6), (17, 10)]);
            dot(12., 16., 2.)
        }
        "Select" => path(&[
            (4, 3),
            (20, 13),
            (13, 14),
            (17, 21),
            (14, 22),
            (10, 15),
            (5, 20),
            (4, 3),
        ]),
        "Settings" => {
            for (y, x) in [(5, 8), (12, 16), (19, 10)] {
                path(&[(3, y), (21, y)]);
                dot(x as f32, y as f32, 2.6)
            }
        }
        "Link" => {
            path(&[(10, 8), (15, 3), (19, 3), (22, 6), (22, 9), (16, 15)]);
            path(&[(8, 10), (2, 16), (2, 19), (5, 22), (9, 22), (14, 17)]);
            path(&[(8, 16), (16, 8)])
        }
        "Split" => {
            circle(6., 6., 3.);
            circle(6., 18., 3.);
            path(&[(8, 8), (21, 19)]);
            path(&[(8, 16), (21, 5)])
        }
        "Full screen" | "Capture" | "OCR" | "OCR area" | "Fit page" => {
            for (x, y, h, v) in [
                (3, 3, 1, 1),
                (21, 3, -1, 1),
                (3, 21, 1, -1),
                (21, 21, -1, -1),
            ] {
                path(&[(x + h * 5, y), (x, y), (x, y + v * 5)])
            }
            if name == "OCR" || name == "OCR area" {
                txt(p, center, Align2::CENTER_CENTER, "A", 12. * k, c)
            } else if name == "Fit page" {
                rect(8., 6., 16., 18.)
            } else if name == "Capture" {
                circle(12., 12., 4.)
            }
        }
        "Word" | "Excel" | "PowerPoint" | "RTF" | "HTML" | "XML" | "Text file" | "Page numbers"
        | "Watermark" | "Properties" => {
            page();
            let t = match name {
                "Word" => "W",
                "Excel" => "X",
                "PowerPoint" => "P",
                "RTF" => "R",
                "HTML" => "<>",
                "XML" => "X",
                "Text file" => "T",
                "Page numbers" => "#",
                "Watermark" => "A",
                _ => "i",
            };
            txt(p, xy(12.5, 14.), Align2::CENTER_CENTER, t, 11. * k, c)
        }
        _ => {
            page();
            path(&[(9, 12), (16, 12)]);
            path(&[(9, 16), (14, 16)])
        }
    }
}
pub fn button(ui: &mut Ui, name: &str, label: &str, active: bool, compact: bool) -> Response {
    let w = if compact {
        30.
    } else {
        (ui.painter()
            .layout_no_wrap(label.into(), FontId::proportional(12.5), C::WHITE)
            .size()
            .x
            + 15.)
            .max(55.)
    };
    let (r, res) = ui.allocate_exact_size(vec2(w, if compact { 29. } else { 59. }), Sense::click());
    res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, res.enabled(), name));
    let hover = res.hovered() || res.has_focus();
    if active || hover {
        ui.painter().rect_filled(r, 5, tint(ui));
    }
    let color = if !res.enabled() {
        muted(ui).gamma_multiply(0.5)
    } else if active || hover {
        primary(ui)
    } else {
        match name {
            "Delete" | "Delete range" | "Redact page" | "Redact range" => {
                if ui.visuals().dark_mode {
                    C::from_rgb(255, 132, 143)
                } else {
                    RED
                }
            }
            "AI" | "OCR" | "Ask AI" | "PowerPoint" => {
                if ui.visuals().dark_mode {
                    C::from_rgb(192, 161, 255)
                } else {
                    VIOLET
                }
            }
            "Excel" | "Image" | "Check box" | "Verify signature" => {
                if ui.visuals().dark_mode {
                    C::from_rgb(92, 216, 184)
                } else {
                    TEAL
                }
            }
            "Highlight" | "Note" | "PNG" | "JPEG" => {
                if ui.visuals().dark_mode {
                    C::from_rgb(248, 177, 106)
                } else {
                    ORANGE
                }
            }
            "Word" | "Open" | "New" | "Save as" | "Text" | "Pen" | "Sign" => primary(ui),
            _ => ink(ui),
        }
    };
    if compact && matches!(name, "PNG" | "JPEG") {
        txt(
            ui.painter(),
            r.center(),
            Align2::CENTER_CENTER,
            if name == "PNG" { "PNG" } else { "JPG" },
            11.5,
            color,
        );
    } else {
        icon(
            ui.painter(),
            r.center() - vec2(0., if compact { 0. } else { 9. }),
            if compact { 18. } else { 23. },
            name,
            color,
        );
    }
    if !compact {
        txt(
            ui.painter(),
            r.center() + vec2(0., 15.),
            Align2::CENTER_CENTER,
            label,
            12.5,
            if active { primary(ui) } else { ink(ui) },
        );
    }
    res.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(name)
}

pub fn app_icon() -> IconData {
    let mut rgba = Vec::with_capacity(64 * 64 * 4);
    for j in 0..64 {
        for i in 0..64 {
            let mut sum = [0u32; 4];
            for b in 0..4 {
                for a in 0..4 {
                    let x = (i * 4 + a) as f32 * 24. / 256.;
                    let y = (j * 4 + b) as f32 * 24. / 256.;
                    let mut color = [0, 0, 0, 0];
                    if x >= 1. + (y - 5.) / 5.
                        && y >= 5. - (x - 1.) / 5.
                        && x <= 17.
                        && y < 24. - (x - 5.) / 5.
                    {
                        color = [67, 200, 210, 255];
                    }
                    if (5.0..22.).contains(&x) && (1.0..21.).contains(&y) && x - y <= 15. {
                        color = if x > 16. && y < 7. {
                            [166, 192, 254, 255]
                        } else {
                            [46, 91, 221, 255]
                        };
                        if ((8.0..10.).contains(&x) && (6.0..18.).contains(&y))
                            || ((9.0..17.).contains(&x)
                                && ((y - 12.).abs() - (x - 9.) * 0.8).abs() < 1.3)
                        {
                            color = [255; 4]
                        }
                    }
                    for k in 0..4 {
                        sum[k] += color[k]
                    }
                }
            }
            let alpha = sum[3].max(1);
            rgba.extend_from_slice(&[
                (sum[0] * 255 / alpha) as u8,
                (sum[1] * 255 / alpha) as u8,
                (sum[2] * 255 / alpha) as u8,
                (sum[3] / 16) as u8,
            ]);
        }
    }
    IconData {
        rgba,
        width: 64,
        height: 64,
    }
}
