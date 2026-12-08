//! Overview tab: Live Session Command Center & Telemetry Dashboard.
//! Shows general character status, XP progress/ETA, readiness alerts, session KPIs,
//! interactive performance & combat vitals graphs, zone/wealth breakdowns,
//! live room targets, and session loot feed.

use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Layout, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};

use std::collections::{BTreeSet, HashMap};

use crate::app::mob_avatars::MobAvatarCache;
use crate::app::session::{format_compact, format_duration, SessionTracker};
use crate::app::state::{ActiveTab, UiAction};
use crate::app::tabs::gear::detect_build;
use crate::app::tabs::quests::RegionEntry;
use crate::app::tabs::world::{
    draw_territory_level_bar, draw_territory_map, format_level_range, level_difficulty_color,
    TileMarker, UnifiedTerritory, MAP_CHAMBER_SWATCH,
};
use crate::app::TrackerApp;
use crate::bestiary::BestiaryDb;
use crate::prices::PriceDb;
use crate::reader::{BagItem, GameSnapshot, InventoryItem, QuestInfo, QuestStatus};
use crate::world_db::{strip_mob_flags, WorldDb};
use crate::ui::charts::{self, ChartOptions, ChartSeries};
use crate::ui::icons;
use crate::ui::theme::*;
use crate::ui::widgets::*;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum PerfMetric {
    #[default]
    XpPerHour,
    GoldPerHour,
    TotalXp,
    TotalGold,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum TimeWindow {
    Min5,
    Min15,
    #[default]
    Session,
}

impl TimeWindow {
    fn secs(self) -> Option<f32> {
        match self {
            TimeWindow::Min5 => Some(5.0 * 60.0),
            TimeWindow::Min15 => Some(15.0 * 60.0),
            TimeWindow::Session => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum OverviewSubTab {
    #[default]
    Live,
    Analytics,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum BreakdownMode {
    #[default]
    Zones,
    Wealth,
}

#[derive(Default)]
pub struct OverviewUiState {
    pub subtab: OverviewSubTab,
    pub perf_metric: PerfMetric,
    pub time_window: TimeWindow,
    pub breakdown_mode: BreakdownMode,
    pub map_height: f32,

    // Generation-keyed caches to avoid per-frame allocations & scans
    cached_bag_key: (u64, u64),
    cached_bag_value: u64,

    cached_spark_gen: u64,
    cached_xp_spark: Vec<f64>,
    cached_gold_spark: Vec<f64>,

    cached_perf_key: (u64, PerfMetric, TimeWindow),
    cached_perf_pts: Vec<(f32, f64)>,
    cached_perf_peak: f64,
    cached_perf_current: f64,

    cached_vitals_gen: u64,
    cached_hp_pts: Vec<(f32, f64)>,
    cached_mp_pts: Vec<(f32, f64)>,

    // Overview current territory map floor selection (auto-follows player when they change region or z)
    map_z_override: Option<(String, i32)>,
    last_player_zone_z: (String, i32),
}

impl OverviewUiState {
    fn refresh_caches(
        &mut self,
        session: &SessionTracker,
        bag_items: &[BagItem],
        price_db: &PriceDb,
        inventory_gen: u64,
    ) {
        let bag_key = (inventory_gen, price_db.revision());
        if self.cached_bag_key != bag_key {
            self.cached_bag_key = bag_key;
            self.cached_bag_value = estimate_bag_value(bag_items, price_db);
        }

        if self.cached_spark_gen != session.perf_gen {
            self.cached_spark_gen = session.perf_gen;
            self.cached_xp_spark.clear();
            self.cached_gold_spark.clear();
            let start = session.perf_samples.len().saturating_sub(24);
            for s in session.perf_samples.iter().skip(start) {
                self.cached_xp_spark.push(s.xp_per_hr);
                self.cached_gold_spark.push(s.gold_per_hr);
            }
        }

        let perf_key = (session.perf_gen, self.perf_metric, self.time_window);
        if self.cached_perf_key != perf_key {
            self.cached_perf_key = perf_key;
            self.cached_perf_pts.clear();
            let now_secs = session.elapsed_secs();
            let cutoff = self
                .time_window
                .secs()
                .map(|w| (now_secs - w).max(0.0))
                .unwrap_or(0.0);
            let mut peak = f64::NEG_INFINITY;
            for s in session.perf_samples.iter().filter(|s| s.elapsed_secs >= cutoff) {
                let v = match self.perf_metric {
                    PerfMetric::XpPerHour => s.xp_per_hr,
                    PerfMetric::GoldPerHour => s.gold_per_hr,
                    PerfMetric::TotalXp => s.total_xp as f64,
                    PerfMetric::TotalGold => s.net_gold as f64,
                };
                if v > peak {
                    peak = v;
                }
                self.cached_perf_pts.push((s.elapsed_secs, v));
            }
            self.cached_perf_peak = peak;
            self.cached_perf_current = self.cached_perf_pts.last().map(|(_, v)| *v).unwrap_or(0.0);
        }

        if self.cached_vitals_gen != session.vitals_gen {
            self.cached_vitals_gen = session.vitals_gen;
            self.cached_hp_pts.clear();
            self.cached_mp_pts.clear();
            for v in &session.vitals_samples {
                self.cached_hp_pts.push((v.elapsed_secs, v.hp_pct as f64));
                self.cached_mp_pts.push((v.elapsed_secs, v.mp_pct as f64));
            }
        }
    }
}

impl TrackerApp {
    pub(crate) fn render_overview_tab(&mut self, ui: &mut Ui, snap: &GameSnapshot, wide: bool) {
        self.world_cache
            .ensure_fresh(&self.world_db, &self.bestiary_db, &self.price_db);
        let cur_territory_key = if !snap.location.region.is_empty() {
            snap.location.region.as_str()
        } else {
            snap.location.location_name.as_str()
        };
        let cur_territory = self.world_cache.get_territory(cur_territory_key).cloned();

        self.overview_ui.refresh_caches(
            &self.session,
            &self.bag_items,
            &self.price_db,
            self.inventory_gen,
        );
        let bag_value = self.overview_ui.cached_bag_value;
        let build_label = detect_build(snap).archetype.label();
        let mut reset_session = false;

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);

                // 1. Character Hero + XP Progress / ETA + Readiness Strip
                render_hero_card(
                    ui,
                    snap,
                    build_label,
                    bag_value,
                    &self.inventory_items,
                    &self.session,
                    self.auto_collect || self.auto_num0,
                    wide,
                    &mut self.pending,
                );

                // 2. Overview sub-tab switcher: Live (Location / Mobs / Quests) vs Graphs & Session
                ui.horizontal(|ui| {
                    segmented(
                        ui,
                        &mut self.overview_ui.subtab,
                        &[
                            (
                                OverviewSubTab::Live,
                                format!("{} Live", icons::COMPASS),
                            ),
                            (
                                OverviewSubTab::Analytics,
                                format!("{} Graphs & Session", icons::CHART_BAR),
                            ),
                        ],
                    );
                });

                let avail = ui.available_width();
                match self.overview_ui.subtab {
                    OverviewSubTab::Live => {
                        if wide && avail >= 680.0 {
                            let gap = 12.0;
                            let left_w = ((avail - gap) * 0.52).floor();
                            let right_w = (avail - gap - left_w).max(260.0);

                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;

                                ui.allocate_ui_with_layout(
                                    Vec2::new(left_w, 0.0),
                                    Layout::top_down(Align::LEFT),
                                    |ui| {
                                        ui.set_max_width(left_w);
                                        ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
                                        render_location_card(
                                            ui,
                                            snap,
                                            cur_territory.as_ref(),
                                            &mut self.overview_ui,
                                            wide,
                                            &mut self.pending,
                                        );
                                    },
                                );

                                ui.allocate_ui_with_layout(
                                    Vec2::new(right_w, 0.0),
                                    Layout::top_down(Align::LEFT),
                                    |ui| {
                                        ui.set_max_width(right_w);
                                        ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
                                        render_targets_card(
                                            ui,
                                            snap,
                                            self.selected_target,
                                            &self.bestiary_db,
                                            &mut self.mob_avatars,
                                            &mut self.pending,
                                        );
                                        render_ground_card(
                                            ui,
                                            snap,
                                            &self.ground_textures,
                                            &mut self.pending,
                                        );
                                        render_active_quests_card(
                                            ui,
                                            snap,
                                            &self.region_id_map,
                                            &self.world_db,
                                            &mut self.quests_ui.selected_id,
                                            &mut self.pending,
                                        );
                                    },
                                );
                            });
                        } else {
                            render_location_card(
                                ui,
                                snap,
                                cur_territory.as_ref(),
                                &mut self.overview_ui,
                                wide,
                                &mut self.pending,
                            );
                            render_targets_card(
                                ui,
                                snap,
                                self.selected_target,
                                &self.bestiary_db,
                                &mut self.mob_avatars,
                                &mut self.pending,
                            );
                            render_ground_card(
                                ui,
                                snap,
                                &self.ground_textures,
                                &mut self.pending,
                            );
                            render_active_quests_card(
                                ui,
                                snap,
                                &self.region_id_map,
                                &self.world_db,
                                &mut self.quests_ui.selected_id,
                                &mut self.pending,
                            );
                        }
                    }
                    OverviewSubTab::Analytics => {
                        render_session_kpi_strip(
                            ui,
                            &self.session,
                            &self.overview_ui.cached_xp_spark,
                            &self.overview_ui.cached_gold_spark,
                            &mut reset_session,
                        );
                        if wide && avail >= 680.0 {
                            let gap = 12.0;
                            let left_w = ((avail - gap) * 0.58).floor();
                            let right_w = (avail - gap - left_w).max(240.0);
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                ui.allocate_ui_with_layout(
                                    Vec2::new(left_w, 0.0),
                                    Layout::top_down(Align::LEFT),
                                    |ui| {
                                        ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
                                        render_performance_graph_card(
                                            ui,
                                            &self.session,
                                            &mut self.overview_ui,
                                        );
                                        render_vitals_timeline_card(
                                            ui,
                                            snap,
                                            &self.session,
                                            &self.overview_ui.cached_hp_pts,
                                            &self.overview_ui.cached_mp_pts,
                                        );
                                    },
                                );
                                ui.allocate_ui_with_layout(
                                    Vec2::new(right_w, 0.0),
                                    Layout::top_down(Align::LEFT),
                                    |ui| {
                                        ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
                                        render_breakdown_card(
                                            ui,
                                            snap,
                                            bag_value,
                                            &self.session,
                                            &mut self.overview_ui.breakdown_mode,
                                        );
                                        render_session_drops_card(
                                            ui,
                                            &self.session,
                                            &mut self.pending,
                                        );
                                    },
                                );
                            });
                        } else {
                            render_performance_graph_card(ui, &self.session, &mut self.overview_ui);
                            render_vitals_timeline_card(
                                ui,
                                snap,
                                &self.session,
                                &self.overview_ui.cached_hp_pts,
                                &self.overview_ui.cached_mp_pts,
                            );
                            render_breakdown_card(
                                ui,
                                snap,
                                bag_value,
                                &self.session,
                                &mut self.overview_ui.breakdown_mode,
                            );
                            render_session_drops_card(ui, &self.session, &mut self.pending);
                        }
                    }
                }
            });

        if reset_session {
            self.session.reset(Some(snap));
            self.notify(crate::app::state::EventKind::Info, "Session metrics reset");
        }
    }
}

fn estimate_bag_value(bag_items: &[BagItem], price_db: &PriceDb) -> u64 {
    bag_items
        .iter()
        .map(|b| {
            let unit = price_db
                .buy_summary_for_item(b.item_id)
                .map(|s| s.max_price)
                .or_else(|| {
                    price_db.market_info_for_item(b.item_id).and_then(|m| {
                        m.best_buy
                            .as_ref()
                            .map(|q| q.price)
                            .or_else(|| m.lowest_sell.as_ref().map(|q| q.price))
                    })
                })
                .unwrap_or(0);
            unit.saturating_mul(b.count as u64)
        })
        .sum()
}

#[allow(clippy::too_many_arguments)]
fn render_hero_card(
    ui: &mut Ui,
    snap: &GameSnapshot,
    build_label: &str,
    bag_value: u64,
    inventory_items: &[InventoryItem],
    session: &SessionTracker,
    automation_on: bool,
    wide: bool,
    actions: &mut Vec<UiAction>,
) {
    card(ui, |ui| {
        if wide && ui.available_width() >= 580.0 {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.horizontal(|ui| {
                        label_nowrap(
                            ui,
                            RichText::new(&snap.name)
                                .size(SIZE_DISPLAY)
                                .strong()
                                .color(TEXT),
                        );
                        pill(ui, format!("Lv. {}", snap.level), GOLD);
                        pill(ui, build_label, TEAL);
                    });
                    render_xp_progress_line(ui, snap, session, 320.0);
                });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    if bag_value > 0 {
                        stat_tile(ui, "Bag Est.", gold(bag_value), GREEN);
                        let (r, _) = ui.allocate_exact_size(Vec2::new(1.0, 32.0), Sense::hover());
                        ui.painter().rect_filled(r, 0, BORDER);
                    }
                    stat_tile(ui, "Bank", gold(snap.bank_gold), TEXT_DIM);
                    let (r, _) = ui.allocate_exact_size(Vec2::new(1.0, 32.0), Sense::hover());
                    ui.painter().rect_filled(r, 0, BORDER);
                    stat_tile(ui, "Gold", gold(snap.gold), GOLD);
                });
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                label_trunc(
                    ui,
                    RichText::new(&snap.name).size(19.0).strong().color(TEXT),
                );
                pill(ui, format!("Lv. {}", snap.level), GOLD);
                pill(ui, build_label, TEAL);
            });
            ui.add_space(4.0);
            render_xp_progress_line(ui, snap, session, ui.available_width().min(320.0));
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                stat_tile(ui, "Gold", gold(snap.gold), GOLD);
                stat_tile(ui, "Bank", gold(snap.bank_gold), TEXT_DIM);
                if bag_value > 0 {
                    stat_tile(ui, "Bag Est.", gold(bag_value), GREEN);
                }
            });
        }

        // Actionable Readiness Strip + Currencies
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);

            // 1. Bag carry weight chip
            let bag_w: i32 = inventory_items
                .iter()
                .map(|i| i.weight.max(0).saturating_mul(i.qty.max(1) as i32))
                .sum();
            let max_w = 100 + (snap.stats.str_stat.base + snap.stats.str_stat.guild).max(0) * 10;
            let w_pct = ((bag_w as f32 / max_w.max(1) as f32) * 100.0).round() as i32;
            let w_col = if w_pct >= 90 {
                RED
            } else if w_pct >= 75 {
                AMBER
            } else {
                TEXT_DIM
            };
            if readiness_chip(
                ui,
                &format!("{} Bag {}%", icons::BACKPACK, w_pct),
                w_col,
                "Open Inventory tab",
            ) {
                actions.push(UiAction::OpenTab(ActiveTab::Gear));
            }

            // 2. Lowest gear durability chip
            let lowest_dur = snap
                .gear
                .iter()
                .filter(|g| g.max_durability > 0)
                .map(|g| {
                    let pct = (g.durability as f32 / g.max_durability as f32 * 100.0).clamp(0.0, 100.0);
                    (pct, g.slot.as_str())
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((min_pct, slot_name)) = lowest_dur {
                let d_col = durability_color(min_pct);
                let label = if min_pct < 50.0 {
                    format!("{} {} {:.0}%", icons::WARNING, slot_name, min_pct)
                } else {
                    format!("{} Gear {:.0}%", icons::SHIELD, min_pct)
                };
                if readiness_chip(ui, &label, d_col, "Lowest equipped gear durability — click to inspect") {
                    actions.push(UiAction::OpenTab(ActiveTab::Gear));
                }
            }

            // 3. Timed buffs summary chip
            let timed_buffs: Vec<_> = snap
                .affects
                .iter()
                .filter(|a| a.remaining_secs > 0)
                .collect();
            if !timed_buffs.is_empty() {
                let soonest = timed_buffs
                    .iter()
                    .min_by_key(|a| a.remaining_secs)
                    .copied();
                let (b_label, b_col) = if let Some(s) = soonest {
                    let col = if s.remaining_secs < 120 { AMBER } else { VIOLET };
                    (
                        format!(
                            "{} {} buffs • {} {}",
                            icons::SPARKLE,
                            timed_buffs.len(),
                            s.name,
                            format_duration(s.remaining_secs as u64)
                        ),
                        col,
                    )
                } else {
                    (format!("{} {} buffs", icons::SPARKLE, timed_buffs.len()), VIOLET)
                };
                if readiness_chip(ui, &b_label, b_col, "Open Stats & Buffs tab") {
                    actions.push(UiAction::OpenTab(ActiveTab::Stats));
                }
            }

            // 4. Automation indicator
            if automation_on {
                pill(ui, format!("{} Auto Active", icons::LIGHTNING), GREEN);
            }

            // 5. Special currencies
            for (cname, val) in &snap.currencies {
                pill(ui, format!("{cname}: {}", format_num(*val)), TEAL);
            }
        });
    });
}

fn readiness_chip(ui: &mut Ui, text: &str, color: Color32, tooltip: &str) -> bool {
    let btn = egui::Button::new(RichText::new(text).size(11.0).color(color))
        .fill(tint(color, 0.14))
        .stroke(Stroke::new(1.0_f32, tint(color, 0.30)))
        .corner_radius(CornerRadius::same(9))
        .min_size(Vec2::new(0.0, 20.0));
    ui.add(btn)
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tooltip)
        .clicked()
}

fn render_xp_progress_line(ui: &mut Ui, snap: &GameSnapshot, session: &SessionTracker, bar_w: f32) {
    if snap.vitals.exp_max > 0 {
        let cur = snap.vitals.exp_cur;
        let max = snap.vitals.exp_max;
        let ratio = (cur as f32 / max as f32).clamp(0.0, 1.0);
        let pct = ratio * 100.0;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            progress(ui, ratio, GOLD, bar_w.min(180.0), 7.0);
            label_nowrap(
                ui,
                mono(
                    format!("{} / {} ({pct:.1}%)", format_num(cur), format_num(max)),
                    TEXT_DIM,
                )
                .size(11.5),
            );
            if let Some(eta) = session.eta_to_level_secs(snap) {
                pill(ui, format!("ETA {}", format_duration(eta)), GREEN);
            }
        });
    } else {
        label_nowrap(
            ui,
            mono(
                format!("XP {}", format_num(snap.experience.max(0) as u64)),
                TEXT_DIM,
            ),
        );
    }
}

fn render_session_kpi_strip(
    ui: &mut Ui,
    session: &SessionTracker,
    xp_spark: &[f64],
    gold_spark: &[f64],
    reset_clicked: &mut bool,
) {
    let elapsed = session.elapsed_secs().max(0.0) as u64;
    let xp_hr = session.xp_per_hr();
    let gold_hr = session.gold_per_hr();

    card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(16.0, 8.0);

            // Tile 1: Session Time
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                label_nowrap(ui, small("SESSION", TEXT_FAINT));
                label_nowrap(
                    ui,
                    RichText::new(format_duration(elapsed))
                        .size(17.0)
                        .strong()
                        .color(TEXT),
                );
                label_nowrap(
                    ui,
                    small(format!("{} rooms • ~{} kills", session.rooms_visited, session.est_kills), TEXT_DIM),
                );
            });

            kpi_divider(ui);

            // Tile 2: XP / hr + Sparkline
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    label_nowrap(ui, small("XP / HOUR", TEXT_FAINT));
                    label_nowrap(
                        ui,
                        RichText::new(format!("{} / hr", format_compact(xp_hr)))
                            .size(17.0)
                            .strong()
                            .color(GREEN),
                    );
                    label_nowrap(
                        ui,
                        small(format!("+{} XP", format_num(session.total_xp_gained)), TEXT_DIM),
                    );
                });
                charts::mini_sparkline(ui, xp_spark, GREEN, Vec2::new(64.0, 26.0));
            });

            kpi_divider(ui);

            // Tile 3: Gold / hr + Sparkline
            let g_col = if session.net_gold_delta < 0 { RED } else { GOLD };
            let net_sign = if session.net_gold_delta >= 0 { "+" } else { "" };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    label_nowrap(ui, small("GOLD / HOUR", TEXT_FAINT));
                    label_nowrap(
                        ui,
                        RichText::new(format!("{} / hr", format_compact(gold_hr)))
                            .size(17.0)
                            .strong()
                            .color(g_col),
                    );
                    label_nowrap(
                        ui,
                        small(
                            format!("{net_sign}{} g", format_compact(session.net_gold_delta as f64)),
                            TEXT_DIM,
                        ),
                    );
                });
                charts::mini_sparkline(ui, gold_spark, g_col, Vec2::new(64.0, 26.0));
            });

            kpi_divider(ui);

            // Tile 4: Session Drops
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                label_nowrap(ui, small("SESSION LOOT", TEXT_FAINT));
                label_nowrap(
                    ui,
                    RichText::new(format!("{} drops", session.total_drop_count))
                        .size(17.0)
                        .strong()
                        .color(AMBER),
                );
                let val_txt = if session.total_drop_value > 0 {
                    format!("~{} g est.", format_compact(session.total_drop_value as f64))
                } else {
                    "No priced drops yet".into()
                };
                label_nowrap(ui, small(val_txt, TEXT_DIM));
            });

            // Right-aligned Reset button
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ghost_button(
                    ui,
                    format!("{} Reset", icons::ARROW_COUNTER_CLOCKWISE),
                    TEXT_DIM,
                )
                .on_hover_text("Reset session timer, graphs, and loot counters")
                .clicked()
                {
                    *reset_clicked = true;
                }
            });
        });
    });
}

fn kpi_divider(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(1.0, 38.0), Sense::hover());
    ui.painter().rect_filled(r, 0, BORDER);
}

fn render_performance_graph_card(
    ui: &mut Ui,
    session: &SessionTracker,
    state: &mut OverviewUiState,
) {
    let now_secs = session.elapsed_secs();
    let (label, color, unit_suffix): (&str, Color32, &str) = match state.perf_metric {
        PerfMetric::XpPerHour => ("XP/hr", GREEN, " /hr"),
        PerfMetric::GoldPerHour => ("Gold/hr", GOLD, " g/hr"),
        PerfMetric::TotalXp => ("Total XP", TEAL, " XP"),
        PerfMetric::TotalGold => ("Net Gold", AMBER, " g"),
    };

    let has_points = state.cached_perf_pts.len() >= 2;
    let peak = state.cached_perf_peak;
    let current = state.cached_perf_current;

    card_titled(
        ui,
        "Session Performance",
        |ui| {
            if has_points {
                pill(ui, format!("Peak {}", format_compact(peak)), TEXT_DIM);
                pill(ui, format!("Now {}", format_compact(current)), color);
            }
        },
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                segmented(
                    ui,
                    &mut state.perf_metric,
                    &[
                        (PerfMetric::XpPerHour, "XP/hr".into()),
                        (PerfMetric::GoldPerHour, "Gold/hr".into()),
                        (PerfMetric::TotalXp, "Total XP".into()),
                        (PerfMetric::TotalGold, "Net Gold".into()),
                    ],
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    segmented(
                        ui,
                        &mut state.time_window,
                        &[
                            (TimeWindow::Min5, "5m".into()),
                            (TimeWindow::Min15, "15m".into()),
                            (TimeWindow::Session, "All".into()),
                        ],
                    );
                });
            });
            ui.add_space(6.0);

            let series = [ChartSeries {
                label,
                color,
                points: &state.cached_perf_pts,
                unit_suffix,
            }];
            charts::area_chart(
                ui,
                "overview_perf_chart",
                &series,
                ChartOptions {
                    height: 162.0,
                    fixed_y: None,
                    y_suffix: "",
                    show_area_fill: true,
                    now_secs,
                },
            );
        },
    );
}

fn render_vitals_timeline_card(
    ui: &mut Ui,
    snap: &GameSnapshot,
    session: &SessionTracker,
    hp_pts: &[(f32, f64)],
    mp_pts: &[(f32, f64)],
) {
    let max_hp = snap.vitals.max_hp.max(snap.stats.hp_total).max(1);
    let cur_hp = if snap.vitals.max_hp > 0 {
        snap.vitals.cur_hp
    } else {
        max_hp
    };
    let max_mp = snap.vitals.max_mp.max(snap.stats.mp_total).max(1);
    let cur_mp = if snap.vitals.max_mp > 0 {
        snap.vitals.cur_mp
    } else {
        max_mp
    };

    card_titled(
        ui,
        "Combat Vitals Timeline (2m)",
        |ui| {
            pill(ui, format!("MP {cur_mp}/{max_mp}"), BLUE);
            pill(ui, format!("HP {cur_hp}/{max_hp}"), RED);
        },
        |ui| {
            let series = [
                ChartSeries {
                    label: "HP",
                    color: RED,
                    points: hp_pts,
                    unit_suffix: "%",
                },
                ChartSeries {
                    label: "MP",
                    color: BLUE,
                    points: mp_pts,
                    unit_suffix: "%",
                },
            ];
            charts::area_chart(
                ui,
                "overview_vitals_chart",
                &series,
                ChartOptions {
                    height: 126.0,
                    fixed_y: Some((0.0, 100.0)),
                    y_suffix: "%",
                    show_area_fill: true,
                    now_secs: session.elapsed_secs(),
                },
            );
        },
    );
}

fn render_breakdown_card(
    ui: &mut Ui,
    snap: &GameSnapshot,
    bag_value: u64,
    session: &SessionTracker,
    mode: &mut BreakdownMode,
) {
    let active_mode = *mode;
    card_titled(
        ui,
        "Session Breakdown",
        |ui| {
            segmented(
                ui,
                mode,
                &[
                    (BreakdownMode::Zones, "Zones".into()),
                    (BreakdownMode::Wealth, "Wealth".into()),
                ],
            );
        },
        |ui| match active_mode {
            BreakdownMode::Zones => {
                let zones = session.top_zones();
                if zones.is_empty() {
                    empty_state(
                        ui,
                        icons::MAP_TRIFOLD,
                        "No zone telemetry yet",
                        "Explore and fight mobs to compare XP/hr across hunting grounds.",
                    );
                    return;
                }
                let max_xp = zones.iter().map(|z| z.xp_gained).max().unwrap_or(1).max(1) as f32;
                let max_t = zones
                    .iter()
                    .map(|z| z.secs_spent)
                    .fold(1.0_f32, f32::max)
                    .max(1.0);
                ui.spacing_mut().item_spacing.y = 8.0;
                for z in zones.into_iter().take(5) {
                    let ratio = if z.xp_gained > 0 {
                        z.xp_gained as f32 / max_xp
                    } else {
                        z.secs_spent / max_t
                    };
                    let val_txt = if z.xp_gained > 0 {
                        format!("+{} XP", format_compact(z.xp_gained as f64))
                    } else {
                        format_duration(z.secs_spent as u64)
                    };
                    let sub_txt = format!(
                        "{} • {}/hr • {} drops",
                        format_duration(z.secs_spent as u64),
                        format_compact(z.xp_per_hr()),
                        z.drops
                    );
                    charts::horizontal_bar_row(ui, &z.region, &val_txt, &sub_txt, ratio, TEAL);
                }
            }
            BreakdownMode::Wealth => {
                let total = snap
                    .gold
                    .saturating_add(snap.bank_gold)
                    .saturating_add(bag_value);
                let segments = [
                    ("Pocket Gold", snap.gold, GOLD),
                    ("Bank Gold", snap.bank_gold, BLUE),
                    ("Est. Bag Value", bag_value, GREEN),
                ];
                ui.horizontal(|ui| {
                    label_nowrap(ui, small("TOTAL NET WORTH", TEXT_FAINT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        label_nowrap(ui, mono(gold(total), GOLD).strong().size(14.0));
                    });
                });
                ui.add_space(4.0);
                charts::stacked_wealth_bar(ui, &segments, 12.0);
                ui.add_space(8.0);
                let denom = total.max(1) as f32;
                ui.spacing_mut().item_spacing.y = 6.0;
                for (name, val, col) in segments {
                    let pct = val as f32 / denom * 100.0;
                    charts::horizontal_bar_row(
                        ui,
                        name,
                        &gold(val),
                        &format!("{pct:.1}%"),
                        val as f32 / denom,
                        col,
                    );
                }
            }
        },
    );
}

fn render_location_card(
    ui: &mut Ui,
    snap: &GameSnapshot,
    territory: Option<&UnifiedTerritory>,
    overview_ui: &mut OverviewUiState,
    wide: bool,
    actions: &mut Vec<UiAction>,
) {
    let loc = &snap.location;
    let multi_level = territory.map(|t| t.levels.len() > 1).unwrap_or(false);
    let coords_str = if multi_level || loc.z != 0 {
        format!("({}, {}, L{})", loc.x, loc.y, loc.z)
    } else {
        format!("({}, {})", loc.x, loc.y)
    };

    let mut local_actions: Vec<UiAction> = Vec::new();
    let mut header_actions: Vec<UiAction> = Vec::new();

    card_titled(
        ui,
        "Location",
        |ui| {
            if let Some(t) = territory {
                if ghost_button(ui, format!("{} Atlas", icons::MAP_TRIFOLD), TEXT_DIM)
                    .on_hover_text("Open current territory in World Codex")
                    .clicked()
                {
                    header_actions.push(UiAction::OpenTerritory(t.name.clone()));
                }
            }
            if loc.location_id > 0
                && loc_chip(ui, loc.location_id)
                    .on_hover_text("Copy current location #ID")
                    .clicked()
            {
                header_actions.push(UiAction::MoveTo(
                    loc.location_id,
                    loc.location_name.clone(),
                ));
            }
            label_nowrap(ui, mono(coords_str, TEXT_DIM));
        },
        |ui| {
            ui.horizontal_wrapped(|ui| {
                label_trunc(
                    ui,
                    RichText::new(if loc.location_name.is_empty() {
                        "Unknown Location"
                    } else {
                        &loc.location_name
                    })
                    .size(SIZE_TITLE)
                    .strong()
                    .color(TEXT),
                );
                if let Some(t) = territory {
                    if let Some(lvl) = format_level_range(t.min_level, t.max_level) {
                        let pl = (snap.level > 0).then_some(snap.level);
                        pill(ui, lvl, level_difficulty_color(t.min_level, pl));
                    }
                }
            });
            let parts: Vec<&str> = [
                loc.world.as_str(),
                loc.kingdom.as_str(),
                loc.region.as_str(),
            ]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect();
            if !parts.is_empty() {
                label_trunc(ui, small(parts.join("  ›  "), TEXT_DIM));
            }

            if loc.exit_up > 0 || loc.exit_down > 0 {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                    let format_stair_btn = |dest_id: i32| -> (String, String) {
                        if let Some(et) = territory.and_then(|t| t.exit_targets.get(&dest_id)) {
                            let same_region = territory
                                .map(|t| et.region.eq_ignore_ascii_case(&t.name))
                                .unwrap_or(false);
                            let short = if !same_region && !et.region.is_empty() {
                                et.region.clone()
                            } else {
                                format!("L{}", et.z)
                            };
                            let full = if !same_region && !et.region.is_empty() {
                                if et.location_name.is_empty() {
                                    format!("{} (#{dest_id})", et.region)
                                } else {
                                    format!("{} - {} (#{dest_id})", et.location_name, et.region)
                                }
                            } else if !et.location_name.is_empty() {
                                format!("{} (L{}, #{dest_id})", et.location_name, et.z)
                            } else {
                                format!("L{} (#{dest_id})", et.z)
                            };
                            (short, full)
                        } else {
                            (format!("#{dest_id}"), format!("#{dest_id}"))
                        }
                    };

                    if loc.exit_up > 0 {
                        let (short, full) = format_stair_btn(loc.exit_up);
                        let btn = egui::Button::new(
                            RichText::new(format!("{} Up - {}", icons::ARROW_UP, short))
                                .size(11.0)
                                .strong()
                                .color(GREEN),
                        )
                        .fill(tint(GREEN, 0.14))
                        .stroke(Stroke::new(1.0_f32, tint(GREEN, 0.55)))
                        .corner_radius(CornerRadius::same(5))
                        .min_size(Vec2::new(0.0, 21.0));
                        if ui
                            .add(btn)
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(format!("Go Up -> {full}  (Key: U / PageUp)"))
                            .clicked()
                        {
                            local_actions.push(UiAction::MoveTo(loc.exit_up, full));
                        }
                    }

                    if loc.exit_down > 0 {
                        let (short, full) = format_stair_btn(loc.exit_down);
                        let btn = egui::Button::new(
                            RichText::new(format!("{} Down - {}", icons::ARROW_DOWN, short))
                                .size(11.0)
                                .strong()
                                .color(GREEN),
                        )
                        .fill(tint(GREEN, 0.14))
                        .stroke(Stroke::new(1.0_f32, tint(GREEN, 0.55)))
                        .corner_radius(CornerRadius::same(5))
                        .min_size(Vec2::new(0.0, 21.0));
                        if ui
                            .add(btn)
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(format!("Go Down -> {full}  (Key: D / PageDown)"))
                            .clicked()
                        {
                            local_actions.push(UiAction::MoveTo(loc.exit_down, full));
                        }
                    }
                });
            }

            if let Some(t) = territory.filter(|t| !t.tiles.is_empty()) {
                ui.add_space(6.0);

                // Auto-follow player when they change region or floor (z) in-game
                let cur_zone_z = (t.name.to_lowercase(), loc.z);
                if overview_ui.last_player_zone_z != cur_zone_z {
                    overview_ui.last_player_zone_z = cur_zone_z.clone();
                    overview_ui.map_z_override = None;
                }

                let player_z = t.player_level(loc.location_id).or(Some(loc.z));
                let selected_z = overview_ui
                    .map_z_override
                    .as_ref()
                    .filter(|(r, z)| r.eq_ignore_ascii_case(&t.name) && t.levels.contains(z))
                    .map(|(_, z)| *z)
                    .unwrap_or_else(|| t.default_level(loc.location_id));

                if let Some(new_z) = draw_territory_level_bar(ui, &t.levels, selected_z, player_z) {
                    overview_ui.map_z_override = Some((t.name.clone(), new_z));
                }

                let map_w = ui.available_width().max(180.0);
                let default_h = if wide { 236.0 } else { 200.0 };
                let map_h = if overview_ui.map_height > 0.0 {
                    overview_ui.map_height.clamp(120.0, 560.0)
                } else {
                    default_h
                };
                let (mr, _) = ui.allocate_exact_size(Vec2::new(map_w, map_h), Sense::hover());
                if let Some((tid, tname)) = draw_territory_map(
                    ui,
                    mr,
                    t,
                    loc.location_id,
                    Some(selected_z),
                    None,
                    &snap.active_path,
                    true,
                ) {
                    local_actions.push(UiAction::MoveTo(tid, format!("{tname} ({})", t.name)));
                }

                // Vertical drag-to-resize handle for the Overview map
                let (grip_r, grip_resp) =
                    ui.allocate_exact_size(Vec2::new(map_w, 9.0), Sense::click_and_drag());
                if grip_resp.dragged() {
                    let next = (map_h + grip_resp.drag_delta().y).clamp(120.0, 560.0);
                    overview_ui.map_height = next;
                }
                if grip_resp.double_clicked() {
                    overview_ui.map_height = 0.0;
                }
                let grip_active = grip_resp.hovered() || grip_resp.dragged();
                if grip_active {
                    ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
                }
                let pill_r = Rect::from_center_size(grip_r.center(), Vec2::new(38.0, 3.0));
                ui.painter().rect_filled(
                    pill_r,
                    CornerRadius::same(2),
                    if grip_resp.dragged() {
                        GOLD
                    } else if grip_resp.hovered() {
                        TEXT_DIM
                    } else {
                        BORDER_HI
                    },
                );
                grip_resp.on_hover_text("Drag to resize map  |  Double-click to reset");

                // Compact legend strip for current floor
                let mut present_markers: BTreeSet<TileMarker> = BTreeSet::new();
                for tile in &t.tiles {
                    if t.levels.len() > 1 && tile.z != selected_z {
                        continue;
                    }
                    let has_shop = t.tile_shops.contains_key(&tile.location_id);
                    if let Some(mk) = TileMarker::classify(tile, has_shop) {
                        present_markers.insert(mk);
                    }
                }
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
                    for (col, lbl) in [
                        (TEAL, "You"),
                        (AMBER, "Mob"),
                        (MAP_CHAMBER_SWATCH, "Room"),
                    ] {
                        legend_dot(ui, col, lbl);
                    }
                    for mk in &present_markers {
                        legend_icon(ui, mk.icon(), mk.color(), mk.label());
                    }
                });
            }
        },
    );
    actions.extend(header_actions);
    actions.extend(local_actions);
}

fn render_targets_card(
    ui: &mut Ui,
    snap: &GameSnapshot,
    selected_target: usize,
    bestiary_db: &BestiaryDb,
    mob_avatars: &mut MobAvatarCache,
    actions: &mut Vec<UiAction>,
) {
    let title = format!("Targets in Room ({})", snap.targets.len());
    let mut attack_first = false;
    card_titled(
        ui,
        &title,
        |ui| {
            if !snap.targets.is_empty()
                && ghost_button(ui, format!("{} Target #1", icons::CROSSHAIR), AMBER)
                    .on_hover_text("Click the first target in the game window")
                    .clicked()
            {
                attack_first = true;
            }
        },
        |ui| {
            if snap.targets.is_empty() {
                empty_state(
                    ui,
                    icons::CROSSHAIR,
                    "Room is clear",
                    "No mobs or players detected in the current room.",
                );
                return;
            }

            ui.spacing_mut().item_spacing.y = 4.0;
            for (i, t) in snap.targets.iter().enumerate() {
                let selected = i == selected_target;
                let row_bg = if selected {
                    SURFACE_SEL
                } else {
                    Color32::from_rgb(0x1A, 0x1D, 0x26)
                };
                let row_stroke = if selected {
                    Stroke::new(1.0_f32, mix(BORDER, GOLD, 0.5))
                } else {
                    Stroke::new(1.0_f32, BORDER)
                };

                let frame_resp = egui::Frame::NONE
                    .fill(row_bg)
                    .stroke(row_stroke)
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            pill(
                                ui,
                                format!("{}", t.index),
                                if selected { GOLD } else { TEXT_DIM },
                            );

                            let is_mob_row = t.is_mob && !t.label.starts_with("pers ");
                            let portrait_tex = if is_mob_row {
                                let clean_raw = strip_mob_flags(&t.label);
                                let clean_name = match clean_raw.rfind('[') {
                                    Some(open) if clean_raw.ends_with(']') => {
                                        clean_raw[..open].trim()
                                    }
                                    _ => clean_raw.trim(),
                                };
                                let avatar_id = bestiary_db
                                    .mobs
                                    .values()
                                    .find(|m| m.name.eq_ignore_ascii_case(clean_name))
                                    .map(|m| m.avatar_id)
                                    .unwrap_or(0);
                                mob_avatars.get_or_request(clean_name, avatar_id)
                            } else {
                                None
                            };

                            if let Some(tex) = portrait_tex {
                                let (img_rect, _) =
                                    ui.allocate_exact_size(Vec2::new(26.0, 34.0), Sense::hover());
                                ui.painter().image(
                                    tex,
                                    img_rect,
                                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                                ui.painter().rect_stroke(
                                    img_rect,
                                    CornerRadius::same(4),
                                    Stroke::new(
                                        1.0_f32,
                                        if selected { GOLD } else { BORDER_HI },
                                    ),
                                    StrokeKind::Inside,
                                );
                            } else {
                                let kind_icon = if is_mob_row {
                                    icons::SWORD
                                } else {
                                    icons::USER
                                };
                                label_nowrap(
                                    ui,
                                    RichText::new(kind_icon)
                                        .size(12.5)
                                        .color(if t.is_mob { AMBER } else { BLUE }),
                                );
                            }

                            let name_rt = RichText::new(&t.label).color(if selected {
                                TEXT
                            } else {
                                Color32::from_rgb(0xD2, 0xD7, 0xE2)
                            });
                            let name_rt = if selected { name_rt.strong() } else { name_rt };
                            label_trunc(ui, name_rt);

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if t.level > 0 {
                                    pill(ui, format!("Lv. {}", t.level), TEXT_DIM);
                                }
                            });
                        });
                    })
                    .response;

                if selected {
                    let bar = Rect::from_min_max(
                        egui::pos2(frame_resp.rect.left() + 1.0, frame_resp.rect.top() + 5.0),
                        egui::pos2(frame_resp.rect.left() + 4.0, frame_resp.rect.bottom() - 5.0),
                    );
                    ui.painter().rect_filled(bar, CornerRadius::same(2), GOLD);
                }

                let interact = ui.interact(
                    frame_resp.rect,
                    ui.make_persistent_id(("target_row", i)),
                    Sense::click(),
                );
                if interact.hovered() && !selected {
                    ui.painter().rect_stroke(
                        frame_resp.rect,
                        CornerRadius::same(7),
                        Stroke::new(1.0_f32, mix(BORDER_HI, GOLD, 0.45)),
                        StrokeKind::Inside,
                    );
                }
                if interact
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(format!("Click to target [{}] {}", t.index, t.label))
                    .clicked()
                {
                    actions.push(UiAction::ClickTarget(i));
                }
            }
        },
    );
    if attack_first {
        actions.push(UiAction::ClickTarget(0));
    }
}

fn render_ground_card(
    ui: &mut Ui,
    snap: &GameSnapshot,
    ground_textures: &HashMap<String, (u64, egui::TextureHandle)>,
    actions: &mut Vec<UiAction>,
) {
    let title = format!("On Ground ({})", snap.ground_items.len());
    let mut collect_first = false;
    card_titled(
        ui,
        &title,
        |ui| {
            if !snap.ground_items.is_empty()
                && ghost_button(ui, format!("{} Collect (G)", icons::PACKAGE), GREEN)
                    .on_hover_text(
                        "Pick up the first item on the ground (or press G while focused here to collect all)",
                    )
                    .clicked()
            {
                collect_first = true;
            }
        },
        |ui| {
            if snap.ground_items.is_empty() {
                ui.horizontal(|ui| {
                    label_nowrap(
                        ui,
                        RichText::new(icons::PACKAGE).size(13.0).color(TEXT_FAINT),
                    );
                    label_nowrap(ui, small("Nothing on the ground", TEXT_DIM));
                });
                return;
            }

            ui.spacing_mut().item_spacing.y = 4.0;
            for (i, g) in snap.ground_items.iter().enumerate() {
                let is_corpse = g.entity_id < 0;
                let frame_resp = egui::Frame::NONE
                    .fill(Color32::from_rgb(0x1A, 0x1D, 0x26))
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            pill(ui, format!("{}", g.index), TEXT_DIM);

                            if let Some((_, tex)) = ground_textures.get(&g.image_key) {
                                let (img_rect, _) =
                                    ui.allocate_exact_size(Vec2::new(24.0, 24.0), Sense::hover());
                                ui.painter().image(
                                    tex.id(),
                                    img_rect,
                                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                                ui.painter().rect_stroke(
                                    img_rect,
                                    CornerRadius::same(4),
                                    Stroke::new(1.0_f32, BORDER_HI),
                                    StrokeKind::Inside,
                                );
                            } else {
                                let icon = if is_corpse {
                                    icons::SKULL
                                } else {
                                    icons::PACKAGE
                                };
                                label_nowrap(
                                    ui,
                                    RichText::new(icon)
                                        .size(13.0)
                                        .color(if is_corpse { AMBER } else { GREEN }),
                                );
                            }

                            label_trunc(
                                ui,
                                RichText::new(&g.label)
                                    .color(Color32::from_rgb(0xD2, 0xD7, 0xE2)),
                            );

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if !is_corpse && g.amount > 1 {
                                    pill(ui, format!("x{}", g.amount), GOLD);
                                } else if is_corpse {
                                    pill(ui, "Corpse", TEXT_DIM);
                                }
                            });
                        });
                    })
                    .response;

                let interact = ui.interact(
                    frame_resp.rect,
                    ui.make_persistent_id(("ground_row", i)),
                    Sense::click(),
                );
                if interact.hovered() {
                    ui.painter().rect_stroke(
                        frame_resp.rect,
                        CornerRadius::same(7),
                        Stroke::new(1.0_f32, mix(BORDER_HI, GREEN, 0.5)),
                        StrokeKind::Inside,
                    );
                }
                if interact
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(format!("Click to collect [{}] {}", g.index, g.label))
                    .clicked()
                {
                    actions.push(UiAction::CollectGround(i));
                }
            }
        },
    );
    if collect_first {
        actions.push(UiAction::CollectGround(0));
    }
}

fn render_session_drops_card(
    ui: &mut Ui,
    session: &SessionTracker,
    actions: &mut Vec<UiAction>,
) {
    let title = format!("Session Loot Feed ({})", session.drops.len());
    card_titled(
        ui,
        &title,
        |ui| {
            if session.total_drop_value > 0 {
                pill(
                    ui,
                    format!("~{} g", format_compact(session.total_drop_value as f64)),
                    GOLD,
                );
            }
        },
        |ui| {
            if session.drops.is_empty() {
                empty_state(
                    ui,
                    icons::STAR,
                    "No drops looted yet",
                    "Items looted from mobs this session will appear here with estimated market value.",
                );
                return;
            }

            let now_secs = session.elapsed_secs();
            ui.spacing_mut().item_spacing.y = 4.0;
            for (i, d) in session.drops.iter().take(8).enumerate() {
                let ago_secs = (now_secs - d.elapsed_secs).max(0.0) as u64;
                let frame_resp = egui::Frame::NONE
                    .fill(Color32::from_rgb(0x1A, 0x1D, 0x26))
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            label_nowrap(
                                ui,
                                RichText::new(icons::STAR).size(12.0).color(GOLD),
                            );
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                label_trunc(
                                    ui,
                                    RichText::new(format!("{} x{}", d.item_name, d.qty))
                                        .strong()
                                        .color(TEXT),
                                );
                                label_trunc(
                                    ui,
                                    small(
                                        format!("{} • {} ago", d.mob_name, format_duration(ago_secs)),
                                        TEXT_DIM,
                                    ),
                                );
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let val = d.total_value();
                                if val > 0 {
                                    pill(ui, format!("{} g", format_compact(val as f64)), GREEN);
                                }
                            });
                        });
                    })
                    .response;

                let interact = ui.interact(
                    frame_resp.rect,
                    ui.make_persistent_id(("session_drop_row", i)),
                    Sense::click(),
                );
                if interact.hovered() {
                    ui.painter().rect_stroke(
                        frame_resp.rect,
                        CornerRadius::same(7),
                        Stroke::new(1.0_f32, mix(BORDER_HI, GOLD, 0.45)),
                        StrokeKind::Inside,
                    );
                }
                if interact
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(format!("Click to search \"{}\" on Market", d.item_name))
                    .clicked()
                {
                    actions.push(UiAction::WebSearch(d.item_name.clone()));
                }
            }
        },
    );
}

fn render_active_quests_card(
    ui: &mut Ui,
    snap: &GameSnapshot,
    region_id_map: &std::collections::HashMap<i32, RegionEntry>,
    world_db: &WorldDb,
    selected_quest_id: &mut Option<i32>,
    actions: &mut Vec<UiAction>,
) {
    let mut active: Vec<&QuestInfo> = snap
        .quests
        .iter()
        .filter(|q| q.status == QuestStatus::InProgress)
        .collect();
    let ready_count = snap
        .quests
        .iter()
        .filter(|q| q.status == QuestStatus::ReadyToTurnIn)
        .count();

    let cur_region_id = snap.location.region_id;
    let cur_region_name = snap.location.region.as_str();

    let resolve_loc = |q: &QuestInfo| -> (String, Option<i32>, bool) {
        if q.target_loc_or_region < 0 {
            let lid = -q.target_loc_or_region;
            let region = world_db
                .locations
                .get(&lid)
                .map(|l| l.region.clone())
                .unwrap_or_default();
            let same = lid == snap.location.location_id
                || (!region.is_empty() && region.eq_ignore_ascii_case(cur_region_name));
            (region, Some(lid), same)
        } else if q.target_loc_or_region > 0 {
            if let Some(reg) = region_id_map.get(&q.target_loc_or_region) {
                let same = q.target_loc_or_region == cur_region_id
                    || reg.region.eq_ignore_ascii_case(cur_region_name);
                let lid = (reg.entry_loc_id > 0).then_some(reg.entry_loc_id);
                (reg.region.clone(), lid, same)
            } else {
                (String::new(), None, false)
            }
        } else {
            (String::new(), None, false)
        }
    };

    // Prioritize: in current region -> tracked -> higher progress -> title
    active.sort_by(|a, b| {
        let (_, _, a_here) = resolve_loc(a);
        let (_, _, b_here) = resolve_loc(b);
        let a_pct = if a.required_count > 0 {
            a.current_count as f32 / a.required_count as f32
        } else {
            0.0
        };
        let b_pct = if b.required_count > 0 {
            b.current_count as f32 / b.required_count as f32
        } else {
            0.0
        };
        b_here
            .cmp(&a_here)
            .then_with(|| b.tracked.cmp(&a.tracked))
            .then_with(|| b_pct.partial_cmp(&a_pct).unwrap_or(std::cmp::Ordering::Equal))
            .then_with(|| a.name.cmp(&b.name))
    });

    let mut open_all = false;
    card_titled(
        ui,
        "Active Quests",
        |ui| {
            if ready_count > 0 {
                pill(ui, format!("{ready_count} ready"), GREEN);
            }
            if !active.is_empty() {
                pill(ui, format!("{} active", active.len()), BLUE);
            }
            if ghost_button(ui, format!("All {}", icons::ARROW_RIGHT), GOLD)
                .on_hover_text("Open full Quests tab")
                .clicked()
            {
                open_all = true;
            }
        },
        |ui| {
            if active.is_empty() {
                if ready_count > 0 {
                    ui.horizontal(|ui| {
                        dot(ui, GREEN);
                        ui.label(small(
                            format!(
                                "No quests in progress — {ready_count} ready to turn in."
                            ),
                            GREEN,
                        ));
                    });
                } else {
                    ui.label(small("No active quests in your journal.", TEXT_DIM));
                }
                return;
            }

            ui.spacing_mut().item_spacing.y = 5.0;
            let max_show = 6;
            for q in active.iter().take(max_show) {
                let (region, travel_loc, is_here) = resolve_loc(q);
                let title = q
                    .name
                    .strip_prefix("!Mission:")
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&q.name);

                let frame_resp = egui::Frame::NONE
                    .fill(SURFACE_HI)
                    .stroke(Stroke::new(
                        1.0_f32,
                        if is_here { tint(TEAL, 0.45) } else { BORDER },
                    ))
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.horizontal(|ui| {
                                    label_trunc(
                                        ui,
                                        RichText::new(title)
                                            .size(SIZE_SMALL + 0.5)
                                            .strong()
                                            .color(TEXT),
                                    );
                                    if q.tracked {
                                        ui.label(
                                            RichText::new(icons::PUSH_PIN)
                                                .size(11.0)
                                                .color(BLUE),
                                        );
                                    }
                                    if is_here {
                                        pill(ui, "Here", TEAL);
                                    }
                                });
                                ui.horizontal(|ui| {
                                    if q.required_count > 0 {
                                        let ratio = (q.current_count.max(0) as f32
                                            / q.required_count as f32)
                                            .clamp(0.0, 1.0);
                                        progress(ui, ratio, BLUE, 64.0, 5.0);
                                        ui.label(mono(
                                            format!("{}/{}", q.current_count, q.required_count),
                                            BLUE,
                                        ));
                                    }
                                    if !region.is_empty() {
                                        ui.label(small(
                                            format!("{} {region}", icons::MAP_PIN),
                                            if is_here { TEAL } else { TEXT_DIM },
                                        ));
                                    }
                                });
                            });

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if let Some(lid) = travel_loc {
                                    let lbl = if region.is_empty() {
                                        format!("Location #{lid}")
                                    } else {
                                        format!("{region} (#{lid})")
                                    };
                                    if icon_button(
                                        ui,
                                        icons::ARROW_RIGHT,
                                        &format!("Auto-walk to {lbl}"),
                                    )
                                    .clicked()
                                    {
                                        actions.push(UiAction::MoveTo(lid, lbl));
                                    }
                                }
                            });
                        });
                    })
                    .response;

                let interact = ui.interact(
                    frame_resp.rect,
                    ui.id().with(("ov_quest", q.quest_id)),
                    Sense::click(),
                );
                if interact
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("Click to inspect in Quests tab")
                    .clicked()
                {
                    *selected_quest_id = Some(q.quest_id);
                    actions.push(UiAction::OpenTab(ActiveTab::Quests));
                }
            }

            if active.len() > max_show {
                let more = active.len() - max_show;
                if ghost_button(
                    ui,
                    format!("+ {more} more active quests {}", icons::ARROW_RIGHT),
                    TEXT_DIM,
                )
                .clicked()
                {
                    actions.push(UiAction::OpenTab(ActiveTab::Quests));
                }
            }
        },
    );
    if open_all {
        actions.push(UiAction::OpenTab(ActiveTab::Quests));
    }
}
