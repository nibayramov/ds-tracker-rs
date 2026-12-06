//! DarkSwords-style rich item inspection tooltip shown when hovering the item sprite or title.

use eframe::egui::{Align, Layout, RichText, Ui};

use crate::reader::GearItem;
use crate::ui::icons;
use crate::ui::theme::*;
use crate::ui::widgets::*;

use super::model::{collect_stat_entries, parse_imbues};

pub(super) fn render_item_tooltip(ui: &mut Ui, item: &GearItem, display_name: &str, dur_pct: f32) {
    ui.set_min_width(240.0);
    ui.set_max_width(290.0);

    // Centered header (matching in-game tooltip)
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(
            RichText::new(display_name)
                .size(15.0)
                .strong()
                .color(if item.is_artifact { GREEN } else { TEXT }),
        );
        let mut sub = String::new();
        if item.item_level > 0 {
            sub.push_str(&format!("[{}]", item.item_level));
        }
        if !item.enchants.is_empty() {
            if !sub.is_empty() {
                sub.push(' ');
            }
            sub.push_str(&item.enchants);
        }
        if item.is_artifact {
            if !sub.is_empty() {
                sub.push(' ');
            }
            sub.push_str("[*]");
        }
        if !sub.is_empty() {
            ui.label(small(sub, TEXT_DIM));
        }
        ui.label(small(&item.slot, TEXT_FAINT));
    });

    // Imbues section with 5-star visual rating + tier value
    let imbues = parse_imbues(&item.enchants);
    if !imbues.is_empty() {
        ui.separator();
        ui.spacing_mut().item_spacing.y = 3.0;
        for (name, tier) in &imbues {
            let tier_num: i32 = tier.trim_start_matches('+').parse().unwrap_or(0);
            let stars = ((tier_num + 15) / 16).clamp(1, 5) as usize;
            ui.horizontal(|ui| {
                label_nowrap(ui, small(*name, TEXT));
                ui.add_space(6.0);
                for s in 0..5 {
                    let col = if s < stars { GOLD } else { TEXT_FAINT };
                    label_nowrap(ui, RichText::new(icons::STAR).size(11.0).color(col));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    label_nowrap(ui, mono(*tier, GOLD).size(11.5));
                });
            });
        }
    }

    // Stat rows (left key, right value)
    let entries = collect_stat_entries(&item.stats);
    if !entries.is_empty() || item.item_level > 0 {
        ui.separator();
        ui.spacing_mut().item_spacing.y = 2.0;
        for entry in &entries {
            let col = entry.kind.color();
            ui.horizontal(|ui| {
                label_nowrap(ui, small(entry.kind.tooltip_label(), TEXT_DIM));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    label_nowrap(ui, mono(entry.value_text(), col).size(12.0).strong());
                });
            });
        }
        if item.item_level > 0 {
            ui.horizontal(|ui| {
                label_nowrap(ui, small("Min level:", TEXT_DIM));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    label_nowrap(ui, mono(item.item_level.to_string(), AMBER).size(12.0));
                });
            });
        }
    }

    // Footer: Weight (left) & Durability (right)
    ui.separator();
    ui.horizontal(|ui| {
        label_nowrap(ui, small(format!("Weight: {}", item.weight), TEXT_DIM));
        if item.max_durability > 0 {
            let dc = durability_color(dur_pct);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                label_nowrap(
                    ui,
                    mono(
                        format!(
                            "Durability: {}/{}",
                            format_num(item.durability.max(0) as u64),
                            format_num(item.max_durability.max(0) as u64)
                        ),
                        dc,
                    )
                    .size(11.0),
                );
            });
        }
    });
}
