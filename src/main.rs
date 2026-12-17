#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod image_cache;
mod platforms;
mod player;
mod ui;

use eframe::egui;

fn main() -> eframe::Result<()> {
    if std::env::args().any(|arg| arg == "--login") {
        if platforms::chzzk::auth::run_login_webview().is_err() {
            std::process::exit(1);
        }
        return Ok(());
    }
    if std::env::args().any(|arg| arg == "--login-soop") {
        if platforms::soop::auth::run_login_webview().is_err() {
            std::process::exit(1);
        }
        return Ok(());
    }

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Stream Viewer")
            .with_inner_size([1320.0, 800.0])
            .with_min_inner_size([760.0, 500.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Stream Viewer",
        native_options,
        Box::new(|cc| Ok(Box::new(ui::StreamViewerApp::new(cc)))),
    )
}
