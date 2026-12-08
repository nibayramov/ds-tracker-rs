//! Stats tab: comprehensive character & combat telemetry sheet.

pub mod calc;
pub mod guilds;
mod panels;

use eframe::egui::{self, Ui, Vec2};

use crate::app::state::UiAction;
use crate::app::tabs::gear::detect_build;
use crate::app::TrackerApp;
use crate::reader::GameSnapshot;

use calc::{compute_telemetry, StatsScenario};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum StatsSubTab {
    #[default]
    Combat,
    Guilds,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum StatMatrixFilter {
    #[default]
    All,
    Boosted,
    Core,
    Combat,
    Resists,
}

impl StatMatrixFilter {
    pub const ALL: [StatMatrixFilter; 5] = [
        StatMatrixFilter::All,
        StatMatrixFilter::Boosted,
        StatMatrixFilter::Core,
        StatMatrixFilter::Combat,
        StatMatrixFilter::Resists,
    ];

    pub fn label(self) -> &'static str {
        match self {
            StatMatrixFilter::All => "All",
            StatMatrixFilter::Boosted => "Buffed",
            StatMatrixFilter::Core => "Core",
            StatMatrixFilter::Combat => "Combat",
            StatMatrixFilter::Resists => "Resists",
        }
    }
}

#[derive(Default)]
pub struct StatsUiState {
    pub subtab: StatsSubTab,
    pub scenario: StatsScenario,
    pub matrix_filter: StatMatrixFilter,
    pub guilds_ui: guilds::GuildsUiState,
    pub tel_cache: Option<(u64, u64, StatsScenario, calc::StatsTelemetry)>,
}

impl TrackerApp {
    pub(crate) fn render_stats_tab(
        &mut self,
        ui: &mut Ui,
        snap: &GameSnapshot,
        actions: &mut Vec<UiAction>,
        wide: bool,
    ) {
        let build = detect_build(snap);
        let tel = match &self.stats_ui.tel_cache {
            Some((seq, inv_gen, sc, t))
                if *seq == snap.seq && *inv_gen == self.inventory_gen && *sc == self.stats_ui.scenario =>
            {
                t.clone()
            }
            _ => {
                let t = compute_telemetry(
                    snap,
                    &self.inventory_items,
                    &self.stats_ui.scenario,
                    Some(&self.combat_log),
                );
                self.stats_ui.tel_cache = Some((
                    snap.seq,
                    self.inventory_gen,
                    self.stats_ui.scenario.clone(),
                    t.clone(),
                ));
                t
            }
        };

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);

                // 1. Hero Telemetry Strip (Vitals + End Damage + Effective HP)
                panels::render_hero_telemetry(ui, snap, build.archetype.label(), &tel, wide);

                // 2. Sub-tab switcher: Combat & Stats | Guilds
                panels::render_stats_subtab_bar(ui, snap, &mut self.stats_ui.subtab);

                if self.stats_ui.subtab == StatsSubTab::Guilds {
                    guilds::render_guilds_subtab(
                        ui,
                        snap,
                        &mut self.stats_ui.guilds_ui,
                        &self.guild_catalog,
                        actions,
                        wide,
                    );
                    return;
                }

                // 3. Interactive Scenario / What-If Bar
                panels::render_scenario_bar(ui, snap, &tel, &mut self.stats_ui.scenario);

                // 3. Asymmetric 2-column workspace on wide screens (>= 960px)
                let avail = ui.available_width();
                if wide && avail >= 960.0 {
                    let gap = 12.0;
                    let left_w = ((avail - gap) * 0.58).floor().max(520.0);
                    let right_w = (avail - gap - left_w).max(280.0);

                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;

                        ui.allocate_ui_with_layout(
                            Vec2::new(left_w, 0.0),
                            egui::Layout::top_down(egui::Align::LEFT),
                            |ui| {
                                ui.set_width(left_w);
                                ui.set_max_width(left_w);
                                ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
                                panels::render_damage_panel(ui, &tel);
                                panels::render_ehp_panel(ui, &tel);
                                panels::render_stat_matrix_panel(
                                    ui,
                                    snap,
                                    &tel,
                                    &mut self.stats_ui.matrix_filter,
                                );
                            },
                        );

                        ui.allocate_ui_with_layout(
                            Vec2::new(right_w, 0.0),
                            egui::Layout::top_down(egui::Align::LEFT),
                            |ui| {
                                ui.set_width(right_w);
                                ui.set_max_width(right_w);
                                ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
                                panels::render_buffs_and_potions_panel(ui, &tel);
                                panels::render_superpowers_panel(ui, &tel);
                                panels::render_triggers_panel(ui, &tel);
                                if panels::render_combat_log_panel(ui, &self.combat_log, &tel) {
                                    self.combat_log = Default::default();
                        self.stats_ui.tel_cache = None;
                                    self.stats_ui.tel_cache = None;
                                }
                            },
                        );
                    });
                } else {
                    panels::render_buffs_and_potions_panel(ui, &tel);
                    panels::render_damage_panel(ui, &tel);
                    panels::render_ehp_panel(ui, &tel);
                    panels::render_superpowers_panel(ui, &tel);
                    panels::render_triggers_panel(ui, &tel);
                    if panels::render_combat_log_panel(ui, &self.combat_log, &tel) {
                        self.combat_log = Default::default();
                        self.stats_ui.tel_cache = None;
                    }
                    panels::render_stat_matrix_panel(
                        ui,
                        snap,
                        &tel,
                        &mut self.stats_ui.matrix_filter,
                    );
                }
            });
    }
}
