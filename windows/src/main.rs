#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod image_cache;
mod platforms;
mod player;
mod ui;
mod updater;

use eframe::egui;

fn load_app_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/icon.png");
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn main() -> eframe::Result<()> {
    if std::env::args().any(|arg| arg == "--login") {
        if platforms::chzzk::auth::run_login_webview().is_err() {
            std::process::exit(1);
        }
        return Ok(());
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Stream Viewer")
        .with_inner_size([1320.0, 800.0])
        .with_min_inner_size([760.0, 500.0]);
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Stream Viewer",
        native_options,
        Box::new(|cc| Ok(Box::new(ui::StreamViewerApp::new(cc)))),
    )
}
