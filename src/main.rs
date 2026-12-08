#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod bestiary;
mod combat_log;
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

/// Dev-only CLI: `ds-tracker-rs probe <cmd> ...` fires inventory signals without the GUI.
fn run_probe_cli(args: &[String]) {
    use reader::{DarkSwordsReader, InvPanel};
    let Some(pid) = reader::find_darkswords_pid() else {
        println!("DarkSwords.exe not running");
        return;
    };
    let r = match DarkSwordsReader::attach(pid) {
        Ok(r) => r,
        Err(e) => {
            println!("attach failed: {e}");
            return;
        }
    };
    let num = |i: usize| args.get(i).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
    let bag = r.inv_panel_slots(InvPanel::Bag);
    let eq = r.inv_panel_slots(InvPanel::Equip);
    let pick = |v: &Vec<u32>, i: i32| v.get(i as usize).copied().unwrap_or(0);
    match args.first().map(String::as_str) {
        Some("list") => {
            for (i, p) in bag.iter().enumerate() {
                println!("bag[{i}] {}", r.inv_slot_debug(*p));
            }
            for (i, p) in eq.iter().enumerate() {
                println!("eq[{i}] {}", r.inv_slot_debug(*p));
            }
        }
        Some("move") => println!("{:?}", r.signal_move_bag_item(pick(&bag, num(1)), (num(2), num(3)))),
        Some("equip") => println!("{:?}", r.signal_equip_item(pick(&bag, num(1)), num(2) as usize)),
        Some("unequip") => println!("{:?}", r.signal_unequip_item(num(1) as usize)),
        Some("chat") => {
            let n = if num(1) > 0 { num(1) as usize } else { 60 };
            for line in r.chat_tail_debug(n) {
                println!("{line}");
            }
        }
        _ => println!("cmds: list | move <bag_i> <x> <y> | equip <bag_i> <slot 0..11> | unequip <slot 0..11> | chat [n]"),
    }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("probe") {
        run_probe_cli(&args[1..]);
        return Ok(());
    }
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
