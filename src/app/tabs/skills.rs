//! Skills & Abilities tab: segmented filter, search, sort, and responsive 1–2 column skill rows.

use eframe::egui::{self, Align, Color32, CornerRadius, Layout, Margin, RichText, Sense, Stroke, Ui, Vec2};

use crate::reader::{GameSnapshot, SkillInfo};
use crate::skills_db;
use crate::ui::icons;
use crate::ui::theme::*;
use crate::ui::widgets::*;

use crate::app::state::SkillFilter;
use crate::app::TrackerApp;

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

fn filter_and_sort<'a>(
    items: &'a [SkillInfo],
    q: &str,
    sort_by_lvl: bool,
) -> Vec<&'a SkillInfo> {
    let mut filtered: Vec<&SkillInfo> = items
        .iter()
        .filter(|s| {
            if q.is_empty() {
                return true;
            }
            let meta = skills_db::lookup_skill(&s.name);
            s.name.to_lowercase().contains(q)
                || meta.category.to_lowercase().contains(q)
                || meta.source.to_lowercase().contains(q)
                || meta.short_desc.to_lowercase().contains(q)
        })
        .collect();

    if sort_by_lvl {
        filtered.sort_by(|a, b| {
            b.level
                .cmp(&a.level)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
    } else {
        filtered.sort_by_key(|a| a.name.to_lowercase());
    }
    filtered
}

impl TrackerApp {
    pub(crate) fn render_skills_tab(&mut self, ui: &mut Ui, snap: &GameSnapshot) {
        let total_skill_lv: i32 = snap.skills.iter().map(|s| s.level).sum();
        let total_spell_lv: i32 = snap.spells.iter().map(|s| s.level).sum();

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);

                page_header(
                    ui,
                    "Skills & Abilities",
                    &format!(
                        "{} skills ({} lv)  •  {} spells ({} lv)  •  hover any row for full description",
                        snap.skills.len(),
                        total_skill_lv,
                        snap.spells.len(),
                        total_spell_lv
                    ),
                    |_| {},
                );

                // Toolbar Card
                card(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        segmented(
                            ui,
                            &mut self.skill_filter,
                            &[
                                (
                                    SkillFilter::All,
                                    format!("All ({})", snap.skills.len() + snap.spells.len()),
                                ),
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
                            segmented(
                                ui,
                                &mut self.skill_sort_by_level,
                                &[
                                    (true, "Level ▼".to_string()),
                                    (false, "Name ▲".to_string()),
                                ],
                            );
                        });
                    });

                    ui.add_space(6.0);
                    let w = ui.available_width();
                    search_field(
                        ui,
                        &mut self.skill_search,
                        "Filter by skill, spell, category, or source...",
                        w,
                    );
                });

                let q = self.skill_search.trim().to_lowercase();
                let sort_by_lvl = self.skill_sort_by_level;

                if matches!(self.skill_filter, SkillFilter::All | SkillFilter::Skills) {
                    let items = filter_and_sort(&snap.skills, &q, sort_by_lvl);
                    render_skill_section(
                        ui,
                        &format!("{} Passive & Combat Skills", icons::SWORD),
                        GREEN,
                        &items,
                    );
                }

                if matches!(self.skill_filter, SkillFilter::All | SkillFilter::Spells) {
                    let items = filter_and_sort(&snap.spells, &q, sort_by_lvl);
                    render_skill_section(
                        ui,
                        &format!("{} Spells & Abilities", icons::MAGIC_WAND),
                        VIOLET,
                        &items,
                    );
                }
            });
    }
}

fn render_skill_section(ui: &mut Ui, title: &str, accent: Color32, items: &[&SkillInfo]) {
    card_titled(
        ui,
        &format!("{title} ({})", items.len()),
        |ui| {
            label_nowrap(ui, small("Hover row for details", TEXT_FAINT));
        },
        |ui| {
            if items.is_empty() {
                empty_state(
                    ui,
                    icons::SPARKLE,
                    "No matching entries",
                    "Try clearing the search filter.",
                );
                return;
            }

            let cols = if ui.available_width() >= 680.0 { 2 } else { 1 };
            ui.spacing_mut().item_spacing.y = 6.0;

            for chunk in items.chunks(cols) {
                if cols == 1 {
                    render_skill_row(ui, chunk[0], accent);
                } else {
                    ui.columns(2, |columns| {
                        for (c_idx, sk) in chunk.iter().enumerate() {
                            render_skill_row(&mut columns[c_idx], sk, accent);
                        }
                    });
                }
            }
        },
    );
}

fn render_skill_row(ui: &mut Ui, sk: &SkillInfo, accent: Color32) {
    let meta = skills_db::lookup_skill(&sk.name);
    let cc = category_color(meta.category);

    let resp = egui::Frame::NONE
        .fill(Color32::from_rgb(0x1A, 0x1D, 0x26))
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                pill(ui, meta.category, cc);

                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    label_trunc(ui, RichText::new(&sk.name).strong().color(TEXT));
                    label_trunc(ui, small(meta.short_desc, TEXT_DIM));
                });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    label_nowrap(ui, mono(format!("Lv.{:>2}", sk.level), accent).strong());
                    let cap = meta.typical_max.max(sk.level).max(1) as f32;
                    let ratio = (sk.level as f32 / cap).clamp(0.06, 1.0);
                    progress(ui, ratio, accent, 46.0, 5.0);
                });
            });
        })
        .response
        .interact(Sense::hover());

    resp.on_hover_ui(|ui| {
        ui.set_max_width(310.0);
        ui.horizontal(|ui| {
            label_nowrap(ui, RichText::new(&sk.name).size(14.5).strong().color(TEXT));
            pill(ui, format!("Lv. {}", sk.level), accent);
        });
        ui.label(small(format!("{}  •  {}", meta.category, meta.source), cc));
        ui.add_space(4.0);
        ui.label(small(meta.description, TEXT_DIM));
    });
}
