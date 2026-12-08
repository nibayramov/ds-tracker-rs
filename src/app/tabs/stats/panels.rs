//! Modular UI panels for the Stats tab.

use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Layout, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};

use crate::reader::{FullStatEntry, GameSnapshot, StatRow};
use crate::ui::icons;
use crate::ui::theme::{self, *};
use crate::ui::widgets::*;

use super::calc::{format_duration, StatsScenario, StatsTelemetry, TriggerKind};
use super::{StatMatrixFilter, StatsSubTab};

fn fmt_f(v: f32) -> String {
    format_num(v.max(0.0).round() as u64)
}

/// 1. Hero Telemetry Strip: Vitals (HP + Heroic Shield, MP, EXP) + End Damage & eHP headlines.
pub fn render_hero_telemetry(
    ui: &mut Ui,
    snap: &GameSnapshot,
    archetype_label: &str,
    tel: &StatsTelemetry,
    wide: bool,
) {
    card(ui, |ui| {
        let avail = ui.available_width();
        let show_side_by_side = wide && avail >= 760.0;
        if show_side_by_side {
            let div_total = 42.0; // two (10 + 1 + 10) dividers
            let left_w = ((avail - div_total) * 0.42).clamp(240.0, 420.0).floor();
            let col_w = ((avail - left_w - div_total) * 0.5).floor().max(130.0);

            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;

                // Left: Character identity + live vitals bars
                ui.allocate_ui_with_layout(
                    Vec2::new(left_w, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(left_w);
                        ui.set_max_width(left_w);
                        render_vitals_block(ui, snap, archetype_label, tel);
                    },
                );

                ui.add_space(10.0);
                let (div_r, _) = ui.allocate_exact_size(Vec2::new(1.0, 82.0), Sense::hover());
                ui.painter().rect_filled(div_r, 0, BORDER);
                ui.add_space(10.0);

                // Right: End Damage & Effective HP Pool in two clean side-by-side columns
                ui.allocate_ui_with_layout(
                    Vec2::new(col_w, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(col_w);
                        ui.set_max_width(col_w);
                        render_damage_headline(ui, tel);
                    },
                );

                ui.add_space(10.0);
                let (d2, _) = ui.allocate_exact_size(Vec2::new(1.0, 74.0), Sense::hover());
                ui.painter().rect_filled(d2, 0, BORDER);
                ui.add_space(10.0);

                ui.allocate_ui_with_layout(
                    Vec2::new(col_w, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(col_w);
                        ui.set_max_width(col_w);
                        render_ehp_headline(ui, tel);
                    },
                );
            });
        } else {
            render_vitals_block(ui, snap, archetype_label, tel);
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(22.0, 8.0);
                render_damage_headline(ui, tel);
                render_ehp_headline(ui, tel);
            });
        }
    });
}

fn render_vitals_block(
    ui: &mut Ui,
    snap: &GameSnapshot,
    archetype_label: &str,
    tel: &StatsTelemetry,
) {
    ui.horizontal(|ui| {
        label_trunc(
            ui,
            RichText::new(&snap.name)
                .size(18.0)
                .strong()
                .color(TEXT),
        );
        pill(ui, format!("Lv. {}", snap.level), GOLD);
        pill(ui, archetype_label, TEAL);
    });
    ui.add_space(6.0);

    // HP bar (with Heroic Shield extension segment if active)
    let e = &tel.ehp;
    let total_bar_max = (e.max_hp + e.heroic_shield).max(1) as f32;
    let hp_frac = (e.cur_hp.max(0) as f32 / total_bar_max).clamp(0.0, 1.0);
    let shield_frac = (e.heroic_shield.max(0) as f32 / total_bar_max).clamp(0.0, 1.0 - hp_frac);

    ui.horizontal(|ui| {
        label_nowrap(ui, small("HP", RED).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if e.heroic_shield > 0 {
                label_nowrap(
                    ui,
                    mono(format!("+{} shield", format_num(e.heroic_shield as u64)), TEAL)
                        .size(11.0),
                );
            }
            label_nowrap(
                ui,
                mono(
                    format!(
                        "{} / {}",
                        format_num(e.cur_hp.max(0) as u64),
                        format_num(e.max_hp.max(0) as u64)
                    ),
                    TEXT,
                )
                .size(11.5),
            );
        });
    });
    paint_segmented_bar(ui, 8.0, &[(hp_frac, RED), (shield_frac, TEAL)]);

    ui.add_space(4.0);

    // MP bar
    let mp_frac = (e.cur_mp.max(0) as f32 / e.max_mp.max(1) as f32).clamp(0.0, 1.0);
    ui.horizontal(|ui| {
        label_nowrap(ui, small("MP", BLUE).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            label_nowrap(
                ui,
                mono(
                    format!(
                        "{} / {}",
                        format_num(e.cur_mp.max(0) as u64),
                        format_num(e.max_mp.max(0) as u64)
                    ),
                    TEXT_DIM,
                )
                .size(11.5),
            );
        });
    });
    paint_segmented_bar(ui, 6.0, &[(mp_frac, BLUE)]);
}

fn render_damage_headline(ui: &mut Ui, tel: &StatsTelemetry) {
    let d = &tel.damage;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let label = if tel.damage.round_measured {
            "DMG / ROUND (MEASURED)"
        } else {
            "END DMG / ROUND"
        };
        label_nowrap(ui, small(label, TEXT_DIM).strong());
        let primary = d.dual_wield_round_avg;
        label_nowrap(
            ui,
            RichText::new(fmt_f(primary))
                .monospace()
                .size(24.0)
                .strong()
                .color(GOLD),
        );
        let sub = if d.phys_mult > 1.01 {
            format!(
                "{}–{} / hit ({:.2}×)",
                fmt_f(d.normal_min),
                fmt_f(d.normal_max),
                d.phys_mult
            )
        } else {
            format!("{}–{} / hit", fmt_f(d.normal_min), fmt_f(d.normal_max))
        };
        label_trunc(ui, mono(sub, TEXT_DIM).size(11.0));
    });
}

fn render_ehp_headline(ui: &mut Ui, tel: &StatsTelemetry) {
    let e = &tel.ehp;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        label_nowrap(ui, small("EFFECTIVE HP POOL", TEXT_DIM).strong());
        label_nowrap(
            ui,
            RichText::new(fmt_f(e.phys_ehp_guaranteed))
                .monospace()
                .size(24.0)
                .strong()
                .color(GREEN),
        )
        .on_hover_ui(|ui| { ui.label(format!(
            "PvE physical: (HP + Shield) / (1 - Soaking){}: {}\n\
             Monster hits always land, so AC adds nothing in PvE.\n\
             PvP with AC dodge ({:.0}% vs equal CHTH, Est.): {}\n\
             ABS also removes {} from every physical hit.",
            if e.sanctuary_active { " x2 Sanctuary" } else { "" },
            fmt_f(e.phys_ehp_guaranteed),
            e.pvp_dodge_pct,
            fmt_f(e.phys_ehp_pvp),
            e.abs_total
        )); });
        label_trunc(
            ui,
            mono(
                format!(
                    "PvE • {} raw • -{} / hit",
                    format_num(e.raw_pool as u64),
                    e.abs_total.max(0)
                ),
                TEXT_DIM,
            )
            .size(11.0),
        );
    });
}

/// Sub-tab bar inside the Stats page: Combat & Stats | Guilds.
pub fn render_stats_subtab_bar(
    ui: &mut Ui,
    snap: &GameSnapshot,
    subtab: &mut StatsSubTab,
) {
    let total_glvl: i32 = snap.guilds.iter().map(|g| g.level).sum();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let tab_btn = |ui: &mut Ui, label: String, selected: bool| -> bool {
            let fill = if selected { SURFACE_SEL } else { SURFACE };
            let stroke = Stroke::new(1.0_f32, if selected { GOLD } else { BORDER });
            let fg = if selected { GOLD } else { TEXT_DIM };
            ui.add(
                egui::Button::new(RichText::new(label).size(12.5).strong().color(fg))
                    .fill(fill)
                    .stroke(stroke)
                    .corner_radius(CornerRadius::same(7))
                    .min_size(Vec2::new(0.0, 28.0)),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked()
        };

        if tab_btn(
            ui,
            format!("{} Combat & Telemetry", icons::CHART_BAR),
            *subtab == StatsSubTab::Combat,
        ) {
            *subtab = StatsSubTab::Combat;
        }
        let g_label = if snap.guilds.is_empty() {
            format!("{} Guilds", icons::BOOK_OPEN)
        } else {
            format!(
                "{} Guilds ({} • {} lv)",
                icons::BOOK_OPEN,
                snap.guilds.len(),
                total_glvl
            )
        };
        if tab_btn(ui, g_label, *subtab == StatsSubTab::Guilds) {
            *subtab = StatsSubTab::Guilds;
        }
    });
}

/// 2. Interactive Scenario / What-If Bar.
pub fn render_scenario_bar(
    ui: &mut Ui,
    snap: &GameSnapshot,
    tel: &StatsTelemetry,
    scenario: &mut StatsScenario,
) {
    egui::Frame::NONE
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                label_nowrap(
                    ui,
                    RichText::new(format!("{} Simulator", icons::SLIDERS))
                        .size(11.5)
                        .strong()
                        .color(TEXT_DIM),
                );

                for (label, live, accent, tip) in [
                    ("Grindstone ×2", tel.grindstone_live, GOLD, "Grindstone / Catalyst active: doubles damage against monsters"),
                    ("Sanctuary −50%", tel.sanctuary_live, TEAL, "Sanctuary active: halves incoming damage (2× Effective HP)"),
                    ("Shadowdance", tel.shadowdance_live, VIOLET, "Elf racial active (40 s): Backstab chance +5% per round, Suppression +300%"),
                    ("Frenzy", tel.frenzy_live, AMBER, "Frenzy active (already reflected in live stats)"),
                ] {
                    if live {
                        live_chip(ui, label, accent, tip);
                    }
                }

                ui.separator();

                let mut tlv = scenario.effective_target_level(snap.level);
                label_nowrap(ui, small("Target Lv.", TEXT_DIM));
                ui.spacing_mut().slider_width = 76.0;
                if ui
                    .add(egui::Slider::new(&mut tlv, 1..=500).show_value(true))
                    .changed()
                {
                    scenario.target_level = tlv;
                    scenario.target_level_custom = true;
                }

                if let Some(mob) = snap.targets.iter().find(|t| t.is_mob && t.level > 0) {
                    if ghost_button(ui, format!("Sync: Lv.{}", mob.level), BLUE)
                        .on_hover_ui(|ui| { ui.label(format!("Match room target: {}", mob.label)); })
                        .clicked()
                    {
                        scenario.target_level = mob.level;
                        scenario.target_level_custom = true;
                    }
                } else if scenario.target_level_custom {
                    if ghost_button(ui, "Reset", TEXT_DIM).clicked() {
                        scenario.target_level_custom = false;
                    }
                }
            });
        });
}

fn live_chip(ui: &mut Ui, label: &str, accent: Color32, tip: &str) {
    ui.add(
        egui::Button::new(
            RichText::new(format!("{} {label} (Live)", icons::CHECK_CIRCLE))
                .size(11.5)
                .strong()
                .color(accent),
        )
        .fill(tint(accent, 0.22))
        .stroke(Stroke::new(1.0_f32, accent))
        .corner_radius(CornerRadius::same(12))
        .min_size(Vec2::new(0.0, 22.0))
        .sense(egui::Sense::hover()),
    )
    .on_hover_text(tip);
}

/// 3. End Damage & Offense Panel.
pub fn render_damage_panel(ui: &mut Ui, tel: &StatsTelemetry) {
    let d = &tel.damage;
    let sp = &tel.special;

    card_titled(
        ui,
        "End Damage & Offense",
        |ui| {
            pill(
                ui,
                format!("Hit Est. {:.0}%", d.hit_chance_est_pct),
                if d.hit_chance_est_pct >= 80.0 {
                    GREEN
                } else if d.hit_chance_est_pct >= 65.0 {
                    AMBER
                } else {
                    RED
                },
            )
            .on_hover_text(
                "Wiki AC vs CHTH curve: t = ln(AC / CHTH), z = -0.50 + 0.45t - 0.15t^2 + 0.22t^3,                  hit = 1 / (1 + e^z). Mob AC is unknown and estimated as 3 x target level.",
            );
            if d.phys_mult > 1.01 {
                pill(ui, format!("{:.2}× Mult", d.phys_mult), GOLD)
                    .on_hover_text("Grindstone is on: physical damage x2 against monsters (PvE only).");
            }
        },
        |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;

            // Normal Swing Range
            ui.horizontal(|ui| {
                label_nowrap(ui, RichText::new("Physical Swing").strong().color(TEXT)).on_hover_text(
                    "One normal weapon swing: MIN.DAM - MAX.DAM from the game's Stats window,                      doubled while Grindstone is on. Both weapons are already included.",
                );
                if d.inverted_raw {
                    pill(ui, "MIN > MAX", AMBER).on_hover_ui(|ui| { ui.label(format!(
                        "Raw stats read MIN.DAM {} > MAX.DAM {}; shown swapped as {}-{}.                          If the in-game Stats window shows different values, the MAX.DAM row is misread.",
                        d.raw_min_dam, d.raw_max_dam, fmt_f(d.normal_min), fmt_f(d.normal_max)
                    )); });
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    label_nowrap(
                        ui,
                        mono(
                            format!("{} – {}  (avg {})", fmt_f(d.normal_min), fmt_f(d.normal_max), fmt_f(d.normal_avg)),
                            GOLD,
                        )
                        .strong(),
                    );
                });
            });
            paint_range_bar(
                ui,
                d.normal_min,
                d.normal_max,
                d.normal_max.max(1.0),
                GOLD,
                Some((
                    format!(
                        "Guaranteed part: every swing deals at least {} (MIN.DAM{}).",
                        fmt_f(d.normal_min),
                        if d.phys_mult > 1.01 { " x Grindstone" } else { "" }
                    ),
                    format!(
                        "Roll range: each swing rolls between {} and {} (avg {}).
Massacre procs and riposte hits come on top.",
                        fmt_f(d.normal_min),
                        fmt_f(d.normal_max),
                        fmt_f(d.normal_avg)
                    ),
                )),
            );

            // Dual-Wield expected round
            {
                metric_row(
                    ui,
                    if d.round_measured { "Damage / Round (measured)" } else { "Damage / Round (Est.)" },
                    format!("~{} / round", fmt_f(d.dual_wield_round_avg)),
                    AMBER,
                    "MIN/MAX.DAM already include the off-hand: the chat shows one hit per round.                      Measured value = all hit lines / rounds, so riposte and massacre are included.                      Without combat-log data it falls back to the swing average.",
                );
            }

            // Backstab burst
            if d.has_backstab {
                metric_row(
                    ui,
                    &format!("Backstab Opener ({:.0}% base)", d.backstab_chance_pct),
                    format!(
                        "{} – {}  (avg {}, {})",
                        fmt_f(d.backstab_min),
                        fmt_f(d.backstab_max),
                        fmt_f(d.backstab_avg),
                        if d.backstab_measured { "measured" } else { "Est." }
                    ),
                    RED,
                    "Fires at combat start with a main-hand dagger: 95% base, x2 vs a target that is not fighting, +5% per round during Shadowdance. Measured range uses non-kill stabs from the chat. The wiki formula (DAM x 1.8 + DEX/24 + DAM/100) is only a fallback: live stabs hit ~4-6x a swing.",
                );
            }

            // Magic Damage + CHTC
            if d.magic_max > 0.0 || d.chtc_total > 0 {
                metric_row(
                    ui,
                    "Magic Damage",
                    format!(
                        "{} – {}  •  CHTC {}",
                        fmt_f(d.magic_min),
                        fmt_f(d.magic_max),
                        d.chtc_total
                    ),
                    VIOLET,
                    "Spell damage range and Cast Chance (CHTC).",
                );
            }

            ui.separator();

            // Sustain & Combat Utility row
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(16.0, 6.0);
                stat_tile(ui, "CHTH", format_num(d.chth_total.max(0) as u64), GOLD);
                stat_tile(
                    ui,
                    "Vampire / Hit",
                    if sp.vampire_pct > 0 {
                        format!("+{} HP ({}%)", fmt_f(d.vampire_heal_per_hit), sp.vampire_pct)
                    } else {
                        "—".into()
                    },
                    RED,
                );
                stat_tile(
                    ui,
                    "Mana Steal / Hit",
                    if sp.mana_steal_pct > 0 {
                        format!("+{} MP ({}%)", fmt_f(d.mana_steal_per_hit), sp.mana_steal_pct)
                    } else {
                        "—".into()
                    },
                    BLUE,
                );
                stat_tile(
                    ui,
                    "Reflection",
                    if sp.reflection_pct > 0 {
                        format!("{}%", sp.reflection_pct)
                    } else {
                        "—".into()
                    },
                    PINK,
                );
            });
        },
    );
}

/// 4. Effective HP Pool & Survivability Panel.
pub fn render_ehp_panel(ui: &mut Ui, tel: &StatsTelemetry) {
    let e = &tel.ehp;

    card_titled(
        ui,
        "Effective HP Pool & Defenses",
        |ui| {
            if e.sanctuary_active {
                pill(ui, "Sanctuary 2×", TEAL);
            }
            pill(ui, format!("Mitig {:.0}%", e.phys_mitigation_pct), AMBER);
            pill(ui, format!("PvP Dodge {:.0}% Est.", e.pvp_dodge_pct), GREEN).on_hover_text(
                "Monster physical hits always land; AC only dodges player hits.                  Estimated vs an opponent with your own CHTH (wiki AC vs CHTH curve).",
            );
        },
        |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;

            // Stacked eHP composition bar
            let total = e.phys_ehp_pvp.max(1.0);
            let hp_seg = (e.max_hp.max(0) as f32 / total).clamp(0.0, 1.0);
            let shield_seg = (e.heroic_shield.max(0) as f32 / total).clamp(0.0, 1.0 - hp_seg);
            let mitig_bonus = (e.phys_ehp_guaranteed - e.raw_pool as f32).max(0.0);
            let mitig_seg = (mitig_bonus / total).clamp(0.0, 1.0 - hp_seg - shield_seg);
            let eva_seg = (1.0 - hp_seg - shield_seg - mitig_seg).max(0.0);

            let tips = [
                format!("HP: {}
Your max health.", format_num(e.max_hp.max(0) as u64)),
                format!(
                    "Heroic Shield: {}
Absorbs damage before HP. Recharges out of combat.",
                    format_num(e.heroic_shield.max(0) as u64)
                ),
                format!(
                    "Mitigation: +{}
Extra HP worth from Soaking {}% (cap 60%){}.
PvE eHP = (HP + Shield) / (1 - Soaking){} = {}",
                    fmt_f(mitig_bonus),
                    e.soaking_capped,
                    if e.sanctuary_active { " and Sanctuary (x2)" } else { "" },
                    if e.sanctuary_active { " x 2" } else { "" },
                    fmt_f(e.phys_ehp_guaranteed)
                ),
                format!(
                    "PvP dodge: +{}
AC {} dodges {:.0}% of hits from a player with your CHTH (Est.).
Monster hits always land, so this does not count in PvE.",
                    fmt_f((e.phys_ehp_pvp - e.phys_ehp_guaranteed).max(0.0)),
                    e.ac_base,
                    e.pvp_dodge_pct
                ),
            ];
            paint_segmented_bar_tips(
                ui,
                12.0,
                &[
                    (hp_seg, RED),
                    (shield_seg, TEAL),
                    (mitig_seg, AMBER),
                    (eva_seg, GREEN),
                ],
                &tips,
            );

            // Legend strip
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(12.0, 4.0);
                legend_dot(ui, RED, format!("HP {}", format_num(e.max_hp.max(0) as u64)));
                if e.heroic_shield > 0 {
                    legend_dot(
                        ui,
                        TEAL,
                        format!("Shield {}", format_num(e.heroic_shield as u64)),
                    );
                }
                legend_dot(
                    ui,
                    AMBER,
                    format!(
                        "Mitig +{} (Soak {}%{})",
                        fmt_f(mitig_bonus),
                        e.soaking_capped,
                        if e.sanctuary_active { ", Sanctuary x2" } else { "" }
                    ),
                );
                legend_dot(
                    ui,
                    GREEN,
                    format!("PvP dodge +{} (AC {})", fmt_f((e.phys_ehp_pvp - e.phys_ehp_guaranteed).max(0.0)), e.ac_base),
                );
            });

            ui.separator();

            // Elemental & Physical eHP breakdown rows
            let max_ehp = e
                .phys_ehp_pvp
                .max(e.fire_ehp)
                .max(e.cold_ehp)
                .max(e.light_ehp)
                .max(1.0);

            ehp_type_row(
                ui,
                "Physical (PvE)",
                e.phys_ehp_guaranteed,
                max_ehp,
                format!("{:.0}% soak, -{} / hit", e.phys_mitigation_pct, e.abs_total.max(0)),
                AMBER,
            );
            ehp_type_row(
                ui,
                "Physical (PvP Est.)",
                e.phys_ehp_pvp,
                max_ehp,
                format!("{:.0}% dodge", e.pvp_dodge_pct),
                GREEN,
            );
            ehp_type_row(
                ui,
                "Fire (PvP Est.)",
                e.fire_ehp,
                max_ehp,
                format!("{} res ({:.0}%)", e.fire_res, e.fire_mit_pct),
                theme::stat_color("Fire resist"),
            );
            ehp_type_row(
                ui,
                "Cold (PvP Est.)",
                e.cold_ehp,
                max_ehp,
                format!("{} res ({:.0}%)", e.cold_res, e.cold_mit_pct),
                theme::stat_color("Cold resist"),
            );
            ehp_type_row(
                ui,
                "Lightning (PvP Est.)",
                e.light_ehp,
                max_ehp,
                format!("{} res ({:.0}%)", e.light_res, e.light_mit_pct),
                theme::stat_color("Lightning resist"),
            );
            ui.label(
                small(
                    format!(
                        "Monster spells always land: PvE elemental eHP is {}. PvP rows assume a caster of the target level (CHTC ~{}), hit = CHTC / (CHTC + res), a miss still deals dmg x hit.",
                        fmt_f(e.elem_ehp_pve),
                        e.resist_ref_chtc
                    ),
                    TEXT_DIM,
                ),
            );

            ui.separator();

            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(18.0, 4.0);
                stat_tile(ui, "HP Regen", format!("+{} / tick", e.hp_regen), RED);
                stat_tile(ui, "MP Regen", format!("+{} / tick", e.mp_regen), BLUE);
                stat_tile(
                    ui,
                    "Soaking",
                    if e.soaking_raw > 60 {
                        format!("{}% (60% cap)", e.soaking_raw)
                    } else {
                        format!("{}%", e.soaking_raw)
                    },
                    TEAL,
                );
                stat_tile(ui, "ABS / hit", format!("-{}", e.abs_total.max(0)), AMBER);
                stat_tile(
                    ui,
                    "Tumble",
                    if e.tumble_dodge_pct > 0.0 {
                        format!("{:.0}% special dodge", e.tumble_dodge_pct)
                    } else {
                        "—".into()
                    },
                    GREEN,
                );
                stat_tile(
                    ui,
                    "Suppression",
                    if tel.special.suppression_pct > 0 {
                        format!("{}%", tel.special.suppression_pct)
                    } else {
                        "—".into()
                    },
                    VIOLET,
                );
            });
        },
    );
}

/// 5. Active Potions & Timed Buffs Panel.
pub fn render_buffs_and_potions_panel(ui: &mut Ui, tel: &StatsTelemetry) {
    let timed = &tel.affects.timed;
    let title = format!("Potions & Timed Buffs ({})", timed.len());

    card_titled(
        ui,
        &title,
        |ui| {
            let urgent = timed.iter().filter(|a| a.remaining_secs > 0 && a.remaining_secs < 300).count();
            if urgent > 0 {
                pill(ui, format!("{urgent} expiring"), AMBER);
            } else if !timed.is_empty() {
                pill(ui, "Live Timers", GREEN);
            }
        },
        |ui| {
            if timed.is_empty() {
                empty_state(
                    ui,
                    icons::TIMER,
                    "No timed buffs active",
                    "Potions, Grindstones, and timed spells will appear here with live countdowns.",
                );
            } else {
                ui.spacing_mut().item_spacing.y = 6.0;
                for a in timed {
                    let col = if a.remaining_secs < 60 {
                        RED
                    } else if a.remaining_secs < 300 {
                        AMBER
                    } else {
                        TEAL
                    };
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(0x1A, 0x1D, 0x26))
                        .stroke(Stroke::new(1.0_f32, if a.remaining_secs < 60 { RED } else { BORDER }))
                        .corner_radius(CornerRadius::same(7))
                        .inner_margin(Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                label_nowrap(ui, RichText::new(icons::CLOCK).size(13.0).color(col));
                                label_trunc(ui, RichText::new(&a.name).strong().color(TEXT));
                                if let Some(v) = &a.value {
                                    pill(ui, format!("×{v}"), GOLD);
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let t_label = format_duration(a.remaining_secs);
                                    label_nowrap(ui, mono(t_label, col).strong());
                                });
                            });
                        });
                }
            }

            // Bag Consumables Quick Strip
            if !tel.consumables.is_empty() {
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);
                label_nowrap(
                    ui,
                    small(format!("{} Ready in Bag", icons::FLASK), TEXT_DIM).strong(),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                    for c in tel.consumables.iter().take(8) {
                        let col = match c.category {
                            "Grindstone" | "Catalyst" => GOLD,
                            "Potion" => RED,
                            "Antidote" => GREEN,
                            _ => BLUE,
                        };
                        pill(ui, format!("{} ×{}", c.name, c.qty), col);
                    }
                });
            }
        },
    );
}

/// 6. Active Superpowers, Shields & Permanent Affects.
pub fn render_superpowers_panel(ui: &mut Ui, tel: &StatsTelemetry) {
    let perms = &tel.affects.permanent;
    if perms.is_empty() {
        return;
    }
    card_titled(
        ui,
        &format!("Superpowers & Shields ({})", perms.len()),
        |ui| {
            if tel.ehp.heroic_shield > 0 {
                pill(
                    ui,
                    format!("Shield {}", format_num(tel.ehp.heroic_shield as u64)),
                    TEAL,
                );
            }
        },
        |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            for a in perms {
                let is_shield = a.name.to_ascii_lowercase().contains("shield");
                let accent = if is_shield { TEAL } else { VIOLET };
                ui.horizontal(|ui| {
                    dot(ui, accent);
                    label_trunc(ui, RichText::new(&a.name).color(TEXT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(v) = &a.value {
                            pill(ui, v.clone(), accent);
                        } else {
                            label_nowrap(ui, small("Active", TEXT_FAINT));
                        }
                    });
                });
            }
        },
    );
}

/// 7. Combat Triggers & Procs Panel.
pub fn render_triggers_panel(ui: &mut Ui, tel: &StatsTelemetry) {
    card_titled(
        ui,
        &format!("Triggers & Combat Procs ({})", tel.triggers.len()),
        |ui| {
            let active_toggles = tel
                .triggers
                .iter()
                .filter(|t| t.kind == TriggerKind::AutoToggle && t.active)
                .count();
            if active_toggles > 0 {
                pill(ui, format!("{active_toggles} Toggle ON"), GREEN);
            }
        },
        |ui| {
            if tel.triggers.is_empty() {
                empty_state(
                    ui,
                    icons::LIGHTNING,
                    "No combat triggers detected",
                    "Learned proc skills and auto-triggers will appear here.",
                );
                return;
            }
            ui.spacing_mut().item_spacing.y = 5.0;
            for tr in &tel.triggers {
                let kind_col = match tr.kind {
                    TriggerKind::AutoToggle => GREEN,
                    TriggerKind::Opener => RED,
                    TriggerKind::OnHitProc => GOLD,
                    TriggerKind::DefensiveProc => BLUE,
                    TriggerKind::Racial => VIOLET,
                };
                egui::Frame::NONE
                    .fill(Color32::from_rgb(0x1A, 0x1D, 0x26))
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(9, 6))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            pill(ui, tr.kind.label(), kind_col);
                            label_trunc(
                                ui,
                                RichText::new(&tr.name)
                                    .strong()
                                    .color(if tr.synergy_ok { TEXT } else { TEXT_DIM }),
                            )
                            .on_hover_text(&tr.effect_summary);

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let ch_col = if !tr.synergy_ok {
                                    RED
                                } else if tr.is_exact {
                                    GREEN
                                } else {
                                    GOLD
                                };
                                label_nowrap(ui, mono(&tr.chance_label, ch_col).strong());
                                if !tr.synergy_ok {
                                    pill(ui, &tr.synergy_note, RED);
                                }
                            });
                        });
                    });
            }
        },
    );
}

/// 8. Full 19-Stat Source Matrix with stacked source-proportion micro-bars.
pub fn render_stat_matrix_panel(
    ui: &mut Ui,
    snap: &GameSnapshot,
    tel: &StatsTelemetry,
    filter: &mut StatMatrixFilter,
) {
    let s = &snap.stats;
    let active_filter = *filter;
    card_titled(
        ui,
        "Full Stat Source Breakdown",
        |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for f in StatMatrixFilter::ALL {
                    let sel = *filter == f;
                    let btn = egui::Button::new(
                        RichText::new(f.label())
                            .size(11.0)
                            .color(if sel { GOLD } else { TEXT_DIM }),
                    )
                    .fill(if sel { tint(GOLD, 0.16) } else { SURFACE_HI })
                    .stroke(Stroke::new(1.0_f32, if sel { GOLD } else { BORDER }))
                    .corner_radius(CornerRadius::same(5))
                    .min_size(Vec2::new(0.0, 20.0));
                    if ui
                        .add(btn)
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        *filter = f;
                    }
                }
            });
        },
        |ui| {
            let fallback_rows;
            let entries: &[FullStatEntry] = if !s.table.is_empty() {
                &s.table
            } else {
                fallback_rows = vec![
                    FullStatEntry { name: "CON", group: 0, row: s.con.clone() },
                    FullStatEntry { name: "STR", group: 0, row: s.str_stat.clone() },
                    FullStatEntry { name: "DEX", group: 0, row: s.dex.clone() },
                    FullStatEntry { name: "INT", group: 0, row: s.int_stat.clone() },
                ];
                &fallback_rows
            };

            let filtered: Vec<&FullStatEntry> = entries
                .iter()
                .filter(|e| match active_filter {
                    StatMatrixFilter::All => true,
                    StatMatrixFilter::Boosted => e.row.magic != 0 || e.row.presents != 0,
                    StatMatrixFilter::Core => e.group == 0,
                    StatMatrixFilter::Combat => matches!(e.group, 1 | 2 | 3),
                    StatMatrixFilter::Resists => e.group == 6 || e.group == 4 || e.group == 5,
                })
                .collect();

            if filtered.is_empty() {
                empty_state(ui, icons::CHART_BAR, "No matching stats", "Try switching the filter to All.");
                return;
            }

            let fmt_plain = |v: i32| if v != 0 { v.to_string() } else { "—".into() };
            let fmt_signed = |v: i32| {
                if v > 0 {
                    format!("+{v}")
                } else if v < 0 {
                    v.to_string()
                } else {
                    "—".into()
                }
            };

            egui::ScrollArea::horizontal()
                .id_salt("stats_tab_matrix_hscroll")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    egui::Grid::new("stats_tab_matrix_grid")
                        .num_columns(8)
                        .striped(true)
                        .spacing([10.0, 4.0])
                        .min_col_width(30.0)
                        .show(ui, |ui| {
                            header_text(ui, "Stat");
                            header_text(ui, "Mix");
                            for h in ["Base", "Guild", "EQ", "Magic", "Pres"] {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    header_text(ui, h);
                                });
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                label_nowrap(
                                    ui,
                                    RichText::new("Total").size(11.5).strong().color(GOLD),
                                );
                            });
                            ui.end_row();

                            for entry in filtered {
                                let r = &entry.row;
                                label_nowrap(
                                    ui,
                                    RichText::new(entry.name)
                                        .size(12.0)
                                        .strong()
                                        .color(theme::stat_color(entry.name)),
                                );

                                // Stacked source proportion micro-bar (Base / Guild / EQ / Magic / Presents)
                                paint_source_mix_bar(ui, r);

                                let right_num = |ui: &mut Ui, txt: String, col: Color32| {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        label_nowrap(ui, mono(txt, col));
                                    });
                                };

                                right_num(
                                    ui,
                                    fmt_plain(r.base),
                                    if r.base != 0 { TEXT } else { TEXT_FAINT },
                                );
                                right_num(
                                    ui,
                                    fmt_plain(r.guild),
                                    if r.guild != 0 { TEXT_DIM } else { TEXT_FAINT },
                                );
                                right_num(
                                    ui,
                                    fmt_plain(r.eq),
                                    if r.eq != 0 { GOLD } else { TEXT_FAINT },
                                );
                                right_num(
                                    ui,
                                    fmt_signed(r.magic),
                                    if r.magic > 0 {
                                        GREEN
                                    } else if r.magic < 0 {
                                        RED
                                    } else {
                                        TEXT_FAINT
                                    },
                                );
                                right_num(
                                    ui,
                                    fmt_signed(r.presents),
                                    if r.presents > 0 {
                                        TEAL
                                    } else if r.presents < 0 {
                                        RED
                                    } else {
                                        TEXT_FAINT
                                    },
                                );

                                let total = r.computed_total();
                                let t_col = if r.magic > 0 || r.presents > 0 {
                                    GREEN
                                } else if r.magic < 0 || r.presents < 0 {
                                    RED
                                } else {
                                    TEXT
                                };
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    label_nowrap(ui, mono(total.to_string(), t_col).strong());
                                });
                                ui.end_row();
                            }
                        });
                });

            // Legend for stacked micro-bar
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(10.0, 2.0);
                legend_dot(ui, TEXT_DIM, "Base".into());
                legend_dot(ui, BLUE, "Guild".into());
                legend_dot(ui, GOLD, "EQ".into());
                legend_dot(ui, GREEN, "Magic".into());
                legend_dot(ui, TEAL, "Presents".into());
                if tel.special.carry_weight > 0 {
                    legend_dot(
                        ui,
                        AMBER,
                        format!("Carry +{}", tel.special.carry_weight),
                    );
                }
            });
        },
    );
}

// ── Custom micro-visualizations ─────────────────────────────────────────────

fn paint_segmented_bar(ui: &mut Ui, height: f32, segments: &[(f32, Color32)]) {
    paint_segmented_bar_tips(ui, height, segments, &[]);
}

/// Segmented bar where hovering a segment shows `tips[i]` (empty tips: no tooltip).
fn paint_segmented_bar_tips(ui: &mut Ui, height: f32, segments: &[(f32, Color32)], tips: &[String]) {
    let w = ui.available_width().max(40.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, height), Sense::hover());
    let hover = resp.hover_pos();
    let mut hovered_tip: Option<&String> = None;
    let p = ui.painter();
    let r = CornerRadius::same((height / 2.0).round() as u8);
    p.rect_filled(rect, r, SURFACE_HI);

    let mut x = rect.left();
    for (i, &(frac, col)) in segments.iter().enumerate() {
        if frac <= 0.001 {
            continue;
        }
        let seg_w = (w * frac).min(rect.right() - x);
        if seg_w <= 0.5 {
            continue;
        }
        let seg_rect = Rect::from_min_max(egui::pos2(x, rect.top()), egui::pos2(x + seg_w, rect.bottom()));
        p.rect_filled(seg_rect, r, col);
        if let (Some(h), Some(tip)) = (hover, tips.get(i)) {
            if seg_rect.contains(h) && !tip.is_empty() {
                hovered_tip = Some(tip);
            }
        }
        x += seg_w;
    }
    p.rect_stroke(rect, r, Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
    if let Some(tip) = hovered_tip {
        let tip = tip.clone();
        resp.on_hover_ui_at_pointer(|ui| {
            ui.label(tip);
        });
    }
}

/// Range bar: dim part = 0..min, bright part = min..max. `tips` = (dim, bright) hover texts.
fn paint_range_bar(
    ui: &mut Ui,
    min_v: f32,
    max_v: f32,
    scale_max: f32,
    color: Color32,
    tips: Option<(String, String)>,
) {
    let w = ui.available_width().max(40.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 8.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(4), SURFACE_HI);
    let hi = (max_v / scale_max.max(1.0)).clamp(0.0, 1.0);
    let lo = (min_v / scale_max.max(1.0)).clamp(0.0, hi);
    let base_rect = Rect::from_min_max(rect.min, egui::pos2(rect.left() + w * lo, rect.bottom()));
    p.rect_filled(base_rect, CornerRadius::same(4), tint(color, 0.35));
    let span_rect = Rect::from_min_max(
        egui::pos2(rect.left() + w * lo, rect.top()),
        egui::pos2(rect.left() + w * hi, rect.bottom()),
    );
    p.rect_filled(span_rect, CornerRadius::same(4), color);
    if let (Some(h), Some((base_tip, span_tip))) = (resp.hover_pos(), tips) {
        let tip = if h.x < span_rect.left() { base_tip } else { span_tip };
        resp.on_hover_ui_at_pointer(|ui| {
            ui.label(tip);
        });
    }
}

fn paint_source_mix_bar(ui: &mut Ui, r: &StatRow) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(54.0, 6.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(3), SURFACE_HI);

    let b = r.base.max(0) as f32;
    let g = r.guild.max(0) as f32;
    let eq = r.eq.max(0) as f32;
    let m = r.magic.max(0) as f32;
    let pr = r.presents.max(0) as f32;
    let sum = (b + g + eq + m + pr).max(1.0);

    let mut x = rect.left();
    for (val, col) in [(b, TEXT_DIM), (g, BLUE), (eq, GOLD), (m, GREEN), (pr, TEAL)] {
        if val <= 0.0 {
            continue;
        }
        let seg_w = (rect.width() * (val / sum)).min(rect.right() - x);
        if seg_w > 0.3 {
            p.rect_filled(
                Rect::from_min_max(egui::pos2(x, rect.top()), egui::pos2(x + seg_w, rect.bottom())),
                CornerRadius::same(2),
                col,
            );
            x += seg_w;
        }
    }
    resp.on_hover_ui(|ui| { ui.label(format!(
        "Base {} • Guild {} • EQ {} • Magic {} • Presents {}",
        r.base, r.guild, r.eq, r.magic, r.presents
    )); });
}

fn metric_row(ui: &mut Ui, label: &str, value: String, color: Color32, tip: &str) {
    ui.horizontal(|ui| {
        label_trunc(ui, RichText::new(label).color(TEXT_DIM)).on_hover_text(tip);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            label_nowrap(ui, mono(value, color).strong()).on_hover_text(tip);
        });
    });
}

fn ehp_type_row(
    ui: &mut Ui,
    label: &str,
    ehp_val: f32,
    max_ehp: f32,
    detail: String,
    color: Color32,
) {
    let bar_w = if ui.available_width() < 360.0 { 44.0 } else { 72.0 };
    ui.horizontal(|ui| {
        label_nowrap(ui, RichText::new(label).size(12.0).color(color).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            label_nowrap(ui, mono(fmt_f(ehp_val), TEXT).strong());
            label_nowrap(ui, small(detail, TEXT_DIM));
            progress(ui, (ehp_val / max_ehp).clamp(0.04, 1.0), color, bar_w, 6.0);
        });
    });
}

fn legend_dot(ui: &mut Ui, color: Color32, text: String) {
    // Allocate as a single atomic widget so `ui.horizontal_wrapped` wraps cleanly
    // instead of overflowing a nested `ui.horizontal` past the card width.
    let font_id = egui::FontId::proportional(SIZE_SMALL);
    let galley = ui.painter().layout_no_wrap(text, font_id, TEXT_DIM);
    let dot_d = 7.0;
    let gap = 4.0;
    let size = Vec2::new(dot_d + gap + galley.size().x, galley.size().y.max(dot_d));
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    let center = egui::pos2(rect.left() + dot_d * 0.5, rect.center().y);
    p.circle_filled(center, dot_d * 0.5, color);
    let text_pos = egui::pos2(
        rect.left() + dot_d + gap,
        rect.center().y - galley.size().y * 0.5,
    );
    p.galley(text_pos, galley, TEXT_DIM);
}

/// 8. Combat Log: numbers measured from the live chat log, next to the formula estimates.
/// Returns true when the user asks to reset the session.
pub fn render_combat_log_panel(
    ui: &mut Ui,
    log: &crate::combat_log::CombatLog,
    tel: &StatsTelemetry,
) -> bool {
    let mut reset = false;
    let d = &tel.damage;
    card_titled(
        ui,
        "Combat Log (measured)",
        |ui| {
            if !log.is_empty() && ghost_button(ui, "Reset", TEXT_DIM).clicked() {
                reset = true;
            }
            if !log.is_empty() {
                pill(ui, format!("{} kills", log.kills), GOLD);
            }
        },
        |ui| {
            if log.is_empty() {
                label_trunc(ui, small("Fight a mob: hits, Backstab and procs are read from the game chat.", TEXT_DIM));
                return;
            }
            ui.spacing_mut().item_spacing.y = 8.0;

            metric_row(
                ui,
                &format!("Hits ({})", log.hits.n),
                format!(
                    "{} – {}  (avg {})",
                    format_num(log.hits.min),
                    format_num(log.hits.max),
                    fmt_f(log.hits.avg())
                ),
                GOLD,
                &format!(
                    "Normal swings seen in chat. Stats estimate: {} – {} (avg {}). \
                     The game's MIN.DAM / MAX.DAM are the swing range before procs.",
                    fmt_f(d.normal_min),
                    fmt_f(d.normal_max),
                    fmt_f(d.normal_avg)
                ),
            );
            if log.backstabs.n + log.backstab_fails > 0 {
                metric_row(
                    ui,
                    &format!(
                        "Backstab ({}/{}, {:.0}%)",
                        log.backstabs.n,
                        log.backstabs.n + log.backstab_fails,
                        log.backstab_rate_pct()
                    ),
                    format!("avg {}  max {}", fmt_f(log.backstabs.avg()), format_num(log.backstabs.max)),
                    RED,
                    &format!(
                        "Wiki estimate: {:.0}% chance, {} – {}. Kill-stabs only deal the mob's remaining HP, so they pull the average down.",
                        d.backstab_chance_pct,
                        fmt_f(d.backstab_min),
                        fmt_f(d.backstab_max)
                    ),
                );
            }
            if log.bleeds.n > 0 {
                metric_row(
                    ui,
                    &format!("Bleeding ({} ticks)", log.bleeds.n),
                    format!("avg {}  total {}", fmt_f(log.bleeds.avg()), format_num(log.bleeds.sum)),
                    PINK,
                    "Open Wounds bleed ticks; damage depends on the mob's current HP.",
                );
            }
            metric_row(
                ui,
                "Damage taken",
                if log.taken.n > 0 {
                    format!("avg {}  max {}", fmt_f(log.taken.avg()), format_num(log.taken.max))
                } else {
                    "—".into()
                },
                AMBER,
                &format!(
                    "Mob hits after shields and mitigation. Mob landed {:.0}% of {} attacks.",
                    log.mob_hit_rate_pct(),
                    log.mob_attacks()
                ),
            );

            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(16.0, 6.0);
                stat_tile(ui, "DPS", fmt_f(log.dps()), GOLD);
                stat_tile(ui, "Exp / hour", fmt_f(log.exp_per_hour()), GREEN);
                stat_tile(ui, "Hit rate", format!("{:.0}%", log.hit_rate_pct()), GOLD);
                stat_tile(ui, "Wound / hit", format!("{:.0}%", log.wound_rate_pct()), PINK);
                stat_tile(ui, "Massacre / hit", format!("{:.0}%", log.massacre_rate_pct()), RED);
                stat_tile(ui, "Parry", format!("{:.0}%", log.parry_rate_pct()), TEAL);
                stat_tile(ui, "Riposte", format!("{:.0}%", log.riposte_rate_pct()), TEAL);
                stat_tile(ui, "Tumbles", log.tumbles.to_string(), GREEN);
                stat_tile(ui, "Vampire", format_num(log.vampire), RED);
                stat_tile(ui, "Mana steal", format_num(log.mana_steal), BLUE);
                stat_tile(ui, "Reflected", format_num(log.reflected), PINK);
                stat_tile(ui, "Shield breaks", log.shield_breaks.to_string(), TEAL);
            });

            egui::CollapsingHeader::new(small("Recent combat lines", TEXT_DIM))
                .id_salt("combat_log_recent")
                .show(ui, |ui| {
                    for l in log.recent.iter().rev().take(20) {
                        label_trunc(ui, mono(l, TEXT_DIM).size(11.0));
                    }
                });
        },
    );
    reset
}
