//! Shared visual primitives and sorting helpers for the Prices & Market tab.

use std::cmp::Ordering;

use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, Response, RichText, Sense, Stroke, TextWrapMode, Ui,
    Vec2,
};

use crate::app::poll::{BranchTier, RankedShopBranch};
use crate::app::tabs::gear::draw_item_sprite_box;
use crate::ui::icons;
use crate::ui::theme::*;
use crate::ui::widgets::*;

pub const WIDE_INSPECTOR_BP: f32 = 860.0;
pub const INSPECTOR_WIDTH: f32 = 356.0;
pub const PANE_GAP: f32 = 12.0;

/// Compare two `u64` prices where `0` means "no price / missing".
/// Zeros ALWAYS sort to the bottom regardless of `asc`.
pub fn cmp_nonzero_u64(a: u64, b: u64, asc: bool) -> Ordering {
    match (a == 0, b == 0) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => {
            if asc {
                a.cmp(&b)
            } else {
                b.cmp(&a)
            }
        }
    }
}

/// Compare two `Option<i64>` values where `None` ALWAYS sorts to the bottom regardless of `asc`.
pub fn cmp_opt_i64(a: Option<i64>, b: Option<i64>, asc: bool) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(x), Some(y)) => {
            if asc {
                x.cmp(&y)
            } else {
                y.cmp(&x)
            }
        }
    }
}

/// Compact two-letter monogram fallback when an item sprite isn't loaded yet.
pub fn item_monogram(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().filter(|w| !w.is_empty()).collect();
    match words.as_slice() {
        [] => "??".into(),
        [w] => w.chars().take(2).collect::<String>().to_uppercase(),
        [a, b, ..] => {
            let mut s = String::new();
            if let Some(c) = a.chars().next() {
                s.push(c);
            }
            if let Some(c) = b.chars().next() {
                s.push(c);
            }
            s.to_uppercase()
        }
    }
}

/// Draw a framed square item sprite (18–48px) with monogram fallback.
pub fn draw_price_item_icon(
    ui: &mut Ui,
    size: f32,
    tex: Option<egui::TextureId>,
    name: &str,
    accent: Color32,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let fallback = item_monogram(name);
    let border = if tex.is_some() {
        mix(BORDER, accent, 0.30)
    } else {
        tint(accent, 0.28)
    };
    draw_item_sprite_box(ui, rect, tex, &fallback, border, 1.0_f32);
    resp
}

/// Compact toggleable filter pill chip.
pub fn price_filter_chip(ui: &mut Ui, label: &str, active: bool, accent: Color32) -> Response {
    let (bg, border, fg) = if active {
        (tint(accent, 0.18), tint(accent, 0.55), accent)
    } else {
        (SURFACE_HI, BORDER, TEXT_DIM)
    };
    let btn = egui::Button::new(RichText::new(label).size(11.5).color(fg))
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(12))
        .wrap_mode(TextWrapMode::Extend)
        .min_size(Vec2::new(0.0, 22.0));
    ui.add(btn).on_hover_cursor(CursorIcon::PointingHand)
}

/// Compact back-bar shown at the top of the Inspector on narrow (`< 860px`) windows.
pub fn compact_back_bar(ui: &mut Ui, title: &str) -> bool {
    let mut back = false;
    ui.horizontal(|ui| {
        if ghost_button(ui, format!("{} Back to list", crate::ui::icons::ARROW_LEFT), TEXT)
            .clicked()
        {
            back = true;
        }
        ui.add_space(6.0);
        label_trunc(ui, RichText::new(title).strong().color(TEXT));
    });
    ui.add_space(4.0);
    back
}

/// Render a percentage delta badge (`Best!`, `-12%`, `+15%`, `Top Bid!`).
pub fn price_delta_badge(ui: &mut Ui, text: &str, color: Color32) -> Response {
    pill(ui, text, color)
}

/// Render a clickable row background highlight when selected.
pub fn selectable_inspector_row(
    ui: &mut Ui,
    selected: bool,
    accent: Color32,
    add: impl FnOnce(&mut Ui),
) -> Response {
    let frame = egui::Frame::NONE
        .fill(if selected {
            tint(accent, 0.14)
        } else {
            SURFACE_HI
        })
        .stroke(Stroke::new(
            1.0_f32,
            if selected {
                tint(accent, 0.50)
            } else {
                BORDER
            },
        ))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(8, 6));
    ui.scope_builder(egui::UiBuilder::new().sense(Sense::click()), |ui| {
        frame.show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add(ui);
        });
    })
    .response
    .on_hover_cursor(CursorIcon::PointingHand)
}

fn branch_status_text(b: &RankedShopBranch) -> String {
    match b.tier {
        BranchTier::VisitedSameWorld => match b.dist {
            Some(0) => "Here (visited)".into(),
            Some(d) => format!("Visited • ~{d} steps"),
            None => "Visited".into(),
        },
        BranchTier::SameWorld => match b.dist {
            Some(d) => format!("Same world • ~{d} steps"),
            None => "Same world".into(),
        },
        BranchTier::VisitedOther => "Visited (other world)".into(),
        BranchTier::OtherWorld => "Other world / unvisited".into(),
        BranchTier::Unknown => "Not on map / unvisited".into(),
    }
}

fn branch_chip_button(ui: &mut Ui, b: &RankedShopBranch) -> Response {
    let color = if b.is_reachable_hint() { BLUE } else { AMBER };
    let text = format!("#{}", b.loc_id);
    let btn = egui::Button::new(mono(text, color).size(11.5))
        .fill(tint(color, 0.12))
        .stroke(Stroke::new(1.0_f32, tint(color, 0.32)))
        .corner_radius(CornerRadius::same(5))
        .min_size(Vec2::new(0.0, 20.0));
    ui.add(btn).on_hover_cursor(CursorIcon::PointingHand)
}

/// Render a shop's best/nearest `#location_id` chip plus an optional `+N` branch picker popup
/// when the shop has multiple locations. Returns `Some(loc_id)` if the user clicked a location
/// to travel to.
pub fn shop_branch_chip(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    shop_name: &str,
    branches: &[RankedShopBranch],
) -> Option<i32> {
    let primary = branches.first()?;
    let mut chosen: Option<i32> = None;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        let tip = {
            let mut s = if primary.town.is_empty() {
                format!("Go to #{} ({})", primary.loc_id, shop_name)
            } else {
                format!("Go to #{} — {} ({})", primary.loc_id, primary.town, shop_name)
            };
            s.push('\n');
            s.push_str(&branch_status_text(primary));
            if !primary.is_reachable_hint() {
                s.push_str("\nMay be unreachable if not discovered on your map");
            }
            if branches.len() > 1 {
                s.push_str(&format!(
                    "\nClick +{} to view all {} branches",
                    branches.len() - 1,
                    branches.len()
                ));
            }
            s
        };

        if branch_chip_button(ui, primary).on_hover_text(tip).clicked() {
            chosen = Some(primary.loc_id);
        }

        if branches.len() > 1 {
            let extra = branches.len() - 1;
            let popup_id = ui.make_persistent_id(("shop_branches_popup", id_salt));
            let more_btn = egui::Button::new(
                RichText::new(format!("+{extra} {}", icons::CARET_DOWN))
                    .size(10.5)
                    .color(TEXT_DIM),
            )
            .fill(SURFACE_HI)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(CornerRadius::same(5))
            .min_size(Vec2::new(0.0, 20.0));

            let resp = ui
                .add(more_btn)
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_ui(|ui| { ui.label(format!(
                    "Show all {} locations for {}",
                    branches.len(),
                    shop_name
                )); });

            if resp.clicked() {
                ui.memory_mut(|m| m.toggle_popup(popup_id));
            }

            egui::popup_below_widget(
                ui,
                popup_id,
                &resp,
                egui::PopupCloseBehavior::CloseOnClickOutside,
                |ui| {
                    ui.set_min_width(250.0);
                    ui.set_max_width(340.0);
                    ui.horizontal(|ui| {
                        label_nowrap(
                            ui,
                            RichText::new(format!("{} ({})", shop_name, branches.len()))
                                .strong()
                                .color(TEXT),
                        );
                    });
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .max_height(240.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            for b in branches {
                                ui.horizontal(|ui| {
                                    if branch_chip_button(ui, b).clicked() {
                                        chosen = Some(b.loc_id);
                                        ui.memory_mut(|m| m.close_popup());
                                    }
                                    let town_lbl = if b.town.is_empty() {
                                        "Unknown town"
                                    } else {
                                        &b.town
                                    };
                                    let town_col = if b.is_reachable_hint() {
                                        TEXT
                                    } else {
                                        TEXT_DIM
                                    };
                                    label_trunc(ui, small(town_lbl, town_col));
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let st_col = match b.tier {
                                                BranchTier::VisitedSameWorld => TEAL,
                                                BranchTier::SameWorld => BLUE,
                                                _ => AMBER,
                                            };
                                            label_nowrap(
                                                ui,
                                                small(branch_status_text(b), st_col),
                                            );
                                        },
                                    );
                                });
                            }
                        });
                },
            );
        }
    });

    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cmp_nonzero_puts_zeros_last() {
        let mut vals = vec![0u64, 300, 100, 0, 200];
        vals.sort_by(|&a, &b| cmp_nonzero_u64(a, b, true));
        assert_eq!(vals, vec![100, 200, 300, 0, 0]);

        vals.sort_by(|&a, &b| cmp_nonzero_u64(a, b, false));
        assert_eq!(vals, vec![300, 200, 100, 0, 0]);
    }

    #[test]
    fn cmp_opt_i64_puts_none_last() {
        let mut vals = vec![None, Some(-10), Some(50), None, Some(20)];
        vals.sort_by(|&a, &b| cmp_opt_i64(a, b, false));
        assert_eq!(vals, vec![Some(50), Some(20), Some(-10), None, None]);

        vals.sort_by(|&a, &b| cmp_opt_i64(a, b, true));
        assert_eq!(vals, vec![Some(-10), Some(20), Some(50), None, None]);
    }
}
