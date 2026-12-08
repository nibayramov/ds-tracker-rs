//! Adaptive application shell: wide sidebar, narrow compact header + icon tabs,
//! automation controls panel, bottom status bar, and offline waiting state.

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Layout, Margin, Rect,
    RichText, Sense, Stroke, StrokeKind, Ui, Vec2,
};

use crate::ui::icons;
use crate::ui::theme::{self, *};
use crate::ui::widgets::*;

use super::state::ActiveTab;
use super::TrackerApp;

impl TrackerApp {
    fn tab_badge(&self, tab: ActiveTab) -> Option<String> {
        match tab {
            ActiveTab::Overview => self
                .snapshot
                .as_ref()
                .filter(|s| !s.targets.is_empty())
                .map(|s| s.targets.len().to_string()),
            ActiveTab::Stats => self.snapshot.as_ref().and_then(|s| {
                let timed = s.affects.iter().filter(|a| a.remaining_secs > 0).count();
                if timed > 0 {
                    Some(timed.to_string())
                } else if !s.affects.is_empty() {
                    Some(s.affects.len().to_string())
                } else {
                    None
                }
            }),
            ActiveTab::Gear => self.snapshot.as_ref().map(|s| {
                let bag_w: i32 = self
                    .inventory_items
                    .iter()
                    .map(|i| i.weight.max(0).saturating_mul(i.qty.max(1) as i32))
                    .sum();
                let max_w = 100 + (s.stats.str_stat.base + s.stats.str_stat.guild).max(0) * 10;
                let pct = ((bag_w as f32 / max_w.max(1) as f32) * 100.0).round() as i32;
                format!("{pct}%")
            }),
            ActiveTab::Skills => self
                .snapshot
                .as_ref()
                .map(|s| (s.skills.len() + s.spells.len()).to_string()),
            ActiveTab::Quests => {
                if let Some(s) = self.snapshot.as_ref() {
                    let ready = s
                        .quests
                        .iter()
                        .filter(|q| q.status == crate::reader::QuestStatus::ReadyToTurnIn)
                        .count();
                    let active = s
                        .quests
                        .iter()
                        .filter(|q| q.status == crate::reader::QuestStatus::InProgress)
                        .count();
                    if ready > 0 {
                        Some(format!("{ready}!"))
                    } else if active > 0 {
                        Some(active.to_string())
                    } else if !s.quests.is_empty() {
                        Some(s.quests.len().to_string())
                    } else {
                        None
                    }
                } else {
                    let n = self.quest_cache.len();
                    (n > 0).then(|| n.to_string())
                }
            }
            ActiveTab::Prices => {
                let n = self.price_db.unique_item_count();
                (n > 0).then(|| n.to_string())
            }
            ActiveTab::World => {
                let n = self.world_db.locations.len();
                (n > 0).then(|| n.to_string())
            }
        }
    }

    fn toggle_pin(&mut self, ctx: &egui::Context) {
        self.always_on_top = !self.always_on_top;
        let level = if self.always_on_top {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
    }

    fn any_automation_active(&self) -> bool {
        self.auto_collect || self.auto_num0 || self.auto_stairs
    }

    /// Wide-mode left sidebar: brand, nav list with count badges, automation panel at bottom.
    pub(crate) fn sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("nav_sidebar")
            .resizable(false)
            .exact_width(214.0)
            .frame(
                egui::Frame::NONE
                    .fill(SIDEBAR)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(Margin::symmetric(12, 14)),
            )
            .show(ctx, |ui| {
                // ── Brand & Pin ──
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        label_nowrap(
                            ui,
                            RichText::new(format!("{} DarkSwords", icons::SWORD))
                                .size(16.0)
                                .strong()
                                .color(GOLD),
                        );
                        label_nowrap(ui, small("Live Companion", TEXT_FAINT));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let pin_col = if self.always_on_top { GOLD } else { TEXT_DIM };
                        let pin_fill = if self.always_on_top {
                            tint(GOLD, 0.18)
                        } else {
                            Color32::TRANSPARENT
                        };
                        let pin_stroke = if self.always_on_top {
                            Stroke::new(1.0_f32, tint(GOLD, 0.45))
                        } else {
                            Stroke::NONE
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(icons::PUSH_PIN).size(14.5).color(pin_col),
                                )
                                    .fill(pin_fill)
                                    .stroke(pin_stroke)
                                    .corner_radius(CornerRadius::same(6))
                                    .min_size(Vec2::new(26.0, 26.0)),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(if self.always_on_top {
                                "Pinned on top (click to unpin)"
                            } else {
                                "Pin window on top"
                            })
                            .clicked()
                        {
                            self.toggle_pin(ctx);
                        }
                    });
                });

                ui.add_space(14.0);

                // ── Navigation items ──
                section_title(ui, "Navigation");
                ui.add_space(4.0);
                for (idx, tab) in ActiveTab::ALL.iter().copied().enumerate() {
                    let badge = self.tab_badge(tab);
                    let selected = self.active_tab == tab;
                    let offline_dim = self.snapshot.is_none() && tab.needs_game();
                    if sidebar_nav_item(
                        ui,
                        tab.icon(),
                        tab.label(),
                        badge.as_deref(),
                        selected,
                        offline_dim,
                        idx + 1,
                    ) {
                        self.active_tab = tab;
                    }
                    ui.add_space(2.0);
                }

                // ── Bottom-anchored Automation panel ──
                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    egui::Frame::NONE
                        .fill(SURFACE)
                        .stroke(Stroke::new(1.0_f32,
                            if self.any_automation_active() {
                                mix(BORDER, GOLD, 0.45)
                            } else {
                                BORDER
                            },
                        ))
                        .corner_radius(CornerRadius::same(RADIUS_CARD))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                                self.automation_panel_body(ui, false);
                            });
                        });
                });
            });
    }

    /// Narrow-mode header: brand, live dot, ⚡ automation popover toggle, 📌 pin, and compact icon tab bar.
    pub(crate) fn compact_header(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("compact_top_bar")
            .frame(
                egui::Frame::NONE
                    .fill(SIDEBAR)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(Margin::symmetric(10, 8)),
            )
            .show(ctx, |ui| {
                // Row 1: Brand + status dot + controls
                ui.horizontal(|ui| {
                    label_nowrap(
                        ui,
                        RichText::new(format!("{} DarkSwords", icons::SWORD))
                            .size(14.5)
                            .strong()
                            .color(GOLD),
                    );
                    let dot_col = if self.snapshot.is_some() { GREEN } else { AMBER };
                    dot(ui, dot_col);

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let pin_col = if self.always_on_top { GOLD } else { TEXT_DIM };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(icons::PUSH_PIN).size(14.0).color(pin_col),
                                )
                                    .fill(if self.always_on_top {
                                        tint(GOLD, 0.18)
                                    } else {
                                        SURFACE_HI
                                    })
                                    .stroke(Stroke::new(1.0_f32,
                                        if self.always_on_top {
                                            tint(GOLD, 0.45)
                                        } else {
                                            BORDER
                                        },
                                    ))
                                    .corner_radius(CornerRadius::same(6))
                                    .min_size(Vec2::new(26.0, 24.0)),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("Pin window on top")
                            .clicked()
                        {
                            self.toggle_pin(ctx);
                        }

                        let auto_active = self.any_automation_active();
                        let auto_col = if auto_active || self.show_automation {
                            GOLD
                        } else {
                            TEXT_DIM
                        };
                        let auto_label = if auto_active {
                            format!("{} On", icons::LIGHTNING)
                        } else {
                            icons::LIGHTNING.to_string()
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(auto_label)
                                        .size(12.0)
                                        .strong()
                                        .color(auto_col),
                                )
                                .fill(if auto_active || self.show_automation {
                                    tint(GOLD, 0.18)
                                } else {
                                    SURFACE_HI
                                })
                                .stroke(Stroke::new(1.0_f32,
                                    if auto_active || self.show_automation {
                                        tint(GOLD, 0.5)
                                    } else {
                                        BORDER
                                    },
                                ))
                                .corner_radius(CornerRadius::same(6))
                                .min_size(Vec2::new(28.0, 24.0)),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("Toggle automation controls (Auto-Collect, Auto-Attack, Numpad)")
                            .clicked()
                        {
                            self.show_automation = !self.show_automation;
                        }
                    });
                });

                // Optional collapsible automation drawer
                if self.show_automation {
                    ui.add_space(6.0);
                    egui::Frame::NONE
                        .fill(SURFACE)
                        .stroke(Stroke::new(1.0_f32, BORDER_HI))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            self.automation_panel_body(ui, true);
                        });
                }

                ui.add_space(6.0);

                // Row 2: 5-column compact tab strip
                let avail = ui.available_width();
                let show_labels = avail >= 420.0;
                let tab_w = ((avail - 16.0) / ActiveTab::ALL.len() as f32).max(48.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for tab in ActiveTab::ALL {
                        let sel = self.active_tab == tab;
                        let badge = self.tab_badge(tab);
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(tab_w, 30.0), Sense::click());
                        let p = ui.painter();
                        let bg = if sel {
                            SURFACE_SEL
                        } else if resp.hovered() {
                            SURFACE_HI
                        } else {
                            Color32::TRANSPARENT
                        };
                        p.rect_filled(rect, CornerRadius::same(6), bg);
                        if sel {
                            let bar = Rect::from_min_max(
                                egui::pos2(rect.left() + 8.0, rect.bottom() - 2.0),
                                egui::pos2(rect.right() - 8.0, rect.bottom()),
                            );
                            p.rect_filled(bar, CornerRadius::same(1), GOLD);
                        }
                        let fg = if sel {
                            GOLD
                        } else if resp.hovered() {
                            TEXT
                        } else {
                            TEXT_DIM
                        };
                        let text = if show_labels {
                            format!("{} {}", tab.icon(), tab.label())
                        } else {
                            match &badge {
                                Some(b) => format!("{} {}", tab.icon(), b),
                                None => tab.icon().to_string(),
                            }
                        };
                        paint_text(ui, rect.center(), Align2::CENTER_CENTER, &text, 12.5, fg);
                        let tip = match badge {
                            Some(b) => format!("{} ({b})", tab.label()),
                            None => tab.label().to_string(),
                        };
                        if resp
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(tip)
                            .clicked()
                        {
                            self.active_tab = tab;
                        }
                    }
                });
            });
    }

    /// Shared automation controls (used in wide sidebar and narrow collapsible drawer).
    fn automation_panel_body(&mut self, ui: &mut Ui, compact: bool) {
        ui.horizontal(|ui| {
            let title_col = if self.any_automation_active() {
                GOLD
            } else {
                TEXT_DIM
            };
            label_nowrap(
                ui,
                RichText::new(format!("{} AUTOMATION", icons::LIGHTNING))
                    .size(10.5)
                    .strong()
                    .extra_letter_spacing(0.8)
                    .color(title_col),
            );
            if self.any_automation_active() {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    pill(ui, "ACTIVE", GREEN);
                });
            }
        });
        ui.add_space(6.0);

        // 1. Auto-Collect (G)
        ui.horizontal(|ui| {
            toggle(ui, &mut self.auto_collect);
            label_nowrap(
                ui,
                RichText::new("Collect (G)").size(12.5).color(if self.auto_collect {
                    TEXT
                } else {
                    TEXT_DIM
                }),
            );
            if self.auto_collect {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    label_nowrap(ui, mono(format!("{}", self.collect_count), GREEN).size(11.0));
                });
            }
        });
        if self.auto_collect || compact {
            ui.horizontal(|ui| {
                ui.spacing_mut().slider_width = if compact { 120.0 } else { 96.0 };
                ui.add(
                    egui::Slider::new(&mut self.auto_collect_ms, 200..=3000)
                        .suffix(" ms")
                        .step_by(50.0),
                );
            });
        }

        ui.add_space(4.0);

        // 2. Auto-Attack (TargetPanel WM_LBUTTONDBLCLK memory signal)
        let agr_blocked = self
            .snapshot
            .as_ref()
            .map(|s| s.dblclick_attack_blocked)
            .unwrap_or(false);
        ui.horizontal(|ui| {
            toggle(ui, &mut self.auto_num0);
            label_nowrap(
                ui,
                RichText::new("Auto-Attack").size(12.5).color(if self.auto_num0 {
                    TEXT
                } else {
                    TEXT_DIM
                }),
            );
            if self.auto_num0 {
                let col = if agr_blocked { TEXT_FAINT } else { AMBER };
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let lbl = label_nowrap(ui, mono(format!("{}", self.num0_count), col).size(11.0));
                    if agr_blocked {
                        lbl.on_hover_text(
                            "AGR (W) is ON in DarkSwords, which disables TargetPanel double-click attack. Press W in-game to turn it off.",
                        );
                    }
                });
            }
        });
        if self.auto_num0 || compact {
            ui.horizontal(|ui| {
                ui.spacing_mut().slider_width = if compact { 120.0 } else { 96.0 };
                ui.add(
                    egui::Slider::new(&mut self.auto_num0_ms, 200..=3000)
                        .suffix(" ms")
                        .step_by(50.0),
                );
            });
            if self.auto_num0 && agr_blocked {
                label_nowrap(ui, small("Turn off AGR (W) in-game to attack", AMBER))
                    .on_hover_text(
                        "DarkSwords blocks TargetPanel double-click attacks while AGR (W) is active.",
                    );
            } else if self.auto_num0 {
                ui.add_space(4.0);
                self.render_auto_attack_territory_mobs(ui, compact);
            }
        }

        ui.add_space(4.0);

        // 3. Numpad Controls
        ui.horizontal(|ui| {
            toggle(ui, &mut self.numpad_enabled);
            label_nowrap(
                ui,
                RichText::new("Numpad 0–9")
                    .size(12.5)
                    .color(if self.numpad_enabled { TEXT } else { TEXT_DIM }),
            )
            .on_hover_text("Num 0: Auto-Select #1 & Attack\nNum 1–9: Pick Target");
        });

        ui.add_space(4.0);

        // 4. Auto-Stairs
        ui.horizontal(|ui| {
            toggle(ui, &mut self.auto_stairs);
            label_nowrap(
                ui,
                RichText::new("Auto-Stairs")
                    .size(12.5)
                    .color(if self.auto_stairs { TEXT } else { TEXT_DIM }),
            )
            .on_hover_text(
                "Automatically go Up/Down when stepping onto a single-stair room.\nRemembers your previous room to prevent up -> down -> up loops.",
            );
        });
    }

    /// Scrollable checklist of mobs in the player's current territory for Auto-Attack.
    /// Active tracked quest mobs are checked by default; manual overrides persist per territory.
    fn render_auto_attack_territory_mobs(&mut self, ui: &mut Ui, compact: bool) {
        let Some(snap) = self.snapshot.as_ref() else {
            label_nowrap(ui, small("Connect to game to select mobs", TEXT_FAINT));
            return;
        };

        self.world_cache
            .ensure_fresh(&self.world_db, &self.bestiary_db, &self.price_db);

        let territory_name = super::poll::current_territory_name(&snap.location);
        let territory_key = territory_name.to_lowercase();
        let quest_mobs = super::poll::tracked_quest_mob_keys(&snap.quests);

        struct MobRow {
            mob_key: String,
            display_name: String,
            min_level: i32,
            max_level: i32,
            is_quest: bool,
            checked: bool,
        }

        let mut by_key: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        let mut rows: Vec<MobRow> = Vec::new();

        if let Some(terr) = self.world_cache.get_territory(&territory_name) {
            for m in &terr.mobs {
                let mk = super::poll::canonical_mob_key(&m.mob_name);
                if mk.is_empty() {
                    continue;
                }
                if let Some(&idx) = by_key.get(&mk) {
                    let existing = &mut rows[idx];
                    if m.min_level > 0
                        && (existing.min_level == 0 || m.min_level < existing.min_level)
                    {
                        existing.min_level = m.min_level;
                    }
                    if m.max_level > existing.max_level {
                        existing.max_level = m.max_level;
                    }
                } else {
                    let is_quest = quest_mobs.contains(&mk);
                    let checked = super::poll::is_mob_auto_attack_enabled(
                        &mk,
                        &territory_key,
                        &quest_mobs,
                        &self.auto_attack_overrides,
                    );
                    by_key.insert(mk.clone(), rows.len());
                    rows.push(MobRow {
                        mob_key: mk,
                        display_name: super::poll::normalize_target_mob_name(&m.mob_name),
                        min_level: m.min_level,
                        max_level: m.max_level,
                        is_quest,
                        checked,
                    });
                }
            }
        }

        // Also include any live mob currently in the room if not yet indexed in world_cache.
        for t in &snap.targets {
            if !t.is_mob || t.label.starts_with("pers ") || t.label.starts_with("Target #") {
                continue;
            }
            let display = super::poll::normalize_target_mob_name(&t.label);
            let mk = display.to_lowercase();
            if mk.is_empty() {
                continue;
            }
            if let Some(&idx) = by_key.get(&mk) {
                if t.level > 0 {
                    let existing = &mut rows[idx];
                    if existing.min_level == 0 || t.level < existing.min_level {
                        existing.min_level = t.level;
                    }
                    if t.level > existing.max_level {
                        existing.max_level = t.level;
                    }
                }
            } else {
                let is_quest = quest_mobs.contains(&mk);
                let checked = super::poll::is_mob_auto_attack_enabled(
                    &mk,
                    &territory_key,
                    &quest_mobs,
                    &self.auto_attack_overrides,
                );
                by_key.insert(mk.clone(), rows.len());
                rows.push(MobRow {
                    mob_key: mk,
                    display_name: display,
                    min_level: t.level.max(0),
                    max_level: t.level.max(0),
                    is_quest,
                    checked,
                });
            }
        }

        // Stable sort: quest mobs first, then by (min_level, name) so clicking never jumps rows.
        rows.sort_by(|a, b| {
            b.is_quest
                .cmp(&a.is_quest)
                .then_with(|| (a.min_level == 0).cmp(&(b.min_level == 0)))
                .then_with(|| a.min_level.cmp(&b.min_level))
                .then_with(|| {
                    a.display_name
                        .to_lowercase()
                        .cmp(&b.display_name.to_lowercase())
                })
        });

        let selected_count = rows.iter().filter(|r| r.checked).count();
        let total_count = rows.len();
        let has_overrides = self
            .auto_attack_overrides
            .get(&territory_key)
            .map(|m| !m.is_empty())
            .unwrap_or(false);
        let territory_label = if territory_name.is_empty() {
            "Current room".to_string()
        } else {
            territory_name.clone()
        };

        // Header: territory name + selected/total count
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let count_txt = format!("{selected_count}/{total_count}");
            let count_col = if selected_count > 0 { TEAL } else { TEXT_FAINT };
            let name_w = (ui.available_width() - 36.0).max(60.0);
            ui.allocate_ui_with_layout(
                Vec2::new(name_w, 16.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    label_trunc(
                        ui,
                        RichText::new(format!("{} {}", icons::MAP_PIN, territory_label))
                            .size(10.5)
                            .strong()
                            .color(TEXT_DIM),
                    )
                    .on_hover_text(format!("Current territory: {territory_label}"));
                },
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                label_nowrap(ui, mono(count_txt, count_col).size(10.0));
            });
        });

        if rows.is_empty() {
            label_trunc(ui, small(format!("No mobs in {territory_label}"), TEXT_FAINT));
            return;
        }

        // Quick actions: All / None / Reset
        let mut action_all = false;
        let mut action_none = false;
        let mut action_reset = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let mini_btn = |ui: &mut Ui, label: &str, col: Color32, tip: &str| -> bool {
                ui.add(
                    egui::Label::new(RichText::new(label).size(10.0).color(col))
                        .selectable(false)
                        .sense(Sense::click()),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(tip)
                .clicked()
            };
            if selected_count < total_count
                && mini_btn(ui, "All", TEXT_DIM, "Check all mobs in this territory")
            {
                action_all = true;
            }
            if selected_count > 0
                && mini_btn(ui, "None", TEXT_DIM, "Uncheck all mobs in this territory")
            {
                action_none = true;
            }
            if has_overrides
                && mini_btn(
                    ui,
                    "Reset",
                    TEAL,
                    "Reset this territory to quest mobs only (default)",
                )
            {
                action_reset = true;
            }
        });

        ui.add_space(2.0);

        let mut toggled: Option<(String, bool, bool)> = None;
        let max_h = if compact { 110.0 } else { 145.0 };
        egui::ScrollArea::vertical()
            .id_salt("auto_attack_territory_mobs")
            .max_height(max_h)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for row in &rows {
                    let row_w = ui.available_width().max(80.0);
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(row_w, 20.0), Sense::click());
                    let hovered = resp.hovered();
                    let p = ui.painter();

                    if hovered {
                        p.rect_filled(rect, CornerRadius::same(4), SURFACE_HI);
                    }

                    // 13x13 themed checkbox with Phosphor icons::CHECK
                    let box_rect = Rect::from_center_size(
                        egui::pos2(rect.left() + 8.5, rect.center().y),
                        Vec2::splat(13.0),
                    );
                    if row.checked {
                        let fill = if row.is_quest { TEAL } else { GOLD };
                        p.rect_filled(box_rect, CornerRadius::same(3), tint(fill, 0.24));
                        p.rect_stroke(
                            box_rect,
                            CornerRadius::same(3),
                            Stroke::new(1.0_f32, fill),
                            StrokeKind::Inside,
                        );
                        p.text(
                            box_rect.center(),
                            Align2::CENTER_CENTER,
                            icons::CHECK,
                            FontId::proportional(10.0),
                            fill,
                        );
                    } else {
                        p.rect_filled(box_rect, CornerRadius::same(3), SURFACE_HI);
                        p.rect_stroke(
                            box_rect,
                            CornerRadius::same(3),
                            Stroke::new(1.0_f32, if hovered { BORDER_HI } else { BORDER }),
                            StrokeKind::Inside,
                        );
                    }

                    // Right-side indicators: level + quest scroll icon
                    let mut right_x = rect.right() - 4.0;
                    if row.min_level > 0 {
                        let lvl_str = format!("{}", row.min_level);
                        let lvl_galley = p.layout_no_wrap(
                            lvl_str,
                            FontId::monospace(9.5),
                            TEXT_FAINT,
                        );
                        let w = lvl_galley.size().x;
                        p.galley(
                            egui::pos2(right_x - w, rect.center().y - lvl_galley.size().y * 0.5),
                            lvl_galley,
                            TEXT_FAINT,
                        );
                        right_x -= w + 4.0;
                    }
                    if row.is_quest {
                        p.text(
                            egui::pos2(right_x - 5.0, rect.center().y),
                            Align2::CENTER_CENTER,
                            icons::SCROLL,
                            FontId::proportional(10.5),
                            TEAL,
                        );
                        right_x -= 14.0;
                    }

                    // Truncated mob name
                    let name_left = box_rect.right() + 6.0;
                    let name_w = (right_x - name_left).max(20.0);
                    let name_col = if row.checked { TEXT } else { TEXT_DIM };
                    let name_rect = Rect::from_min_max(
                        egui::pos2(name_left, rect.top()),
                        egui::pos2(name_left + name_w, rect.bottom()),
                    );
                    let mut child_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(name_rect)
                            .layout(Layout::left_to_right(Align::Center)),
                    );
                    child_ui.add(
                        egui::Label::new(RichText::new(&row.display_name).size(11.0).color(name_col))
                            .truncate()
                            .selectable(false),
                    );

                    let lvl_tip = if row.min_level > 0 && row.max_level > row.min_level {
                        format!(" (Lv. {}-{})", row.min_level, row.max_level)
                    } else if row.min_level > 0 {
                        format!(" (Lv. {})", row.min_level)
                    } else {
                        String::new()
                    };
                    let quest_tip = if row.is_quest {
                        "\nActive tracked quest mob (checked by default)"
                    } else {
                        ""
                    };
                    let tip = format!(
                        "{}{lvl_tip}{quest_tip}\nClick to {} auto-attack",
                        row.display_name,
                        if row.checked { "disable" } else { "enable" }
                    );
                    if resp
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(tip)
                        .clicked()
                    {
                        toggled = Some((row.mob_key.clone(), !row.checked, row.is_quest));
                    }
                }
            });

        if action_reset {
            self.clear_auto_attack_overrides_for_territory(&territory_key);
        } else if action_all {
            for row in &rows {
                self.set_auto_attack_override(&territory_key, &row.mob_key, true, row.is_quest);
            }
        } else if action_none {
            for row in &rows {
                self.set_auto_attack_override(&territory_key, &row.mob_key, false, row.is_quest);
            }
        } else if let Some((mk, desired, is_quest)) = toggled {
            self.set_auto_attack_override(&territory_key, &mk, desired, is_quest);
        }
    }

    /// Bottom status bar: connection, active automation pills, and latest event.
    pub(crate) fn status_bar(&mut self, ctx: &egui::Context, wide: bool) {
        egui::TopBottomPanel::bottom("status_bar")
            .exact_height(26.0)
            .frame(
                egui::Frame::NONE
                    .fill(SIDEBAR)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(Margin::symmetric(12, 4)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let live = self.snapshot.is_some();
                    dot(ui, if live { GREEN } else { AMBER });
                    label_nowrap(
                        ui,
                        small(&self.status, if live { TEXT_DIM } else { AMBER }),
                    );

                    if wide && self.any_automation_active() {
                        ui.separator();
                        if self.auto_collect {
                            label_nowrap(
                                ui,
                                small(
                                    format!("Collect {}ms ({})", self.auto_collect_ms, self.collect_count),
                                    GREEN,
                                ),
                            );
                        }
                        if self.auto_num0 {
                            label_nowrap(
                                ui,
                                small(
                                    format!("Attack {}ms ({})", self.auto_num0_ms, self.num0_count),
                                    AMBER,
                                ),
                            );
                        }
                    }

                    // Right side: latest event or shortcut hint
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(ev) = &self.event {
                            let age = ev.at.elapsed().as_secs();
                            let col = if age < 30 {
                                ev.kind.color()
                            } else {
                                theme::mix(TEXT_FAINT, ev.kind.color(), 0.45)
                            };
                            label_trunc(
                                ui,
                                small(format!("{} {}", ev.kind.icon(), ev.text), col),
                            );
                        } else if wide {
                            label_nowrap(
                                ui,
                                small("Ctrl+1–6 tabs  •  Ctrl+F search", TEXT_FAINT),
                            );
                        }
                    });
                });
            });
    }

    /// Shown on live-only tabs (Overview / Gear / Skills) when DarkSwords.exe isn't running.
    pub(crate) fn render_waiting(&mut self, ui: &mut Ui) {
        ui.centered_and_justified(|ui| {
            egui::Frame::NONE
                .fill(SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(CornerRadius::same(RADIUS_CARD))
                .inner_margin(Margin::same(28))
                .show(ui, |ui| {
                    ui.set_max_width(400.0);
                    ui.vertical_centered(|ui| {
                        label_nowrap(ui, RichText::new(icons::SWORD).size(38.0).color(GOLD));
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Waiting for DarkSwords")
                                .size(18.0)
                                .strong()
                                .color(TEXT),
                        );
                        ui.add_space(4.0);
                        ui.label(dim(&self.status));
                        ui.add_space(10.0);
                        ui.label(small(
                            "Start DarkSwords.exe to see live character stats, gear, skills, and room targets. Your saved Prices and World databases are available offline:",
                            TEXT_FAINT,
                        ));
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            let w = ui.available_width();
                            ui.add_space(((w - 220.0) / 2.0).max(0.0));
                            if ghost_button(
                                ui,
                                format!(
                                    "{} Prices ({})",
                                    icons::COINS,
                                    self.price_db.unique_item_count()
                                ),
                                GOLD,
                            )
                            .clicked()
                            {
                                self.active_tab = ActiveTab::Prices;
                            }
                            if ghost_button(
                                ui,
                                format!(
                                    "{} World ({})",
                                    icons::MAP_TRIFOLD,
                                    self.world_db.locations.len()
                                ),
                                BLUE,
                            )
                            .clicked()
                            {
                                self.active_tab = ActiveTab::World;
                            }
                        });
                    });
                });
        });
    }
}

/// Custom-painted sidebar navigation row with gold left indicator and right count badge.
fn sidebar_nav_item(
    ui: &mut Ui,
    icon: &str,
    label: &str,
    badge: Option<&str>,
    selected: bool,
    dimmed: bool,
    shortcut_num: usize,
) -> bool {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::click());
    let p = ui.painter();

    let bg = if selected {
        SURFACE_SEL
    } else if resp.hovered() {
        SURFACE_HI
    } else {
        Color32::TRANSPARENT
    };
    p.rect_filled(rect, CornerRadius::same(7), bg);

    if selected {
        p.rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(1.0_f32, mix(BORDER, GOLD, 0.35)),
            StrokeKind::Inside,
        );
        let bar = Rect::from_min_max(
            egui::pos2(rect.left() + 1.0, rect.top() + 7.0),
            egui::pos2(rect.left() + 4.0, rect.bottom() - 7.0),
        );
        p.rect_filled(bar, CornerRadius::same(2), GOLD);
    }

    let fg = if selected {
        TEXT
    } else if dimmed {
        TEXT_FAINT
    } else if resp.hovered() {
        TEXT
    } else {
        TEXT_DIM
    };
    let icon_col = if selected { GOLD } else { fg };

    p.text(
        egui::pos2(rect.left() + 14.0, rect.center().y),
        Align2::LEFT_CENTER,
        icon,
        FontId::proportional(16.0),
        icon_col,
    );
    p.text(
        egui::pos2(rect.left() + 36.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.5),
        fg,
    );

    if let Some(b) = badge {
        let (bfg, bbg) = if selected {
            (GOLD, tint(GOLD, 0.20))
        } else {
            (TEXT_DIM, SURFACE_HI)
        };
        paint_badge(ui, rect, b, bfg, bbg);
    }

    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(format!("{label} (Ctrl+{shortcut_num})"))
        .clicked()
}
