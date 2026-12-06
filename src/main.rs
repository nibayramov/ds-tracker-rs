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

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([360.0, 480.0])
            .with_title("DarkSwords Live Tracker"),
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
