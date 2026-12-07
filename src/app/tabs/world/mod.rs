//! Redesigned World Codex tab:
//! - Zero symbol icons anywhere; real 75×100 mob portraits, real 75×75 drop item sprites
//!   with rarity sheen, and interactive `(x, y)` Territory Coordinate Maps.
//! - Master–Inspector split workspace (`>= 860px`) with clean stacked back-navigation on compact overlays.
//! - Generation-cached `WorldIndexCache` merging live `WorldDb`, official `BestiaryDb`, and `PriceDb`.

mod cache;
mod drops;
mod map;
mod mobs;
mod territories;
mod visuals;

pub(crate) use cache::{UnifiedTerritory, WorldIndexCache};
pub(crate) use map::{
    draw_territory_level_bar, draw_territory_map, TileMarker, MAP_CHAMBER_SWATCH,
};
pub(crate) use visuals::{format_level_range, level_difficulty_color};

use std::collections::HashSet;

use eframe::egui::{self, Align, CornerRadius, CursorIcon, Layout, RichText, Stroke, Ui, Vec2};

use crate::app::state::*;
use crate::app::TrackerApp;
use crate::bestiary::normalize_mob_key;
use crate::reader::GameSnapshot;
use crate::ui::theme::*;
use crate::ui::widgets::*;

use visuals::{world_filter_chip, world_search_field, world_sort_bar};

pub(super) const WIDE_INSPECTOR_BP: f32 = 860.0;
pub(super) const INSPECTOR_WIDTH: f32 = 368.0;
pub(super) const PANE_GAP: f32 = 12.0;

/// Cross-navigation actions emitted by Bestiary, Territories, and Loot Table panes.
pub(super) enum WorldNavAction {
    OpenMob(String),
    OpenTerritory(String),
    OpenDrop(i32, String),
    FilterDropItem(String),
    LookupMob(String),
}

/// Live game context passed into World Codex sub-views.
pub(super) struct LiveWorldCtx {
    pub player_level: Option<i32>,
    pub current_region: String,
    pub current_loc_id: i32,
    pub active_path: Vec<i32>,
    pub room_mob_keys: HashSet<String>,
}

impl LiveWorldCtx {
    pub fn is_mob_in_room(&self, mob_name: &str, mob_regions: &[String]) -> bool {
        let nk = normalize_mob_key(mob_name);
        if !self.room_mob_keys.contains(&nk) {
            return false;
        }
        if self.current_region.is_empty() || mob_regions.is_empty() {
            return true;
        }
        mob_regions
            .iter()
            .any(|r| r.eq_ignore_ascii_case(&self.current_region))
    }

    fn from_snap(snap: Option<&GameSnapshot>) -> Self {
        let Some(s) = snap else {
            return Self {
                player_level: None,
                current_region: String::new(),
                current_loc_id: 0,
                active_path: Vec::new(),
                room_mob_keys: HashSet::new(),
            };
        };
        let room_mob_keys = s
            .targets
            .iter()
            .filter(|t| t.is_mob && !t.label.starts_with("pers ") && !t.label.starts_with("Target #"))
            .map(|t| normalize_mob_key(&t.label))
            .collect();
        Self {
            player_level: (s.level > 0).then_some(s.level),
            current_region: s.location.region.clone(),
            current_loc_id: s.location.location_id,
            active_path: s.active_path.clone(),
            room_mob_keys,
        }
    }
}

impl TrackerApp {
    pub(crate) fn render_world_tab(&mut self, ui: &mut Ui, snap: Option<&GameSnapshot>) {
        // Ensure generation-cached index is up to date (O(1) no-op when unchanged)
        self.world_cache
            .ensure_fresh(&self.world_db, &self.bestiary_db, &self.price_db);

        let live = LiveWorldCtx::from_snap(snap);
        let wide = ui.available_width() >= WIDE_INSPECTOR_BP;
        let mut nav_actions: Vec<WorldNavAction> = Vec::new();

        ui.spacing_mut().item_spacing = Vec2::new(10.0, 8.0);

        // ── 1. Compact Header ────────────────────────────────────────────────
        let subtitle = if !self.last_drop_note.is_empty() {
            self.last_drop_note.clone()
        } else {
            format!(
                "{} encountered  ·  {} cataloged  ·  {} territories  ·  {} drops ({} live)",
                self.world_cache.encountered_mob_count,
                self.world_cache.mobs.len(),
                self.world_cache.territories.len(),
                self.world_cache.drops.len(),
                self.world_cache.live_drop_count,
            )
        };

        page_header(ui, "World Codex", &subtitle, |ui| {
            // Sync Bestiary button / live progress
            if self.bestiary_sync_running {
                let ratio = if self.bestiary_sync_total > 0 {
                    self.bestiary_sync_done as f32 / self.bestiary_sync_total as f32
                } else {
                    0.0
                };
                ui.horizontal(|ui| {
                    progress(ui, ratio, GOLD, 74.0, 6.0);
                    let txt = if self.bestiary_sync_total > 0 {
                        format!(
                            "Syncing {}/{}",
                            self.bestiary_sync_done, self.bestiary_sync_total
                        )
                    } else {
                        "Syncing...".into()
                    };
                    label_nowrap(ui, small(txt, GOLD));
                });
            } else {
                let label = if self.bestiary_db.is_empty() {
                    "Sync Bestiary"
                } else {
                    "Refresh Bestiary"
                };
                if ghost_button(ui, label, GOLD)
                    .on_hover_text(
                        "Fetch official 487-monster catalog, portraits & drops from darkswords.net",
                    )
                    .clicked()
                {
                    self.start_bestiary_sync();
                }
            }

            if !live.current_region.is_empty() {
                let btn = egui::Button::new(
                    RichText::new(format!("Zone: {}", live.current_region))
                        .size(11.5)
                        .strong()
                        .color(TEAL),
                )
                .fill(tint(TEAL, 0.14))
                .stroke(Stroke::new(1.0_f32, tint(TEAL, 0.38)))
                .corner_radius(CornerRadius::same(12))
                .min_size(Vec2::new(0.0, 24.0));
                if ui
                    .add(btn)
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("Open your current territory in the Atlas")
                    .clicked()
                {
                    nav_actions.push(WorldNavAction::OpenTerritory(live.current_region.clone()));
                }
            }
        });

        // ── 2. Unified Control Deck ──────────────────────────────────────────
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let prev_tab = self.world_subtab;
                segmented(
                    ui,
                    &mut self.world_subtab,
                    &[
                        (
                            WorldSubTab::Mobs,
                            format!("Bestiary ({})", self.world_cache.mobs.len()),
                        ),
                        (
                            WorldSubTab::Locations,
                            format!("Territories ({})", self.world_cache.territories.len()),
                        ),
                        (
                            WorldSubTab::Drops,
                            format!("Loot Table ({})", self.world_cache.drops.len()),
                        ),
                    ],
                );
                if self.world_subtab != prev_tab {
                    self.world_compact_detail = false;
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    match self.world_subtab {
                        WorldSubTab::Mobs => {
                            world_sort_bar(
                                ui,
                                &mut self.mob_sort,
                                &mut self.mob_sort_asc,
                                &[
                                    (MobSort::Level, "Level", true),
                                    (MobSort::Seen, "Seen", false),
                                    (MobSort::Drops, "Drops", false),
                                    (MobSort::Name, "Name", true),
                                ],
                            );
                            segmented(
                                ui,
                                &mut self.world_view_mode,
                                &[
                                    (WorldViewMode::Cards, "Cards".into()),
                                    (WorldViewMode::Compact, "List".into()),
                                ],
                            );
                        }
                        WorldSubTab::Locations => {
                            world_sort_bar(
                                ui,
                                &mut self.loc_sort,
                                &mut self.loc_sort_asc,
                                &[
                                    (LocSort::Mobs, "Mobs", false),
                                    (LocSort::Level, "Level", true),
                                    (LocSort::Visits, "Visits", false),
                                    (LocSort::Territory, "Name", true),
                                ],
                            );
                        }
                        WorldSubTab::Drops => {
                            world_sort_bar(
                                ui,
                                &mut self.drop_sort,
                                &mut self.drop_sort_asc,
                                &[
                                    (DropSort::Count, "Looted", false),
                                    (DropSort::Price, "Price", false),
                                    (DropSort::Item, "Item", true),
                                    (DropSort::Mob, "Mob", true),
                                    (DropSort::Region, "Zone", true),
                                ],
                            );
                        }
                    }
                });
            });

            ui.add_space(6.0);

            let w = ui.available_width();
            let hint = match self.world_subtab {
                WorldSubTab::Mobs => {
                    "Search mob name, level, territory, tile #ID, drop item, or craft recipe..."
                }
                WorldSubTab::Locations => {
                    "Search territory, kingdom, tile name, #ID, resident mob, or drop..."
                }
                WorldSubTab::Drops => {
                    "Search item name, dropping mob, territory, item stats, or craft recipe..."
                }
            };
            world_search_field(ui, &mut self.world_search, hint, w);

            // Contextual filter chips
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                match self.world_subtab {
                    WorldSubTab::Mobs => {
                        let chips = [
                            (MobFilter::All, "All", GOLD),
                            (MobFilter::Encountered, "Encountered", TEAL),
                            (MobFilter::CurrentZone, "Current Zone", TEAL),
                            (MobFilter::NearLevel, "Near My Level", GREEN),
                            (MobFilter::Aggressive, "Aggro / Hostile", RED),
                            (MobFilter::HasDrops, "Has Drops", AMBER),
                        ];
                        for (f, label, col) in chips {
                            let disabled = (f == MobFilter::CurrentZone
                                && live.current_region.is_empty())
                                || (f == MobFilter::NearLevel && live.player_level.is_none());
                            if disabled {
                                continue;
                            }
                            let sel = self.world_mob_filter == f;
                            if world_filter_chip(ui, label, sel, col).clicked() {
                                self.world_mob_filter = f;
                            }
                        }
                        if let Some(ref reg) = self.world_region_filter.clone() {
                            if world_filter_chip(
                                ui,
                                &format!("Zone: {reg}  (clear)"),
                                true,
                                BLUE,
                            )
                            .clicked()
                            {
                                self.world_region_filter = None;
                            }
                        }
                    }
                    WorldSubTab::Locations => {
                        if !live.current_region.is_empty() {
                            let is_cur = self
                                .world_selected_territory
                                .as_deref()
                                .map(|s| s.eq_ignore_ascii_case(&live.current_region))
                                .unwrap_or(false);
                            if world_filter_chip(
                                ui,
                                &format!("Focus: {}", live.current_region),
                                is_cur,
                                TEAL,
                            )
                            .clicked()
                            {
                                self.world_selected_territory = Some(live.current_region.clone());
                            }
                        }
                        label_nowrap(
                            ui,
                            small(
                                "Click any tile on the Territory Atlas map to travel directly in-game.",
                                TEXT_FAINT,
                            ),
                        );
                    }
                    WorldSubTab::Drops => {
                        let chips = [
                            (DropFilter::All, "All Drops", GOLD),
                            (DropFilter::Live, "Live Loot", GREEN),
                            (DropFilter::Official, "Official Drops", BLUE),
                            (DropFilter::Craft, "Craft Materials", VIOLET),
                            (DropFilter::Priced, "Priced", AMBER),
                        ];
                        for (f, label, col) in chips {
                            let sel = self.world_drop_filter == f;
                            if world_filter_chip(ui, label, sel, col).clicked() {
                                self.world_drop_filter = f;
                            }
                        }
                    }
                }
            });
        });

        // ── 3. Active Sub-View (Master–Inspector Split vs Compact Stack) ─────
        let q = self.world_search.trim().to_lowercase();
        match self.world_subtab {
            WorldSubTab::Mobs => self.render_bestiary_view(ui, &live, &q, wide, &mut nav_actions),
            WorldSubTab::Locations => {
                self.render_territories_view(ui, &live, &q, wide, &mut nav_actions)
            }
            WorldSubTab::Drops => self.render_drops_view(ui, &live, &q, wide, &mut nav_actions),
        }

        // ── 4. Process Cross-Navigation Actions ──────────────────────────────
        for action in nav_actions {
            match action {
                WorldNavAction::OpenMob(mob_key) => {
                    self.world_subtab = WorldSubTab::Mobs;
                    self.world_selected_mob = Some(mob_key);
                    self.world_mob_filter = MobFilter::All;
                    self.world_region_filter = None;
                    self.world_search.clear();
                    self.world_compact_detail = !wide;
                }
                WorldNavAction::OpenTerritory(region_name) => {
                    self.world_subtab = WorldSubTab::Locations;
                    self.world_selected_territory = Some(region_name);
                    self.world_search.clear();
                    self.world_compact_detail = !wide;
                }
                WorldNavAction::OpenDrop(item_id, item_name) => {
                    self.world_subtab = WorldSubTab::Drops;
                    self.world_selected_drop = Some((item_id, item_name));
                    self.world_drop_filter = DropFilter::All;
                    self.world_search.clear();
                    self.world_compact_detail = !wide;
                }
                WorldNavAction::FilterDropItem(item_name) => {
                    self.world_subtab = WorldSubTab::Drops;
                    self.world_drop_filter = DropFilter::All;
                    self.world_search = item_name;
                    self.world_compact_detail = false;
                }
                WorldNavAction::LookupMob(mob_name) => {
                    self.lookup_bestiary_mob(mob_name);
                }
            }
        }
    }
}
