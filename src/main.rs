#![cfg_attr(windows, windows_subsystem = "windows")]

#[macro_use]
mod i18n;
mod app;
mod archive;
mod diff;
mod drives;
mod icons;
mod ops;
mod platform;
mod pane;
mod search;
mod theme;
mod update;
mod util;

use eframe::egui;

fn main() -> eframe::Result<()> {
    // administratorski pomoćni režim (Windows UAC): izvrši posao i izađi
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 4 && args[1] == "--elevated-job" {
        std::process::exit(ops::run_elevated_job(std::path::Path::new(&args[2]), std::path::Path::new(&args[3])));
    }
    // ostatak stare verzije posle ažuriranja na Windows-u
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(exe.with_extension("old.exe"));
    }
    let icon = egui::IconData {
        rgba: include_bytes!("../assets/icon256.rgba").to_vec(),
        width: 256,
        height: 256,
    };
    let transparent = app::startup_transparency() > 0;
    let mut opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_transparent(transparent)
            .with_title("Dvopanel")
            .with_app_id("dvopanel")
            .with_icon(icon)
            .with_decorations(false)
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([760.0, 440.0]),
        ..Default::default()
    };
    // KWin zamućenje radi preko X11 svojstva; na Wayland sesiji prozor ide kroz XWayland
    #[cfg(target_os = "linux")]
    if transparent && std::env::var_os("WAYLAND_DISPLAY").is_some() && std::env::var_os("DVOPANEL_WAYLAND").is_none() {
        opts.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::x11::EventLoopBuilderExtX11;
            b.with_x11();
        }));
    }
    eframe::run_native("Dvopanel", opts, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
