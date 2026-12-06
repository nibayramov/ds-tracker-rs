//! Collapsible Gear Recommendation Options drawer:
//! - Content Focus (`PvE` / `Balanced` / `PvP`)
//! - Rule checkmarks (weapon type lock + per-weapon checkmarks, dual-wield/shield,
//!   future upgrades + level cap, #1 best-in-bag only, sidegrades, min upgrade %,
//!   enchanted only, ignore broken, protect sustain)
//! - 3-state per-stat priority toggles (`Off` / `Normal` / `★ Boost 2×`) grouped by
//!   Offense, Defense, and Sustain & Utility, with live effective-weight tooltips.

use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Layout, RichText, Sense, Stroke, StrokeKind, Ui,
    Vec2,
};

use crate::app::state::BuildArchetype;
use crate::ui::icons;
use crate::ui::theme::*;
use crate::ui::widgets::*;

use super::build::{effective_weights, BuildContext};
use super::prefs::{ContentFocus, GearRecPrefs, StatGroup, StatPriority, StatWeightKey, WeaponKind};

/// Render the collapsible Recommendation Options card. Returns `true` if any preference changed.
pub(super) fn render_options_drawer(
    ui: &mut Ui,
    prefs: &mut GearRecPrefs,
    active_build: BuildArchetype,
    ctx: &BuildContext,
    now_upgrades: usize,
    future_upgrades: usize,
) -> bool {
    let mut changed = false;

    card(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);

        // ── Header row: Title + Content Focus + Reset Defaults ──
        ui.horizontal_wrapped(|ui| {
            section_title(ui, "RECOMMENDATION OPTIONS");
            ui.add_space(6.0);

            for focus in ContentFocus::ALL {
                let active = prefs.content_focus == focus;
                let col = if active { GOLD } else { TEXT_DIM };
                let fill = if active { tint(GOLD, 0.16) } else { SURFACE_HI };
                let stroke = Stroke::new(1.0_f32, if active { tint(GOLD, 0.5) } else { BORDER });
                if ui
                    .add(
                        egui::Button::new(RichText::new(focus.label()).size(11.5).color(col))
                            .fill(fill)
                            .stroke(stroke)
                            .corner_radius(CornerRadius::same(5)),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    if prefs.content_focus != focus {
                        prefs.content_focus = focus;
                        changed = true;
                    }
                }
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ghost_button(ui, "Reset Defaults", TEXT_DIM)
                    .on_hover_text("Reset all recommendation rules and stat priorities to defaults")
                    .clicked()
                {
                    prefs.reset_to_defaults();
                    changed = true;
                }
                ui.add_space(6.0);
                label_nowrap(
                    ui,
                    small(
                        format!(
                            "{} • {} now, {} future",
                            active_build.label(),
                            now_upgrades,
                            future_upgrades
                        ),
                        TEXT_FAINT,
                    ),
                );
            });
        });

        ui.separator();

        // ── Rules & Filters (Checkmarks) ──
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(14.0, 5.0);

            if ui
                .checkbox(&mut prefs.match_weapon_type, "Match weapon type")
                .on_hover_text(
                    "Only recommend weapons matching your detected build/mastery (or custom weapon checkmarks below)",
                )
                .changed()
            {
                changed = true;
            }
            if ui
                .checkbox(&mut prefs.respect_offhand_style, "Respect Dual Wield / Shield")
                .on_hover_text("Don't recommend Shields for Dual Wield builds")
                .changed()
            {
                changed = true;
            }
            if ui
                .checkbox(&mut prefs.include_future_upgrades, "Future (higher-lvl) upgrades")
                .on_hover_text("Highlight upgrades above your current character level in amber")
                .changed()
            {
                changed = true;
            }
            if ui
                .checkbox(&mut prefs.best_per_slot_only, "Best in bag only (#1 per slot)")
                .on_hover_text("Only highlight the #1 best upgrade per slot (top 2 for Rings & Dual Weapons)")
                .changed()
            {
                changed = true;
            }
            if ui
                .checkbox(&mut prefs.show_sidegrades, "Highlight sidegrades (≈)")
                .on_hover_text("Show close trade-offs within ±5% score in teal")
                .changed()
            {
                changed = true;
            }
            if ui
                .checkbox(&mut prefs.enchanted_only, "Artifacts / enchanted only")
                .on_hover_text("Ignore plain unenchanted base items")
                .changed()
            {
                changed = true;
            }
            if ui
                .checkbox(&mut prefs.ignore_broken, "Ignore broken (<10% dur)")
                .on_hover_text("Skip nearly broken items in recommendations")
                .changed()
            {
                changed = true;
            }
            if ui
                .checkbox(&mut prefs.protect_sustain, "Protect Vampire / Soaking")
                .on_hover_text("Warn and downgrade to Sidegrade if replacing an item drops Vampire or Soaking by 2%+")
                .changed()
            {
                changed = true;
            }
        });

        // ── Inline Weapon Class Checkmarks & Thresholds ──
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);

            if prefs.match_weapon_type {
                label_nowrap(ui, small("Weapons:", TEXT_DIM));
                let is_auto = prefs.custom_weapons.is_none();
                let auto_lbl = format!("Auto ({})", ctx.preferred_weapon_summary());
                if chip_toggle(ui, &auto_lbl, is_auto, GOLD) && !is_auto {
                    prefs.custom_weapons = None;
                    changed = true;
                }
                let effective_mask = prefs.custom_weapons.unwrap_or(ctx.preferred_weapons);
                for wk in WeaponKind::SELECTABLE {
                    let idx = wk as usize;
                    let on = effective_mask[idx];
                    if chip_toggle(ui, wk.label(), on, TEAL) {
                        let mut next = effective_mask;
                        next[idx] = !next[idx];
                        prefs.custom_weapons = Some(next);
                        changed = true;
                    }
                }
                ui.add_space(10.0);
            }

            label_nowrap(ui, small("Min gain:", TEXT_DIM));
            for pct in [0u8, 3, 5, 10, 15] {
                if chip_toggle(ui, &format!("{pct}%"), prefs.min_upgrade_pct == pct, GREEN) {
                    if prefs.min_upgrade_pct != pct {
                        prefs.min_upgrade_pct = pct;
                        changed = true;
                    }
                }
            }

            if prefs.include_future_upgrades {
                ui.add_space(10.0);
                label_nowrap(ui, small("Max lvl ahead:", TEXT_DIM));
                for (cap, lbl) in [(0u16, "Any"), (20, "+20"), (40, "+40"), (60, "+60")] {
                    if chip_toggle(ui, lbl, prefs.max_level_ahead == cap, AMBER) {
                        if prefs.max_level_ahead != cap {
                            prefs.max_level_ahead = cap;
                            changed = true;
                        }
                    }
                }
            }
        });

        ui.separator();

        // ── Per-Stat Priorities (Off / Normal / ★ Boost) ──
        let weights = effective_weights(active_build, prefs);
        ui.horizontal(|ui| {
            label_nowrap(
                ui,
                RichText::new("STAT PRIORITIES")
                    .size(10.5)
                    .strong()
                    .extra_letter_spacing(0.6)
                    .color(TEXT_DIM),
            );
            label_nowrap(
                ui,
                small(
                    format!(
                        "Click stat to toggle On/Off  •  Click {} to Boost 2×",
                        crate::ui::icons::STAR
                    ),
                    TEXT_FAINT,
                ),
            );
        });

        for (group, title) in [
            (StatGroup::Offense, "Offense"),
            (StatGroup::Defense, "Defense"),
            (StatGroup::SustainUtility, "Sustain"),
        ] {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
                label_nowrap(
                    ui,
                    RichText::new(format!("{title}:"))
                        .size(11.0)
                        .strong()
                        .color(TEXT_DIM),
                );
                for key in StatWeightKey::ALL.into_iter().filter(|k| k.group() == group) {
                    if stat_priority_pill(ui, prefs, key, weights.get(key)) {
                        changed = true;
                    }
                }
            });
        }
    });

    if changed {
        prefs.save();
    }
    changed
}

fn chip_toggle(ui: &mut Ui, label: &str, active: bool, accent: Color32) -> bool {
    let col = if active { accent } else { TEXT_DIM };
    let fill = if active { tint(accent, 0.16) } else { SURFACE_HI };
    let stroke = Stroke::new(1.0_f32, if active { tint(accent, 0.45) } else { BORDER });
    ui.add(
        egui::Button::new(RichText::new(label).size(11.0).color(col))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(5))
            .min_size(Vec2::new(0.0, 20.0)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
    .clicked()
}

/// Interactive stat priority pill: left portion toggles Normal <-> Off, right `★` toggles Boost 2×.
fn stat_priority_pill(
    ui: &mut Ui,
    prefs: &mut GearRecPrefs,
    key: StatWeightKey,
    eff_weight: f32,
) -> bool {
    let prio = prefs.priority(key);
    let stat_col = key.to_stat_kind().color();

    let (fg, bg, border) = match prio {
        StatPriority::Off => (TEXT_FAINT, SURFACE, BORDER),
        StatPriority::Normal => (stat_col, tint(stat_col, 0.10), tint(stat_col, 0.30)),
        StatPriority::Boost => (GOLD, tint(GOLD, 0.18), tint(GOLD, 0.55)),
    };

    let check = match prio {
        StatPriority::Off => icons::SQUARE,
        StatPriority::Normal | StatPriority::Boost => icons::CHECK_SQUARE,
    };
    let text = format!("{check} {}", key.short_label());
    let star = icons::STAR;

    let label_g = ui
        .painter()
        .layout_no_wrap(text, egui::FontId::proportional(11.0), fg);
    let star_col = if prio == StatPriority::Boost {
        GOLD
    } else {
        TEXT_FAINT
    };
    let star_g = ui
        .painter()
        .layout_no_wrap(star.to_owned(), egui::FontId::proportional(11.0), star_col);

    let pad_x = 6.0;
    let gap = 5.0;
    let total_w = pad_x + label_g.size().x + gap + star_g.size().x + pad_x;
    let h = 21.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(total_w, h), Sense::click());

    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(6), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0_f32, if resp.hovered() { BORDER_HI } else { border }),
        StrokeKind::Inside,
    );

    let ly = rect.center().y - label_g.size().y * 0.5;
    let sy = rect.center().y - star_g.size().y * 0.5;
    let star_x = rect.right() - pad_x - star_g.size().x;
    p.galley(egui::pos2(rect.left() + pad_x, ly), label_g, fg);
    p.galley(egui::pos2(star_x, sy), star_g, star_col);

    let mut changed = false;
    if resp.clicked() {
        let clicked_star = resp
            .interact_pointer_pos()
            .is_some_and(|pos| pos.x >= star_x - 3.0);
        let next = if clicked_star {
            if prio == StatPriority::Boost {
                StatPriority::Normal
            } else {
                StatPriority::Boost
            }
        } else if prio == StatPriority::Off {
            StatPriority::Normal
        } else {
            StatPriority::Off
        };
        prefs.set_priority(key, next);
        changed = true;
    }

    let state_lbl = match prio {
        StatPriority::Off => "Off (0×)",
        StatPriority::Normal => "Normal (1×)",
        StatPriority::Boost => "Priority Boost (2×)",
    };
    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(format!(
            "{}: {state_lbl}\nEffective weight: {eff_weight:.2} pts/unit\nClick name to toggle On/Off • Click star to Boost 2×",
            key.short_label()
        ));

    changed
}
