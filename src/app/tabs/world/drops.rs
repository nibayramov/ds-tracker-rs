//! Loot Table sub-view:
//! - Viewport-culled visual drop rows: every item leads with its real 34×34 bevel-cropped sprite
//!   (with artifact/enchant rarity sheen), paired with a 22×28 mini portrait of the dropping mob.
//! - Right-side Item Loot Dossier Inspector with 68×68 hero sprite, stats/craft recipes,
//!   market intelligence card, and "Dropped By" list of all mob sources with portraits & travel chips.

use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Layout, Margin, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};

use crate::app::state::{DropFilter, DropSort, UiAction};
use crate::app::TrackerApp;
use crate::bestiary::MobTemperament;
use crate::ui::theme::*;
use crate::ui::widgets::*;

use super::cache::{DropSource, UnifiedDrop};
use super::visuals::{
    draw_drop_sprite, draw_mob_portrait, format_level_range, level_difficulty_color,
    world_empty_state,
};
use super::{LiveWorldCtx, WorldNavAction, INSPECTOR_WIDTH, PANE_GAP};

const DROP_ROW_H: f32 = 52.0;

impl TrackerApp {
    pub(super) fn render_drops_view(
        &mut self,
        ui: &mut Ui,
        live: &LiveWorldCtx,
        q: &str,
        wide: bool,
        nav: &mut Vec<WorldNavAction>,
    ) {
        let mut indices: Vec<usize> = self
            .world_cache
            .drops
            .iter()
            .enumerate()
            .filter(|(_, d)| {
                match self.world_drop_filter {
                    DropFilter::All => {}
                    DropFilter::Live => {
                        if d.count == 0 {
                            return false;
                        }
                    }
                    DropFilter::Official => {
                        if d.source != DropSource::Official {
                            return false;
                        }
                    }
                    DropFilter::Craft => {
                        if d.craft_use.is_empty() {
                            return false;
                        }
                    }
                    DropFilter::Priced => {
                        if d.display_price().is_none() {
                            return false;
                        }
                    }
                }
                if !q.is_empty() {
                    let matched = d.item_name.to_lowercase().contains(q)
                        || d.mob_name.to_lowercase().contains(q)
                        || d.region.to_lowercase().contains(q)
                        || d.craft_use.to_lowercase().contains(q)
                        || d.stats_summary.to_lowercase().contains(q);
                    if !matched {
                        return false;
                    }
                }
                true
            })
            .map(|(i, _)| i)
            .collect();

        let sort = self.drop_sort;
        let asc = self.drop_sort_asc;
        indices.sort_by(|&ai, &bi| {
            let a = &self.world_cache.drops[ai];
            let b = &self.world_cache.drops[bi];
            let ord = match sort {
                DropSort::Item => a.item_name.to_lowercase().cmp(&b.item_name.to_lowercase()),
                DropSort::Mob => a.mob_name.to_lowercase().cmp(&b.mob_name.to_lowercase()),
                DropSort::Region => a.region.to_lowercase().cmp(&b.region.to_lowercase()),
                DropSort::Count => a
                    .count
                    .cmp(&b.count)
                    .then_with(|| a.item_name.to_lowercase().cmp(&b.item_name.to_lowercase())),
                DropSort::Price => a
                    .sort_price()
                    .cmp(&b.sort_price())
                    .then_with(|| a.item_name.to_lowercase().cmp(&b.item_name.to_lowercase())),
            };
            if asc { ord } else { ord.reverse() }
        });

        if wide {
            let valid = self
                .world_selected_drop
                .as_ref()
                .map(|(iid, iname)| {
                    indices.iter().any(|&i| {
                        let d = &self.world_cache.drops[i];
                        (*iid > 0 && d.item_id == *iid) || d.item_name == *iname
                    })
                })
                .unwrap_or(false);
            if !valid {
                self.world_selected_drop = indices.first().map(|&i| {
                    let d = &self.world_cache.drops[i];
                    (d.item_id, d.item_name.clone())
                });
            }
        }

        if wide {
            let total_w = ui.available_width();
            let master_w = (total_w - INSPECTOR_WIDTH - PANE_GAP).max(320.0);
            let avail_h = ui.available_height().max(260.0);

            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = PANE_GAP;
                ui.allocate_ui_with_layout(
                    Vec2::new(master_w, avail_h),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_max_width(master_w);
                        ui.set_max_height(avail_h);
                        self.render_drops_master_list(ui, &indices, false, nav);
                    },
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(INSPECTOR_WIDTH, avail_h),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_max_width(INSPECTOR_WIDTH);
                        ui.set_max_height(avail_h);
                        self.render_drop_inspector(ui, live, false, nav);
                    },
                );
            });
        } else if self.world_compact_detail && self.world_selected_drop.is_some() {
            self.render_drop_inspector(ui, live, true, nav);
        } else {
            self.render_drops_master_list(ui, &indices, true, nav);
        }
    }

    fn render_drops_master_list(
        &mut self,
        ui: &mut Ui,
        indices: &[usize],
        compact_mode: bool,
        nav: &mut Vec<WorldNavAction>,
    ) {
        let avail_h = ui.available_height().max(220.0);
        let scroll_h = (avail_h - 30.0).max(160.0);
        card_frame().show(ui, |ui| {
            let pane_w = ui.available_width().max(200.0);
            ui.set_min_width(pane_w);
            ui.set_max_width(pane_w);
            ui.set_min_height(scroll_h);
            ui.set_max_height(scroll_h);

            if indices.is_empty() {
                let has_filter =
                    !self.world_search.is_empty() || self.world_drop_filter != DropFilter::All;
                if world_empty_state(
                    ui,
                    "No drops match your filter",
                    "Loot items after killing monsters or sync the official bestiary to populate drops.",
                    if has_filter { Some("Reset filters") } else { None },
                ) {
                    self.world_search.clear();
                    self.world_drop_filter = DropFilter::All;
                }
                return;
            }

            egui::ScrollArea::vertical()
                .id_salt("world_drops_master_scroll")
                .max_height(scroll_h)
                .auto_shrink([false, false])
                .show_rows(ui, DROP_ROW_H + 5.0, indices.len(), |ui, row_range| {
                    ui.spacing_mut().item_spacing.y = 5.0;
                    for pos in row_range {
                        let didx = indices[pos];
                        self.render_drop_row(ui, didx, compact_mode, nav);
                    }
                });
        });
    }

    fn render_drop_row(
        &mut self,
        ui: &mut Ui,
        didx: usize,
        compact_mode: bool,
        nav: &mut Vec<WorldNavAction>,
    ) {
        let d = self.world_cache.drops[didx].clone();
        let selected = self
            .world_selected_drop
            .as_ref()
            .map(|(iid, iname)| (*iid > 0 && d.item_id == *iid) || d.item_name == *iname)
            .unwrap_or(false);

        let w = (ui.available_width() - 8.0).max(240.0);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, DROP_ROW_H), Sense::click());

        let fill = if selected {
            SURFACE_SEL
        } else if resp.hovered() {
            SURFACE_HI
        } else {
            Color32::from_rgb(0x13, 0x16, 0x1E)
        };
        let stroke = if selected {
            mix(BORDER, GOLD, 0.72)
        } else {
            BORDER
        };
        ui.painter().rect_filled(rect, CornerRadius::same(7), fill);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(if selected { 1.4_f32 } else { 1.0_f32 }, stroke),
            StrokeKind::Inside,
        );

        // Left: Real 36×36 item sprite
        let sr = Rect::from_min_size(
            Pos2::new(rect.left() + 8.0, rect.center().y - 18.0),
            Vec2::splat(36.0),
        );
        let itex = self.item_icons.get_or_request(d.item_id);
        draw_drop_sprite(
            ui,
            sr,
            itex,
            &d.item_name,
            d.is_artifact,
            d.is_enchanted,
            d.count,
        );

        let inner = Rect::from_min_max(
            Pos2::new(sr.right() + 10.0, rect.top() + 6.0),
            Pos2::new(rect.right() - 10.0, rect.bottom() - 6.0),
        );

        let mut mob_clicked = false;
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
            ui.horizontal_centered(|ui| {
                // Item name + subtitle (craft use / stats)
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let name_col = if selected {
                        GOLD
                    } else if d.is_artifact {
                        GREEN
                    } else if d.is_enchanted {
                        BLUE
                    } else {
                        TEXT
                    };
                    label_trunc(ui, RichText::new(&d.item_name).size(13.0).strong().color(name_col));

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        // Mini mob portrait + name
                        let (mpr, mpresp) =
                            ui.allocate_exact_size(Vec2::new(16.0, 20.0), Sense::click());
                        let mtex = self.mob_avatars.get_or_request(&d.mob_name, d.mob_avatar_id);
                        draw_mob_portrait(
                            ui,
                            mpr,
                            mtex,
                            &d.mob_name,
                            MobTemperament::Passive,
                            false,
                            false,
                        );
                        let mresp = ui
                            .add(
                                egui::Label::new(small(&d.mob_name, AMBER))
                                    .truncate()
                                    .sense(Sense::click()),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("Open mob in Bestiary");
                        if mpresp.clicked() || mresp.clicked() {
                            mob_clicked = true;
                        }
                        if !d.region.is_empty() && w > 380.0 {
                            label_trunc(ui, small(&d.region, TEXT_FAINT));
                        }
                    });
                });

                // Right: Price + Source badge
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some((price, is_market)) = d.display_price() {
                        label_nowrap(
                            ui,
                            mono(gold(price), if is_market { GOLD } else { TEXT_DIM }).size(11.5),
                        );
                    }
                    let src_col = match d.source {
                        DropSource::Live => GREEN,
                        DropSource::Official => BLUE,
                        DropSource::Codex => VIOLET,
                    };
                    let src_lbl = if d.count > 0 {
                        format!("x{}", d.count)
                    } else {
                        d.source.label().into()
                    };
                    pill(ui, src_lbl, src_col);
                });
            });
        });

        if mob_clicked {
            nav.push(WorldNavAction::OpenMob(d.mob_key));
        } else if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.world_selected_drop = Some((d.item_id, d.item_name));
            if compact_mode {
                self.world_compact_detail = true;
            }
        }
    }

    fn render_drop_inspector(
        &mut self,
        ui: &mut Ui,
        live: &LiveWorldCtx,
        compact_mode: bool,
        nav: &mut Vec<WorldNavAction>,
    ) {
        let avail_h = ui.available_height().max(220.0);

        // Resolve all matching drop entries for the selected item
        let sources: Vec<UnifiedDrop> = if let Some((iid, ref iname)) = self.world_selected_drop {
            if iid > 0 {
                self.world_cache
                    .drops_by_item
                    .get(&iid)
                    .map(|idxs| {
                        idxs.iter()
                            .map(|&i| self.world_cache.drops[i].clone())
                            .collect()
                    })
                    .unwrap_or_default()
            } else {
                self.world_cache
                    .drops
                    .iter()
                    .filter(|d| d.item_name == *iname)
                    .cloned()
                    .collect()
            }
        } else {
            Vec::new()
        };

        card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height((avail_h - 28.0).max(180.0));

            if compact_mode {
                ui.horizontal(|ui| {
                    if ghost_button(ui, "Back to Loot Table", TEXT_DIM).clicked() {
                        self.world_compact_detail = false;
                    }
                });
                ui.add_space(6.0);
            }

            let Some(primary) = sources.first() else {
                world_empty_state(
                    ui,
                    "Select a drop item",
                    "Click any item to inspect its sprite, market value, and every monster that drops it.",
                    None,
                );
                return;
            };

            egui::ScrollArea::vertical()
                .id_salt("world_drop_inspector_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);

                    // ── Hero Item Sprite & Identity ──────────────────────────
                    ui.horizontal_top(|ui| {
                        let (sr, _) = ui.allocate_exact_size(Vec2::splat(68.0), Sense::hover());
                        let itex = self.item_icons.get_or_request(primary.item_id);
                        draw_drop_sprite(
                            ui,
                            sr,
                            itex,
                            &primary.item_name,
                            primary.is_artifact,
                            primary.is_enchanted,
                            0,
                        );

                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            let title_col = if primary.is_artifact {
                                GREEN
                            } else if primary.is_enchanted {
                                BLUE
                            } else {
                                TEXT
                            };
                            ui.label(
                                RichText::new(&primary.item_name)
                                    .size(16.5)
                                    .strong()
                                    .color(title_col),
                            );

                            let total_looted: u32 = sources.iter().map(|s| s.count).sum();
                            ui.horizontal_wrapped(|ui| {
                                if total_looted > 0 {
                                    pill(ui, format!("Looted x{total_looted}"), GREEN);
                                }
                                if primary.is_artifact {
                                    pill(ui, "Artifact", GREEN);
                                } else if primary.is_enchanted {
                                    pill(ui, "Enchanted", BLUE);
                                }
                                if primary.item_id > 0 {
                                    label_nowrap(
                                        ui,
                                        mono(format!("ID #{}", primary.item_id), TEXT_FAINT)
                                            .size(10.5),
                                    );
                                }
                            });

                            if !primary.stats_summary.is_empty() {
                                ui.label(small(&primary.stats_summary, TEXT_DIM));
                            }
                            if !primary.craft_use.is_empty() {
                                ui.label(small(
                                    format!("Crafts: {}", primary.craft_use),
                                    VIOLET,
                                ));
                            }
                        });
                    });

                    // ── Market Intelligence Box ──────────────────────────────
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(0x13, 0x16, 0x1E))
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            section_title(ui, "Market Intelligence");
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 16.0;
                                if let Some(sell) = primary.market_sell.filter(|&v| v > 0) {
                                    stat_tile(ui, "Lowest Sell", gold(sell), SELL);
                                }
                                if let Some(buy) = primary.market_buy.filter(|&v| v > 0) {
                                    stat_tile(ui, "Best Buy", gold(buy), BUY);
                                }
                                if primary.npc_price > 0 {
                                    stat_tile(ui, "NPC Base", gold(primary.npc_price), TEXT_DIM);
                                }
                                if primary.market_sell.is_none()
                                    && primary.market_buy.is_none()
                                    && primary.npc_price == 0
                                {
                                    label_nowrap(
                                        ui,
                                        small("No local price recorded yet", TEXT_FAINT),
                                    );
                                }
                            });
                            ui.add_space(6.0);
                            if primary_button(ui, "Search Live Market", true).clicked() {
                                self.pending
                                    .push(UiAction::WebSearch(primary.item_name.clone()));
                            }
                        });

                    ui.separator();

                    // ── Dropped By (All Mob Sources with Real Portraits) ─────
                    section_title(ui, &format!("Dropped By ({})", sources.len()));
                    for src in &sources {
                        let row_w = (ui.available_width() - 4.0).max(200.0);
                        let (rr, rresp) =
                            ui.allocate_exact_size(Vec2::new(row_w, 50.0), Sense::click());
                        let fill = if rresp.hovered() {
                            SURFACE_HI
                        } else {
                            Color32::from_rgb(0x13, 0x16, 0x1E)
                        };
                        ui.painter().rect_filled(rr, CornerRadius::same(7), fill);
                        ui.painter().rect_stroke(
                            rr,
                            CornerRadius::same(7),
                            Stroke::new(1.0_f32, if rresp.hovered() { BORDER_HI } else { BORDER }),
                            StrokeKind::Inside,
                        );

                        let pr = Rect::from_min_size(
                            Pos2::new(rr.left() + 7.0, rr.center().y - 18.0),
                            Vec2::new(28.0, 36.0),
                        );
                        let mtex = self
                            .mob_avatars
                            .get_or_request(&src.mob_name, src.mob_avatar_id);
                        draw_mob_portrait(
                            ui,
                            pr,
                            mtex,
                            &src.mob_name,
                            MobTemperament::Passive,
                            live.room_mob_keys.contains(&src.mob_key),
                            false,
                        );

                        let inner = Rect::from_min_max(
                            Pos2::new(pr.right() + 8.0, rr.top() + 5.0),
                            Pos2::new(rr.right() - 8.0, rr.bottom() - 5.0),
                        );
                        let mut travel_clicked = None;
                        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
                            ui.horizontal_centered(|ui| {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    ui.horizontal(|ui| {
                                        label_trunc(
                                            ui,
                                            RichText::new(&src.mob_name)
                                                .size(12.5)
                                                .strong()
                                                .color(AMBER),
                                        );
                                        if let Some(lvl) =
                                            format_level_range(src.mob_level, src.mob_level)
                                        {
                                            label_nowrap(
                                                ui,
                                                mono(
                                                    lvl,
                                                    level_difficulty_color(
                                                        src.mob_level,
                                                        live.player_level,
                                                    ),
                                                )
                                                .size(10.5),
                                            );
                                        }
                                    });
                                    label_trunc(ui, small(&src.region, TEXT_DIM));
                                });

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if src.best_tile_id > 0 {
                                        if loc_chip(ui, src.best_tile_id)
                                            .on_hover_ui(|ui| { ui.label(format!(
                                                "Go to #{} ({})",
                                                src.best_tile_id, src.best_tile_name
                                            )); })
                                            .clicked()
                                        {
                                            travel_clicked = Some((
                                                src.best_tile_id,
                                                format!("{} ({})", src.mob_name, src.region),
                                            ));
                                        }
                                    }
                                    if src.count > 0 {
                                        pill(ui, format!("x{}", src.count), GREEN);
                                    }
                                });
                            });
                        });

                        if let Some((tid, lbl)) = travel_clicked {
                            self.pending.push(UiAction::MoveTo(tid, lbl));
                        } else if rresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            nav.push(WorldNavAction::OpenMob(src.mob_key.clone()));
                        }
                    }
                });
        });
    }
}
