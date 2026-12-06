//! Overview tab: character hero, location, room targets, full stat breakdown, and guilds.

use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Layout, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};

use crate::reader::{FullStatEntry, GameSnapshot};
use crate::ui::icons;
use crate::ui::theme::{self, *};
use crate::ui::widgets::*;

use crate::app::state::{ActiveTab, UiAction};
use crate::app::TrackerApp;

impl TrackerApp {
    pub(crate) fn render_overview_tab(&mut self, ui: &mut Ui, snap: &GameSnapshot, wide: bool) {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);

                // Character Hero Card (always full width at top)
                render_hero_card(ui, snap, wide);

                let avail = ui.available_width();
                if wide && avail >= 660.0 {
                    // 2-column dashboard: Left (Location + Targets + Guilds), Right (Stats)
                    ui.columns(2, |cols| {
                        cols[0].spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
                        cols[1].spacing_mut().item_spacing = Vec2::new(10.0, 10.0);

                        render_location_card(&mut cols[0], snap, &mut self.pending);
                        render_targets_card(
                            &mut cols[0],
                            snap,
                            self.selected_target,
                            &mut self.pending,
                        );
                        if !snap.guilds.is_empty() {
                            render_guilds_card(&mut cols[0], snap);
                        }

                        render_stats_card(&mut cols[1], snap, &mut self.pending);
                    });
                } else {
                    render_location_card(ui, snap, &mut self.pending);
                    render_targets_card(ui, snap, self.selected_target, &mut self.pending);
                    render_stats_card(ui, snap, &mut self.pending);
                    if !snap.guilds.is_empty() {
                        render_guilds_card(ui, snap);
                    }
                }
            });
    }
}

fn render_hero_card(ui: &mut Ui, snap: &GameSnapshot, wide: bool) {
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
                    });
                    label_nowrap(
                        ui,
                        mono(
                            format!("XP {}", format_num(snap.experience.max(0) as u64)),
                            TEXT_DIM,
                        ),
                    );
                });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 18.0;
                    stat_tile(ui, "Bank", gold(snap.bank_gold), TEXT_DIM);
                    let (r, _) = ui.allocate_exact_size(Vec2::new(1.0, 32.0), Sense::hover());
                    ui.painter().rect_filled(r, 0, BORDER);
                    stat_tile(ui, "Gold", gold(snap.gold), GOLD);
                });
            });
        } else {
            ui.horizontal(|ui| {
                label_trunc(
                    ui,
                    RichText::new(&snap.name).size(19.0).strong().color(TEXT),
                );
                pill(ui, format!("Lv. {}", snap.level), GOLD);
            });
            label_nowrap(
                ui,
                mono(
                    format!("XP {}", format_num(snap.experience.max(0) as u64)),
                    TEXT_DIM,
                ),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 18.0;
                stat_tile(ui, "Gold", gold(snap.gold), GOLD);
                stat_tile(ui, "Bank", gold(snap.bank_gold), TEXT_DIM);
            });
        }

        if !snap.currencies.is_empty() {
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                for (cname, val) in &snap.currencies {
                    pill(ui, format!("{cname}: {}", format_num(*val)), TEAL);
                }
            });
        }
    });
}

fn render_location_card(ui: &mut Ui, snap: &GameSnapshot, actions: &mut Vec<UiAction>) {
    let loc = &snap.location;
    card_titled(
        ui,
        "Location",
        |ui| {
            if loc.location_id > 0
                && loc_chip(ui, loc.location_id)
                    .on_hover_text("Copy current location #ID")
                    .clicked()
            {
                actions.push(UiAction::MoveTo(
                    loc.location_id,
                    loc.location_name.clone(),
                ));
            }
            label_nowrap(ui, mono(format!("({}, {})", loc.x, loc.y), TEXT_DIM));
        },
        |ui| {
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
        },
    );
}

fn render_targets_card(
    ui: &mut Ui,
    snap: &GameSnapshot,
    selected_target: usize,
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
                            // Key hint [1]..[9]
                            pill(
                                ui,
                                format!("{}", t.index),
                                if selected { GOLD } else { TEXT_DIM },
                            );

                            let kind_icon = if t.is_mob && !t.label.starts_with("pers ") {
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

fn render_stats_card(ui: &mut Ui, snap: &GameSnapshot, actions: &mut Vec<UiAction>) {
    let s = &snap.stats;
    card_titled(
        ui,
        "Character Stats",
        |ui| {
            if ghost_button(ui, format!("{} Details", icons::CHART_BAR), GOLD)
                .on_hover_text("Open full Stats, End Damage, eHP, Buffs & Triggers (Ctrl+2)")
                .clicked()
            {
                actions.push(UiAction::OpenTab(ActiveTab::Stats));
            }
            if s.hp_total > 0 || s.mp_total > 0 {
                pill(ui, format!("MP {}", s.mp_total), BLUE);
                pill(ui, format!("HP {}", s.hp_total), RED);
            }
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

            let fmt_plain = |v: i32| -> String {
                if v != 0 {
                    v.to_string()
                } else {
                    "—".into()
                }
            };
            let fmt_signed = |v: i32| -> String {
                if v > 0 {
                    format!("+{v}")
                } else if v < 0 {
                    v.to_string()
                } else {
                    "—".into()
                }
            };

            egui::Grid::new("overview_stats_grid")
                .num_columns(7)
                .striped(true)
                .spacing([12.0, 4.0])
                .min_col_width(34.0)
                .show(ui, |ui| {
                    header_text(ui, "Stat");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        header_text(ui, "Base");
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        header_text(ui, "Guild");
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        header_text(ui, "EQ");
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        header_text(ui, "Magic");
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        header_text(ui, "Pres");
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        label_nowrap(ui, RichText::new("Total").size(11.5).strong().color(GOLD));
                    });
                    ui.end_row();

                    let mut prev_group = entries.first().map(|e| e.group).unwrap_or(0);
                    for entry in entries {
                        if entry.group != prev_group {
                            for _ in 0..7 {
                                ui.separator();
                            }
                            ui.end_row();
                            prev_group = entry.group;
                        }
                        let r = &entry.row;
                        label_nowrap(
                            ui,
                            RichText::new(entry.name)
                                .size(12.0)
                                .strong()
                                .color(theme::stat_color(entry.name)),
                        );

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
                                GREEN
                            } else if r.presents < 0 {
                                RED
                            } else {
                                TEXT_FAINT
                            },
                        );

                        let boosted = r.magic > 0 || r.presents > 0;
                        let debuffed = r.magic < 0 || r.presents < 0;
                        let total = r.computed_total();
                        let total_col = if boosted {
                            GREEN
                        } else if debuffed {
                            RED
                        } else {
                            TEXT
                        };
                        let total_txt = if boosted {
                            format!("{total} {}", icons::CARET_UP)
                        } else if debuffed {
                            format!("{total} {}", icons::CARET_DOWN)
                        } else {
                            total.to_string()
                        };
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            label_nowrap(ui, mono(total_txt, total_col).strong()).on_hover_text(
                                format!(
                                    "{}: {} total (Base {}, Guild {}, EQ {}, Magic {}, Presents {})",
                                    entry.name, total, r.base, r.guild, r.eq, r.magic, r.presents
                                ),
                            );
                        });
                        ui.end_row();
                    }
                });
        },
    );
}

fn render_guilds_card(ui: &mut Ui, snap: &GameSnapshot) {
    let total_glvl: i32 = snap.guilds.iter().map(|g| g.level).sum();
    let max_lvl = snap
        .guilds
        .iter()
        .map(|g| g.level)
        .max()
        .unwrap_or(1)
        .max(1) as f32;

    card_titled(
        ui,
        &format!("Guilds ({})", snap.guilds.len()),
        |ui| {
            pill(ui, format!("{total_glvl} total lv"), GREEN);
        },
        |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            for g in &snap.guilds {
                ui.horizontal(|ui| {
                    label_trunc(ui, RichText::new(&g.name).color(TEXT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        label_nowrap(ui, mono(format!("Lv. {:>2}", g.level), GREEN).strong());
                        let ratio = (g.level as f32 / max_lvl).clamp(0.08, 1.0);
                        progress(ui, ratio, GREEN, 80.0, 6.0);
                    });
                });
            }
        },
    );
}
