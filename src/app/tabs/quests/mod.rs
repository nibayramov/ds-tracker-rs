//! Quests tab:
//! - Live `DarkSwords.exe` quest journal (`TQuestListForm`) with offline SQLite fallback.
//! - Adaptive Master–Inspector workspace (`>= 860px`) with inline detail drawer on compact overlays.
//! - Cross-system enrichment: region/location resolution, mob portraits & spawn-tile routing,
//!   bag quantity matching, market search links, XP reward totals, and personal pins & notes.

mod model;

use std::collections::BTreeMap;

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, Layout, Margin, Rect, RichText, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};

use crate::app::state::{QuestFilter, QuestGroupMode, QuestSort, QuestTypeFilter, UiAction};
use crate::app::TrackerApp;
use crate::reader::{GameSnapshot, QuestStatus, QuestType};
use crate::ui::icons;
use crate::ui::theme::*;
use crate::ui::widgets::*;

pub use model::{extract_mission_mob, QuestsUiState, RegionEntry};
use model::{build_enriched_quests, format_quest_dialogue, matches_filters, sort_quests, EnrichedQuest};

const INSPECTOR_BREAKPOINT: f32 = 860.0;
const INSPECTOR_WIDTH: f32 = 344.0;
const PANE_GAP: f32 = 14.0;

fn status_color(s: QuestStatus) -> Color32 {
    match s {
        QuestStatus::ReadyToTurnIn => GREEN,
        QuestStatus::InProgress => BLUE,
        QuestStatus::Story => AMBER,
        QuestStatus::Failed => RED,
    }
}

fn status_icon(s: QuestStatus) -> &'static str {
    match s {
        QuestStatus::ReadyToTurnIn => icons::CHECK_CIRCLE,
        QuestStatus::InProgress => icons::COMPASS,
        QuestStatus::Story => icons::BOOK_OPEN,
        QuestStatus::Failed => icons::WARNING,
    }
}

fn type_icon(t: QuestType) -> &'static str {
    match t {
        QuestType::Kill => icons::SWORD,
        QuestType::Collect => icons::PACKAGE,
        QuestType::DropHunt => icons::SKULL,
        QuestType::Talk => icons::CHAT_CIRCLE_TEXT,
        QuestType::Unknown => icons::SCROLL,
    }
}

fn type_color(t: QuestType) -> Color32 {
    match t {
        QuestType::Kill => RED,
        QuestType::Collect => GOLD,
        QuestType::DropHunt => VIOLET,
        QuestType::Talk => TEAL,
        QuestType::Unknown => TEXT_DIM,
    }
}

fn filter_chip(ui: &mut Ui, label: &str, active: bool, accent: Color32) -> bool {
    let fill = if active {
        tint(accent, 0.22)
    } else {
        SURFACE_HI
    };
    let stroke = if active {
        Stroke::new(1.0_f32, tint(accent, 0.6))
    } else {
        Stroke::new(1.0_f32, BORDER)
    };
    let text_col = if active { accent } else { TEXT_DIM };
    ui.add(
        egui::Button::new(RichText::new(label).size(SIZE_SMALL).color(text_col))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(12))
            .min_size(Vec2::new(0.0, 22.0)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
    .clicked()
}

impl TrackerApp {
    pub(crate) fn render_quests_tab(&mut self, ui: &mut Ui, snap: Option<&GameSnapshot>, _wide: bool) {
        let all_quests = build_enriched_quests(
            snap,
            &self.quest_cache,
            &self.region_id_map,
            &self.world_db,
            &self.bestiary_db,
            &self.bag_items,
        );

        let total_count = all_quests.len();
        let active_count = all_quests
            .iter()
            .filter(|q| q.info.status == QuestStatus::InProgress)
            .count();
        let ready_count = all_quests
            .iter()
            .filter(|q| q.info.status == QuestStatus::ReadyToTurnIn)
            .count();
        let nearby_count = all_quests
            .iter()
            .filter(|q| q.is_same_region || q.in_room_target_idx.is_some())
            .count();
        let pending_xp: u64 = all_quests
            .iter()
            .filter(|q| q.info.status == QuestStatus::ReadyToTurnIn)
            .map(|q| q.reward_xp)
            .sum();

        let is_live = snap.is_some();
        let player_name = snap.map(|s| s.name.as_str()).unwrap_or("");

        // ── Page Header & KPI Strip ──
        page_header(
            ui,
            &format!("{} Quests", icons::SCROLL),
            if is_live {
                "Live journal synced from DarkSwords.exe with smart region routing"
            } else {
                "Offline cached quest journal from ds_tracker.db"
            },
            |ui| {
                if is_live {
                    pill(ui, format!("{} Live", icons::CHECK_CIRCLE), GREEN);
                } else {
                    pill(ui, format!("{} Cached", icons::INFO), AMBER);
                }
                if pending_xp > 0 {
                    pill(
                        ui,
                        format!("{} +{} XP Ready", icons::SPARKLE, format_num(pending_xp)),
                        GOLD,
                    );
                }
            },
        );

        // Quick clickable KPI pills
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
            if filter_chip(
                ui,
                &format!("All ({total_count})"),
                self.quests_ui.filter == QuestFilter::All,
                GOLD,
            ) {
                self.quests_ui.filter = QuestFilter::All;
            }
            if filter_chip(
                ui,
                &format!("{} Active ({active_count})", icons::COMPASS),
                self.quests_ui.filter == QuestFilter::Active,
                BLUE,
            ) {
                self.quests_ui.filter = QuestFilter::Active;
            }
            if filter_chip(
                ui,
                &format!("{} Ready ({ready_count})", icons::CHECK_CIRCLE),
                self.quests_ui.filter == QuestFilter::Ready,
                GREEN,
            ) {
                self.quests_ui.filter = QuestFilter::Ready;
            }
            if filter_chip(
                ui,
                &format!("{} Nearby ({nearby_count})", icons::MAP_PIN),
                self.quests_ui.filter == QuestFilter::Nearby,
                TEAL,
            ) {
                self.quests_ui.filter = QuestFilter::Nearby;
            }
            let other_count = total_count.saturating_sub(active_count + ready_count);
            if filter_chip(
                ui,
                &format!("Other ({other_count})"),
                self.quests_ui.filter == QuestFilter::Other,
                AMBER,
            ) {
                self.quests_ui.filter = QuestFilter::Other;
            }
        });

        ui.add_space(6.0);

        // ── Search, Type Filter, Group & Sort Bar ──
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);
            let search_w = (ui.available_width() * 0.32).clamp(150.0, 260.0);
            search_field(
                ui,
                &mut self.quests_ui.search,
                "Search quests, mobs, regions, rewards...",
                search_w,
            );

            // Grouping selector
            segmented(
                ui,
                &mut self.quests_ui.group_mode,
                &[
                    (QuestGroupMode::ByRegion, format!("{} Region", icons::MAP_TRIFOLD)),
                    (QuestGroupMode::ByStatus, format!("{} Status", icons::LIST_CHECKS)),
                    (QuestGroupMode::Flat, "Flat".into()),
                ],
            );

            // Sort dropdown + direction toggle
            let sort_label = match self.quests_ui.sort {
                QuestSort::Status => "Status",
                QuestSort::Progress => "Progress",
                QuestSort::Region => "Region",
                QuestSort::Name => "Name",
                QuestSort::Reward => "Reward",
            };
            egui::ComboBox::from_id_salt("quest_sort_combo")
                .selected_text(format!("{} {sort_label}", icons::ARROWS_DOWN_UP))
                .width(105.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.quests_ui.sort, QuestSort::Status, "Status");
                    ui.selectable_value(&mut self.quests_ui.sort, QuestSort::Progress, "Progress");
                    ui.selectable_value(&mut self.quests_ui.sort, QuestSort::Region, "Region");
                    ui.selectable_value(&mut self.quests_ui.sort, QuestSort::Name, "Name");
                    ui.selectable_value(&mut self.quests_ui.sort, QuestSort::Reward, "Reward");
                });
            let dir_icon = if self.quests_ui.sort_asc {
                icons::ARROW_UP
            } else {
                icons::ARROW_DOWN
            };
            if icon_button(ui, dir_icon, "Toggle sort order").clicked() {
                self.quests_ui.sort_asc = !self.quests_ui.sort_asc;
            }
        });

        ui.add_space(4.0);

        // Type / Origin filter chips
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
            let chips = [
                (QuestTypeFilter::All, "All Types", TEXT_DIM),
                (QuestTypeFilter::Missions, "Missions", GOLD),
                (QuestTypeFilter::Story, "Story / Side", AMBER),
                (QuestTypeFilter::Kill, "Kill", RED),
                (QuestTypeFilter::Collect, "Collect", GOLD),
                (QuestTypeFilter::DropHunt, "Drop-Hunt", VIOLET),
                (QuestTypeFilter::Talk, "Talk", TEAL),
                (QuestTypeFilter::Tracked, "Tracked", BLUE),
                (QuestTypeFilter::Pinned, "Pinned", GOLD),
            ];
            for (tf, lbl, col) in chips {
                if filter_chip(ui, lbl, self.quests_ui.type_filter == tf, col) {
                    self.quests_ui.type_filter = tf;
                }
            }
        });

        ui.add_space(8.0);

        // ── Filter & Sort ──
        let mut filtered: Vec<EnrichedQuest> = all_quests
            .iter()
            .filter(|q| {
                matches_filters(
                    q,
                    self.quests_ui.filter,
                    self.quests_ui.type_filter,
                    &self.quests_ui.search,
                )
            })
            .cloned()
            .collect();
        sort_quests(&mut filtered, self.quests_ui.sort, self.quests_ui.sort_asc);

        if total_count == 0 {
            empty_state(
                ui,
                icons::SCROLL,
                "No quests found",
                "Connect to DarkSwords.exe with an active character to sync your quest journal.",
            );
            return;
        }

        // Ensure selection stays valid
        if let Some(sel) = self.quests_ui.selected_id {
            if !all_quests.iter().any(|q| q.info.quest_id == sel) {
                self.quests_ui.selected_id = filtered.first().map(|q| q.info.quest_id);
            }
        } else if let Some(first) = filtered.first() {
            self.quests_ui.selected_id = Some(first.info.quest_id);
        }

        let selected_quest = self
            .quests_ui
            .selected_id
            .and_then(|id| all_quests.iter().find(|q| q.info.quest_id == id))
            .cloned();

        let avail_w = ui.available_width();
        let split_mode = avail_w >= INSPECTOR_BREAKPOINT;

        if split_mode {
            let list_w = (avail_w - INSPECTOR_WIDTH - PANE_GAP).max(260.0);
            let avail_h = ui.available_height().max(240.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = PANE_GAP;
                ui.allocate_ui_with_layout(
                    Vec2::new(list_w, avail_h),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        self.render_quest_list(ui, &filtered, false);
                    },
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(INSPECTOR_WIDTH, avail_h),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        if let Some(ref q) = selected_quest {
                            self.render_quest_inspector(ui, q, player_name, false);
                        } else {
                            empty_state(
                                ui,
                                icons::SCROLL,
                                "Select a quest",
                                "Click any quest on the left to view full details, routing, and notes.",
                            );
                        }
                    },
                );
            });
        } else if self.quests_ui.compact_detail {
            if let Some(ref q) = selected_quest {
                self.render_quest_inspector(ui, q, player_name, true);
            } else {
                self.quests_ui.compact_detail = false;
            }
        } else {
            self.render_quest_list(ui, &filtered, true);
        }
    }

    fn render_quest_list(&mut self, ui: &mut Ui, filtered: &[EnrichedQuest], compact: bool) {
        if filtered.is_empty() {
            empty_state(
                ui,
                icons::MAGNIFYING_GLASS,
                "No matching quests",
                "Try clearing your search or switching status/type filters.",
            );
            return;
        }

        egui::ScrollArea::vertical()
            .id_salt("quests_master_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| match self.quests_ui.group_mode {
                QuestGroupMode::Flat => {
                    for q in filtered {
                        self.render_quest_row(ui, q, compact);
                        ui.add_space(5.0);
                    }
                }
                QuestGroupMode::ByRegion => {
                    let mut groups: BTreeMap<String, Vec<&EnrichedQuest>> = BTreeMap::new();
                    for q in filtered {
                        let key = if q.region_name.is_empty() {
                            "Unassigned / Story".to_string()
                        } else {
                            q.region_name.clone()
                        };
                        groups.entry(key).or_default().push(q);
                    }
                    // Sort so regions with Ready quests or current region appear first
                    let mut ordered: Vec<(String, Vec<&EnrichedQuest>)> =
                        groups.into_iter().collect();
                    ordered.sort_by(|(ka, va), (kb, vb)| {
                        let a_here = va.iter().any(|q| q.is_same_region);
                        let b_here = vb.iter().any(|q| q.is_same_region);
                        let a_un = ka == "Unassigned / Story";
                        let b_un = kb == "Unassigned / Story";
                        a_un.cmp(&b_un)
                            .then_with(|| b_here.cmp(&a_here))
                            .then_with(|| vb.len().cmp(&va.len()))
                            .then_with(|| ka.cmp(kb))
                    });

                    for (group_name, items) in ordered {
                        let ready = items
                            .iter()
                            .filter(|q| q.info.status == QuestStatus::ReadyToTurnIn)
                            .count();
                        let active = items
                            .iter()
                            .filter(|q| q.info.status == QuestStatus::InProgress)
                            .count();
                        let is_here = items.iter().any(|q| q.is_same_region);
                        let kingdom = items
                            .iter()
                            .find(|q| !q.kingdom_name.is_empty())
                            .map(|q| q.kingdom_name.as_str())
                            .unwrap_or("");
                        let travel_target = items
                            .iter()
                            .find_map(|q| q.travel_loc_id.map(|id| (id, q.travel_label.clone())));
                        let collapsed = self.quests_ui.collapsed_groups.contains(&group_name);

                        self.render_group_header(
                            ui,
                            &group_name,
                            kingdom,
                            ready,
                            active,
                            items.len(),
                            is_here,
                            travel_target,
                            collapsed,
                        );
                        if !collapsed {
                            ui.add_space(4.0);
                            for q in items {
                                self.render_quest_row(ui, q, compact);
                                ui.add_space(5.0);
                            }
                        }
                        ui.add_space(6.0);
                    }
                }
                QuestGroupMode::ByStatus => {
                    let buckets = [
                        ("Ready to Turn In", QuestStatus::ReadyToTurnIn),
                        ("In Progress", QuestStatus::InProgress),
                        ("Story", QuestStatus::Story),
                        ("Failed / Expired", QuestStatus::Failed),
                    ];
                    for (label, st) in buckets {
                        let items: Vec<&EnrichedQuest> = filtered
                            .iter()
                            .filter(|q| q.info.status == st)
                            .collect();
                        if items.is_empty() {
                            continue;
                        }
                        let key = format!("status:{label}");
                        let collapsed = self.quests_ui.collapsed_groups.contains(&key);
                        self.render_group_header(
                            ui,
                            label,
                            "",
                            if st == QuestStatus::ReadyToTurnIn { items.len() } else { 0 },
                            if st == QuestStatus::InProgress { items.len() } else { 0 },
                            items.len(),
                            false,
                            None,
                            collapsed,
                        );
                        if !collapsed {
                            ui.add_space(4.0);
                            for q in items {
                                self.render_quest_row(ui, q, compact);
                                ui.add_space(5.0);
                            }
                        }
                        ui.add_space(6.0);
                    }
                }
            });
    }

    #[allow(clippy::too_many_arguments)]
    fn render_group_header(
        &mut self,
        ui: &mut Ui,
        title: &str,
        subtitle: &str,
        ready: usize,
        active: usize,
        total: usize,
        is_here: bool,
        travel_target: Option<(i32, String)>,
        collapsed: bool,
    ) {
        let key = if subtitle.is_empty() && travel_target.is_none() && !is_here {
            format!("status:{title}")
        } else {
            title.to_string()
        };
        egui::Frame::NONE
            .fill(SURFACE_HI)
            .stroke(Stroke::new(1.0_f32, if is_here { tint(TEAL, 0.5) } else { BORDER }))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let caret = if collapsed {
                        icons::CARET_RIGHT
                    } else {
                        icons::CARET_DOWN
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(format!("{caret} {title}"))
                                    .size(SIZE_BODY)
                                    .strong()
                                    .color(if is_here { TEAL } else { TEXT }),
                            )
                            .frame(false),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        if collapsed {
                            self.quests_ui.collapsed_groups.remove(&key);
                        } else {
                            self.quests_ui.collapsed_groups.insert(key);
                        }
                    }

                    if !subtitle.is_empty() {
                        ui.label(small(subtitle, TEXT_FAINT));
                    }
                    if is_here {
                        pill(ui, format!("{} Here", icons::MAP_PIN), TEAL);
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some((loc_id, lbl)) = travel_target {
                            if ghost_button(
                                ui,
                                format!("{} Travel", icons::ARROW_RIGHT),
                                GOLD,
                            )
                            .on_hover_text(format!("Auto-walk to {lbl}"))
                            .clicked()
                            {
                                self.pending.push(UiAction::MoveTo(loc_id, lbl));
                            }
                        }
                        if ready > 0 {
                            pill(ui, format!("{ready} ready"), GREEN);
                        }
                        if active > 0 {
                            pill(ui, format!("{active} active"), BLUE);
                        }
                        if ready == 0 && active == 0 {
                            ui.label(small(format!("{total}"), TEXT_DIM));
                        }
                    });
                });
            });
    }

    fn render_quest_row(&mut self, ui: &mut Ui, q: &EnrichedQuest, compact: bool) {
        let selected = self.quests_ui.selected_id == Some(q.info.quest_id);
        let accent = status_color(q.info.status);
        let bg = if selected { SURFACE_SEL } else { SURFACE };
        let border = if selected {
            Stroke::new(1.2_f32, GOLD)
        } else {
            Stroke::new(1.0_f32, BORDER)
        };

        let resp = egui::Frame::NONE
            .fill(bg)
            .stroke(border)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // Left semantic status bar
                    let (bar_rect, _) =
                        ui.allocate_exact_size(Vec2::new(3.5, 42.0), Sense::hover());
                    ui.painter().rect_filled(bar_rect, CornerRadius::same(2), accent);

                    // Mob portrait (local cache) or quest-type icon badge
                    let portrait_tex = q.mob_target.as_deref().and_then(|mob| {
                        let avatar_id = self
                            .bestiary_db
                            .mobs
                            .values()
                            .find(|m| m.name.eq_ignore_ascii_case(mob))
                            .map(|m| m.avatar_id)
                            .unwrap_or(0);
                        self.mob_avatars.get_or_request(mob, avatar_id)
                    });

                    if let Some(tex) = portrait_tex {
                        let (img_rect, _) =
                            ui.allocate_exact_size(Vec2::new(34.0, 42.0), Sense::hover());
                        ui.painter().image(
                            tex,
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
                        let (icon_rect, _) =
                            ui.allocate_exact_size(Vec2::new(34.0, 34.0), Sense::hover());
                        let tcol = type_color(q.info.quest_type);
                        ui.painter().rect_filled(
                            icon_rect,
                            CornerRadius::same(6),
                            tint(tcol, 0.16),
                        );
                        paint_text(
                            ui,
                            icon_rect.center(),
                            Align2::CENTER_CENTER,
                            type_icon(q.info.quest_type),
                            16.0,
                            tcol,
                        );
                    }

                    // Center content: title, badges, progress
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.horizontal(|ui| {
                            label_trunc(
                                ui,
                                RichText::new(q.display_title())
                                    .size(SIZE_BODY)
                                    .strong()
                                    .color(if selected { GOLD } else { TEXT }),
                            );
                            if q.user_pinned {
                                ui.label(RichText::new(icons::STAR).size(12.0).color(GOLD));
                            }
                            if q.info.tracked {
                                ui.label(RichText::new(icons::PUSH_PIN).size(12.0).color(BLUE));
                            }
                            if q.in_room_target_idx.is_some() {
                                pill(ui, format!("{} In Room", icons::CROSSHAIR), RED);
                            } else if q.is_here {
                                pill(ui, "Here", TEAL);
                            }
                        });

                        // Second line: progress bar or status + region + bag/reward hint
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if q.has_countable_progress() {
                                let bar_w = if compact { 68.0 } else { 90.0 };
                                progress(ui, q.progress_ratio, accent, bar_w, 6.0);
                                ui.label(mono(
                                    format!("{}/{}", q.info.current_count, q.info.required_count),
                                    accent,
                                ));
                            } else {
                                ui.label(small(
                                    format!("{} {}", status_icon(q.info.status), q.info.status.label()),
                                    accent,
                                ));
                            }

                            if !q.region_name.is_empty() {
                                ui.label(small(
                                    format!("{} {}", icons::MAP_PIN, q.region_name),
                                    if q.is_same_region { TEAL } else { TEXT_DIM },
                                ));
                            }
                            if let Some((_, qty)) = q.bag_match {
                                ui.label(small(format!("Bag: {qty}"), GOLD));
                            }
                            if !q.info.reward.is_empty() {
                                ui.label(small(&q.info.reward, GOLD));
                            }
                        });
                    });

                    // Right-aligned quick travel button
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(loc_id) = q.travel_loc_id {
                            if icon_button(
                                ui,
                                icons::ARROW_RIGHT,
                                &format!("Auto-walk to {}", q.travel_label),
                            )
                            .clicked()
                            {
                                self.pending
                                    .push(UiAction::MoveTo(loc_id, q.travel_label.clone()));
                            }
                        }
                    });
                });
            })
            .response;

        let click = ui.interact(
            resp.rect,
            ui.id().with(("quest_row", q.info.quest_id)),
            Sense::click(),
        );
        if click.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if click.clicked() {
            self.quests_ui.selected_id = Some(q.info.quest_id);
            if compact {
                self.quests_ui.compact_detail = true;
            }
        }
    }

    fn render_quest_inspector(
        &mut self,
        ui: &mut Ui,
        q: &EnrichedQuest,
        player_name: &str,
        compact: bool,
    ) {
        let accent = status_color(q.info.status);

        egui::ScrollArea::vertical()
            .id_salt(("quest_inspector_scroll", q.info.quest_id))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if compact {
                    if ghost_button(ui, format!("{} Back to Quests", icons::ARROW_LEFT), TEXT_DIM)
                        .clicked()
                    {
                        self.quests_ui.compact_detail = false;
                    }
                    ui.add_space(6.0);
                }

                // ── Hero Card ──
                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        let portrait_tex = q.mob_target.as_deref().and_then(|mob| {
                            let avatar_id = self
                                .bestiary_db
                                .mobs
                                .values()
                                .find(|m| m.name.eq_ignore_ascii_case(mob))
                                .map(|m| m.avatar_id)
                                .unwrap_or(0);
                            self.mob_avatars.get_or_request(mob, avatar_id)
                        });
                        if let Some(tex) = portrait_tex {
                            let (img_rect, _) =
                                ui.allocate_exact_size(Vec2::new(46.0, 58.0), Sense::hover());
                            ui.painter().image(
                                tex,
                                img_rect,
                                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                Color32::WHITE,
                            );
                            ui.painter().rect_stroke(
                                img_rect,
                                CornerRadius::same(6),
                                Stroke::new(1.0_f32, BORDER_HI),
                                StrokeKind::Inside,
                            );
                        } else {
                            let (icon_rect, _) =
                                ui.allocate_exact_size(Vec2::new(44.0, 44.0), Sense::hover());
                            let tcol = type_color(q.info.quest_type);
                            ui.painter().rect_filled(
                                icon_rect,
                                CornerRadius::same(8),
                                tint(tcol, 0.18),
                            );
                            paint_text(
                                ui,
                                icon_rect.center(),
                                Align2::CENTER_CENTER,
                                type_icon(q.info.quest_type),
                                22.0,
                                tcol,
                            );
                        }

                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(q.display_title())
                                        .size(SIZE_TITLE)
                                        .strong()
                                        .color(TEXT),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let pin_col = if q.user_pinned { GOLD } else { TEXT_DIM };
                                    if icon_button(
                                        ui,
                                        icons::STAR,
                                        if q.user_pinned {
                                            "Unpin quest"
                                        } else {
                                            "Pin quest to top"
                                        },
                                    )
                                    .clicked()
                                    {
                                        let next = !q.user_pinned;
                                        if let Some(c) = self.quest_cache.get_mut(&q.info.quest_id) {
                                            c.user_pinned = next;
                                        }
                                        self.db.set_quest_pinned(q.info.quest_id, next);
                                    }
                                    let _ = pin_col;
                                });
                            });

                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
                                pill(
                                    ui,
                                    format!("{} {}", status_icon(q.info.status), q.info.status.label()),
                                    accent,
                                );
                                pill(
                                    ui,
                                    format!(
                                        "{} {}",
                                        type_icon(q.info.quest_type),
                                        q.info.quest_type.label()
                                    ),
                                    type_color(q.info.quest_type),
                                );
                                if q.is_mission {
                                    pill(ui, "Board Mission", GOLD);
                                }
                                if q.info.tracked {
                                    pill(ui, format!("{} Tracked", icons::PUSH_PIN), BLUE);
                                }
                                ui.label(small(format!("#{}", q.info.quest_id), TEXT_FAINT));
                            });
                        });
                    });
                });

                ui.add_space(8.0);

                // ── Objective & Progress Card ──
                card_titled(ui, "Objective & Progress", |_| {}, |ui| {
                    if q.has_countable_progress() {
                        let pct = (q.progress_ratio * 100.0).round() as i32;
                        ui.horizontal(|ui| {
                            ui.label(
                                mono(
                                    format!("{} / {}", q.info.current_count, q.info.required_count),
                                    accent,
                                )
                                .strong(),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(mono(format!("{pct}%"), TEXT_DIM));
                            });
                        });
                        ui.add_space(3.0);
                        progress(ui, q.progress_ratio, accent, ui.available_width(), 9.0);
                        ui.add_space(6.0);
                    }

                    let target_display = if !q.info.target_name.is_empty() {
                        q.info.target_name.as_str()
                    } else if let Some(ref mob) = q.mob_target {
                        mob.as_str()
                    } else {
                        ""
                    };

                    if !target_display.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(small("Target:", TEXT_DIM));
                            ui.label(RichText::new(target_display).strong().color(TEXT));
                            if let Some((lo, hi)) = q.mob_level {
                                let lv = if lo == hi {
                                    format!("Lv {lo}")
                                } else {
                                    format!("Lv {lo}-{hi}")
                                };
                                pill(ui, lv, AMBER);
                            }
                        });
                    }

                    if let Some(idx) = q.in_room_target_idx {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            dot(ui, RED);
                            ui.label(small("Target mob is in your current room!", RED));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if primary_button(ui, &format!("{} Attack", icons::SWORD), true)
                                    .clicked()
                                {
                                    self.pending.push(UiAction::ClickTarget(idx));
                                }
                            });
                        });
                    }

                    if let Some((_, qty)) = q.bag_match {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            pill(
                                ui,
                                format!("{} In Bag: {qty}", icons::BACKPACK),
                                if qty as i32 >= q.info.required_count && q.info.required_count > 0 {
                                    GREEN
                                } else {
                                    GOLD
                                },
                            );
                            if ghost_button(
                                ui,
                                format!("{} Market", icons::MAGNIFYING_GLASS),
                                BLUE,
                            )
                            .clicked()
                            {
                                self.pending
                                    .push(UiAction::WebSearch(q.info.target_name.clone()));
                            }
                        });
                    }
                });

                ui.add_space(8.0);

                // ── Location & Smart Routing Card ──
                card_titled(ui, "Location & Routing", |_| {}, |ui| {
                    if !q.location_name.is_empty() {
                        ui.horizontal(|ui| {
                            ui.label(small("Room:", TEXT_DIM));
                            ui.label(RichText::new(&q.location_name).strong().color(TEXT));
                        });
                    }
                    if !q.region_name.is_empty() {
                        ui.horizontal(|ui| {
                            ui.label(small("Region:", TEXT_DIM));
                            ui.label(
                                RichText::new(&q.region_name)
                                    .strong()
                                    .color(if q.is_same_region { TEAL } else { TEXT }),
                            );
                            if !q.kingdom_name.is_empty() {
                                ui.label(small(format!("({})", q.kingdom_name), TEXT_FAINT));
                            }
                        });
                    }
                    if q.location_name.is_empty() && q.region_name.is_empty() {
                        ui.label(small(
                            "No map coordinate attached — check the briefing below for NPC clues.",
                            TEXT_DIM,
                        ));
                    }

                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);
                        if let Some(loc_id) = q.travel_loc_id {
                            if primary_button(
                                ui,
                                &format!("{} Travel to Quest", icons::ARROW_RIGHT),
                                q.is_live,
                            )
                            .on_hover_text(format!("Auto-walk to {}", q.travel_label))
                            .clicked()
                            {
                                self.pending
                                    .push(UiAction::MoveTo(loc_id, q.travel_label.clone()));
                            }
                            if loc_chip(ui, loc_id)
                                .on_hover_text("Click to copy #id")
                                .clicked()
                            {
                                ui.ctx().copy_text(format!("#{loc_id}"));
                            }
                        }
                        if !q.region_name.is_empty()
                            && ghost_button(
                                ui,
                                format!("{} World Map", icons::MAP_TRIFOLD),
                                TEAL,
                            )
                            .clicked()
                        {
                            self.pending
                                .push(UiAction::OpenTerritory(q.region_name.clone()));
                        }
                        if let Some(ref mob) = q.mob_target {
                            if ghost_button(ui, format!("{} Bestiary", icons::SKULL), VIOLET)
                                .clicked()
                            {
                                self.pending.push(UiAction::OpenMob(mob.clone()));
                            }
                        }
                    });
                });

                ui.add_space(8.0);

                // ── Reward Card ──
                if !q.info.reward.is_empty() {
                    card_titled(ui, "Reward", |_| {}, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            pill(
                                ui,
                                format!("{} {}", icons::SPARKLE, q.info.reward),
                                GOLD,
                            );
                            if let Some(ref item_q) = q.reward_item_query {
                                if ghost_button(
                                    ui,
                                    format!("{} Check Market", icons::COINS),
                                    BLUE,
                                )
                                .clicked()
                                {
                                    self.pending.push(UiAction::WebSearch(item_q.clone()));
                                }
                            }
                        });
                    });
                    ui.add_space(8.0);
                }

                // ── Briefing / NPC Dialogue Card ──
                card_titled(ui, "Briefing & Dialogue", |_| {}, |ui| {
                    if !q.info.description.is_empty() {
                        let formatted = format_quest_dialogue(&q.info.description, player_name);
                        ui.label(RichText::new(formatted).size(SIZE_BODY).color(TEXT));
                    } else {
                        ui.label(small(
                            "Full description and reward are loaded by DarkSwords when you open this quest in-game.",
                            TEXT_DIM,
                        ));
                        ui.add_space(6.0);
                        if primary_button(
                            ui,
                            &format!("{} Load Details in Game", icons::DOWNLOAD_SIMPLE),
                            q.is_live,
                        )
                        .clicked()
                        {
                            self.pending.push(UiAction::OpenQuestInGame(q.info.quest_id));
                        }
                    }
                });

                ui.add_space(8.0);

                // ── Personal Notes Card (persisted in SQLite) ──
                card_titled(ui, "Personal Notes", |_| {}, |ui| {
                    if self.quests_ui.note_draft_id != Some(q.info.quest_id) {
                        self.quests_ui.note_draft_id = Some(q.info.quest_id);
                        self.quests_ui.note_draft = q.user_notes.clone();
                    }
                    let resp = ui.add(
                        egui::TextEdit::multiline(&mut self.quests_ui.note_draft)
                            .hint_text("Add turn-in NPC, location clues, or reminders...")
                            .desired_rows(2)
                            .desired_width(f32::INFINITY),
                    );
                    if resp.changed() {
                        if let Some(c) = self.quest_cache.get_mut(&q.info.quest_id) {
                            c.user_notes = self.quests_ui.note_draft.clone();
                        }
                        self.db
                            .set_quest_notes(q.info.quest_id, &self.quests_ui.note_draft);
                    }
                });
            });
    }
}
