//! Skills & Abilities tab:
//! - Live character-aware Master–Inspector workspace (`>= 860px`) with inline drawer on compact overlays.
//! - Deduplicates overlapping Skill/Spell entries in `All` view with `Skill + Spell` origin badges.
//! - Live equipped-weapon synergy checks (`✓ Dagger`, `✓ Dual-Wield`, `No Blade`) and live stat scaling values.
//! - Category filter chips, grouping toggle, Phosphor-icon sort controls, and Guild/Category mastery breakdown.

use std::collections::BTreeMap;

use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Layout, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};

use crate::app::state::{SkillFilter, SkillSort};
use crate::app::tabs::gear::{classify_weapon_kind, detect_build, WeaponKind};
use crate::app::TrackerApp;
use crate::reader::{GameSnapshot, GearItem, SkillInfo};
use crate::skills_db::{self, SkillMeta, WeaponReq};
use crate::ui::icons;
use crate::ui::theme::*;
use crate::ui::widgets::*;

const INSPECTOR_BREAKPOINT: f32 = 860.0;
const INSPECTOR_WIDTH: f32 = 324.0;
const PANE_GAP: f32 = 14.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SkillOrigin {
    Skill,
    Spell,
    Both,
}

impl SkillOrigin {
    fn accent(self) -> Color32 {
        match self {
            SkillOrigin::Skill => GREEN,
            SkillOrigin::Spell => VIOLET,
            SkillOrigin::Both => TEAL,
        }
    }

    fn label(self) -> &'static str {
        match self {
            SkillOrigin::Skill => "Skill",
            SkillOrigin::Spell => "Spell",
            SkillOrigin::Both => "Skill + Spell",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum SynergyStatus {
    Neutral,
    Matched(String),
    Missing(&'static str),
}

#[derive(Clone, Debug)]
struct SkillEntry {
    name: String,
    level: i32,
    origin: SkillOrigin,
    meta: SkillMeta,
    ratio: f32,
    is_maxed: bool,
    synergy: SynergyStatus,
}

#[derive(Clone, Debug, Default)]
struct LoadoutSnapshot {
    main_hand: Option<(String, WeaponKind)>,
    off_hand_weapon: Option<(String, WeaponKind)>,
    has_shield: bool,
    is_dual_wield: bool,
}

impl LoadoutSnapshot {
    fn from_gear(gear: &[GearItem]) -> Self {
        let mut out = Self::default();
        for g in gear {
            let slot_lo = g.slot.to_ascii_lowercase();
            let name_lo = g.base_name.to_ascii_lowercase();
            if slot_lo.contains("main") || g.slot_order == 8 {
                let wk = classify_weapon_kind(&g.base_name);
                out.main_hand = Some((g.base_name.clone(), wk));
            } else if slot_lo.contains("off") || g.slot_order == 9 {
                if name_lo.contains("shield") || name_lo.contains("buckler") || name_lo.contains("aegis") {
                    out.has_shield = true;
                } else {
                    let wk = classify_weapon_kind(&g.base_name);
                    out.off_hand_weapon = Some((g.base_name.clone(), wk));
                }
            }
        }
        out.is_dual_wield = out.main_hand.is_some() && out.off_hand_weapon.is_some();
        out
    }

    fn summary_label(&self) -> String {
        if self.is_dual_wield {
            match (&self.main_hand, &self.off_hand_weapon) {
                (Some((_, a)), Some((_, b))) if a == b && *a != WeaponKind::Other => {
                    format!("Dual {}s", a.singular())
                }
                (Some((_, a)), Some((_, b))) => {
                    format!("{} + {}", a.singular(), b.singular())
                }
                _ => "Dual-Wield".into(),
            }
        } else if let Some((_, wk)) = &self.main_hand {
            if self.has_shield {
                format!("{} + Shield", wk.singular())
            } else {
                wk.singular().into()
            }
        } else if self.has_shield {
            "Shield".into()
        } else {
            "Unarmed".into()
        }
    }

    fn check_synergy(&self, req: WeaponReq) -> SynergyStatus {
        let find_kind = |target: WeaponKind| -> Option<String> {
            if let Some((name, wk)) = &self.main_hand {
                if *wk == target {
                    return Some(name.clone());
                }
            }
            if let Some((name, wk)) = &self.off_hand_weapon {
                if *wk == target {
                    return Some(name.clone());
                }
            }
            None
        };

        match req {
            WeaponReq::Any => SynergyStatus::Neutral,
            WeaponReq::DualWield => {
                if self.is_dual_wield {
                    let mh = self.main_hand.as_ref().map(|(n, _)| n.as_str()).unwrap_or("Main");
                    let oh = self.off_hand_weapon.as_ref().map(|(n, _)| n.as_str()).unwrap_or("Off");
                    SynergyStatus::Matched(format!("{mh} + {oh}"))
                } else {
                    SynergyStatus::Missing("Dual-Wield")
                }
            }
            WeaponReq::Shield => {
                if self.has_shield {
                    SynergyStatus::Matched("Shield equipped".into())
                } else {
                    SynergyStatus::Missing("Shield")
                }
            }
            WeaponReq::Dagger => match find_kind(WeaponKind::Dagger) {
                Some(n) => SynergyStatus::Matched(n),
                None => SynergyStatus::Missing("Dagger"),
            },
            WeaponReq::Sword => match find_kind(WeaponKind::Sword) {
                Some(n) => SynergyStatus::Matched(n),
                None => SynergyStatus::Missing("Blade"),
            },
            WeaponReq::Axe => match find_kind(WeaponKind::Axe) {
                Some(n) => SynergyStatus::Matched(n),
                None => SynergyStatus::Missing("Axe"),
            },
            WeaponReq::Mace => match find_kind(WeaponKind::Mace) {
                Some(n) => SynergyStatus::Matched(n),
                None => SynergyStatus::Missing("Mace"),
            },
            WeaponReq::Spear => match find_kind(WeaponKind::Spear) {
                Some(n) => SynergyStatus::Matched(n),
                None => SynergyStatus::Missing("Spear"),
            },
            WeaponReq::Staff => match find_kind(WeaponKind::Staff) {
                Some(n) => SynergyStatus::Matched(n),
                None => SynergyStatus::Missing("Staff"),
            },
        }
    }
}

fn category_color(cat: &str) -> Color32 {
    match cat {
        "Combat" => AMBER,
        "Defense" => BLUE,
        "Mastery" => GOLD,
        "Passive" => GREEN,
        "Control" => PINK,
        "Buff" => TEAL,
        "Heal" => GREEN,
        "Racial" => VIOLET,
        "Utility" => TEXT_DIM,
        _ => TEXT_DIM,
    }
}

fn category_icon(cat: &str) -> &'static str {
    match cat {
        "Combat" => icons::SWORD,
        "Defense" => icons::SHIELD,
        "Mastery" => icons::STAR,
        "Passive" => icons::LIGHTNING,
        "Control" => icons::CROSSHAIR,
        "Buff" => icons::SPARKLE,
        "Heal" => icons::HEART,
        "Racial" => icons::MAGIC_WAND,
        "Utility" => icons::INFO,
        _ => icons::SPARKLE,
    }
}

fn build_entries(
    skills: &[SkillInfo],
    spells: &[SkillInfo],
    filter: SkillFilter,
    loadout: &LoadoutSnapshot,
) -> Vec<SkillEntry> {
    let mut map: BTreeMap<String, (String, i32, SkillOrigin)> = BTreeMap::new();

    if matches!(filter, SkillFilter::All | SkillFilter::Skills) {
        for s in skills {
            let key = s.name.trim().to_lowercase();
            map.entry(key)
                .and_modify(|e| {
                    e.1 = e.1.max(s.level);
                })
                .or_insert_with(|| (s.name.clone(), s.level, SkillOrigin::Skill));
        }
    }

    if matches!(filter, SkillFilter::All | SkillFilter::Spells) {
        for s in spells {
            let key = s.name.trim().to_lowercase();
            map.entry(key)
                .and_modify(|e| {
                    e.1 = e.1.max(s.level);
                    if e.2 == SkillOrigin::Skill {
                        e.2 = SkillOrigin::Both;
                    }
                })
                .or_insert_with(|| (s.name.clone(), s.level, SkillOrigin::Spell));
        }
    }

    map.into_values()
        .map(|(name, level, origin)| {
            let meta = skills_db::lookup_skill(&name);
            let cap = meta.typical_max.max(level).max(1);
            let ratio = (level as f32 / cap as f32).clamp(0.0, 1.0);
            let is_maxed = level >= meta.typical_max && meta.typical_max > 0;
            let synergy = loadout.check_synergy(meta.weapon_req);
            SkillEntry {
                name,
                level,
                origin,
                meta,
                ratio,
                is_maxed,
                synergy,
            }
        })
        .collect()
}

fn live_stat_value(snap: &GameSnapshot, stat_name: &str) -> Option<i32> {
    match stat_name {
        "CON" => Some(snap.stats.con.computed_total()),
        "STR" => Some(snap.stats.str_stat.computed_total()),
        "DEX" => Some(snap.stats.dex.computed_total()),
        "INT" => Some(snap.stats.int_stat.computed_total()),
        "HP" => Some(snap.stats.hp_total),
        "MP" => Some(snap.stats.mp_total),
        other => snap
            .stats
            .table
            .iter()
            .find(|e| e.name.eq_ignore_ascii_case(other))
            .map(|e| e.row.computed_total()),
    }
}

fn guild_tier_label(level: i32) -> (&'static str, Color32) {
    if level >= 46 {
        ("High", GOLD)
    } else if level >= 31 {
        ("Elite", VIOLET)
    } else if level >= 16 {
        ("Middle", BLUE)
    } else {
        ("Basic", TEXT_DIM)
    }
}

impl TrackerApp {
    pub(crate) fn render_skills_tab(&mut self, ui: &mut Ui, snap: &GameSnapshot) {
        let loadout = LoadoutSnapshot::from_gear(&snap.gear);
        let build = detect_build(snap);

        // Compute deduplicated totals for summary header
        let all_entries = build_entries(&snap.skills, &snap.spells, SkillFilter::All, &loadout);
        let unique_count = all_entries.len();
        let maxed_count = all_entries.iter().filter(|e| e.is_maxed).count();
        let total_lv: i32 = all_entries.iter().map(|e| e.level).sum();

        // Entries for the active filter (All / Skills / Spells)
        let tab_entries = build_entries(&snap.skills, &snap.spells, self.skill_filter, &loadout);

        // Category counts within active tab
        let mut cat_counts: BTreeMap<&'static str, usize> = BTreeMap::new();
        for e in &tab_entries {
            *cat_counts.entry(e.meta.category).or_insert(0) += 1;
        }
        // Clear category filter if it no longer exists in this tab
        if let Some(sel_cat) = self.skill_category {
            if !cat_counts.contains_key(sel_cat) {
                self.skill_category = None;
            }
        }

        // Apply category + search filter
        let q = self.skill_search.trim().to_lowercase();
        let mut visible: Vec<&SkillEntry> = tab_entries
            .iter()
            .filter(|e| {
                if let Some(cat) = self.skill_category {
                    if e.meta.category != cat {
                        return false;
                    }
                }
                if q.is_empty() {
                    return true;
                }
                e.name.to_lowercase().contains(&q)
                    || e.meta.category.to_lowercase().contains(&q)
                    || e.meta.source.to_lowercase().contains(&q)
                    || e.meta.short_desc.to_lowercase().contains(&q)
                    || e.meta.description.to_lowercase().contains(&q)
                    || e.meta
                        .scaling_stats
                        .iter()
                        .any(|s| s.to_lowercase().contains(&q))
            })
            .collect();

        // Sort visible entries
        let sort = self.skill_sort;
        let asc = self.skill_sort_asc;
        visible.sort_by(|a, b| {
            let ord = match sort {
                SkillSort::Level => a
                    .level
                    .cmp(&b.level)
                    .then_with(|| crate::ui::widgets::cmp_ci(&b.name, &a.name)),
                SkillSort::Progress => a
                    .ratio
                    .partial_cmp(&b.ratio)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.level.cmp(&b.level)),
                SkillSort::Name => crate::ui::widgets::cmp_ci(&a.name, &b.name),
                SkillSort::Category => a
                    .meta
                    .category
                    .cmp(b.meta.category)
                    .then_with(|| b.level.cmp(&a.level)),
            };
            if asc { ord } else { ord.reverse() }
        });

        let wide_inspector = ui.available_width() >= INSPECTOR_BREAKPOINT;

        // Auto-select first visible skill on wide layout if nothing is selected
        if wide_inspector {
            let valid_sel = self
                .skill_selected
                .as_deref()
                .map(|sel| visible.iter().any(|e| e.name == sel))
                .unwrap_or(false);
            if !valid_sel {
                self.skill_selected = visible.first().map(|e| e.name.clone());
            }
        }

        ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);

        // ── Fixed Header ────────────────────────────────────────────────────
        page_header(
            ui,
            "Skills & Abilities",
            &format!(
                "{} skills  •  {} spells  •  {}/{} maxed  •  {} total lv  •  {} guilds",
                snap.skills.len(),
                snap.spells.len(),
                maxed_count,
                unique_count,
                total_lv,
                snap.guilds.len()
            ),
            |ui| {
                let loadout_text = format!(
                    "{} {}  •  {}",
                    icons::SWORD,
                    loadout.summary_label(),
                    build.archetype.label()
                );
                pill(ui, loadout_text, GOLD);
            },
        );

        // ── Filter & Sort Toolbar ───────────────────────────────────────────
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                segmented(
                    ui,
                    &mut self.skill_filter,
                    &[
                        (SkillFilter::All, format!("All ({unique_count})")),
                        (
                            SkillFilter::Skills,
                            format!("{} Skills ({})", icons::SWORD, snap.skills.len()),
                        ),
                        (
                            SkillFilter::Spells,
                            format!("{} Spells ({})", icons::MAGIC_WAND, snap.spells.len()),
                        ),
                    ],
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // Sort buttons with Phosphor carets (fixes missing Unicode triangle glyphs)
                    let sort_items = [
                        (SkillSort::Category, "Category", true),
                        (SkillSort::Name, "Name", true),
                        (SkillSort::Progress, "Cap %", false),
                        (SkillSort::Level, "Level", false),
                    ];
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(0x11, 0x13, 0x19))
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(3))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
                                for (s_kind, label, default_asc) in sort_items {
                                    let active = self.skill_sort == s_kind;
                                    let txt = if active {
                                        let caret = if self.skill_sort_asc {
                                            icons::CARET_UP
                                        } else {
                                            icons::CARET_DOWN
                                        };
                                        format!("{label} {caret}")
                                    } else {
                                        label.to_string()
                                    };
                                    let rt = RichText::new(txt).size(12.0);
                                    let rt = if active {
                                        rt.strong().color(TEXT)
                                    } else {
                                        rt.color(TEXT_DIM)
                                    };
                                    let btn = egui::Button::new(rt)
                                        .fill(if active { SURFACE_SEL } else { Color32::TRANSPARENT })
                                        .stroke(if active {
                                            Stroke::new(1.0_f32, mix(BORDER, GOLD, 0.55))
                                        } else {
                                            Stroke::NONE
                                        })
                                        .corner_radius(CornerRadius::same(6))
                                        .min_size(Vec2::new(0.0, 24.0));
                                    if ui
                                        .add(btn)
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        if active {
                                            self.skill_sort_asc = !self.skill_sort_asc;
                                        } else {
                                            self.skill_sort = s_kind;
                                            self.skill_sort_asc = default_asc;
                                        }
                                    }
                                }
                            });
                        });

                    // Group-by-category toggle
                    let grp_active = self.skill_group_by_category;
                    let grp_btn = egui::Button::new(
                        RichText::new(format!("{} Group", icons::SQUARES_FOUR))
                            .size(12.0)
                            .color(if grp_active { GOLD } else { TEXT_DIM }),
                    )
                    .fill(if grp_active { SURFACE_SEL } else { SURFACE_HI })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if grp_active {
                            mix(BORDER, GOLD, 0.55)
                        } else {
                            BORDER
                        },
                    ))
                    .corner_radius(CornerRadius::same(6))
                    .min_size(Vec2::new(0.0, 26.0));
                    if ui
                        .add(grp_btn)
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("Group skills by category")
                        .clicked()
                    {
                        self.skill_group_by_category = !self.skill_group_by_category;
                    }
                });
            });

            // Category filter chips
            if cat_counts.len() > 1 {
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                    let all_sel = self.skill_category.is_none();
                    if filter_chip(ui, "All Categories", all_sel, GOLD).clicked() {
                        self.skill_category = None;
                    }
                    for (cat, cnt) in &cat_counts {
                        let sel = self.skill_category == Some(*cat);
                        let col = category_color(cat);
                        let label = format!("{} {} ({cnt})", category_icon(cat), cat);
                        if filter_chip(ui, &label, sel, col).clicked() {
                            self.skill_category = if sel { None } else { Some(*cat) };
                        }
                    }
                });
            }

            ui.add_space(6.0);
            let w = ui.available_width();
            search_field(
                ui,
                &mut self.skill_search,
                "Filter by skill, spell, guild, scaling stat, or description...",
                w,
            );
        });

        // ── Main Content: Wide Split vs Compact Stack ───────────────────────
        if wide_inspector {
            let total_w = ui.available_width();
            let left_w = (total_w - INSPECTOR_WIDTH - PANE_GAP).max(360.0);
            let avail_h = ui.available_height().max(240.0);

            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = PANE_GAP;

                // Left pane: scrollable roster
                ui.allocate_ui_with_layout(
                    Vec2::new(left_w, avail_h),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_max_width(left_w);
                        egui::ScrollArea::vertical()
                            .id_salt("skills_roster_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_max_width(ui.available_width());
                                render_roster(
                                    ui,
                                    &visible,
                                    self.skill_group_by_category,
                                    &mut self.skill_selected,
                                    false,
                                    snap,
                                );
                            });
                    },
                );

                // Right pane: sticky inspector + mastery breakdown
                ui.allocate_ui_with_layout(
                    Vec2::new(INSPECTOR_WIDTH, avail_h),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_max_width(INSPECTOR_WIDTH);
                        egui::ScrollArea::vertical()
                            .id_salt("skills_inspector_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_max_width(ui.available_width());
                                ui.spacing_mut().item_spacing.y = 10.0;
                                let selected_entry = self
                                    .skill_selected
                                    .as_deref()
                                    .and_then(|sel| visible.iter().copied().find(|e| e.name == sel));
                                if let Some(entry) = selected_entry {
                                    render_inspector_card(ui, entry, snap);
                                }
                                render_mastery_card(ui, &all_entries, snap);
                            });
                    },
                );
            });
        } else {
            // Compact single-column layout
            egui::ScrollArea::vertical()
                .id_salt("skills_compact_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 10.0;
                    render_roster(
                        ui,
                        &visible,
                        self.skill_group_by_category,
                        &mut self.skill_selected,
                        true,
                        snap,
                    );
                    render_mastery_card(ui, &all_entries, snap);
                });
        }
    }
}

fn filter_chip(ui: &mut Ui, label: &str, selected: bool, color: Color32) -> egui::Response {
    let fill = if selected {
        tint(color, 0.22)
    } else {
        Color32::from_rgb(0x13, 0x16, 0x1E)
    };
    let stroke = if selected {
        Stroke::new(1.0_f32, tint(color, 0.55))
    } else {
        Stroke::new(1.0_f32, BORDER)
    };
    let text_col = if selected { color } else { TEXT_DIM };
    let btn = egui::Button::new(RichText::new(label).size(11.5).color(text_col))
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(10))
        .min_size(Vec2::new(0.0, 22.0));
    ui.add(btn).on_hover_cursor(CursorIcon::PointingHand)
}

fn render_roster(
    ui: &mut Ui,
    items: &[&SkillEntry],
    grouped: bool,
    selected: &mut Option<String>,
    inline_drawer: bool,
    snap: &GameSnapshot,
) {
    if items.is_empty() {
        card(ui, |ui| {
            empty_state(
                ui,
                icons::SPARKLE,
                "No matching skills or spells",
                "Try clearing the search query or category filter.",
            );
        });
        return;
    }

    ui.spacing_mut().item_spacing.y = 6.0;

    if grouped {
        let mut groups: BTreeMap<&'static str, Vec<&SkillEntry>> = BTreeMap::new();
        for &item in items {
            groups.entry(item.meta.category).or_default().push(item);
        }
        for (cat, list) in groups {
            let cc = category_color(cat);
            ui.horizontal(|ui| {
                label_nowrap(ui, RichText::new(category_icon(cat)).size(12.0).color(cc));
                section_title(ui, &format!("{cat} ({})", list.len()));
            });
            for entry in list {
                render_skill_row(ui, entry, selected, inline_drawer, snap);
            }
            ui.add_space(4.0);
        }
    } else {
        for &entry in items {
            render_skill_row(ui, entry, selected, inline_drawer, snap);
        }
    }
}

fn render_skill_row(
    ui: &mut Ui,
    entry: &SkillEntry,
    selected: &mut Option<String>,
    inline_drawer: bool,
    snap: &GameSnapshot,
) {
    let cc = category_color(entry.meta.category);
    let accent = entry.origin.accent();
    let is_sel = selected.as_deref() == Some(entry.name.as_str());

    let fill = if is_sel {
        SURFACE_SEL
    } else {
        Color32::from_rgb(0x18, 0x1B, 0x24)
    };
    let stroke = if is_sel {
        Stroke::new(1.0_f32, mix(BORDER, GOLD, 0.6))
    } else {
        Stroke::new(1.0_f32, BORDER)
    };

    let frame = egui::Frame::NONE
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin {
            left: 12,
            right: 10,
            top: 8,
            bottom: 8,
        });

    let prepared = frame.show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            // Left: icon + name + tags + short desc
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    label_nowrap(
                        ui,
                        RichText::new(category_icon(entry.meta.category))
                            .size(13.0)
                            .color(cc),
                    );
                    label_trunc(ui, RichText::new(&entry.name).strong().color(TEXT));

                    // Activation tag
                    label_nowrap(
                        ui,
                        small(entry.meta.activation.label(), TEXT_FAINT),
                    );

                    // Dual-origin badge if in both Skills & Spells
                    if entry.origin == SkillOrigin::Both {
                        pill(ui, "Skill + Spell", TEAL);
                    }

                    // Live weapon synergy badge
                    match &entry.synergy {
                        SynergyStatus::Matched(_) => {
                            pill(
                                ui,
                                format!("{} {}", icons::CHECK_CIRCLE, entry.meta.weapon_req.short_label()),
                                GREEN,
                            );
                        }
                        SynergyStatus::Missing(req) => {
                            pill(ui, format!("No {req}"), AMBER);
                        }
                        SynergyStatus::Neutral => {}
                    }
                });

                label_trunc(ui, small(entry.meta.short_desc, TEXT_DIM));
            });

            // Right: MAX badge + Lv. X/Y + progress bar
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let cap = entry.meta.typical_max.max(entry.level).max(1);
                let lv_text = if cap <= 1 {
                    format!("Lv.{}", entry.level)
                } else {
                    format!("Lv.{:>2}/{:<2}", entry.level, cap)
                };
                label_nowrap(
                    ui,
                    mono(lv_text, if entry.is_maxed { GOLD } else { accent }).strong(),
                );
                progress(
                    ui,
                    entry.ratio.max(0.06),
                    if entry.is_maxed { GOLD } else { accent },
                    58.0,
                    5.0,
                );
                if entry.is_maxed && cap > 1 {
                    pill(ui, "MAX", GOLD);
                }
            });
        });
    });

    // Paint 3px colored left category stripe inside the card
    let rect = prepared.response.rect;
    let stripe = Rect::from_min_max(
        egui::pos2(rect.left() + 1.0, rect.top() + 5.0),
        egui::pos2(rect.left() + 4.0, rect.bottom() - 5.0),
    );
    ui.painter()
        .rect_filled(stripe, CornerRadius::same(2), cc);

    let resp = prepared
        .response
        .interact(Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);

    if resp.hovered() && !is_sel {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0_f32, BORDER_HI),
            StrokeKind::Inside,
        );
    }

    if resp.clicked() {
        if inline_drawer && is_sel {
            *selected = None;
        } else {
            *selected = Some(entry.name.clone());
        }
    }

    // Inline drawer for compact layout
    if inline_drawer && is_sel {
        ui.add_space(2.0);
        render_inspector_card(ui, entry, snap);
    }
}

fn render_inspector_card(ui: &mut Ui, entry: &SkillEntry, snap: &GameSnapshot) {
    let cc = category_color(entry.meta.category);
    let accent = if entry.is_maxed {
        GOLD
    } else {
        entry.origin.accent()
    };
    let cap = entry.meta.typical_max.max(entry.level).max(1);

    card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;

        // Header: Name + Category
        ui.horizontal_wrapped(|ui| {
            label_nowrap(
                ui,
                RichText::new(category_icon(entry.meta.category))
                    .size(16.0)
                    .color(cc),
            );
            label_trunc(
                ui,
                RichText::new(&entry.name)
                    .size(SIZE_TITLE)
                    .strong()
                    .color(TEXT),
            );
        });

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
            pill(ui, entry.meta.category, cc);
            pill(ui, entry.origin.label(), entry.origin.accent());
            pill(ui, entry.meta.activation.label(), TEXT_DIM);
        });

        label_trunc(
            ui,
            small(format!("Source: {}", entry.meta.source), TEXT_DIM),
        );

        // Level Progress Box
        egui::Frame::NONE
            .fill(Color32::from_rgb(0x12, 0x15, 0x1D))
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    label_nowrap(
                        ui,
                        mono(format!("Lv. {} / {}", entry.level, cap), accent).strong(),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let status = if entry.is_maxed {
                            "MAXED".to_string()
                        } else {
                            format!("{} to typical cap", (cap - entry.level).max(0))
                        };
                        label_nowrap(
                            ui,
                            small(status, if entry.is_maxed { GOLD } else { TEXT_DIM }),
                        );
                    });
                });
                ui.add_space(4.0);
                let bw = ui.available_width();
                progress(ui, entry.ratio.max(0.04), accent, bw, 6.0);
            });

        // Live Scaling & Weapon Synergy
        if !entry.meta.scaling_stats.is_empty() || entry.meta.weapon_req != WeaponReq::Any {
            section_title(ui, "Scaling & Synergy");

            if !entry.meta.scaling_stats.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                    for &st in entry.meta.scaling_stats {
                        let col = stat_color(st);
                        let text = match live_stat_value(snap, st) {
                            Some(val) if val != 0 => format!("{st}: {val}"),
                            _ => st.to_string(),
                        };
                        pill(ui, text, col);
                    }
                });
            }

            match &entry.synergy {
                SynergyStatus::Matched(item) => {
                    ui.horizontal_top(|ui| {
                        label_nowrap(
                            ui,
                            RichText::new(icons::CHECK_CIRCLE).size(13.0).color(GREEN),
                        );
                        ui.add(
                            egui::Label::new(small(
                                format!("{} active ({})", entry.meta.weapon_req.label(), item),
                                GREEN,
                            ))
                            .wrap(),
                        );
                    });
                }
                SynergyStatus::Missing(req) => {
                    ui.horizontal_top(|ui| {
                        label_nowrap(
                            ui,
                            RichText::new(icons::WARNING).size(13.0).color(AMBER),
                        );
                        ui.add(
                            egui::Label::new(small(
                                format!("Requires {req} equipped to take full effect"),
                                AMBER,
                            ))
                            .wrap(),
                        );
                    });
                }
                SynergyStatus::Neutral => {}
            }
        }

        // Full Mechanics
        section_title(ui, "Mechanics");
        ui.add(
            egui::Label::new(RichText::new(entry.meta.description).size(12.5).color(TEXT_DIM))
                .wrap(),
        );

        // Tactical Tip
        if !entry.meta.tip.is_empty() {
            egui::Frame::NONE
                .fill(tint(GOLD, 0.08))
                .stroke(Stroke::new(1.0_f32, tint(GOLD, 0.28)))
                .corner_radius(CornerRadius::same(7))
                .inner_margin(Margin::symmetric(10, 7))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal_top(|ui| {
                        label_nowrap(ui, RichText::new(icons::SPARKLE).size(12.5).color(GOLD));
                        ui.add(egui::Label::new(small(entry.meta.tip, TEXT)).wrap());
                    });
                });
        }
    });
}

fn render_mastery_card(ui: &mut Ui, all_entries: &[SkillEntry], snap: &GameSnapshot) {
    card_titled(
        ui,
        "Build & Guild Mastery",
        |ui| {
            let total_guild_lv: i32 = snap.guilds.iter().map(|g| g.level).sum();
            if total_guild_lv > 0 {
                label_nowrap(ui, mono(format!("{total_guild_lv} guild lv"), TEXT_DIM));
            }
        },
        |ui| {
            // Category investment bars
            let mut by_cat: BTreeMap<&'static str, i32> = BTreeMap::new();
            for e in all_entries {
                *by_cat.entry(e.meta.category).or_insert(0) += e.level;
            }
            let mut rows: Vec<(&'static str, i32)> = by_cat.into_iter().collect();
            rows.sort_by(|a, b| b.1.cmp(&a.1));
            let max_cat_lv = rows.first().map(|r| r.1).unwrap_or(1).max(1) as f32;

            ui.spacing_mut().item_spacing.y = 5.0;
            for (cat, lv) in rows.iter().take(6) {
                let cc = category_color(cat);
                ui.horizontal(|ui| {
                    label_nowrap(ui, RichText::new(category_icon(cat)).size(11.5).color(cc));
                    ui.add_sized(
                        Vec2::new(66.0, 16.0),
                        egui::Label::new(small(*cat, TEXT_DIM)).truncate().selectable(false),
                    );
                    let bar_w = (ui.available_width() - 56.0).max(40.0);
                    progress(ui, (*lv as f32 / max_cat_lv).clamp(0.06, 1.0), cc, bar_w, 5.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        label_nowrap(ui, mono(format!("{lv} lv"), TEXT_DIM));
                    });
                });
            }

            // Learned Guilds
            if !snap.guilds.is_empty() {
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);
                section_title(ui, &format!("Learned Guilds ({})", snap.guilds.len()));
                ui.add_space(2.0);

                let mut guilds: Vec<_> = snap.guilds.iter().cloned().collect();
                guilds.sort_by(|a, b| b.level.cmp(&a.level));

                for g in &guilds {
                    let (tier, tier_col) = guild_tier_label(g.level);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        pill(ui, tier, tier_col);
                        label_nowrap(ui, mono(format!("Lv.{:>2}", g.level), GOLD).strong());
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            label_trunc(ui, RichText::new(&g.name).size(12.5).color(TEXT));
                        });
                    });
                }
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deduplicates_overlapping_skill_and_spell() {
        let skills = vec![
            SkillInfo { name: "Stealth".into(), level: 20 },
            SkillInfo { name: "Backstab".into(), level: 17 },
        ];
        let spells = vec![
            SkillInfo { name: "Stealth".into(), level: 20 },
            SkillInfo { name: "Cure Wounds".into(), level: 10 },
        ];
        let loadout = LoadoutSnapshot::default();
        let all = build_entries(&skills, &spells, SkillFilter::All, &loadout);
        assert_eq!(all.len(), 3);
        let stealth = all.iter().find(|e| e.name == "Stealth").unwrap();
        assert_eq!(stealth.origin, SkillOrigin::Both);
        assert!(stealth.is_maxed);
    }

    #[test]
    fn evaluates_weapon_synergy_from_gear() {
        let gear = vec![
            GearItem {
                slot_order: 8,
                slot: "Main Hand".into(),
                base_name: "Fang of Ishtar".into(),
                ..Default::default()
            },
            GearItem {
                slot_order: 9,
                slot: "Off Hand".into(),
                base_name: "Shadow Dagger".into(),
                ..Default::default()
            },
        ];
        let loadout = LoadoutSnapshot::from_gear(&gear);
        assert!(loadout.is_dual_wield);
        assert!(matches!(
            loadout.check_synergy(WeaponReq::Dagger),
            SynergyStatus::Matched(_)
        ));
        assert!(matches!(
            loadout.check_synergy(WeaponReq::DualWield),
            SynergyStatus::Matched(_)
        ));
        assert_eq!(
            loadout.check_synergy(WeaponReq::Sword),
            SynergyStatus::Missing("Blade")
        );
        assert_eq!(
            loadout.check_synergy(WeaponReq::Shield),
            SynergyStatus::Missing("Shield")
        );
    }
}
