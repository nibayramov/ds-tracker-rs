//! Shared visual primitives and sorting helpers for the Prices & Market tab.

use std::cmp::Ordering;

use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, Response, RichText, Sense, Stroke, TextWrapMode, Ui,
    Vec2,
};

use crate::app::tabs::gear::draw_item_sprite_box;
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
