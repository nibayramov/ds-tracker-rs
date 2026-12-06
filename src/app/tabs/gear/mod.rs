//! Gear tab: auto-detected build banner, Equipped Gear / Inventory sub-tabs,
//! summary stat strip, aggregated stat pills, and responsive grids.

mod build;
mod cache;
mod card;
mod inventory;
mod model;
mod tooltip;

pub(crate) use cache::InventoryCache;

use eframe::egui::{self, CornerRadius, RichText, Stroke, Ui, Vec2};

use crate::app::state::{BuildArchetype, GearSubTab};
use crate::app::TrackerApp;
use crate::reader::{GameSnapshot, GearItem};
use crate::ui::icons;
use crate::ui::theme::*;
use crate::ui::widgets::*;

use build::detect_build;
use cache::{gear_fingerprint, EvalKey};
use card::{modifier_pill, render_empty_slot, render_gear_card};
use model::{collect_stat_entries, GearSummary, CANONICAL_SLOTS};

impl TrackerApp {
    /// Fast-path texture lookup: checks already-uploaded GPU texture first (zero clone),
    /// then borrows in-memory game bytes if present, then falls back to async disk/web load.
    pub(super) fn resolve_item_texture(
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
        let detected = detect_build(snap);
        let active_build = self.build_override.unwrap_or(detected.archetype);

        let eval_key = EvalKey {
            inv_gen: self.inventory_gen,
            gear_fp: gear_fingerprint(&summary.canonical),
            player_level: snap.level,
            archetype: active_build,
        };
        self.inv_cache
            .sync_eval(&self.inventory_items, &summary.canonical, eval_key);
        let upgrade_count = self.inv_cache.upgrade_count();

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);

                page_header(
                    ui,
                    "Gear & Inventory",
                    &format!(
                        "{} of 12 equipped  •  {} in inventory  •  Build: {} ({})",
                        snap.gear.len(),
                        self.inventory_items.len(),
                        active_build.label(),
                        detected.reason
                    ),
                    |ui| {
                        // Build profile selector (Auto or manual override)
                        let sel_label = match self.build_override {
                            None => format!("Auto: {}", detected.archetype.label()),
                            Some(b) => b.label().to_string(),
                        };
                        egui::ComboBox::from_id_salt("gear_build_selector")
                            .selected_text(RichText::new(sel_label).size(12.0).color(GOLD))
                            .width(155.0)
                            .show_ui(ui, |ui| {
                                let auto_lbl = format!("Auto ({})", detected.archetype.label());
                                ui.selectable_value(&mut self.build_override, None, auto_lbl);
                                for arch in BuildArchetype::ALL {
                                    ui.selectable_value(
                                        &mut self.build_override,
                                        Some(arch),
                                        arch.label(),
                                    );
                                }
                            });
                    },
                );

                // Sub-tab switcher: Equipped | Inventory (with live upgrade badge)
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let eq_active = self.gear_subtab == GearSubTab::Equipped;
                    if subtab_btn(
                        ui,
                        &format!("{} Equipped ({})", icons::SHIELD, snap.gear.len()),
                        eq_active,
                        GOLD,
                    ) {
                        self.gear_subtab = GearSubTab::Equipped;
                    }

                    let inv_active = self.gear_subtab == GearSubTab::Inventory;
                    let inv_label = if upgrade_count > 0 {
                        format!(
                            "{} Inventory ({})  {} {}",
                            icons::BACKPACK,
                            self.inventory_items.len(),
                            icons::ARROW_FAT_UP,
                            upgrade_count
                        )
                    } else {
                        format!(
                            "{} Inventory ({})",
                            icons::BACKPACK,
                            self.inventory_items.len()
                        )
                    };
                    let inv_accent = if upgrade_count > 0 { GREEN } else { GOLD };
                    if subtab_btn(ui, &inv_label, inv_active, inv_accent) {
                        self.gear_subtab = GearSubTab::Inventory;
                    }
                });

                match self.gear_subtab {
                    GearSubTab::Equipped => self.render_equipped_view(ui, snap, &summary),
                    GearSubTab::Inventory => {
                        self.render_inventory_view(ui, &summary.canonical, snap.level)
                    }
                }
            });
    }

    fn render_equipped_view(
        &mut self,
        ui: &mut Ui,
        snap: &GameSnapshot,
        summary: &GearSummary<'_>,
    ) {
        let total_entries = collect_stat_entries(&summary.totals);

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
                        let tex = self.resolve_item_texture(columns[c_idx].ctx(), item.item_id);
                        render_gear_card(&mut columns[c_idx], item, tex, &mut self.pending);
                    } else {
                        render_empty_slot(&mut columns[c_idx], slot_name);
                    }
                }
            });
        }
    }
}

fn subtab_btn(ui: &mut Ui, label: &str, active: bool, accent: egui::Color32) -> bool {
    let col = if active { accent } else { TEXT_DIM };
    let fill = if active { tint(accent, 0.14) } else { SURFACE };
    let stroke = Stroke::new(1.0_f32, if active { tint(accent, 0.48) } else { BORDER });
    ui.add(
        egui::Button::new(RichText::new(label).size(12.5).strong().color(col))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(7)),
    )
    .clicked()
}
