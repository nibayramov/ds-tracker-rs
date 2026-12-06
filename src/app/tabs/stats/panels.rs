//! Modular UI panels for the Stats tab.

use std::collections::BTreeMap;

use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Layout, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};

use crate::reader::{FullStatEntry, GameSnapshot, GuildInfo, StatRow};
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
        let show_side_by_side = wide && avail >= 700.0;
        if show_side_by_side {
            let left_w = (avail * 0.44).clamp(260.0, 440.0);
            let right_w = (avail - left_w - 28.0).max(260.0);
            let col_w = ((right_w - 24.0) * 0.5).max(130.0);

            ui.horizontal_top(|ui| {
                // Left: Character identity + live vitals bars
                ui.allocate_ui_with_layout(
                    Vec2::new(left_w, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(left_w);
                        render_vitals_block(ui, snap, archetype_label, tel);
                    },
                );

                ui.add_space(6.0);
                let (div_r, _) = ui.allocate_exact_size(Vec2::new(1.0, 82.0), Sense::hover());
                ui.painter().rect_filled(div_r, 0, BORDER);
                ui.add_space(10.0);

                // Right: End Damage & Effective HP Pool in two clean side-by-side columns
                ui.allocate_ui_with_layout(
                    Vec2::new(col_w, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(col_w);
                        render_damage_headline(ui, tel);
                    },
                );

                let (d2, _) = ui.allocate_exact_size(Vec2::new(1.0, 74.0), Sense::hover());
                ui.painter().rect_filled(d2, 0, BORDER);
                ui.add_space(10.0);

                ui.allocate_ui_with_layout(
                    Vec2::new(col_w, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(col_w);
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
        let label = if tel.special.is_dual_wield {
            "END DMG / ROUND"
        } else {
            "END DMG / HIT"
        };
        label_nowrap(ui, small(label, TEXT_DIM).strong());
        let primary = if tel.special.is_dual_wield {
            d.dual_wield_round_avg
        } else {
            d.normal_avg
        };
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
        label_nowrap(ui, mono(sub, TEXT_DIM).size(11.0));
    });
}

fn render_ehp_headline(ui: &mut Ui, tel: &StatsTelemetry) {
    let e = &tel.ehp;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        label_nowrap(ui, small("EFFECTIVE HP POOL", TEXT_DIM).strong());
        label_nowrap(
            ui,
            RichText::new(fmt_f(e.phys_ehp_evasive))
                .monospace()
                .size(24.0)
                .strong()
                .color(GREEN),
        )
        .on_hover_text(format!(
            "Guaranteed (Mitigation + Shield): {}\nWith AC/Tumble Evasion ({:.0}% Est.): {}",
            fmt_f(e.phys_ehp_guaranteed),
            e.evasion_est_pct,
            fmt_f(e.phys_ehp_evasive)
        ));
        label_nowrap(
            ui,
            mono(
                format!(
                    "{} guaranteed • {} raw",
                    fmt_f(e.phys_ehp_guaranteed),
                    format_num(e.raw_pool as u64)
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

/// Normalize a guild name into its school/track family (e.g. "Elite School of Quickness" -> "Quickness").
fn guild_track_name(name: &str) -> String {
    let mut s = name.trim();
    for prefix in [
        "High School of ",
        "Elite School of ",
        "Middle School of ",
        "School of ",
        "Elite Guild of ",
        "Middle Guild of ",
        "High Guild of ",
        "Guild of ",
        "Academy of ",
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.trim();
            break;
        }
    }
    s.to_string()
}

/// Dedicated Guilds sub-tab inside Stats: guild stat contributions, grouped school tracks, and full list.
pub fn render_guilds_subtab(
    ui: &mut Ui,
    snap: &GameSnapshot,
    search: &mut String,
    wide: bool,
) {
    let total_glvl: i32 = snap.guilds.iter().map(|g| g.level).sum();
    let maxed_count = snap.guilds.iter().filter(|g| g.level >= 15).count();

    // 1. Guild Stat Bonuses Summary Card
    card_titled(
        ui,
        "Guild Progression & Stat Bonuses",
        |ui| {
            pill(ui, format!("{total_glvl} / {} lv", snap.level.max(total_glvl)), GOLD);
            pill(ui, format!("{maxed_count}/{} maxed", snap.guilds.len()), GREEN);
        },
        |ui| {
            let s = &snap.stats;
            let find_guild_val = |name: &str, fallback: i32| -> i32 {
                s.table
                    .iter()
                    .find(|e| e.name.eq_ignore_ascii_case(name))
                    .map(|e| e.row.guild)
                    .unwrap_or(fallback)
            };
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(18.0, 6.0);
                for (lbl, val, col) in [
                    ("CON", s.con.guild, theme::stat_color("CON")),
                    ("STR", s.str_stat.guild, theme::stat_color("STR")),
                    ("DEX", s.dex.guild, theme::stat_color("DEX")),
                    ("INT", s.int_stat.guild, theme::stat_color("INT")),
                    ("DAM", find_guild_val("MIN.DAM", s.dam_guild), GOLD),
                    ("CHTH", find_guild_val("CHTH", s.chth_guild), AMBER),
                    ("AC", find_guild_val("AC", s.ac_guild), GREEN),
                    ("HP", find_guild_val("HP", 0), RED),
                    ("MP", find_guild_val("MP", 0), BLUE),
                ] {
                    if val != 0 {
                        stat_tile(ui, lbl, format!("+{val}"), col);
                    }
                }
            });
        },
    );

    if snap.guilds.is_empty() {
        card(ui, |ui| {
            empty_state(
                ui,
                icons::BOOK_OPEN,
                "No guilds learned yet",
                "Learned guilds from TGuildTreeForm will appear here automatically.",
            );
        });
        return;
    }

    // Group guilds by track/school
    let mut tracks: BTreeMap<String, Vec<&GuildInfo>> = BTreeMap::new();
    for g in &snap.guilds {
        tracks.entry(guild_track_name(&g.name)).or_default().push(g);
    }
    let mut track_list: Vec<(String, i32, Vec<&GuildInfo>)> = tracks
        .into_iter()
        .map(|(name, list)| {
            let sum: i32 = list.iter().map(|g| g.level).sum();
            (name, sum, list)
        })
        .collect();
    track_list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let q = search.trim().to_ascii_lowercase();
    let filtered_guilds: Vec<&GuildInfo> = snap
        .guilds
        .iter()
        .filter(|g| q.is_empty() || g.name.to_ascii_lowercase().contains(&q))
        .collect();

    let render_tracks_card = |ui: &mut Ui| {
        card_titled(
            ui,
            &format!("By School / Track ({})", track_list.len()),
            |ui| {
                label_nowrap(ui, small("Grouped tiers", TEXT_FAINT));
            },
            |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                let max_track = track_list.iter().map(|t| t.1).max().unwrap_or(15).max(15) as f32;
                for (track_name, sum, members) in &track_list {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.horizontal(|ui| {
                            label_trunc(ui, RichText::new(track_name).strong().color(TEXT));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                label_nowrap(ui, mono(format!("{sum} lv"), GOLD).strong());
                                progress(
                                    ui,
                                    (*sum as f32 / max_track).clamp(0.06, 1.0),
                                    GOLD,
                                    72.0,
                                    6.0,
                                );
                            });
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(5.0, 3.0);
                            for m in members {
                                let col = if m.level >= 15 { GREEN } else { AMBER };
                                pill(ui, format!("{} ({})", m.name, m.level), col);
                            }
                        });
                    });
                }
            },
        );
    };

    let render_all_guilds_card = |ui: &mut Ui, search: &mut String| {
        card_titled(
            ui,
            &format!("All Taken Guilds ({})", filtered_guilds.len()),
            |ui| {
                ui.add(
                    egui::TextEdit::singleline(search)
                        .hint_text("Filter guilds...")
                        .desired_width(140.0),
                );
            },
            |ui| {
                ui.spacing_mut().item_spacing.y = 5.0;
                for g in &filtered_guilds {
                    let maxed = g.level >= 15;
                    let col = if maxed { GREEN } else { AMBER };
                    ui.horizontal(|ui| {
                        dot(ui, col);
                        label_trunc(ui, RichText::new(&g.name).color(TEXT));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            label_nowrap(ui, mono(format!("Lv. {:>2}/15", g.level), col).strong());
                            progress(ui, (g.level as f32 / 15.0).clamp(0.06, 1.0), col, 70.0, 6.0);
                        });
                    });
                }
            },
        );
    };

    if wide && ui.available_width() >= 840.0 {
        let gap = 12.0;
        let half = ((ui.available_width() - gap) * 0.5).floor();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.allocate_ui_with_layout(
                Vec2::new(half, 0.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(half);
                    render_tracks_card(ui);
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(half, 0.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(half);
                    render_all_guilds_card(ui, search);
                },
            );
        });
    } else {
        render_tracks_card(ui);
        render_all_guilds_card(ui, search);
    }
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

                scenario_chip(
                    ui,
                    "Grindstone ×2",
                    &mut scenario.grindstone_2x,
                    tel.grindstone_live,
                    GOLD,
                    "PvE Grindstone / Catalyst: doubles damage against monsters",
                );
                scenario_chip(
                    ui,
                    "Sanctuary −50%",
                    &mut scenario.sanctuary_50,
                    tel.sanctuary_live,
                    TEAL,
                    "Sanctuary halves incoming damage (2× Effective HP)",
                );
                scenario_chip(
                    ui,
                    "Shadowdance 2× AC",
                    &mut scenario.shadowdance_2x_ac,
                    tel.shadowdance_live,
                    VIOLET,
                    "Elf racial: doubles Armor Class (AC) while active",
                );
                scenario_chip(
                    ui,
                    "Frenzy +25%",
                    &mut scenario.frenzy_on,
                    tel.frenzy_live,
                    AMBER,
                    "Simulated Frenzy physical damage boost (Est.)",
                );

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
                        .on_hover_text(format!("Match room target: {}", mob.label))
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

fn scenario_chip(
    ui: &mut Ui,
    label: &str,
    flag: &mut bool,
    live: bool,
    accent: Color32,
    tip: &str,
) {
    let active = *flag || live;
    let fill = if active { tint(accent, 0.22) } else { SURFACE_HI };
    let stroke = Stroke::new(1.0_f32, if active { accent } else { BORDER });
    let fg = if active { accent } else { TEXT_DIM };
    let text = if live {
        format!("{} {label} (Live)", icons::CHECK_CIRCLE)
    } else if *flag {
        format!("{} {label}", icons::CHECK)
    } else {
        label.to_string()
    };
    let resp = ui
        .add(
            egui::Button::new(RichText::new(text).size(11.5).strong().color(fg))
                .fill(fill)
                .stroke(stroke)
                .corner_radius(CornerRadius::same(12))
                .min_size(Vec2::new(0.0, 22.0)),
        )
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tip);
    if resp.clicked() && !live {
        *flag = !*flag;
    }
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
            );
            if d.phys_mult > 1.01 {
                pill(ui, format!("{:.2}× Mult", d.phys_mult), GOLD);
            }
        },
        |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;

            // Normal Swing Range
            ui.horizontal(|ui| {
                label_nowrap(ui, RichText::new("Physical Swing").strong().color(TEXT));
                if d.inverted_raw {
                    pill(ui, "Magic Buff Floor", GREEN).on_hover_text(format!(
                        "Raw TStatsForm shows MIN.DAM {} > MAX.DAM {} due to active magic buffs; normalized to {}–{}.",
                        d.raw_min_dam, d.raw_max_dam, fmt_f(d.normal_min), fmt_f(d.normal_max)
                    ));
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
            paint_range_bar(ui, d.normal_min, d.normal_max, d.normal_max.max(1.0), GOLD);

            // Dual-Wield expected round
            if sp.is_dual_wield {
                metric_row(
                    ui,
                    "Dual-Wield Round (Est.)",
                    format!(
                        "~{} / round  (+{:.0}% off-hand)",
                        fmt_f(d.dual_wield_round_avg),
                        d.dual_wield_offhand_factor * 100.0
                    ),
                    AMBER,
                    "Main-hand + off-hand swing scaled by Dual Weapon skill level.",
                );
            }

            // Backstab burst
            if d.has_backstab {
                metric_row(
                    ui,
                    &format!("Backstab Opener ({:.0}% Exact)", d.backstab_chance_pct),
                    format!("{} – {} (Est.)", fmt_f(d.backstab_min), fmt_f(d.backstab_max)),
                    RED,
                    "Trigger chance = min(95%, 42 + DEX/2). Burst damage scaled by Backstab level.",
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
            pill(ui, format!("Eva {:.0}% Est.", e.evasion_est_pct), GREEN);
        },
        |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;

            // Stacked eHP composition bar
            let total = e.phys_ehp_evasive.max(1.0);
            let hp_seg = (e.max_hp.max(0) as f32 / total).clamp(0.0, 1.0);
            let shield_seg = (e.heroic_shield.max(0) as f32 / total).clamp(0.0, 1.0 - hp_seg);
            let mitig_bonus = (e.phys_ehp_guaranteed - e.raw_pool as f32).max(0.0);
            let mitig_seg = (mitig_bonus / total).clamp(0.0, 1.0 - hp_seg - shield_seg);
            let eva_seg = (1.0 - hp_seg - shield_seg - mitig_seg).max(0.0);

            paint_segmented_bar(
                ui,
                12.0,
                &[
                    (hp_seg, RED),
                    (shield_seg, TEAL),
                    (mitig_seg, AMBER),
                    (eva_seg, GREEN),
                ],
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
                    format!("Mitig +{} (ABS {}, Soak {}%)", fmt_f(mitig_bonus), e.abs_total, e.soaking_capped),
                );
                legend_dot(
                    ui,
                    GREEN,
                    format!("Evasion +{} (AC {})", fmt_f((e.phys_ehp_evasive - e.phys_ehp_guaranteed).max(0.0)), e.ac_effective),
                );
            });

            ui.separator();

            // Elemental & Physical eHP breakdown rows
            let max_ehp = e
                .phys_ehp_evasive
                .max(e.fire_ehp)
                .max(e.cold_ehp)
                .max(e.light_ehp)
                .max(1.0);

            ehp_type_row(
                ui,
                "Physical (Guar.)",
                e.phys_ehp_guaranteed,
                max_ehp,
                format!("{:.0}% DR", e.phys_mitigation_pct),
                AMBER,
            );
            ehp_type_row(
                ui,
                "Fire eHP (Est.)",
                e.fire_ehp,
                max_ehp,
                format!("{} res ({:.0}%)", e.fire_res, e.fire_mit_pct),
                theme::stat_color("Fire resist"),
            );
            ehp_type_row(
                ui,
                "Cold eHP (Est.)",
                e.cold_ehp,
                max_ehp,
                format!("{} res ({:.0}%)", e.cold_res, e.cold_mit_pct),
                theme::stat_color("Cold resist"),
            );
            ehp_type_row(
                ui,
                "Lightning eHP (Est.)",
                e.light_ehp,
                max_ehp,
                format!("{} res ({:.0}%)", e.light_res, e.light_mit_pct),
                theme::stat_color("Lightning resist"),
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
                        label_nowrap(ui, RichText::new("Total").size(11.5).strong().color(GOLD));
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

                        right_num(ui, fmt_plain(r.base), if r.base != 0 { TEXT } else { TEXT_FAINT });
                        right_num(ui, fmt_plain(r.guild), if r.guild != 0 { TEXT_DIM } else { TEXT_FAINT });
                        right_num(ui, fmt_plain(r.eq), if r.eq != 0 { GOLD } else { TEXT_FAINT });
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
    let w = ui.available_width().max(40.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, height), Sense::hover());
    let p = ui.painter();
    let r = CornerRadius::same((height / 2.0).round() as u8);
    p.rect_filled(rect, r, SURFACE_HI);

    let mut x = rect.left();
    for &(frac, col) in segments {
        if frac <= 0.001 {
            continue;
        }
        let seg_w = (w * frac).min(rect.right() - x);
        if seg_w <= 0.5 {
            continue;
        }
        let seg_rect = Rect::from_min_max(egui::pos2(x, rect.top()), egui::pos2(x + seg_w, rect.bottom()));
        p.rect_filled(seg_rect, r, col);
        x += seg_w;
    }
    p.rect_stroke(rect, r, Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
}

fn paint_range_bar(ui: &mut Ui, min_v: f32, max_v: f32, scale_max: f32, color: Color32) {
    let w = ui.available_width().max(40.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 8.0), Sense::hover());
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
    resp.on_hover_text(format!(
        "Base {} • Guild {} • EQ {} • Magic {} • Presents {}",
        r.base, r.guild, r.eq, r.magic, r.presents
    ));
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
    ui.horizontal(|ui| {
        label_nowrap(ui, RichText::new(label).size(12.0).color(color).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            label_nowrap(ui, mono(fmt_f(ehp_val), TEXT).strong());
            label_nowrap(ui, small(detail, TEXT_DIM));
            progress(ui, (ehp_val / max_ehp).clamp(0.04, 1.0), color, 72.0, 6.0);
        });
    });
}

fn legend_dot(ui: &mut Ui, color: Color32, text: String) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        dot(ui, color);
        label_nowrap(ui, small(text, TEXT_DIM));
    });
}
