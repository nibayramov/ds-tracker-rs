//! World, Mobs & Drops tab: Territories, Mobs, and Drops browser (works offline too).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use eframe::egui::{self, Align, Layout, RichText, Ui, Vec2};
use egui_extras::{Column, TableBuilder};

use crate::reader::GameSnapshot;
use crate::ui::icons;
use crate::ui::theme::*;
use crate::ui::widgets::*;
use crate::world_db::{DropRecord, MobSighting, TrackedLocation};

use crate::app::state::*;
use crate::app::TrackerApp;

struct MobRow {
    name: String,
    min_lvl: i32,
    max_lvl: i32,
    total_seen: u32,
    sights: Vec<MobSighting>,
    drops: Vec<DropRecord>,
}

struct TerritoryMob {
    mob_name: String,
    min_level: i32,
    max_level: i32,
    total_seen: u32,
    tiles: Vec<(i32, String, u32)>,
    drops: Vec<DropRecord>,
}

struct TerritoryGroup {
    name: String,
    kingdom: String,
    tiles: Vec<TrackedLocation>,
    total_visits: u32,
    min_level: i32,
    max_level: i32,
    mobs: Vec<TerritoryMob>,
}

fn format_level_range(min_lvl: i32, max_lvl: i32) -> Option<String> {
    if min_lvl <= 0 {
        None
    } else if min_lvl == max_lvl {
        Some(format!("Lv. {min_lvl}"))
    } else {
        Some(format!("Lv. {min_lvl}–{max_lvl}"))
    }
}

impl TrackerApp {
    pub(crate) fn render_world_tab(&mut self, ui: &mut Ui, snap: Option<&GameSnapshot>) {
        let live_drops = self
            .world_db
            .drops
            .values()
            .filter(|d| d.count > 0)
            .count();

        ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);

        let subtitle = if !self.last_drop_note.is_empty() {
            self.last_drop_note.clone()
        } else {
            "Automatically logs visited territories, mobs seen, and items looted after kills."
                .into()
        };

        page_header(ui, "World Codex", &subtitle, |ui| {
            if let Some(s) = snap {
                if !s.location.region.is_empty() {
                    pill(ui, format!("{} {}", icons::MAP_PIN, s.location.region), TEAL);
                }
            }
        });

        // Summary Stat Strip
        stat_strip(
            ui,
            &[
                (
                    "Territories",
                    format_num(self.world_db.unique_region_count() as u64),
                    TEAL,
                ),
                (
                    "Tiles",
                    format_num(self.world_db.locations.len() as u64),
                    BLUE,
                ),
                (
                    "Mobs",
                    format_num(self.world_db.unique_mob_count() as u64),
                    AMBER,
                ),
                (
                    "Drops",
                    format!("{} ({} live)", self.world_db.drops.len(), live_drops),
                    GOLD,
                ),
            ],
        );

        // Sub-tab switcher & shared search
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                segmented(
                    ui,
                    &mut self.world_subtab,
                    &[
                        (
                            WorldSubTab::Mobs,
                            format!("{} Mobs ({})", icons::SWORD, self.world_db.unique_mob_count()),
                        ),
                        (
                            WorldSubTab::Locations,
                            format!(
                                "{} Territories ({})",
                                icons::MAP_TRIFOLD,
                                self.world_db.unique_region_count()
                            ),
                        ),
                        (
                            WorldSubTab::Drops,
                            format!("{} Drops ({})", icons::TREASURE_CHEST, self.world_db.drops.len()),
                        ),
                    ],
                );
            });
            ui.add_space(6.0);
            let w = ui.available_width();
            search_field(
                ui,
                &mut self.world_search,
                "Search mob, territory, tile #ID, or drop item...",
                w,
            );
        });

        let q = self.world_search.trim().to_lowercase();

        match self.world_subtab {
            WorldSubTab::Mobs => self.render_world_mobs(ui, &q),
            WorldSubTab::Locations => self.render_world_territories(ui, &q),
            WorldSubTab::Drops => self.render_world_drops(ui, &q),
        }
    }

    fn build_mob_rows(&self, q: &str) -> Vec<MobRow> {
        let mut mob_names: BTreeSet<String> = BTreeSet::new();
        for m in self.world_db.mobs.values() {
            mob_names.insert(m.mob_name.clone());
        }
        for d in self.world_db.drops.values() {
            mob_names.insert(d.mob_name.clone());
        }

        let mut entries = Vec::new();
        for name in mob_names {
            let sights: Vec<_> = self
                .world_db
                .mobs
                .values()
                .filter(|m| m.mob_name == name)
                .cloned()
                .collect();
            let min_lvl = sights
                .iter()
                .filter(|s| s.min_level > 0)
                .map(|s| s.min_level)
                .min()
                .unwrap_or(0);
            let max_lvl = sights
                .iter()
                .filter(|s| s.max_level > 0)
                .map(|s| s.max_level)
                .max()
                .unwrap_or(0);
            let total_seen: u32 = sights.iter().map(|s| s.seen_count).sum();
            let mut drops: Vec<_> = self
                .world_db
                .drops
                .values()
                .filter(|d| d.mob_name == name)
                .cloned()
                .collect();
            drops.sort_by(|a, b| {
                b.count
                    .cmp(&a.count)
                    .then_with(|| a.item_name.cmp(&b.item_name))
            });

            if !q.is_empty() {
                let matched = name.to_lowercase().contains(q)
                    || (min_lvl > 0 && min_lvl.to_string().contains(q))
                    || sights.iter().any(|s| {
                        s.location_name.to_lowercase().contains(q)
                            || s.region.to_lowercase().contains(q)
                    })
                    || drops.iter().any(|d| {
                        d.item_name.to_lowercase().contains(q)
                            || d.region.to_lowercase().contains(q)
                    });
                if !matched {
                    continue;
                }
            }
            entries.push(MobRow {
                name,
                min_lvl,
                max_lvl,
                total_seen,
                sights,
                drops,
            });
        }

        let asc = self.mob_sort_asc;
        entries.sort_by(|a, b| {
            let ord = match self.mob_sort {
                MobSort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                MobSort::Level => match (a.min_lvl == 0, b.min_lvl == 0) {
                    (true, true) => return a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                    (true, false) => return std::cmp::Ordering::Greater,
                    (false, true) => return std::cmp::Ordering::Less,
                    (false, false) => a.min_lvl.cmp(&b.min_lvl),
                },
                MobSort::Seen => a.total_seen.cmp(&b.total_seen),
            };
            if asc { ord } else { ord.reverse() }
        });
        entries
    }

    fn render_world_mobs(&mut self, ui: &mut Ui, q: &str) {
        let entries = self.build_mob_rows(q);

        card_titled(
            ui,
            &format!("Mobs ({})", entries.len()),
            |ui| {
                sort_header(ui, "Seen", MobSort::Seen, &mut self.mob_sort, &mut self.mob_sort_asc, false);
                sort_header(ui, "Name", MobSort::Name, &mut self.mob_sort, &mut self.mob_sort_asc, true);
                sort_header(ui, "Level", MobSort::Level, &mut self.mob_sort, &mut self.mob_sort_asc, true);
                label_nowrap(ui, small("Sort:", TEXT_FAINT));
            },
            |ui| {
                if entries.is_empty() {
                    empty_state(
                        ui,
                        icons::SWORD,
                        "No mobs match your filter",
                        "Explore rooms in-game to automatically log mob sightings and drops.",
                    );
                    return;
                }

                egui::ScrollArea::vertical()
                    .id_salt("world_mobs_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        for m in entries.iter().take(200) {
                            let lvl_str = format_level_range(m.min_lvl, m.max_lvl)
                                .map(|s| format!("  [{s}]"))
                                .unwrap_or_default();
                            let region = m
                                .sights
                                .first()
                                .map(|s| s.region.as_str())
                                .or_else(|| m.drops.first().map(|d| d.region.as_str()))
                                .unwrap_or("");
                            let header = if region.is_empty() {
                                format!(
                                    "{}{}  •  {} locs  •  {} drops",
                                    m.name,
                                    lvl_str,
                                    m.sights.len(),
                                    m.drops.len()
                                )
                            } else {
                                format!(
                                    "{}{}  •  {}  •  {} drops",
                                    m.name,
                                    lvl_str,
                                    region,
                                    m.drops.len()
                                )
                            };

                            egui::CollapsingHeader::new(RichText::new(header).color(
                                if !m.sights.is_empty() { TEXT } else { TEXT_DIM },
                            ))
                            .id_salt(("world_mob", &m.name))
                            .show(ui, |ui| {
                                if !m.sights.is_empty() {
                                    section_title(ui, "Seen at");
                                    ui.add_space(2.0);
                                    for s in &m.sights {
                                        ui.horizontal(|ui| {
                                            if loc_chip(ui, s.location_id)
                                                .on_hover_text(format!(
                                                    "Go directly to #{} ({})",
                                                    s.location_id, s.location_name
                                                ))
                                                .clicked()
                                            {
                                                self.pending.push(UiAction::MoveTo(
                                                    s.location_id,
                                                    s.location_name.clone(),
                                                ));
                                            }
                                            label_trunc(
                                                ui,
                                                small(
                                                    format!(
                                                        "{} ({})  •  seen {}x",
                                                        s.location_name, s.region, s.seen_count
                                                    ),
                                                    TEXT_DIM,
                                                ),
                                            );
                                        });
                                    }
                                    ui.add_space(4.0);
                                }

                                if !m.drops.is_empty() {
                                    section_title(ui, "Drops");
                                    ui.add_space(2.0);
                                    for d in &m.drops {
                                        ui.horizontal(|ui| {
                                            if icon_button(ui, icons::GLOBE, "Check live web price")
                                                .clicked()
                                            {
                                                self.pending
                                                    .push(UiAction::WebSearch(d.item_name.clone()));
                                            }
                                            if d.count > 0 {
                                                pill(ui, format!("x{} Live", d.count), GREEN);
                                            } else {
                                                pill(ui, "Codex", BLUE);
                                            }
                                            let lbl = label_trunc(
                                                ui,
                                                RichText::new(&d.item_name).color(TEXT),
                                            );
                                            if !d.craft_use.is_empty() {
                                                lbl.on_hover_text(format!(
                                                    "{}\nCrafts: {}",
                                                    d.item_name, d.craft_use
                                                ));
                                            }
                                            if let Some(ps) =
                                                self.price_db.summary_for_item(d.item_id)
                                            {
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        label_nowrap(
                                                            ui,
                                                            mono(
                                                                format!("~{}", gold(ps.min_price)),
                                                                GOLD,
                                                            ),
                                                        );
                                                    },
                                                );
                                            }
                                        });
                                    }
                                }
                            });
                        }
                    });
            },
        );
    }

    fn build_territories(&self, q: &str) -> Vec<TerritoryGroup> {
        let mut map: BTreeMap<String, TerritoryGroup> = BTreeMap::new();

        for l in self.world_db.locations.values() {
            let key = if !l.region.is_empty() {
                l.region.clone()
            } else if !l.location_name.is_empty() {
                l.location_name.clone()
            } else {
                continue;
            };
            let grp = map.entry(key.clone()).or_insert_with(|| TerritoryGroup {
                name: key,
                kingdom: String::new(),
                tiles: Vec::new(),
                total_visits: 0,
                min_level: 0,
                max_level: 0,
                mobs: Vec::new(),
            });
            if grp.kingdom.is_empty() && !l.kingdom.is_empty() {
                grp.kingdom = l.kingdom.clone();
            }
            grp.total_visits = grp.total_visits.saturating_add(l.visits);
            grp.tiles.push(l.clone());
        }

        let mut mob_map: HashMap<(String, String), TerritoryMob> = HashMap::new();
        for m in self.world_db.mobs.values() {
            let region_key = if !m.region.is_empty() {
                m.region.clone()
            } else if !m.location_name.is_empty() {
                m.location_name.clone()
            } else {
                continue;
            };
            map.entry(region_key.clone())
                .or_insert_with(|| TerritoryGroup {
                    name: region_key.clone(),
                    kingdom: String::new(),
                    tiles: Vec::new(),
                    total_visits: 0,
                    min_level: 0,
                    max_level: 0,
                    mobs: Vec::new(),
                });
            let entry = mob_map
                .entry((region_key, m.mob_name.clone()))
                .or_insert_with(|| TerritoryMob {
                    mob_name: m.mob_name.clone(),
                    min_level: 0,
                    max_level: 0,
                    total_seen: 0,
                    tiles: Vec::new(),
                    drops: Vec::new(),
                });
            entry.total_seen = entry.total_seen.saturating_add(m.seen_count);
            if m.min_level > 0 && (entry.min_level == 0 || m.min_level < entry.min_level) {
                entry.min_level = m.min_level;
            }
            if m.max_level > entry.max_level {
                entry.max_level = m.max_level;
            }
            entry
                .tiles
                .push((m.location_id, m.location_name.clone(), m.seen_count));
        }

        for ((region_key, _), mut tm) in mob_map {
            tm.tiles
                .sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
            tm.drops = self
                .world_db
                .drops
                .values()
                .filter(|d| d.mob_name == tm.mob_name)
                .cloned()
                .collect();
            tm.drops.sort_by(|a, b| {
                b.count
                    .cmp(&a.count)
                    .then_with(|| a.item_name.cmp(&b.item_name))
            });
            if let Some(grp) = map.get_mut(&region_key) {
                if tm.min_level > 0 && (grp.min_level == 0 || tm.min_level < grp.min_level) {
                    grp.min_level = tm.min_level;
                }
                if tm.max_level > grp.max_level {
                    grp.max_level = tm.max_level;
                }
                grp.mobs.push(tm);
            }
        }

        let mut territories: Vec<TerritoryGroup> = map
            .into_values()
            .filter_map(|mut grp| {
                grp.tiles.sort_by(|a, b| {
                    b.visits
                        .cmp(&a.visits)
                        .then_with(|| a.location_id.cmp(&b.location_id))
                });
                grp.mobs.sort_by(|a, b| match (a.min_level == 0, b.min_level == 0) {
                    (true, true) => a.mob_name.to_lowercase().cmp(&b.mob_name.to_lowercase()),
                    (true, false) => std::cmp::Ordering::Greater,
                    (false, true) => std::cmp::Ordering::Less,
                    (false, false) => a
                        .min_level
                        .cmp(&b.min_level)
                        .then_with(|| a.mob_name.to_lowercase().cmp(&b.mob_name.to_lowercase())),
                });
                if !q.is_empty() {
                    let matched = grp.name.to_lowercase().contains(q)
                        || grp.kingdom.to_lowercase().contains(q)
                        || grp.tiles.iter().any(|t| {
                            t.location_name.to_lowercase().contains(q)
                                || t.location_id.to_string().contains(q)
                        })
                        || grp.mobs.iter().any(|m| {
                            m.mob_name.to_lowercase().contains(q)
                                || (m.min_level > 0 && m.min_level.to_string().contains(q))
                                || m.drops.iter().any(|d| d.item_name.to_lowercase().contains(q))
                        });
                    if !matched {
                        return None;
                    }
                }
                Some(grp)
            })
            .collect();

        let asc = self.loc_sort_asc;
        territories.sort_by(|a, b| {
            let ord = match self.loc_sort {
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
                LocSort::Visits => a.total_visits.cmp(&b.total_visits),
            };
            if asc { ord } else { ord.reverse() }
        });

        territories
    }

    fn render_world_territories(&mut self, ui: &mut Ui, q: &str) {
        let territories = self.build_territories(q);
        let auto_open = territories.len() <= 2;

        card_titled(
            ui,
            &format!("Territories ({})", territories.len()),
            |ui| {
                sort_header(ui, "Visits", LocSort::Visits, &mut self.loc_sort, &mut self.loc_sort_asc, false);
                sort_header(ui, "Name", LocSort::Territory, &mut self.loc_sort, &mut self.loc_sort_asc, true);
                sort_header(ui, "Level", LocSort::Level, &mut self.loc_sort, &mut self.loc_sort_asc, true);
                sort_header(ui, "Mobs", LocSort::Mobs, &mut self.loc_sort, &mut self.loc_sort_asc, false);
                label_nowrap(ui, small("Sort:", TEXT_FAINT));
            },
            |ui| {
                if territories.is_empty() {
                    empty_state(
                        ui,
                        icons::MAP_TRIFOLD,
                        "No territories recorded",
                        "Walk around in-game to build your personal territory and tile codex.",
                    );
                    return;
                }

                egui::ScrollArea::vertical()
                    .id_salt("world_territories_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        for grp in &territories {
                            let lvl_str = format_level_range(grp.min_level, grp.max_level)
                                .map(|s| format!("  [{s}]"))
                                .unwrap_or_default();
                            let header = format!(
                                "{}{}  •  {} mobs  •  {} tiles",
                                grp.name,
                                lvl_str,
                                grp.mobs.len(),
                                grp.tiles.len()
                            );

                            egui::CollapsingHeader::new(RichText::new(header).strong().color(
                                if !grp.mobs.is_empty() { TEXT } else { TEXT_DIM },
                            ))
                            .id_salt(("world_territory", &grp.name))
                            .default_open(auto_open)
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    if !grp.kingdom.is_empty() {
                                        pill(ui, format!("Kingdom: {}", grp.kingdom), VIOLET);
                                    }
                                    if let Some(first_tile) = grp.tiles.first() {
                                        if loc_chip(ui, first_tile.location_id)
                                            .on_hover_text(format!(
                                                "Go to #{} ({}) in {}",
                                                first_tile.location_id,
                                                first_tile.location_name,
                                                grp.name
                                            ))
                                            .clicked()
                                        {
                                            self.pending.push(UiAction::MoveTo(
                                                first_tile.location_id,
                                                format!(
                                                    "{} ({})",
                                                    first_tile.location_name, grp.name
                                                ),
                                            ));
                                        }
                                    }
                                });

                                ui.add_space(4.0);

                                if grp.mobs.is_empty() {
                                    label_nowrap(
                                        ui,
                                        small("No mobs seen in this territory yet.", TEXT_FAINT),
                                    );
                                } else {
                                    egui::Grid::new(("territory_mobs_grid", &grp.name))
                                        .num_columns(5)
                                        .striped(true)
                                        .spacing([12.0, 4.0])
                                        .show(ui, |ui| {
                                            header_text(ui, "Mob");
                                            header_text(ui, "Level");
                                            header_text(ui, "Seen");
                                            header_text(ui, "Tile");
                                            header_text(ui, "Drops");
                                            ui.end_row();

                                            for m in &grp.mobs {
                                                label_nowrap(
                                                    ui,
                                                    RichText::new(&m.mob_name).color(AMBER),
                                                );
                                                if let Some(lvl) =
                                                    format_level_range(m.min_level, m.max_level)
                                                {
                                                    label_nowrap(ui, mono(lvl, GOLD));
                                                } else {
                                                    dash(ui);
                                                }
                                                label_nowrap(
                                                    ui,
                                                    mono(format!("{}x", m.total_seen), TEXT_DIM),
                                                );

                                                if let Some((best_id, best_loc, _)) = m.tiles.first()
                                                {
                                                    let mut tip = format!(
                                                        "Go to #{best_id} ({best_loc})\nSeen on {} tile(s):",
                                                        m.tiles.len()
                                                    );
                                                    for (tid, tname, cnt) in m.tiles.iter().take(8) {
                                                        tip.push_str(&format!(
                                                            "\n  #{tid} {tname} ({cnt}x)"
                                                        ));
                                                    }
                                                    if loc_chip(ui, *best_id)
                                                        .on_hover_text(tip)
                                                        .clicked()
                                                    {
                                                        self.pending.push(UiAction::MoveTo(
                                                            *best_id,
                                                            format!(
                                                                "{} ({})",
                                                                m.mob_name, grp.name
                                                            ),
                                                        ));
                                                    }
                                                } else {
                                                    dash(ui);
                                                }

                                                if m.drops.is_empty() {
                                                    dash(ui);
                                                } else {
                                                    let joined: String = m
                                                        .drops
                                                        .iter()
                                                        .map(|d| {
                                                            if d.count > 0 {
                                                                format!(
                                                                    "{} (x{})",
                                                                    d.item_name, d.count
                                                                )
                                                            } else {
                                                                d.item_name.clone()
                                                            }
                                                        })
                                                        .collect::<Vec<_>>()
                                                        .join(", ");
                                                    label_trunc(ui, small(&joined, GREEN))
                                                        .on_hover_text(joined);
                                                }
                                                ui.end_row();
                                            }
                                        });
                                }

                                if !grp.tiles.is_empty() {
                                    ui.add_space(4.0);
                                    egui::CollapsingHeader::new(small(
                                        format!("Visited tiles ({})", grp.tiles.len()),
                                        TEXT_DIM,
                                    ))
                                    .id_salt(("territory_tiles", &grp.name))
                                    .show(ui, |ui| {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                                            for t in &grp.tiles {
                                                if loc_chip(ui, t.location_id)
                                                    .on_hover_text(format!(
                                                        "{} ({}, {}) • {} visits\nClick to go there",
                                                        t.location_name, t.x, t.y, t.visits
                                                    ))
                                                    .clicked()
                                                {
                                                    self.pending.push(UiAction::MoveTo(
                                                        t.location_id,
                                                        t.location_name.clone(),
                                                    ));
                                                }
                                            }
                                        });
                                    });
                                }
                            });
                        }
                    });
            },
        );
    }

    fn render_world_drops(&mut self, ui: &mut Ui, q: &str) {
        let mut drops: Vec<DropRecord> = self
            .world_db
            .drops
            .values()
            .filter(|d| {
                q.is_empty()
                    || d.item_name.to_lowercase().contains(q)
                    || d.mob_name.to_lowercase().contains(q)
                    || d.region.to_lowercase().contains(q)
                    || d.craft_use.to_lowercase().contains(q)
            })
            .cloned()
            .collect();

        let asc = self.drop_sort_asc;
        drops.sort_by(|a, b| {
            let ord = match self.drop_sort {
                DropSort::Item => a.item_name.to_lowercase().cmp(&b.item_name.to_lowercase()),
                DropSort::Mob => a.mob_name.to_lowercase().cmp(&b.mob_name.to_lowercase()),
                DropSort::Region => a.region.to_lowercase().cmp(&b.region.to_lowercase()),
                DropSort::Count => a
                    .count
                    .cmp(&b.count)
                    .then_with(|| a.item_name.to_lowercase().cmp(&b.item_name.to_lowercase())),
            };
            if asc { ord } else { ord.reverse() }
        });

        card_titled(
            ui,
            &format!("Mob Drops ({})", drops.len()),
            |_| {},
            |ui| {
                if drops.is_empty() {
                    empty_state(
                        ui,
                        icons::TREASURE_CHEST,
                        "No drops match your filter",
                        "Loot items after killing mobs to record live drops automatically.",
                    );
                    return;
                }

                let avail_h = ui.available_height().max(200.0);
                TableBuilder::new(ui)
                    .id_salt("world_drops_table")
                    .striped(true)
                    .resizable(true)
                    .vscroll(true)
                    .max_scroll_height(avail_h)
                    .cell_layout(Layout::left_to_right(Align::Center))
                    .column(Column::remainder().at_least(140.0).clip(true)) // Item
                    .column(Column::initial(130.0).at_least(90.0).clip(true)) // Mob
                    .column(Column::initial(130.0).at_least(80.0).clip(true)) // Region
                    .column(Column::initial(74.0).at_least(60.0).clip(true)) // Looted
                    .column(Column::initial(84.0).at_least(66.0).clip(true)) // Price
                    .header(26.0, |mut header| {
                        header.col(|ui| {
                            sort_header(ui, "Item", DropSort::Item, &mut self.drop_sort, &mut self.drop_sort_asc, true);
                        });
                        header.col(|ui| {
                            sort_header(ui, "Mob", DropSort::Mob, &mut self.drop_sort, &mut self.drop_sort_asc, true);
                        });
                        header.col(|ui| {
                            sort_header(ui, "Region", DropSort::Region, &mut self.drop_sort, &mut self.drop_sort_asc, true);
                        });
                        header.col(|ui| {
                            sort_header(ui, "Looted", DropSort::Count, &mut self.drop_sort, &mut self.drop_sort_asc, false);
                        });
                        header.col(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                header_text(ui, "Price");
                            });
                        });
                    })
                    .body(|body| {
                        body.rows(28.0, drops.len(), |mut row| {
                            let d = &drops[row.index()];
                            row.col(|ui| {
                                if icon_button(ui, icons::GLOBE, "Check live web price").clicked() {
                                    self.pending
                                        .push(UiAction::WebSearch(d.item_name.clone()));
                                }
                                let lbl = label_trunc(ui, RichText::new(&d.item_name).color(TEXT));
                                if !d.craft_use.is_empty() {
                                    lbl.on_hover_text(format!(
                                        "{}\nCrafts: {}",
                                        d.item_name, d.craft_use
                                    ));
                                } else {
                                    lbl.on_hover_text(&d.item_name);
                                }
                            });
                            row.col(|ui| {
                                label_trunc(ui, small(&d.mob_name, AMBER))
                                    .on_hover_text(&d.mob_name);
                            });
                            row.col(|ui| {
                                label_trunc(ui, small(&d.region, TEXT_DIM))
                                    .on_hover_text(&d.region);
                            });
                            row.col(|ui| {
                                if d.count > 0 {
                                    pill(ui, format!("x{}", d.count), GREEN);
                                } else {
                                    pill(ui, "codex", BLUE);
                                }
                            });
                            row.col(|ui| {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if let Some(ps) = self.price_db.summary_for_item(d.item_id) {
                                        label_nowrap(ui, mono(gold(ps.min_price), GOLD));
                                    } else {
                                        dash(ui);
                                    }
                                });
                            });
                        });
                    });
            },
        );
    }
}
