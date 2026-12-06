//! Unified Gear & Inventory tab:
//! - Wide mode (`avail >= 740px`): Left 3×7 in-game Paperdoll + Total Gear Bonuses paired
//!   side-by-side with the Right 5-per-row Inventory grid (independent scrolling, live hover
//!   cross-highlighting, and click-to-filter slots).
//! - Compact mode (`avail < 740px`): Clean Equipped | Inventory switcher for narrow overlays.

mod build;
mod cache;
mod card;
mod inventory;
mod model;
mod paperdoll;
mod tooltip;

pub(crate) use cache::InventoryCache;
pub(crate) use model::StatKind;
pub(crate) use tooltip::TooltipCache;

use eframe::egui::{self, CornerRadius, RichText, Stroke, Ui, Vec2};

use crate::app::state::{BuildArchetype, GearSubTab};
use crate::app::TrackerApp;
use crate::reader::GameSnapshot;
use crate::ui::icons;
use crate::ui::theme::*;
use crate::ui::widgets::*;

use build::detect_build;
use cache::{gear_fingerprint, EvalKey};
use model::GearSummary;
use paperdoll::GEAR_PANE_WIDTH;

/// Minimum content width for the 2-column Paperdoll + Inventory workspace.
const SPLIT_BREAKPOINT: f32 = 740.0;
/// Minimum content width for the 3-column Fullscreen workspace (Paperdoll | 5×N Inventory | Currencies & Insights).
const WIDE_3COL_BREAKPOINT: f32 = 1080.0;
/// Exact width for the 5-per-row Inventory pane (5×75px tiles + 4×10px gaps + card margins + scrollbar).
const INV_PANE_WIDTH: f32 = 458.0;
const PANE_GAP: f32 = 14.0;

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

        let gear_fp = gear_fingerprint(&summary.canonical);
        let eval_key = EvalKey {
            inv_gen: self.inventory_gen,
            gear_fp,
            player_level: snap.level,
            archetype: active_build,
        };
        self.inv_cache
            .sync_eval(&self.inventory_items, &summary.canonical, eval_key);
        self.inv_cache
            .sync_valuation(&self.inventory_items, &self.price_db, self.inventory_gen);
        let upgrade_count = self.inv_cache.upgrade_count();

        ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);

        // Fixed top header
        page_header(
            ui,
            "Inventory",
            &format!(
                "{} of 12 equipped  •  {} in inventory  •  Build: {} ({})",
                snap.gear.len(),
                self.inventory_items.len(),
                active_build.label(),
                detected.reason
            ),
            |ui| {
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

        let avail = ui.available_size();
        if avail.x >= WIDE_3COL_BREAKPOINT {
            // ── 3-Column Fullscreen Workspace: Paperdoll | 5-per-row Inventory | Currencies & Insights ──
            let left_w = GEAR_PANE_WIDTH;
            let center_w = INV_PANE_WIDTH;
            let right_w = (avail.x - left_w - center_w - PANE_GAP * 2.0).max(280.0);
            let pane_h = avail.y.max(200.0);

            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = PANE_GAP;

                // Left pane: Paperdoll + Total Gear Bonuses
                ui.allocate_ui_with_layout(
                    Vec2::new(left_w, pane_h),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("gear_left_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                self.render_gear_pane(ui, snap, &summary, active_build, gear_fp);
                            });
                    },
                );

                // Center pane: Exact 5-per-row Inventory Grid + Weight Bar
                ui.allocate_ui_with_layout(
                    Vec2::new(center_w, pane_h),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        let inner_w = (center_w - 14.0).max(200.0);
                        egui::ScrollArea::vertical()
                            .id_salt("gear_center_scroll")
                            .max_width(center_w)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_width(inner_w);
                                ui.set_max_width(inner_w);
                                ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
                                let prev_hover = self.hovered_inv_target;
                                self.render_inventory_view(
                                    ui,
                                    snap,
                                    &summary.canonical,
                                    summary.total_weight,
                                    gear_fp,
                                    false,
                                );
                                if self.hovered_inv_target != prev_hover {
                                    ui.ctx().request_repaint();
                                }
                            });
                    },
                );

                // Right pane: Currencies, Market Valuation & Bag Insights
                ui.allocate_ui_with_layout(
                    Vec2::new(right_w, pane_h),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        let inner_w = (right_w - 14.0).max(200.0);
                        egui::ScrollArea::vertical()
                            .id_salt("gear_right_sidebar_scroll")
                            .max_width(right_w)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_width(inner_w);
                                ui.set_max_width(inner_w);
                                ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
                                self.render_inventory_sidebar(ui, snap, summary.total_weight);
                            });
                    },
                );
            });
        } else if avail.x >= SPLIT_BREAKPOINT {
            // ── 2-Column Medium Workspace: Left Gear Paperdoll | Right Inventory ──
            let left_w = GEAR_PANE_WIDTH;
            let right_w = (avail.x - left_w - PANE_GAP).max(400.0);
            let pane_h = avail.y.max(200.0);

            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = PANE_GAP;

                // Left pane: Paperdoll + Total Gear Bonuses (independent scroll)
                ui.allocate_ui_with_layout(
                    Vec2::new(left_w, pane_h),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("gear_left_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                self.render_gear_pane(ui, snap, &summary, active_build, gear_fp);
                            });
                    },
                );

                // Right pane: Inventory (independent scroll)
                ui.allocate_ui_with_layout(
                    Vec2::new(right_w, pane_h),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("gear_right_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
                                let prev_hover = self.hovered_inv_target;
                                self.render_inventory_view(
                                    ui,
                                    snap,
                                    &summary.canonical,
                                    summary.total_weight,
                                    gear_fp,
                                    true,
                                );
                                if self.hovered_inv_target != prev_hover {
                                    ui.ctx().request_repaint();
                                }
                            });
                    },
                );
            });
        } else {
            // ── Compact Overlay Fallback: Equipped | Inventory Switcher ──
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

            egui::ScrollArea::vertical()
                .id_salt("gear_compact_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
                    match self.gear_subtab {
                        GearSubTab::Equipped => {
                            self.render_gear_pane(ui, snap, &summary, active_build, gear_fp)
                        }
                        GearSubTab::Inventory => self.render_inventory_view(
                            ui,
                            snap,
                            &summary.canonical,
                            summary.total_weight,
                            gear_fp,
                            true,
                        ),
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
