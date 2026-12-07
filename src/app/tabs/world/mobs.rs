//! Bestiary sub-view:
//! - Viewport-culled Visual Portrait Cards (or Compact List) with real 75×100 mob portraits
//!   and inline 22×22 drop item sprite previews.
//! - Docked right-side Mob Dossier Inspector with 96×128 hero portrait, Spawn Radar minimap,
//!   clickable `#ID` travel rows, and full Drop Table with 42×42 item sprites.

use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Layout, Margin, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};

use crate::app::state::{MobFilter, MobSort, UiAction, WorldViewMode};
use crate::app::TrackerApp;
use crate::bestiary::MobTemperament;
use crate::ui::theme::*;
use crate::ui::widgets::*;

use super::cache::{DropSource, UnifiedMob};
use super::map::draw_territory_map;
use super::visuals::{
    draw_drop_sprite, draw_mob_portrait, format_level_range, level_difficulty_color,
    temperament_color, world_empty_state,
};
use super::{LiveWorldCtx, WorldNavAction, INSPECTOR_WIDTH, PANE_GAP};

const CARD_HEIGHT: f32 = 96.0;
const CARD_GAP: f32 = 8.0;
const COMPACT_ROW_H: f32 = 52.0;

impl TrackerApp {
    pub(super) fn render_bestiary_view(
        &mut self,
        ui: &mut Ui,
        live: &LiveWorldCtx,
        q: &str,
        wide: bool,
        nav: &mut Vec<WorldNavAction>,
    ) {
        // Filter & sort indices into `self.world_cache.mobs`
        let mut indices: Vec<usize> = self
            .world_cache
            .mobs
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                match self.world_mob_filter {
                    MobFilter::All => {}
                    MobFilter::Encountered => {
                        if !m.encountered() {
                            return false;
                        }
                    }
                    MobFilter::CurrentZone => {
                        if live.current_region.is_empty()
                            || !m
                                .regions
                                .iter()
                                .any(|r| r.eq_ignore_ascii_case(&live.current_region))
                        {
                            return false;
                        }
                    }
                    MobFilter::NearLevel => {
                        if let Some(pl) = live.player_level {
                            if m.min_lvl <= 0 || (m.min_lvl - pl).abs() > 18 {
                                return false;
                            }
                        }
                    }
                    MobFilter::Aggressive => {
                        if m.temperament == MobTemperament::Passive {
                            return false;
                        }
                    }
                    MobFilter::HasDrops => {
                        if m.drops.is_empty() {
                            return false;
                        }
                    }
                }
                if let Some(ref reg) = self.world_region_filter {
                    if !m.regions.iter().any(|r| r.eq_ignore_ascii_case(reg)) {
                        return false;
                    }
                }
                if !q.is_empty() {
                    let matched = m.name.to_lowercase().contains(q)
                        || (m.min_lvl > 0 && m.min_lvl.to_string().contains(q))
                        || m.regions.iter().any(|r| r.to_lowercase().contains(q))
                        || m.sights.iter().any(|s| {
                            s.location_name.to_lowercase().contains(q)
                                || s.location_id.to_string().contains(q)
                        })
                        || m.drops.iter().any(|d| {
                            d.item_name.to_lowercase().contains(q)
                                || d.craft_use.to_lowercase().contains(q)
                                || d.stats_summary.to_lowercase().contains(q)
                        });
                    if !matched {
                        return false;
                    }
                }
                true
            })
            .map(|(i, _)| i)
            .collect();

        let sort = self.mob_sort;
        let asc = self.mob_sort_asc;
        indices.sort_by(|&ai, &bi| {
            let a = &self.world_cache.mobs[ai];
            let b = &self.world_cache.mobs[bi];
            let ord = match sort {
                MobSort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                MobSort::Level => match (a.min_lvl == 0, b.min_lvl == 0) {
                    (true, true) => return a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                    (true, false) => return std::cmp::Ordering::Greater,
                    (false, true) => return std::cmp::Ordering::Less,
                    (false, false) => a
                        .min_lvl
                        .cmp(&b.min_lvl)
                        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
                },
                MobSort::Seen => a
                    .total_seen
                    .cmp(&b.total_seen)
                    .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
                MobSort::Drops => a
                    .drops
                    .len()
                    .cmp(&b.drops.len())
                    .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
            };
            if asc { ord } else { ord.reverse() }
        });

        // Auto-select first visible mob on wide mode if selection is missing/filtered out
        if wide {
            let valid = self
                .world_selected_mob
                .as_deref()
                .map(|sel| indices.iter().any(|&i| self.world_cache.mobs[i].key == sel))
                .unwrap_or(false);
            if !valid {
                self.world_selected_mob = indices
                    .first()
                    .map(|&i| self.world_cache.mobs[i].key.clone());
            }
        }

        if wide {
            let total_w = ui.available_width();
            let master_w = (total_w - INSPECTOR_WIDTH - PANE_GAP).max(320.0);
            let avail_h = ui.available_height().max(260.0);

            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = PANE_GAP;

                // Left: Master Bestiary Pane
                ui.allocate_ui_with_layout(
                    Vec2::new(master_w, avail_h),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_max_width(master_w);
                        ui.set_max_height(avail_h);
                        self.render_mob_master_pane(ui, &indices, live, false);
                    },
                );

                // Right: Docked Mob Dossier Inspector
                ui.allocate_ui_with_layout(
                    Vec2::new(INSPECTOR_WIDTH, avail_h),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_max_width(INSPECTOR_WIDTH);
                        ui.set_max_height(avail_h);
                        self.render_mob_inspector(ui, live, false, nav);
                    },
                );
            });
        } else if self.world_compact_detail && self.world_selected_mob.is_some() {
            self.render_mob_inspector(ui, live, true, nav);
        } else {
            self.render_mob_master_pane(ui, &indices, live, true);
        }
    }

    fn render_mob_master_pane(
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
                let has_filter = !self.world_search.is_empty()
                    || self.world_mob_filter != MobFilter::All
                    || self.world_region_filter.is_some();
                let cta = if has_filter {
                    Some("Reset filters")
                } else if self.bestiary_db.is_empty() {
                    Some("Sync Official Bestiary")
                } else {
                    None
                };
                if world_empty_state(
                    ui,
                    "No monsters match your filter",
                    "Adjust your search or sync the official bestiary to browse all 487 monsters.",
                    cta,
                ) {
                    if has_filter {
                        self.world_search.clear();
                        self.world_mob_filter = MobFilter::All;
                        self.world_region_filter = None;
                    } else {
                        self.start_bestiary_sync();
                    }
                }
                return;
            }

            let inner_w = (pane_w - 12.0).max(180.0);
            match self.world_view_mode {
                WorldViewMode::Cards => {
                    let cols = ((inner_w + CARD_GAP) / 255.0).floor().clamp(1.0, 4.0) as usize;
                    let card_w = ((inner_w - CARD_GAP * (cols.saturating_sub(1) as f32))
                        / cols as f32)
                        .floor()
                        .max(170.0);
                    let total_rows = indices.len().div_ceil(cols);

                    egui::ScrollArea::vertical()
                        .id_salt("world_bestiary_cards_scroll")
                        .max_height(scroll_h)
                        .auto_shrink([false, false])
                        .show_rows(ui, CARD_HEIGHT + CARD_GAP, total_rows, |ui, row_range| {
                            ui.spacing_mut().item_spacing = Vec2::new(0.0, CARD_GAP);
                            for row_idx in row_range {
                                let (row_rect, _) = ui.allocate_exact_size(
                                    Vec2::new(inner_w, CARD_HEIGHT),
                                    Sense::hover(),
                                );
                                for c in 0..cols {
                                    let pos = row_idx * cols + c;
                                    let Some(&mob_idx) = indices.get(pos) else {
                                        break;
                                    };
                                    let card_rect = Rect::from_min_size(
                                        Pos2::new(
                                            row_rect.left() + (c as f32) * (card_w + CARD_GAP),
                                            row_rect.top(),
                                        ),
                                        Vec2::new(card_w, CARD_HEIGHT),
                                    );
                                    self.render_mob_card(
                                        ui,
                                        mob_idx,
                                        card_rect,
                                        live,
                                        compact_mode,
                                    );
                                }
                            }
                        });
                }
                WorldViewMode::Compact => {
                    egui::ScrollArea::vertical()
                        .id_salt("world_bestiary_list_scroll")
                        .max_height(scroll_h)
                        .auto_shrink([false, false])
                        .show_rows(ui, COMPACT_ROW_H + 4.0, indices.len(), |ui, row_range| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            for pos in row_range {
                                let mob_idx = indices[pos];
                                self.render_mob_compact_row(ui, mob_idx, live, compact_mode);
                            }
                        });
                }
            }
        });
    }

    fn render_mob_card(
        &mut self,
        ui: &mut Ui,
        mob_idx: usize,
        rect: Rect,
        live: &LiveWorldCtx,
        compact_mode: bool,
    ) {
        let mob = self.world_cache.mobs[mob_idx].clone();
        let selected = self.world_selected_mob.as_deref() == Some(mob.key.as_str());
        let in_room = live.is_mob_in_room(&mob.name, &mob.regions);

        let resp = ui.interact(
            rect,
            ui.id().with(("mob_card", &mob.key)),
            Sense::click(),
        );
        let hovered = resp.hovered();

        let fill = if selected {
            SURFACE_SEL
        } else if hovered {
            SURFACE_HI
        } else {
            Color32::from_rgb(0x13, 0x16, 0x1E)
        };
        let stroke_col = if selected {
            mix(BORDER, GOLD, 0.72)
        } else if in_room {
            tint(TEAL, 0.55)
        } else if hovered {
            BORDER_HI
        } else {
            BORDER
        };

        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(8), fill);
        p.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(if selected || in_room { 1.4_f32 } else { 1.0_f32 }, stroke_col),
            StrokeKind::Inside,
        );

        // Portrait (54×72, 3:4 aspect ratio)
        let portrait_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 10.0, rect.center().y - 36.0),
            Vec2::new(54.0, 72.0),
        );
        let tex = self.mob_avatars.get_or_request(&mob.name, mob.avatar_id);
        draw_mob_portrait(
            ui,
            portrait_rect,
            tex,
            &mob.name,
            mob.temperament,
            in_room,
            selected,
        );

        // Exact pixel-positioned 3-row card body (zero layout expansion)
        let left_x = portrait_rect.right() + 10.0;
        let right_x = rect.right() - 10.0;
        let body_w = (right_x - left_x).max(40.0);
        let p = ui.painter();

        // Row 1 (y = top + 10): Mob Name (left) + Level (right)
        let lvl_galley = format_level_range(mob.min_lvl, mob.max_lvl).map(|lvl_txt| {
            let col = level_difficulty_color(mob.min_lvl, live.player_level);
            (
                p.layout_no_wrap(lvl_txt, egui::FontId::monospace(11.0), col),
                col,
            )
        });
        let lvl_w = lvl_galley
            .as_ref()
            .map(|(g, _)| g.size().x + 6.0)
            .unwrap_or(0.0);
        let name_col = if selected { GOLD } else { TEXT };
        let name_max_w = (body_w - lvl_w).max(30.0);
        let name_galley = p.layout(
            mob.name.clone(),
            egui::FontId::proportional(13.0),
            name_col,
            f32::INFINITY,
        );
        let name_clip = Rect::from_min_max(
            Pos2::new(left_x, rect.top() + 8.0),
            Pos2::new(left_x + name_max_w, rect.top() + 28.0),
        );
        p.with_clip_rect(name_clip)
            .galley(Pos2::new(left_x, rect.top() + 10.0), name_galley, name_col);
        if let Some((lg, col)) = lvl_galley {
            p.galley(
                Pos2::new(right_x - lg.size().x, rect.top() + 11.0),
                lg,
                col,
            );
        }

        // Row 2 (y = top + 31): Temperament / In Room tag + Region name
        let mut r2_x = left_x;
        let r2_y = rect.top() + 31.0;
        if in_room {
            let g = p.layout_no_wrap("In Room".into(), egui::FontId::proportional(10.5), TEAL);
            let gw = g.size().x;
            p.galley(Pos2::new(r2_x, r2_y), g, TEAL);
            r2_x += gw + 6.0;
        } else if mob.temperament != MobTemperament::Passive {
            let tc = temperament_color(mob.temperament);
            let g = p.layout_no_wrap(
                mob.temperament.label().into(),
                egui::FontId::proportional(10.5),
                tc,
            );
            let gw = g.size().x;
            p.galley(Pos2::new(r2_x, r2_y), g, tc);
            r2_x += gw + 6.0;
        }
        let reg = mob.primary_region();
        if !reg.is_empty() && r2_x < right_x - 16.0 {
            let rg = p.layout_no_wrap(reg.into(), egui::FontId::proportional(11.0), TEXT_DIM);
            let rclip = Rect::from_min_max(
                Pos2::new(r2_x, r2_y - 1.0),
                Pos2::new(right_x, r2_y + 17.0),
            );
            p.with_clip_rect(rclip)
                .galley(Pos2::new(r2_x, r2_y), rg, TEXT_DIM);
        }

        // Row 3 (y = bottom - 34): Real 24×24 drop item sprites + sighting count
        let r3_y = rect.bottom() - 34.0;
        let seen_galley = (mob.total_seen > 0).then(|| {
            p.layout_no_wrap(
                format!("{}x", mob.total_seen),
                egui::FontId::monospace(10.5),
                TEXT_DIM,
            )
        });
        let seen_w = seen_galley
            .as_ref()
            .map(|g| g.size().x + 6.0)
            .unwrap_or(0.0);
        let sprite_avail_w = (body_w - seen_w).max(24.0);
        let max_icons = ((sprite_avail_w - 22.0) / 28.0).floor().clamp(1.0, 5.0) as usize;

        let mut sx = left_x;
        let mut shown = 0usize;
        for d in mob.drops.iter().filter(|d| d.item_id > 0).take(max_icons) {
            let ir = Rect::from_min_size(Pos2::new(sx, r3_y), Vec2::splat(24.0));
            let itex = self.item_icons.get_or_request(d.item_id);
            draw_drop_sprite(ui, ir, itex, &d.item_name, d.is_artifact, d.is_enchanted, 0);
            sx += 28.0;
            shown += 1;
        }
        let extra = mob.drops.len().saturating_sub(shown);
        let p = ui.painter();
        if extra > 0 {
            let eg = p.layout_no_wrap(
                format!("+{extra}"),
                egui::FontId::proportional(10.5),
                TEXT_FAINT,
            );
            p.galley(Pos2::new(sx, r3_y + 5.0), eg, TEXT_FAINT);
        } else if shown == 0 {
            let ng = p.layout_no_wrap(
                "No drops".into(),
                egui::FontId::proportional(10.5),
                TEXT_FAINT,
            );
            p.galley(Pos2::new(left_x, r3_y + 5.0), ng, TEXT_FAINT);
        }
        if let Some(sg) = seen_galley {
            p.galley(
                Pos2::new(right_x - sg.size().x, r3_y + 5.0),
                sg,
                TEXT_DIM,
            );
        }

        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.world_selected_mob = Some(mob.key);
            if compact_mode {
                self.world_compact_detail = true;
            }
        }
    }

    fn render_mob_compact_row(
        &mut self,
        ui: &mut Ui,
        mob_idx: usize,
        live: &LiveWorldCtx,
        compact_mode: bool,
    ) {
        let mob = self.world_cache.mobs[mob_idx].clone();
        let selected = self.world_selected_mob.as_deref() == Some(mob.key.as_str());
        let in_room = live.is_mob_in_room(&mob.name, &mob.regions);
        let w = (ui.available_width() - 8.0).max(200.0);

        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, COMPACT_ROW_H), Sense::click());
        let fill = if selected {
            SURFACE_SEL
        } else if resp.hovered() {
            SURFACE_HI
        } else {
            Color32::from_rgb(0x13, 0x16, 0x1E)
        };
        let stroke = if selected {
            mix(BORDER, GOLD, 0.7)
        } else if in_room {
            tint(TEAL, 0.5)
        } else {
            BORDER
        };
        ui.painter().rect_filled(rect, CornerRadius::same(7), fill);
        ui.painter().rect_stroke(rect, CornerRadius::same(7), Stroke::new(1.0_f32, stroke), StrokeKind::Inside);

        let pr = Rect::from_min_size(
            Pos2::new(rect.left() + 8.0, rect.center().y - 19.0),
            Vec2::new(29.0, 38.0),
        );
        let tex = self.mob_avatars.get_or_request(&mob.name, mob.avatar_id);
        draw_mob_portrait(ui, pr, tex, &mob.name, mob.temperament, in_room, selected);

        let inner = Rect::from_min_max(
            Pos2::new(pr.right() + 10.0, rect.top() + 6.0),
            Pos2::new(rect.right() - 10.0, rect.bottom() - 6.0),
        );
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
            ui.horizontal_centered(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.horizontal(|ui| {
                        label_trunc(
                            ui,
                            RichText::new(&mob.name)
                                .strong()
                                .color(if selected { GOLD } else { TEXT }),
                        );
                        if let Some(lvl) = format_level_range(mob.min_lvl, mob.max_lvl) {
                            let col = level_difficulty_color(mob.min_lvl, live.player_level);
                            label_nowrap(ui, mono(lvl, col).size(11.0));
                        }
                    });
                    label_trunc(ui, small(mob.primary_region(), TEXT_DIM));
                });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if mob.total_seen > 0 {
                        label_nowrap(ui, mono(format!("{}x", mob.total_seen), TEXT_DIM).size(11.0));
                    }
                    let top_drops: Vec<_> = mob.drops.iter().filter(|d| d.item_id > 0).take(4).collect();
                    for d in top_drops.into_iter().rev() {
                        let (ir, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                        let itex = self.item_icons.get_or_request(d.item_id);
                        draw_drop_sprite(ui, ir, itex, &d.item_name, d.is_artifact, d.is_enchanted, 0);
                    }
                });
            });
        });

        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.world_selected_mob = Some(mob.key);
            if compact_mode {
                self.world_compact_detail = true;
            }
        }
    }

    fn render_mob_inspector(
        &mut self,
        ui: &mut Ui,
        live: &LiveWorldCtx,
        compact_mode: bool,
        nav: &mut Vec<WorldNavAction>,
    ) {
        let avail_h = ui.available_height().max(220.0);
        let mob_opt: Option<UnifiedMob> = self
            .world_selected_mob
            .as_deref()
            .and_then(|k| self.world_cache.get_mob(k))
            .cloned();

        card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height((avail_h - 28.0).max(180.0));

            if compact_mode {
                ui.horizontal(|ui| {
                    if ghost_button(ui, "Back to Bestiary", TEXT_DIM).clicked() {
                        self.world_compact_detail = false;
                    }
                });
                ui.add_space(6.0);
            }

            let Some(mob) = mob_opt else {
                world_empty_state(
                    ui,
                    "Select a monster",
                    "Click any monster card to inspect its portrait, spawn radar, and full drop table.",
                    None,
                );
                return;
            };

            let in_room = live.is_mob_in_room(&mob.name, &mob.regions);

            egui::ScrollArea::vertical()
                .id_salt("world_mob_inspector_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);

                    // ── Hero Portrait & Identity ─────────────────────────────
                    ui.horizontal_top(|ui| {
                        let (pr, _) = ui.allocate_exact_size(Vec2::new(90.0, 120.0), Sense::hover());
                        let tex = self.mob_avatars.get_or_request(&mob.name, mob.avatar_id);
                        draw_mob_portrait(
                            ui,
                            pr,
                            tex,
                            &mob.name,
                            mob.temperament,
                            in_room,
                            true,
                        );

                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 5.0;
                            ui.label(
                                RichText::new(&mob.name)
                                    .size(17.5)
                                    .strong()
                                    .color(TEXT),
                            );

                            ui.horizontal_wrapped(|ui| {
                                if let Some(lvl) = format_level_range(mob.min_lvl, mob.max_lvl) {
                                    let col = level_difficulty_color(mob.min_lvl, live.player_level);
                                    pill(ui, lvl, col);
                                }
                                let tc = temperament_color(mob.temperament);
                                pill(ui, mob.temperament.label(), tc);
                                if in_room {
                                    pill(ui, "In Room Now", TEAL);
                                }
                            });

                            if mob.total_seen > 0 {
                                label_nowrap(
                                    ui,
                                    small(
                                        format!(
                                            "Encountered {}x across {} tile{}",
                                            mob.total_seen,
                                            mob.sights.len(),
                                            if mob.sights.len() == 1 { "" } else { "s" }
                                        ),
                                        TEXT_DIM,
                                    ),
                                );
                            } else {
                                label_nowrap(
                                    ui,
                                    small("Not yet encountered in-game", TEXT_FAINT),
                                );
                            }

                            // Clickable Territory chips
                            if !mob.regions.is_empty() {
                                ui.horizontal_wrapped(|ui| {
                                    for r in &mob.regions {
                                        let btn = egui::Button::new(
                                            RichText::new(r).size(11.5).color(TEAL),
                                        )
                                        .fill(tint(TEAL, 0.12))
                                        .stroke(Stroke::new(1.0_f32, tint(TEAL, 0.32)))
                                        .corner_radius(CornerRadius::same(6))
                                        .min_size(Vec2::new(0.0, 22.0));
                                        if ui
                                            .add(btn)
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text("Open territory in Atlas")
                                            .clicked()
                                        {
                                            nav.push(WorldNavAction::OpenTerritory(r.clone()));
                                        }
                                    }
                                });
                            }

                            if !mob.has_official && !self.bestiary_sync_running {
                                if ghost_button(ui, "Lookup Official Card", GOLD)
                                    .on_hover_text("Fetch portrait & official drops from darkswords.net")
                                    .clicked()
                                {
                                    nav.push(WorldNavAction::LookupMob(mob.name.clone()));
                                }
                            }
                        });
                    });

                    ui.separator();

                    // ── Spawn Radar & Sightings ──────────────────────────────
                    if !mob.sights.is_empty() {
                        section_title(ui, &format!("Spawn Locations ({})", mob.sights.len()));

                        // Mini Spawn Radar of the mob's primary territory
                        if let Some(primary_terr) = mob
                            .regions
                            .first()
                            .and_then(|r| self.world_cache.get_territory(r))
                        {
                            if !primary_terr.tiles.is_empty() {
                                let map_w = (ui.available_width() - 4.0).max(160.0);
                                let (mr, _) = ui.allocate_exact_size(
                                    Vec2::new(map_w, 188.0),
                                    Sense::hover(),
                                );
                                let spawn_z = mob
                                    .sights
                                    .iter()
                                    .find_map(|s| {
                                        primary_terr
                                            .tiles
                                            .iter()
                                            .find(|t| t.location_id == s.location_id)
                                            .map(|t| t.z)
                                    });
                                if let Some((tid, tname)) = draw_territory_map(
                                    ui,
                                    mr,
                                    primary_terr,
                                    live.current_loc_id,
                                    spawn_z,
                                    Some(&mob.name),
                                    &live.active_path,
                                    true,
                                ) {
                                    self.pending.push(UiAction::MoveTo(tid, tname));
                                }
                            }
                        }

                        let max_seen = mob
                            .sights
                            .iter()
                            .map(|s| s.seen_count)
                            .max()
                            .unwrap_or(1)
                            .max(1);
                        for s in mob.sights.iter().take(10) {
                            ui.horizontal(|ui| {
                                if loc_chip(ui, s.location_id)
                                    .on_hover_text(format!(
                                        "Travel to #{} ({})",
                                        s.location_id, s.location_name
                                    ))
                                    .clicked()
                                {
                                    self.pending.push(UiAction::MoveTo(
                                        s.location_id,
                                        s.location_name.clone(),
                                    ));
                                }
                                label_trunc(ui, small(&s.location_name, TEXT));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    label_nowrap(
                                        ui,
                                        mono(format!("{}x", s.seen_count), AMBER).size(11.0),
                                    );
                                    let ratio = s.seen_count as f32 / max_seen as f32;
                                    progress(ui, ratio, AMBER, 42.0, 4.0);
                                });
                            });
                        }
                        if mob.sights.len() > 10 {
                            label_nowrap(
                                ui,
                                small(format!("+{} more tiles", mob.sights.len() - 10), TEXT_FAINT),
                            );
                        }
                        ui.separator();
                    }

                    // ── Drop Table (Real 42×42 Item Sprites) ─────────────────
                    section_title(ui, &format!("Drop Table ({})", mob.drops.len()));
                    if mob.drops.is_empty() {
                        label_nowrap(
                            ui,
                            small("No known drops recorded for this monster yet.", TEXT_FAINT),
                        );
                    } else {
                        for d in &mob.drops {
                            egui::Frame::NONE
                                .fill(Color32::from_rgb(0x13, 0x16, 0x1E))
                                .stroke(Stroke::new(1.0_f32, BORDER))
                                .corner_radius(CornerRadius::same(7))
                                .inner_margin(Margin::same(8))
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.horizontal_top(|ui| {
                                        let (ir, iresp) = ui.allocate_exact_size(
                                            Vec2::splat(42.0),
                                            Sense::click(),
                                        );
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
                                        if iresp
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text("Inspect item in Loot Table")
                                            .clicked()
                                        {
                                            nav.push(WorldNavAction::OpenDrop(
                                                d.item_id,
                                                d.item_name.clone(),
                                            ));
                                        }

                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 2.0;
                                            ui.horizontal(|ui| {
                                                let name_col = if d.is_artifact {
                                                    GREEN
                                                } else if d.is_enchanted {
                                                    BLUE
                                                } else {
                                                    TEXT
                                                };
                                                label_trunc(
                                                    ui,
                                                    RichText::new(&d.item_name)
                                                        .size(12.5)
                                                        .strong()
                                                        .color(name_col),
                                                );
                                            });

                                            if !d.stats_summary.is_empty() {
                                                label_trunc(ui, small(&d.stats_summary, TEXT_DIM));
                                            }
                                            if !d.craft_use.is_empty() {
                                                label_trunc(
                                                    ui,
                                                    small(format!("Crafts: {}", d.craft_use), VIOLET),
                                                );
                                            }

                                            ui.horizontal_wrapped(|ui| {
                                                let src_col = match d.source {
                                                    DropSource::Live => GREEN,
                                                    DropSource::Official => BLUE,
                                                    DropSource::Codex => VIOLET,
                                                };
                                                let src_txt = if d.count > 0 {
                                                    format!("Live x{}", d.count)
                                                } else {
                                                    d.source.label().into()
                                                };
                                                pill(ui, src_txt, src_col);

                                                if let Some((price, is_market)) = d.display_price() {
                                                    let ptxt = if is_market {
                                                        format!("~{}", gold(price))
                                                    } else {
                                                        format!("NPC {}", gold(price))
                                                    };
                                                    label_nowrap(
                                                        ui,
                                                        mono(
                                                            ptxt,
                                                            if is_market { GOLD } else { TEXT_DIM },
                                                        )
                                                        .size(11.0),
                                                    );
                                                }

                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        if ghost_button(ui, "Market", GOLD)
                                                            .on_hover_text(
                                                                "Search live player shops on darkswords.net",
                                                            )
                                                            .clicked()
                                                        {
                                                            self.pending.push(UiAction::WebSearch(
                                                                d.item_name.clone(),
                                                            ));
                                                        }
                                                    },
                                                );
                                            });
                                        });
                                    });
                                });
                        }
                    }
                });
        });
    }
}
