//! Inventory drag & drop: payload type, drop-target styling, and the sprite ghost that
//! follows the pointer. Drops are turned into `UiAction`s that drive the game's own
//! VCL drag & drop (`DarkSwordsReader::signal_move_bag_item` / `signal_equip_item` /
//! `signal_unequip_item`).

use std::sync::Arc;

use eframe::egui::{self, Color32, CornerRadius, Id, LayerId, Order, Rect, Stroke, StrokeKind, Vec2};

use crate::app::TrackerApp;

/// What is being dragged.
#[derive(Clone, Copy, Debug)]
pub(crate) enum InvDragPayload {
    /// A bag item. `fits` is the canonical paperdoll slot it equips into, if any.
    Bag {
        slot_ptr: u32,
        item_id: i32,
        fits: Option<usize>,
    },
    /// An equipped item in canonical paperdoll slot `equip_idx`.
    Equipped { equip_idx: usize, item_id: i32 },
}

impl InvDragPayload {
    pub(crate) fn item_id(&self) -> i32 {
        match *self {
            Self::Bag { item_id, .. } | Self::Equipped { item_id, .. } => item_id,
        }
    }
}

/// Current drag payload, if an inventory drag is in progress.
pub(super) fn active_payload(ctx: &egui::Context) -> Option<Arc<InvDragPayload>> {
    egui::DragAndDrop::payload::<InvDragPayload>(ctx)
}

/// Does a bag item that equips into `fits` belong in paperdoll slot `slot_idx`?
/// Rings (10/11) and hands (8/9) accept either side; the game rejects invalid drops itself.
pub(super) fn fits_slot(fits: Option<usize>, slot_idx: usize) -> bool {
    let Some(f) = fits else { return false };
    let pair = |i: usize| match i {
        10 | 11 => 10,
        8 | 9 => 8,
        other => other,
    };
    pair(f) == pair(slot_idx)
}

/// Outline + wash marking a drop target (green = valid, red = invalid).
pub(super) fn paint_drop_target(ui: &egui::Ui, rect: Rect, valid: bool) {
    let col = if valid {
        Color32::from_rgb(0x34, 0xF5, 0x7A)
    } else {
        Color32::from_rgb(0xE5, 0x48, 0x4D)
    };
    let p = ui.painter();
    p.rect_filled(
        rect,
        CornerRadius::same(8),
        Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 34),
    );
    p.rect_stroke(rect, CornerRadius::same(8), Stroke::new(2.0_f32, col), StrokeKind::Inside);
}

/// Dim the tile an item is being dragged out of.
pub(super) fn paint_drag_source(ui: &egui::Ui, rect: Rect) {
    ui.painter()
        .rect_filled(rect, CornerRadius::same(8), Color32::from_black_alpha(150));
}

impl TrackerApp {
    /// Paint the dragged item's sprite under the pointer (top layer, semi-transparent).
    pub(super) fn paint_inv_drag_ghost(&mut self, ctx: &egui::Context) {
        let Some(payload) = active_payload(ctx) else {
            return;
        };
        let Some(pos) = ctx.pointer_latest_pos() else {
            return;
        };
        let rect = Rect::from_center_size(pos, Vec2::splat(56.0));
        let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("inv_drag_ghost")));
        painter.rect_filled(rect, CornerRadius::same(8), Color32::from_black_alpha(170));
        if let Some(tex) = self.resolve_item_texture(ctx, payload.item_id()) {
            painter.image(
                tex,
                rect.shrink(4.0),
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::from_white_alpha(210),
            );
        }
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rings_and_hands_accept_either_side() {
        assert!(fits_slot(Some(10), 11));
        assert!(fits_slot(Some(9), 8));
        assert!(fits_slot(Some(3), 3));
        assert!(!fits_slot(Some(3), 4));
        assert!(!fits_slot(None, 3));
    }
}
