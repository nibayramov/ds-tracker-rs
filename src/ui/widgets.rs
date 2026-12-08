//! Reusable, themed UI components. Every screen is built from these so the
//! look stays consistent.

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Layout, Margin, Rect,
    Response, RichText, Sense, Stroke, StrokeKind, TextWrapMode, Ui, Vec2,
};

use super::theme::*;

// ── Text helpers ────────────────────────────────────────────────────────────

pub fn format_num(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

/// `12,345 g`
pub fn gold(n: u64) -> String {
    format!("{} g", format_num(n))
}

/// Monospace number text, for aligned numeric columns.
pub fn mono(text: impl Into<String>, color: Color32) -> RichText {
    RichText::new(text).monospace().size(SIZE_MONO).color(color)
}

pub fn dim(text: impl Into<String>) -> RichText {
    RichText::new(text).color(TEXT_DIM)
}

pub fn faint(text: impl Into<String>) -> RichText {
    RichText::new(text).color(TEXT_FAINT)
}

pub fn small(text: impl Into<String>, color: Color32) -> RichText {
    RichText::new(text).size(SIZE_SMALL).color(color)
}

/// A non-wrapping, non-selectable label.
pub fn label_nowrap(ui: &mut Ui, text: RichText) -> Response {
    ui.add(
        egui::Label::new(text)
            .wrap_mode(TextWrapMode::Extend)
            .selectable(false),
    )
}

/// A label that is elided with "…" when too wide (full text shown on hover).
pub fn label_trunc(ui: &mut Ui, text: RichText) -> Response {
    ui.add(egui::Label::new(text).truncate().selectable(false))
}

/// Placeholder for missing values in tables.
pub fn dash(ui: &mut Ui) {
    label_nowrap(ui, faint("—"));
}

// ── Containers ──────────────────────────────────────────────────────────────

pub fn card_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin::same(14))
}

/// Plain card filling the available width.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_frame()
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Card with a section title (left) and an optional action area (right).
pub fn card_titled<R>(
    ui: &mut Ui,
    title: &str,
    right: impl FnOnce(&mut Ui),
    body: impl FnOnce(&mut Ui) -> R,
) -> R {
    card(ui, |ui| {
        ui.horizontal(|ui| {
            section_title(ui, title);
            ui.with_layout(Layout::right_to_left(Align::Center), right);
        });
        ui.add_space(6.0);
        body(ui)
    })
}

/// Small, letter-spaced caption used as card titles.
pub fn section_title(ui: &mut Ui, text: &str) {
    label_nowrap(
        ui,
        RichText::new(text.to_uppercase())
            .size(11.0)
            .strong()
            .extra_letter_spacing(0.8)
            .color(TEXT_DIM),
    );
}

/// Page header: big title + one-line subtitle, actions on the right.
pub fn page_header(ui: &mut Ui, title: &str, subtitle: &str, right: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            label_nowrap(
                ui,
                RichText::new(title).size(SIZE_DISPLAY).strong().color(TEXT),
            );
            if !subtitle.is_empty() {
                label_trunc(ui, dim(subtitle));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), right);
    });
    ui.add_space(6.0);
}

/// Centered "nothing here" placeholder.
pub fn empty_state(ui: &mut Ui, icon: &str, title: &str, hint: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(18.0);
        label_nowrap(ui, RichText::new(icon).size(30.0).color(TEXT_FAINT));
        ui.add_space(4.0);
        ui.label(RichText::new(title).strong().color(TEXT_DIM));
        if !hint.is_empty() {
            ui.label(small(hint, TEXT_FAINT));
        }
        ui.add_space(18.0);
    });
}

// ── Badges / chips ──────────────────────────────────────────────────────────

/// Rounded tinted badge. Self-sized leaf widget so `horizontal_wrapped` wraps it properly.
pub fn pill(ui: &mut Ui, text: impl Into<String>, color: Color32) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.into(), FontId::proportional(11.0), color);
    let size = galley.size() + Vec2::new(14.0, 4.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(9), tint(color, 0.16));
    p.rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(1.0_f32, tint(color, 0.32)),
        StrokeKind::Inside,
    );
    p.galley(rect.center() - galley.size() / 2.0, galley, color);
    resp
}

/// Clickable `#1234` location chip. Click = travel there in-game.
pub fn loc_chip(ui: &mut Ui, loc_id: i32) -> Response {
    let text = format!("#{loc_id}");
    let btn = egui::Button::new(mono(text, BLUE).size(11.5))
        .fill(tint(BLUE, 0.12))
        .stroke(Stroke::new(1.0_f32, tint(BLUE, 0.30)))
        .corner_radius(CornerRadius::same(5))
        .min_size(Vec2::new(0.0, 20.0));
    ui.add(btn).on_hover_cursor(CursorIcon::PointingHand)
}

/// Borderless icon button with tooltip.
pub fn icon_button(ui: &mut Ui, icon: &str, tooltip: &str) -> Response {
    let btn = egui::Button::new(RichText::new(icon).size(13.0).color(TEXT_DIM))
        .frame(false)
        .min_size(Vec2::new(22.0, 22.0));
    ui.add(btn)
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tooltip)
}

/// Gold filled primary action.
pub fn primary_button(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    let btn = egui::Button::new(RichText::new(text).strong().color(BG))
        .fill(if enabled { GOLD } else { mix(SURFACE_HI, GOLD, 0.3) })
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(RADIUS_CTRL))
        .min_size(Vec2::new(0.0, 26.0));
    ui.add_enabled(enabled, btn)
        .on_hover_cursor(CursorIcon::PointingHand)
}

/// Neutral outline button.
pub fn ghost_button(ui: &mut Ui, text: impl Into<String>, color: Color32) -> Response {
    let btn = egui::Button::new(RichText::new(text).color(color))
        .fill(SURFACE_HI)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(RADIUS_CTRL))
        .min_size(Vec2::new(0.0, 26.0));
    ui.add(btn).on_hover_cursor(CursorIcon::PointingHand)
}

// ── Data display ────────────────────────────────────────────────────────────

/// Rounded horizontal progress bar.
pub fn progress(ui: &mut Ui, ratio: f32, color: Color32, width: f32, height: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let r = CornerRadius::same((height / 2.0).round() as u8);
    let p = ui.painter();
    p.rect_filled(rect, r, SURFACE_HI);
    let ratio = ratio.clamp(0.0, 1.0);
    if ratio > 0.0 {
        let w = (rect.width() * ratio).max(height);
        p.rect_filled(Rect::from_min_size(rect.min, Vec2::new(w, height)), r, color);
    }
    resp
}

/// Caption above a big number. Self-sized via exact allocation so it works cleanly
/// in both left-to-right and right-to-left layouts without overlapping siblings.
pub fn stat_tile(ui: &mut Ui, caption: &str, value: impl Into<String>, color: Color32) {
    let cap_galley = ui.painter().layout_no_wrap(
        caption.to_uppercase(),
        FontId::proportional(10.5),
        TEXT_FAINT,
    );
    let val_galley = ui.painter().layout_no_wrap(
        value.into(),
        FontId::proportional(17.5),
        color,
    );
    let cap_sz = cap_galley.size();
    let val_sz = val_galley.size();
    let w = cap_sz.x.max(val_sz.x);
    let h = cap_sz.y + 2.0 + val_sz.y;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());

    let right_aligned = ui.layout().horizontal_align() == Align::RIGHT
        || ui.layout().main_dir() == egui::Direction::RightToLeft;
    let cap_x = if right_aligned {
        rect.right() - cap_sz.x
    } else {
        rect.left()
    };
    let val_x = if right_aligned {
        rect.right() - val_sz.x
    } else {
        rect.left()
    };

    let p = ui.painter();
    p.galley(egui::pos2(cap_x, rect.top()), cap_galley, TEXT_FAINT);
    p.galley(egui::pos2(val_x, rect.top() + cap_sz.y + 2.0), val_galley, color);
}

/// A row of stat tiles inside a card, separated by thin dividers.
pub fn stat_strip(ui: &mut Ui, tiles: &[(&str, String, Color32)]) {
    card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(18.0, 8.0);
            for (i, (cap, val, col)) in tiles.iter().enumerate() {
                if i > 0 {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(1.0, 30.0), Sense::hover());
                    ui.painter().rect_filled(r, 0, BORDER);
                }
                stat_tile(ui, cap, val.clone(), *col);
            }
        });
    });
}

// ── Inputs ──────────────────────────────────────────────────────────────────

/// Joined segmented control. Returns true when the selection changed.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, current: &mut T, items: &[(T, String)]) -> bool {
    let mut changed = false;
    egui::Frame::NONE
        .fill(Color32::from_rgb(0x11, 0x13, 0x19))
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
                for (v, label) in items {
                    let sel = *current == *v;
                    let text = RichText::new(label.as_str()).size(12.5);
                    let text = if sel { text.strong().color(TEXT) } else { text.color(TEXT_DIM) };
                    let btn = egui::Button::new(text)
                        .fill(if sel { SURFACE_SEL } else { Color32::TRANSPARENT })
                        .stroke(if sel {
                            Stroke::new(1.0_f32, mix(BORDER, GOLD, 0.55))
                        } else {
                            Stroke::NONE
                        })
                        .corner_radius(CornerRadius::same(6))
                        .wrap_mode(TextWrapMode::Extend)
                        .min_size(Vec2::new(0.0, 24.0));
                    let resp = ui.add(btn).on_hover_cursor(CursorIcon::PointingHand);
                    if resp.clicked() && !sel {
                        *current = *v;
                        changed = true;
                    }
                }
            });
        });
    changed
}

/// Search box with magnifier, clear button and Ctrl+F focus.
/// Returns the TextEdit response (check `.changed()` / Enter yourself).
pub fn search_field(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let focus_shortcut =
        ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::F));
    egui::Frame::NONE
        .fill(Color32::from_rgb(0x0B, 0x0D, 0x12))
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(RADIUS_CTRL))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.set_width(width - 18.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                label_nowrap(
                    ui,
                    RichText::new(crate::ui::icons::MAGNIFYING_GLASS)
                        .size(13.5)
                        .color(TEXT_FAINT),
                );
                let clear_w = if text.is_empty() { 0.0 } else { 22.0 };
                let resp = ui.add(
                    egui::TextEdit::singleline(text)
                        .hint_text(RichText::new(hint).color(TEXT_FAINT))
                        .frame(false)
                        .desired_width((ui.available_width() - clear_w).max(40.0)),
                );
                if focus_shortcut {
                    resp.request_focus();
                }
                if !text.is_empty() && icon_button(ui, crate::ui::icons::X, "Clear").clicked() {
                    text.clear();
                }
                resp
            })
            .inner
        })
        .inner
}

/// iOS-style toggle switch.
pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let size = Vec2::new(30.0, 16.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    let p = ui.painter();
    let track = mix(Color32::from_rgb(0x2A, 0x2F, 0x3D), GOLD, t);
    p.rect_filled(rect, CornerRadius::same(8), track);
    if resp.hovered() {
        p.rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.0_f32, mix(BORDER_HI, GOLD, 0.6)), StrokeKind::Outside);
    }
    let x = egui::lerp((rect.left() + 8.0)..=(rect.right() - 8.0), t);
    p.circle_filled(egui::pos2(x, rect.center().y), 6.0, mix(TEXT_DIM, BG, t));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Clickable column header that toggles sort column / direction.
pub fn sort_header<T: Copy + PartialEq>(
    ui: &mut Ui,
    label: &str,
    col: T,
    current: &mut T,
    asc: &mut bool,
    default_asc: bool,
) {
    let active = *current == col;
    let text = if active {
        format!(
            "{label} {}",
            if *asc {
                crate::ui::icons::CARET_UP
            } else {
                crate::ui::icons::CARET_DOWN
            }
        )
    } else {
        label.to_string()
    };
    let rt = RichText::new(text).size(11.5).strong();
    let rt = if active { rt.color(GOLD) } else { rt.color(TEXT_DIM) };
    if ui
        .add(egui::Button::new(rt).frame(false).wrap_mode(TextWrapMode::Extend))
        .on_hover_cursor(CursorIcon::PointingHand)
        .clicked()
    {
        if active {
            *asc = !*asc;
        } else {
            *current = col;
            *asc = default_asc;
        }
    }
}

/// Static (non-sortable) table header text.
pub fn header_text(ui: &mut Ui, label: &str) {
    label_nowrap(ui, RichText::new(label).size(11.5).strong().color(TEXT_DIM));
}

/// Paint a small badge with text at the right edge of `rect` (used by nav items).
pub fn paint_badge(ui: &Ui, rect: Rect, text: &str, fg: Color32, bg: Color32) {
    let p = ui.painter();
    let galley = p.layout_no_wrap(text.to_string(), FontId::proportional(10.5), fg);
    let size = galley.size() + Vec2::new(10.0, 4.0);
    let br = Rect::from_center_size(
        egui::pos2(rect.right() - 8.0 - size.x / 2.0, rect.center().y),
        size,
    );
    p.rect_filled(br, CornerRadius::same(8), bg);
    p.galley(
        br.center() - galley.size() / 2.0,
        galley,
        fg,
    );
}

/// Small status dot.
pub fn dot(ui: &mut Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(8.0, 8.0), Sense::hover());
    ui.painter().circle_filled(r.center(), 3.5, color);
    ui.painter()
        .circle_stroke(r.center(), 4.0, Stroke::new(1.0_f32, color.gamma_multiply(0.35)));
}

/// Self-sized `[dot + label]` legend item so `horizontal_wrapped` wraps it cleanly.
pub fn legend_dot(ui: &mut Ui, color: Color32, label: &str) {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(SIZE_SMALL), TEXT_FAINT);
    let dot_w = 8.0;
    let gap = 4.0;
    let h = galley.size().y.max(10.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(dot_w + gap + galley.size().x, h), Sense::hover());
    let center = egui::pos2(rect.left() + dot_w * 0.5, rect.center().y);
    let p = ui.painter();
    p.circle_filled(center, 3.5, color);
    p.circle_stroke(center, 4.0, Stroke::new(1.0_f32, color.gamma_multiply(0.35)));
    p.galley(
        egui::pos2(rect.left() + dot_w + gap, rect.center().y - galley.size().y * 0.5),
        galley,
        TEXT_FAINT,
    );
}

/// Self-sized `[icon + label]` legend item so `horizontal_wrapped` wraps it cleanly.
pub fn legend_icon(ui: &mut Ui, icon: &str, icon_color: Color32, label: &str) {
    let icon_galley = ui
        .painter()
        .layout_no_wrap(icon.to_owned(), FontId::proportional(11.0), icon_color);
    let lbl_galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(SIZE_SMALL), TEXT_FAINT);
    let gap = 3.0;
    let h = icon_galley.size().y.max(lbl_galley.size().y);
    let total_w = icon_galley.size().x + gap + lbl_galley.size().x;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(total_w, h), Sense::hover());
    let p = ui.painter();
    let icon_w = icon_galley.size().x;
    p.galley(
        egui::pos2(rect.left(), rect.center().y - icon_galley.size().y * 0.5),
        icon_galley,
        icon_color,
    );
    p.galley(
        egui::pos2(rect.left() + icon_w + gap, rect.center().y - lbl_galley.size().y * 0.5),
        lbl_galley,
        TEXT_FAINT,
    );
}

/// Paint text at a position (helper for custom-painted widgets).
pub fn paint_text(ui: &Ui, pos: egui::Pos2, anchor: Align2, text: &str, size: f32, color: Color32) {
    ui.painter()
        .text(pos, anchor, text, FontId::proportional(size), color);
}

/// Case-insensitive ordering without allocating.
pub fn cmp_ci(a: &str, b: &str) -> std::cmp::Ordering {
    a.chars()
        .flat_map(char::to_lowercase)
        .cmp(b.chars().flat_map(char::to_lowercase))
}
