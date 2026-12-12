// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod engine;
mod hotkeys;
mod icon;
mod model;
mod recorder;
mod storage;
mod ui;
mod win;

use std::sync::Arc;

use eframe::egui;

fn main() -> eframe::Result {
    // A second start only brings the running window to the front.
    let Some(instance) = win::system::Instance::acquire() else {
        return Ok(());
    };
    let icon = egui::IconData {
        rgba: icon::render(64, icon::Style::App, icon::Mark::None),
        width: 64,
        height: 64,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Universal Autoclicker")
            .with_inner_size([480.0, 680.0])
            .with_min_inner_size([ui::MIN_WIDTH, ui::MIN_HEIGHT])
            .with_icon(Arc::new(icon)),
        ..Default::default()
    };
    eframe::run_native(
        "universal-autoclicker",
        options,
        Box::new(|cc| Ok(Box::new(ui::App::new(cc, instance)))),
    )
}
