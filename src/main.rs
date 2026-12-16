#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod chzzk;
mod player;
mod ui;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("CHZZK Native Viewer")
            .with_inner_size([1280.0, 760.0])
            .with_min_inner_size([720.0, 460.0]),
        ..Default::default()
    };

    eframe::run_native(
        "CHZZK Native Viewer",
        native_options,
        Box::new(|cc| Ok(Box::new(ui::ChzzkViewerApp::new(cc)))),
    )
}
