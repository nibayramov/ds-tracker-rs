//! Gear tab: summary stat strip, aggregated stat pills, and a responsive grid of
//! all 12 canonical equipment slots (plus any extra slots).

mod card;
mod model;
mod tooltip;

use eframe::egui::{self, Ui, Vec2};

use crate::app::TrackerApp;
use crate::reader::{GameSnapshot, GearItem};
use crate::ui::icons;
use crate::ui::theme::*;
use crate::ui::widgets::*;

use card::{modifier_pill, render_empty_slot, render_gear_card};
use model::{collect_stat_entries, GearSummary, CANONICAL_SLOTS};

impl TrackerApp {
    /// Fast-path texture lookup: checks already-uploaded GPU texture first (zero clone),
    /// then borrows in-memory game bytes if present, then falls back to async disk/web load.
    fn resolve_item_texture(
        &mut self,
        ctx: &egui::Context,
        item_id: i32,
    ) -> Option<egui::TextureId> {
        if let Some(tid) = self.item_icons.get_ready(item_id) {
            return Some(tid);
        }
        if let Some(ref r) = self.reader {
            if let Some(Some(tid)) = r.with_cached_item_image(item_id, |bytes| {
                self.item_icons.register_bytes(ctx, item_id, bytes)
            }) {
                return Some(tid);
            }
        }
        self.item_icons.get_or_request(item_id)
    }

    pub(crate) fn render_gear_tab(&mut self, ui: &mut Ui, snap: &GameSnapshot) {
        let summary = GearSummary::from_gear(&snap.gear);
        let total_entries = collect_stat_entries(&summary.totals);

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);

                page_header(
                    ui,
                    "Equipped Gear",
                    &format!(
                        "{} of 12 slots filled  •  click {} on any item to check live market prices",
                        snap.gear.len(),
                        icons::GLOBE
                    ),
                    |_| {},
                );

                // 1. Summary Strip
                let (dur_val, dur_col) = match summary.lowest_durability {
                    Some((slot, pct)) => (format!("{pct:.0}% ({slot})"), durability_color(pct)),
                    None => ("—".into(), TEXT_FAINT),
                };

                stat_strip(
                    ui,
                    &[
                        ("Slots", format!("{} / 12", snap.gear.len()), TEXT),
                        ("Weight", summary.total_weight.to_string(), TEXT_DIM),
                        ("Enchanted", summary.enchanted_count.to_string(), BLUE),
                        ("Lowest Dur", dur_val, dur_col),
                    ],
                );

                // 2. Aggregated Stat Pills
                if !total_entries.is_empty() {
                    card_titled(ui, "Total Gear Bonuses", |_| {}, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                            for entry in &total_entries {
                                modifier_pill(ui, *entry);
                            }
                        });
                    });
                }

                // 3. Responsive Equipment Grid (12 canonical slots + any extra)
                let avail = ui.available_width();
                let cols = if avail >= 980.0 {
                    3
                } else if avail >= 580.0 {
                    2
                } else {
                    1
                };

                let mut slots: Vec<(&str, Option<&GearItem>)> =
                    Vec::with_capacity(CANONICAL_SLOTS.len() + summary.extras.len());
                for (idx, def) in CANONICAL_SLOTS.iter().enumerate() {
                    slots.push((def.name, summary.canonical[idx]));
                }
                for extra in &summary.extras {
                    slots.push((extra.slot.as_str(), Some(*extra)));
                }

                for chunk in slots.chunks(cols) {
                    ui.columns(cols, |columns| {
                        for (c_idx, (slot_name, item_opt)) in chunk.iter().enumerate() {
                            if let Some(item) = item_opt {
                                let tex = self
                                    .resolve_item_texture(columns[c_idx].ctx(), item.item_id);
                                render_gear_card(
                                    &mut columns[c_idx],
                                    item,
                                    tex,
                                    &mut self.pending,
                                );
                            } else {
                                render_empty_slot(&mut columns[c_idx], slot_name);
                            }
                        }
                    });
                }
            });
    }
}
