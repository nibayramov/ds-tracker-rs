//! Territories & Interactive Atlas sub-view:
//! - Left Master list of Territory cards with live-painted `(x, y)` minimap thumbnails
//!   and overlapping resident mob portrait clusters.
//! - Right Territory Atlas Inspector with interactive `(x, y)` coordinate map (click any tile
//!   to travel, hover any resident mob to highlight its spawn tiles!), resident mobs with real
//!   portraits, and notable zone loot sprite strip.

use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Layout, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};

use crate::app::state::{LocSort, UiAction};
use crate::app::TrackerApp;
use crate::ui::theme::*;
use crate::ui::widgets::*;

use std::collections::BTreeSet;

use super::cache::UnifiedTerritory;
use super::visuals::{
    draw_drop_sprite, draw_mob_portrait, draw_territory_level_bar, draw_territory_map,
    format_level_range, level_difficulty_color, world_empty_state, TileMarker,
};
use super::{LiveWorldCtx, WorldNavAction, INSPECTOR_WIDTH, PANE_GAP};

const TERRITORY_ROW_H: f32 = 74.0;

impl TrackerApp {
    pub(super) fn render_territories_view(
        &mut self,
        ui: &mut Ui,
        live: &LiveWorldCtx,
        q: &str,
        wide: bool,
        nav: &mut Vec<WorldNavAction>,
    ) {
        let mut indices: Vec<usize> = self
            .world_cache
            .territories
            .iter()
            .enumerate()
            .filter(|(_, grp)| {
                if q.is_empty() {
                    return true;
                }
                grp.name.to_lowercase().contains(q)
                    || grp.kingdom.to_lowercase().contains(q)
                    || grp.tiles.iter().any(|t| {
                        t.location_name.to_lowercase().contains(q)
                            || t.location_id.to_string().contains(q)
                    })
                    || grp.mobs.iter().any(|m| {
                        m.mob_name.to_lowercase().contains(q)
                            || (m.min_level > 0 && m.min_level.to_string().contains(q))
                    })
                    || grp
                        .notable_drops
                        .iter()
                        .any(|d| d.item_name.to_lowercase().contains(q))
            })
            .map(|(i, _)| i)
            .collect();

        let sort = self.loc_sort;
        let asc = self.loc_sort_asc;
        indices.sort_by(|&ai, &bi| {
            let a = &self.world_cache.territories[ai];
            let b = &self.world_cache.territories[bi];
            let ord = match sort {
                LocSort::Territory => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                LocSort::Level => match (a.min_level == 0, b.min_level == 0) {
                    (true, true) => return a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                    (true, false) => return std::cmp::Ordering::Greater,
                    (false, true) => return std::cmp::Ordering::Less,
                    (false, false) => a.min_level.cmp(&b.min_level),
                },
                LocSort::Mobs => a
                    .mobs
                    .len()
                    .cmp(&b.mobs.len())
                    .then_with(|| a.total_visits.cmp(&b.total_visits)),
                LocSort::Visits => a
                    .total_visits
                    .cmp(&b.total_visits)
                    .then_with(|| a.tiles.len().cmp(&b.tiles.len())),
            };
            if asc { ord } else { ord.reverse() }
        });

        if wide {
            let valid = self
                .world_selected_territory
                .as_deref()
                .map(|sel| {
                    indices
                        .iter()
                        .any(|&i| self.world_cache.territories[i].name.eq_ignore_ascii_case(sel))
                })
                .unwrap_or(false);
            if !valid {
                // Prefer current player zone if present in list, otherwise first
                let cur_match = (!live.current_region.is_empty())
                    .then(|| {
                        indices.iter().find(|&&i| {
                            self.world_cache.territories[i]
                                .name
                                .eq_ignore_ascii_case(&live.current_region)
                        })
                    })
                    .flatten()
                    .copied();
                self.world_selected_territory = cur_match
                    .or_else(|| indices.first().copied())
                    .map(|i| self.world_cache.territories[i].name.clone());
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
                        self.render_territory_master_list(ui, &indices, live, false);
                    },
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(INSPECTOR_WIDTH, avail_h),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_max_width(INSPECTOR_WIDTH);
                        ui.set_max_height(avail_h);
                        self.render_territory_inspector(ui, live, false, nav);
                    },
                );
            });
        } else if self.world_compact_detail && self.world_selected_territory.is_some() {
            self.render_territory_inspector(ui, live, true, nav);
        } else {
            self.render_territory_master_list(ui, &indices, live, true);
        }
    }

    fn render_territory_master_list(
        &mut self,
        ui: &mut Ui,
        indices: &[usize],
        live: &LiveWorldCtx,
        compact_mode: bool,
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
                if world_empty_state(
                    ui,
                    "No territories match your filter",
                    "Explore rooms in-game to record tiles and build your personal atlas.",
                    if self.world_search.is_empty() {
                        None
                    } else {
                        Some("Clear search")
                    },
                ) {
                    self.world_search.clear();
                }
                return;
            }

            egui::ScrollArea::vertical()
                .id_salt("world_territories_master_scroll")
                .max_height(scroll_h)
                .auto_shrink([false, false])
                .show_rows(ui, TERRITORY_ROW_H + 6.0, indices.len(), |ui, row_range| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    for pos in row_range {
                        let tidx = indices[pos];
                        self.render_territory_card(ui, tidx, live, compact_mode);
                    }
                });
        });
    }

    fn render_territory_card(
        &mut self,
        ui: &mut Ui,
        tidx: usize,
        live: &LiveWorldCtx,
        compact_mode: bool,
    ) {
        let grp = self.world_cache.territories[tidx].clone();
        let selected = self
            .world_selected_territory
            .as_deref()
            .map(|s| s.eq_ignore_ascii_case(&grp.name))
            .unwrap_or(false);
        let is_current = !live.current_region.is_empty()
            && grp.name.eq_ignore_ascii_case(&live.current_region);

        let w = (ui.available_width() - 8.0).max(240.0);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, TERRITORY_ROW_H), Sense::click());

        let fill = if selected {
            SURFACE_SEL
        } else if resp.hovered() {
            SURFACE_HI
        } else {
            Color32::from_rgb(0x13, 0x16, 0x1E)
        };
        let stroke_col = if selected {
            mix(BORDER, GOLD, 0.72)
        } else if is_current {
            tint(TEAL, 0.6)
        } else {
            BORDER
        };
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(8), fill);
        p.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(if selected || is_current { 1.4_f32 } else { 1.0_f32 }, stroke_col),
            StrokeKind::Inside,
        );

        // Left: 68×54 live-painted minimap thumbnail
        let mini_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 10.0, rect.center().y - 27.0),
            Vec2::new(68.0, 54.0),
        );
        let thumb_z = self
            .world_territory_z
            .get(&grp.name.to_lowercase())
            .copied()
            .filter(|z| grp.levels.contains(z))
            .or_else(|| Some(grp.default_level(live.current_loc_id)));
        draw_territory_map(ui, mini_rect, &grp, live.current_loc_id, thumb_z, None, false);

        // Right: Overlapping resident mob portraits (up to 4)
        let portrait_count = grp.mobs.len().min(4);
        let cluster_w = if portrait_count > 0 {
            (portrait_count as f32) * 24.0 + 18.0
        } else {
            0.0
        };
        if portrait_count > 0 && w > 360.0 {
            let start_x = rect.right() - 10.0 - cluster_w;
            for (i, m) in grp.mobs.iter().take(4).enumerate() {
                let pr = Rect::from_min_size(
                    Pos2::new(start_x + (i as f32) * 24.0, rect.center().y - 19.0),
                    Vec2::new(28.0, 38.0),
                );
                let tex = self.mob_avatars.get_or_request(&m.mob_name, m.avatar_id);
                draw_mob_portrait(ui, pr, tex, &m.mob_name, m.temperament, false, false);
            }
        }

        // Center metadata
        let text_right = if portrait_count > 0 && w > 360.0 {
            rect.right() - cluster_w - 18.0
        } else {
            rect.right() - 12.0
        };
        let body_rect = Rect::from_min_max(
            Pos2::new(mini_rect.right() + 12.0, rect.top() + 8.0),
            Pos2::new(text_right.max(mini_rect.right() + 80.0), rect.bottom() - 8.0),
        );
        let scroll_clip = ui.clip_rect();
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(body_rect), |ui| {
            ui.set_clip_rect(scroll_clip.intersect(body_rect));
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 3.0);

            ui.horizontal(|ui| {
                label_trunc(
                    ui,
                    RichText::new(&grp.name)
                        .size(14.0)
                        .strong()
                        .color(if selected { GOLD } else { TEXT }),
                );
                if is_current {
                    pill(ui, "You are here", TEAL);
                }
            });

            ui.horizontal(|ui| {
                if let Some(lvl) = format_level_range(grp.min_level, grp.max_level) {
                    let col = level_difficulty_color(grp.min_level, live.player_level);
                    label_nowrap(ui, mono(lvl, col).size(11.0).strong());
                }
                if !grp.kingdom.is_empty() {
                    label_trunc(ui, small(&grp.kingdom, VIOLET));
                }
            });

            let levels_suffix = if grp.levels.len() > 1 {
                format!("  ·  {} levels", grp.levels.len())
            } else {
                String::new()
            };
            label_trunc(
                ui,
                small(
                    format!(
                        "{} mobs  ·  {} tiles{}  ·  {} visits",
                        grp.mobs.len(),
                        grp.tiles.len(),
                        levels_suffix,
                        grp.total_visits
                    ),
                    TEXT_DIM,
                ),
            );
        });

        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.world_selected_territory = Some(grp.name);
            if compact_mode {
                self.world_compact_detail = true;
            }
        }
    }

    fn render_territory_inspector(
        &mut self,
        ui: &mut Ui,
        live: &LiveWorldCtx,
        compact_mode: bool,
        nav: &mut Vec<WorldNavAction>,
    ) {
        let avail_h = ui.available_height().max(220.0);
        let grp_opt: Option<UnifiedTerritory> = self
            .world_selected_territory
            .as_deref()
            .and_then(|n| self.world_cache.get_territory(n))
            .cloned();

        card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height((avail_h - 28.0).max(180.0));

            if compact_mode {
                ui.horizontal(|ui| {
                    if ghost_button(ui, "Back to Territories", TEXT_DIM).clicked() {
                        self.world_compact_detail = false;
                    }
                });
                ui.add_space(6.0);
            }

            let Some(grp) = grp_opt else {
                world_empty_state(
                    ui,
                    "Select a territory",
                    "Click any territory to explore its interactive tile map, resident mobs, and loot.",
                    None,
                );
                return;
            };

            let mut hovered_mob_this_frame: Option<String> = None;

            egui::ScrollArea::vertical()
                .id_salt("world_territory_inspector_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);

                    // Header
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(RichText::new(&grp.name).size(17.5).strong().color(TEXT));
                            ui.horizontal_wrapped(|ui| {
                                if !grp.kingdom.is_empty() {
                                    pill(ui, &grp.kingdom, VIOLET);
                                }
                                if let Some(lvl) = format_level_range(grp.min_level, grp.max_level) {
                                    pill(
                                        ui,
                                        lvl,
                                        level_difficulty_color(grp.min_level, live.player_level),
                                    );
                                }
                            });
                        });
                        if let Some(hub) = grp.tiles.first() {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if loc_chip(ui, hub.location_id)
                                    .on_hover_text(format!(
                                        "Travel to most visited tile #{} ({})",
                                        hub.location_id, hub.location_name
                                    ))
                                    .clicked()
                                {
                                    self.pending.push(UiAction::MoveTo(
                                        hub.location_id,
                                        format!("{} ({})", hub.location_name, grp.name),
                                    ));
                                }
                            });
                        }
                    });

                    // Floor/Level switcher for multi-level territories
                    let tkey = grp.name.to_lowercase();
                    let player_z = grp.player_level(live.current_loc_id);
                    let selected_z = self
                        .world_territory_z
                        .get(&tkey)
                        .copied()
                        .filter(|z| grp.levels.contains(z))
                        .unwrap_or_else(|| grp.default_level(live.current_loc_id));
                    if let Some(new_z) =
                        draw_territory_level_bar(ui, &grp.levels, selected_z, player_z)
                    {
                        self.world_territory_z.insert(tkey, new_z);
                    }

                    // Interactive (x, y) Territory Map
                    let map_w = (ui.available_width() - 4.0).max(180.0);
                    let (mr, _) = ui.allocate_exact_size(Vec2::new(map_w, 236.0), Sense::hover());
                    if let Some((tid, tname)) = draw_territory_map(
                        ui,
                        mr,
                        &grp,
                        live.current_loc_id,
                        Some(selected_z),
                        self.world_hovered_territory_mob.as_deref(),
                        true,
                    ) {
                        self.pending.push(UiAction::MoveTo(tid, tname));
                    }

                    // Collect marker tiles & distinct marker kinds present in this territory
                    let mut present_markers: BTreeSet<TileMarker> = BTreeSet::new();
                    let mut poi_tiles: Vec<(TileMarker, i32, String)> = Vec::new();
                    for t in &grp.tiles {
                        let has_shop = grp.tile_shops.contains_key(&t.location_id);
                        if let Some(mk) = TileMarker::classify(t, has_shop) {
                            present_markers.insert(mk);
                            poi_tiles.push((mk, t.location_id, t.location_name.clone()));
                        }
                    }
                    poi_tiles.sort_by(|a, b| {
                        a.0.cmp(&b.0)
                            .then_with(|| a.2.to_lowercase().cmp(&b.2.to_lowercase()))
                            .then_with(|| a.1.cmp(&b.1))
                    });

                    // Legend strip
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let legend = [
                            (TEAL, "You"),
                            (AMBER, "Mob spawn"),
                            (GOLD, "Hovered mob"),
                            (mix(BORDER_HI, BLUE, 0.45), "Tile"),
                        ];
                        for (col, lbl) in legend {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                dot(ui, col);
                                label_nowrap(ui, small(lbl, TEXT_FAINT));
                            });
                        }
                        for mk in &present_markers {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                label_nowrap(
                                    ui,
                                    RichText::new(mk.icon()).size(11.5).color(mk.color()),
                                );
                                label_nowrap(ui, small(mk.label(), TEXT_FAINT));
                            });
                        }
                    });

                    // Quick-travel Points of Interest (Shops, Banks, Alchemists, Guilds, etc.)
                    if !poi_tiles.is_empty() {
                        ui.add_space(2.0);
                        section_title(ui, &format!("Markers ({})", poi_tiles.len()));
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                            for (mk, tid, tname) in &poi_tiles {
                                let col = mk.color();
                                let btn_txt = RichText::new(format!("{} {}", mk.icon(), tname))
                                    .size(11.0)
                                    .color(col);
                                let resp = ui
                                    .add(
                                        egui::Button::new(btn_txt)
                                            .fill(tint(col, 0.12))
                                            .stroke(Stroke::new(1.0_f32, tint(col, 0.42)))
                                            .corner_radius(CornerRadius::same(5)),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(format!(
                                        "{} (#{})\n{} - Click to travel",
                                        tname,
                                        tid,
                                        mk.label()
                                    ));
                                if resp.clicked() {
                                    self.pending.push(UiAction::MoveTo(
                                        *tid,
                                        format!("{} ({})", tname, grp.name),
                                    ));
                                }
                            }
                        });
                    }

                    ui.separator();

                    // Resident Mobs (hover highlights their tiles on the map above!)
                    section_title(ui, &format!("Resident Mobs ({})", grp.mobs.len()));
                    if grp.mobs.is_empty() {
                        label_nowrap(
                            ui,
                            small("No mobs recorded in this territory yet.", TEXT_FAINT),
                        );
                    } else {
                        for m in &grp.mobs {
                            let row_w = (ui.available_width() - 4.0).max(200.0);
                            let (rr, rresp) =
                                ui.allocate_exact_size(Vec2::new(row_w, 46.0), Sense::click());
                            if rresp.hovered() {
                                hovered_mob_this_frame = Some(m.mob_name.clone());
                            }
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
                                Pos2::new(rr.left() + 6.0, rr.center().y - 17.0),
                                Vec2::new(26.0, 34.0),
                            );
                            let tex = self.mob_avatars.get_or_request(&m.mob_name, m.avatar_id);
                            draw_mob_portrait(
                                ui,
                                pr,
                                tex,
                                &m.mob_name,
                                m.temperament,
                                live.room_mob_keys.contains(&m.mob_key),
                                false,
                            );

                            let inner = Rect::from_min_max(
                                Pos2::new(pr.right() + 8.0, rr.top() + 4.0),
                                Pos2::new(rr.right() - 8.0, rr.bottom() - 4.0),
                            );
                            let mut travel_clicked = None;
                            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
                                ui.horizontal_centered(|ui| {
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 1.0;
                                        ui.horizontal(|ui| {
                                            label_trunc(
                                                ui,
                                                RichText::new(&m.mob_name)
                                                    .size(12.5)
                                                    .strong()
                                                    .color(AMBER),
                                            );
                                            if let Some(lvl) =
                                                format_level_range(m.min_level, m.max_level)
                                            {
                                                label_nowrap(
                                                    ui,
                                                    mono(
                                                        lvl,
                                                        level_difficulty_color(
                                                            m.min_level,
                                                            live.player_level,
                                                        ),
                                                    )
                                                    .size(10.5),
                                                );
                                            }
                                        });
                                        // Mini drop sprites
                                        if !m.drop_item_ids.is_empty() {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 3.0;
                                                for (iid, iname, art, ench) in
                                                    m.drop_item_ids.iter().take(4)
                                                {
                                                    let (ir, _) = ui.allocate_exact_size(
                                                        Vec2::splat(16.0),
                                                        Sense::hover(),
                                                    );
                                                    let itex = self.item_icons.get_or_request(*iid);
                                                    draw_drop_sprite(
                                                        ui, ir, itex, iname, *art, *ench, 0,
                                                    );
                                                }
                                            });
                                        }
                                    });

                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if let Some((best_id, best_loc, _)) = m.tiles.first() {
                                            if loc_chip(ui, *best_id)
                                                .on_hover_text(format!(
                                                    "Go to #{best_id} ({best_loc})"
                                                ))
                                                .clicked()
                                            {
                                                travel_clicked = Some((
                                                    *best_id,
                                                    format!("{} ({})", m.mob_name, grp.name),
                                                ));
                                            }
                                        }
                                    });
                                });
                            });

                            if let Some((tid, lbl)) = travel_clicked {
                                self.pending.push(UiAction::MoveTo(tid, lbl));
                            } else if rresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                nav.push(WorldNavAction::OpenMob(m.mob_key.clone()));
                            }
                        }
                    }

                    // Notable Zone Loot Sprite Strip
                    if !grp.notable_drops.is_empty() {
                        ui.separator();
                        section_title(
                            ui,
                            &format!("Notable Zone Loot ({})", grp.notable_drops.len()),
                        );
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                            for d in &grp.notable_drops {
                                let (ir, iresp) =
                                    ui.allocate_exact_size(Vec2::splat(38.0), Sense::click());
                                let itex = self.item_icons.get_or_request(d.item_id);
                                draw_drop_sprite(
                                    ui,
                                    ir,
                                    itex,
                                    &d.item_name,
                                    d.is_artifact,
                                    d.is_enchanted,
                                    d.count,
                                );
                                let price_line = d
                                    .display_price()
                                    .map(|(p, mkt)| {
                                        if mkt {
                                            format!("\nMarket: ~{}", gold(p))
                                        } else {
                                            format!("\nNPC: {}", gold(p))
                                        }
                                    })
                                    .unwrap_or_default();
                                if iresp
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(format!(
                                        "{}\nDropped by: {}{}\nClick to inspect in Loot Table",
                                        d.item_name, d.mob_name, price_line
                                    ))
                                    .clicked()
                                {
                                    nav.push(WorldNavAction::OpenDrop(
                                        d.item_id,
                                        d.item_name.clone(),
                                    ));
                                }
                            }
                        });
                    }
                });

            self.world_hovered_territory_mob = hovered_mob_this_frame;
        });
    }
}
