#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod bestiary;
mod db;
mod prices;
mod reader;
mod skills_db;
mod ui;
mod web_market;
mod world_db;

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
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1100.0, 720.0])
        .with_min_inner_size([360.0, 480.0])
        .with_title("DarkSwords Live Tracker");
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "DarkSwords Live Tracker",
        options,
        Box::new(|cc| {
            ui::theme::apply(&cc.egui_ctx);
            Ok(Box::new(app::TrackerApp::new()))
        }),
    )
}
