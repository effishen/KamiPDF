#![cfg_attr(windows, windows_subsystem = "windows")]
mod app;
mod network;
mod pdf;
#[cfg(windows)]
mod print;
fn main() -> eframe::Result<()> {
    let mut args = std::env::args_os().skip(1).peekable();
    let mut app = app::App::default();
    if args.peek().is_some_and(|s| s == "--updated-from") {
        args.next();
        if let Some(hash) = args.next() {
            std::thread::spawn(move || {
                let _ = network::cleanup(&hash.to_string_lossy());
            });
        }
    }
    for path in args {
        app.open(path.into());
    }
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1220., 830.])
            .with_min_inner_size([800., 540.])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native("KamiPDF", options, Box::new(move |_| Ok(Box::new(app))))
}
