#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod canvas;
mod check;
mod dict;
mod inspector;
mod mcp;
mod mld;
mod model;
mod reverse;
mod scene;
mod skin;
mod sql;
mod theme;
mod tuto;

use eframe::egui;

fn main() -> eframe::Result<()> {
    if std::env::args().any(|a| a == "--mcp") {
        mcp::serve();
        return Ok(());
    }
    let file = std::env::args().nth(1).map(std::path::PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1300.0, 820.0])
            .with_min_inner_size([800.0, 500.0])
            .with_title("Rmerise")
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default()),
        ..Default::default()
    };
    eframe::run_native("Rmerise", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, file)))))
}
