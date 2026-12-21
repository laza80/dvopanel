#[macro_use]
mod i18n;
mod app;
mod archive;
mod diff;
mod drives;
mod icons;
mod ops;
mod pane;
mod search;
mod theme;
mod update;
mod util;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let icon = egui::IconData {
        rgba: include_bytes!("../assets/icon256.rgba").to_vec(),
        width: 256,
        height: 256,
    };
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Dvopanel")
            .with_app_id("dvopanel")
            .with_icon(icon)
            .with_decorations(false)
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([760.0, 440.0]),
        ..Default::default()
    };
    eframe::run_native("Dvopanel", opts, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
