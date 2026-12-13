#![cfg_attr(windows, windows_subsystem = "windows")]
mod app;
mod certificate;
mod convert;
mod design;
mod drawing;
#[cfg(windows)]
mod native;
mod network;
mod office;
mod pages;
mod passages;
mod pdf;
#[cfg(windows)]
mod print;
mod reader;
mod reflow;
mod slides;
mod tools;
fn main() {
    if let Err(error) = run() {
        let message =
            format!("KamiPDF could not open the window. Check the graphics driver.\n\n{error}");
        eprintln!("{message}");
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
            let message: Vec<u16> = message.encode_utf16().chain([0]).collect();
            let title: Vec<u16> = "KamiPDF startup error".encode_utf16().chain([0]).collect();
            MessageBoxW(
                std::ptr::null_mut(),
                message.as_ptr(),
                title.as_ptr(),
                MB_ICONERROR,
            );
        }
        std::process::exit(1)
    }
}
fn run() -> eframe::Result<()> {
    let mut args = std::env::args_os().skip(1).peekable();
    let mut app = app::App::default();
    let mut previous = None;
    if args.peek().is_some_and(|s| s == "--updated-from") {
        args.next();
        previous = args.next();
    }
    for path in args {
        app.open(path.into());
    }
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_icon(design::app_icon())
            .with_inner_size([1220., 830.])
            .with_min_inner_size([800., 540.])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    #[cfg(windows)]
    let options = {
        let mut o = options;
        if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut o.wgpu_options.wgpu_setup {
            setup.instance_descriptor.backends = wgpu::Backends::DX12;
        }
        o
    };
    eframe::run_native(
        "KamiPDF",
        options,
        Box::new(move |_| {
            // Keep the previous executable if Windows fails to create the new window.
            if let Some(hash) = previous {
                std::thread::spawn(move || {
                    let _ = network::cleanup(&hash.to_string_lossy());
                });
            }
            Ok(Box::new(app))
        }),
    )
}
