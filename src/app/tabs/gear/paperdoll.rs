//! Faithful 3×7 DarkSwords in-game paperdoll layout with central Character Core spine,
//! integrated durability bars, live inventory hover cross-highlighting, and click-to-filter slots.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};

use crate::app::state::{BuildArchetype, HoverSlotKind, HoveredSlotHint, UiAction};
use crate::app::TrackerApp;
use crate::reader::{GameSnapshot, GearItem};
use crate::ui::theme::*;
use crate::ui::widgets::*;

use super::dnd::{active_payload, fits_slot, paint_drag_source, paint_drop_target, InvDragPayload};
use super::card::{bonus_modifier_pill, draw_item_sprite_box, draw_rarity_sheen};
use super::model::{
    collect_stat_entries, display_name, durability_pct, fallback_icon, slot_color, GearSummary,
    StatValue, CANONICAL_SLOTS,
};
use super::tooltip::TooltipCache;

/// Paperdoll tile size (matches in-game proportions while fitting 7 rows cleanly at 720px height).
const SLOT_SIZE: f32 = 72.0;
const COL_GAP: f32 = 8.0;
const ROW_GAP: f32 = 6.0;
const CORE_WIDTH: f32 = 86.0;

/// Total width of the 3-column paperdoll grid (`72 + 8 + 86 + 8 + 72 = 246px`).
pub(super) const PAPERDOLL_GRID_WIDTH: f32 = SLOT_SIZE * 2.0 + CORE_WIDTH + COL_GAP * 2.0;

/// Recommended fixed width for the left Gear pane (grid + card margins).
pub(super) const GEAR_PANE_WIDTH: f32 = PAPERDOLL_GRID_WIDTH + 30.0;

/// Left/right column slot indices for rows 1..=5, matching `reader.rs::slot_name_and_order`.
const MIDDLE_ROWS: [(usize, usize); 5] = [
    (1, 2),   // Neck, Cloak
    (4, 3),   // Gloves, Armor
    (10, 11), // Left Ring, Right Ring
    (8, 9),   // Main Hand, Off Hand
    (5, 6),   // Belt, Legs
];

impl TrackerApp {
    /// Render the complete left Gear pane: 3×7 paperdoll card, any extra slots, and Total Gear Bonuses.
    pub(super) fn render_gear_pane(
        &mut self,
        ui: &mut Ui,
        snap: &GameSnapshot,
        summary: &GearSummary<'_>,
        active_build: BuildArchetype,
        gear_fp: u64,
    ) {
        ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);

        // 1. Paperdoll card
        card(ui, |ui| {
            let avail = ui.available_width();
            let pad_x = ((avail - PAPERDOLL_GRID_WIDTH) * 0.5).max(0.0);

            ui.horizontal(|ui| {
                if pad_x > 0.0 {
                    ui.add_space(pad_x);
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(0.0, ROW_GAP);

                    // Row 0: Head (centered)
                    let center_x = (PAPERDOLL_GRID_WIDTH - SLOT_SIZE) * 0.5;
                    ui.horizontal(|ui| {
                        ui.add_space(center_x);
                        self.render_paperdoll_slot(ui, 0, summary.canonical[0], gear_fp);
                    });

                    // Rows 1..=5: Left column | Center Character Core | Right column
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = COL_GAP;

                        // Left column
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = ROW_GAP;
                            for (left_idx, _) in MIDDLE_ROWS {
                                self.render_paperdoll_slot(
                                    ui,
                                    left_idx,
                                    summary.canonical[left_idx],
                                    gear_fp,
                                );
                            }
                        });

                        // Center Character Core spine
                        let spine_h = SLOT_SIZE * 5.0 + ROW_GAP * 4.0;
                        render_character_core(
                            ui,
                            snap,
                            summary,
                            active_build,
                            Vec2::new(CORE_WIDTH, spine_h),
                        );

                        // Right column
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = ROW_GAP;
                            for (_, right_idx) in MIDDLE_ROWS {
                                self.render_paperdoll_slot(
                                    ui,
                                    right_idx,
                                    summary.canonical[right_idx],
                                    gear_fp,
                                );
                            }
                        });
                    });

                    // Row 6: Boots (centered)
                    ui.horizontal(|ui| {
                        ui.add_space(center_x);
                        self.render_paperdoll_slot(ui, 7, summary.canonical[7], gear_fp);
                    });
                });
            });

            // Subtle interaction hint when a slot filter is active
            if let Some(sel_idx) = self.selected_gear_slot {
                if let Some(def) = CANONICAL_SLOTS.get(sel_idx) {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        label_nowrap(
                            ui,
                            small(format!("Filtering bag by {}", def.name), GOLD),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(small("Clear", TEXT_DIM))
                                        .frame(false),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                self.selected_gear_slot = None;
                            }
                        });
                    });
                }
            }
        });

        // 2. Any non-canonical extra slots (if reported by game)
        if !summary.extras.is_empty() {
            card_titled(ui, "Other Equipped", |_| {}, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                    for extra in &summary.extras {
                        let ctx = ui.ctx().clone();
                        let tex = self.resolve_item_texture(&ctx, extra.item_id);
                        let (stat_hl, dimmed) = match self.hovered_bonus_stat {
                            Some(kind) => match kind.extract(&extra.stats) {
                                Some(val) => (Some((kind.color(), val)), false),
                                None => (None, true),
                            },
                            None => (None, false),
                        };
                        render_equipped_tile(
                            ui,
                            extra,
                            tex,
                            false,
                            None,
                            stat_hl,
                            dimmed,
                            gear_fp,
                            &mut self.tooltip_cache,
                            &mut self.pending,
                        );
                    }
                });
            });
        }

        // 3. Total Gear Bonuses docked under the paperdoll
        let total_entries = collect_stat_entries(&summary.totals);
        let prev_bonus = self.hovered_bonus_stat;
        let mut next_bonus = None;
        if !total_entries.is_empty() {
            card_titled(ui, "Total Gear Bonuses", |_| {}, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                    for entry in &total_entries {
                        if bonus_modifier_pill(ui, *entry, &snap.gear) {
                            next_bonus = Some(entry.kind);
                        }
                    }
                });
            });
        }
        self.hovered_bonus_stat = next_bonus;
        if self.hovered_bonus_stat != prev_bonus {
            ui.ctx().request_repaint();
        }
    }

    fn render_paperdoll_slot(
        &mut self,
        ui: &mut Ui,
        slot_idx: usize,
        item_opt: Option<&GearItem>,
        gear_fp: u64,
    ) {
        let selected = self.selected_gear_slot == Some(slot_idx);
        let hover_hint = self
            .hovered_inv_target
            .filter(|h| h.slot_idx == slot_idx);

        let resp = if let Some(item) = item_opt {
            let ctx = ui.ctx().clone();
            let tex = self.resolve_item_texture(&ctx, item.item_id);
            let (stat_hl, dimmed) = match self.hovered_bonus_stat {
                Some(kind) => match kind.extract(&item.stats) {
                    Some(val) => (Some((kind.color(), val)), false),
                    None => (None, true),
                },
                None => (None, false),
            };
            render_equipped_tile(
                ui,
                item,
                tex,
                selected,
                hover_hint,
                stat_hl,
                dimmed,
                gear_fp,
                &mut self.tooltip_cache,
                &mut self.pending,
            )
        } else {
            render_empty_paperdoll_slot(
                ui,
                slot_idx,
                selected,
                hover_hint,
                self.hovered_bonus_stat.is_some(),
            )
        };

        // Drag an equipped item out (drop on the bag to unequip).
        if let Some(item) = item_opt {
            if resp.drag_started() {
                egui::DragAndDrop::set_payload(
                    ui.ctx(),
                    InvDragPayload::Equipped { equip_idx: slot_idx, item_id: item.item_id },
                );
            }
        }
        // Drop a bag item here to equip it.
        if let Some(p) = active_payload(ui.ctx()) {
            match *p {
                InvDragPayload::Equipped { equip_idx, .. } if equip_idx == slot_idx => {
                    paint_drag_source(ui, resp.rect);
                }
                InvDragPayload::Bag { fits, .. } if resp.contains_pointer() => {
                    paint_drop_target(ui, resp.rect, fits_slot(fits, slot_idx));
                }
                _ => {}
            }
        }
        if let Some(p) = resp.dnd_release_payload::<InvDragPayload>() {
            if let InvDragPayload::Bag { slot_ptr, fits, .. } = *p {
                if fits_slot(fits, slot_idx) {
                    let name = self
                        .inventory_items
                        .iter()
                        .find(|i| i.slot_ptr == slot_ptr)
                        .map(|i| i.base_name.clone())
                        .unwrap_or_default();
                    self.pending.push(UiAction::EquipItem { slot_ptr, equip_idx: slot_idx, name });
                }
            }
        }

        if resp.clicked() {
            if self.selected_gear_slot == Some(slot_idx) {
                self.selected_gear_slot = None;
            } else {
                self.selected_gear_slot = Some(slot_idx);
            }
        }
    }
}

/// Draw an equipped 72×72 paperdoll slot tile (click + drag source).
#[allow(clippy::too_many_arguments)]
fn render_equipped_tile(
    ui: &mut Ui,
    item: &GearItem,
    tex: Option<egui::TextureId>,
    selected: bool,
    hover_hint: Option<HoveredSlotHint>,
    stat_highlight: Option<(Color32, StatValue)>,
    dimmed: bool,
    gear_fp: u64,
    tooltip_cache: &mut TooltipCache,
    actions: &mut Vec<UiAction>,
) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(SLOT_SIZE, SLOT_SIZE), Sense::click_and_drag());

    let sc = slot_color(item.slot_order, &item.slot);
    let (border_col, border_w) = if let Some((hl_col, _)) = stat_highlight {
        (hl_col, 2.2)
    } else {
        slot_border_style(
            selected,
            hover_hint,
            resp.hovered(),
            item.is_artifact,
            tint(sc, 0.42),
        )
    };

    let fallback = if tex.is_none() {
        fallback_icon(item.slot_order, &item.slot, &item.base_name)
    } else {
        ""
    };

    draw_item_sprite_box(ui, rect, tex, fallback, border_col, border_w);
    draw_rarity_sheen(ui, rect, item.is_artifact, !item.enchants.is_empty());

    let p = ui.painter();

    // Soft highlight wash when hovering a matching bonus stat or inventory item
    if let Some((hl_col, _)) = stat_highlight {
        let wash = Color32::from_rgba_unmultiplied(hl_col.r(), hl_col.g(), hl_col.b(), 36);
        p.rect_filled(rect.shrink(1.0), CornerRadius::same(7), wash);
    } else if let Some(hint) = hover_hint {
        let wash = match hint.kind {
            HoverSlotKind::Upgrade => Color32::from_rgba_unmultiplied(0x5F, 0xD3, 0x8D, 36),
            HoverSlotKind::FutureUpgrade => Color32::from_rgba_unmultiplied(0xF0, 0xA8, 0x58, 32),
            HoverSlotKind::Sidegrade => Color32::from_rgba_unmultiplied(0x6C, 0xD6, 0xC4, 30),
            HoverSlotKind::SameSlot => Color32::from_rgba_unmultiplied(0xE8, 0xBE, 0x6A, 24),
        };
        p.rect_filled(rect.shrink(1.0), CornerRadius::same(7), wash);
    } else if dimmed {
        p.rect_filled(
            rect.shrink(1.0),
            CornerRadius::same(7),
            Color32::from_black_alpha(125),
        );
    }

    // Top-right stat contribution badge when hovering a Total Gear Bonuses pill
    if let Some((hl_col, val)) = stat_highlight {
        let txt = val.badge_text();
        let galley = p.layout_no_wrap(txt, FontId::monospace(9.5), hl_col);
        let sz = galley.size() + Vec2::new(6.0, 2.0);
        let badge = Rect::from_min_size(
            Pos2::new(rect.right() - sz.x - 3.0, rect.top() + 3.0),
            sz,
        );
        p.rect_filled(badge, CornerRadius::same(3), Color32::from_black_alpha(220));
        p.rect_stroke(
            badge,
            CornerRadius::same(3),
            Stroke::new(0.8_f32, tint(hl_col, 0.70)),
            StrokeKind::Inside,
        );
        p.galley(badge.center() - galley.size() / 2.0, galley, hl_col);
    }

    // Bottom-left item level tag
    if item.item_level > 0 {
        let txt = item.item_level.to_string();
        let galley = p.layout_no_wrap(txt, FontId::monospace(9.5), TEXT);
        let sz = galley.size() + Vec2::new(5.0, 2.0);
        let bar_offset = if item.max_durability > 0 { 6.0 } else { 3.0 };
        let badge = Rect::from_min_size(
            Pos2::new(rect.left() + 3.0, rect.bottom() - sz.y - bar_offset),
            sz,
        );
        p.rect_filled(badge, CornerRadius::same(3), Color32::from_black_alpha(195));
        p.galley(badge.center() - galley.size() / 2.0, galley, TEXT);
    }

    // Bottom inner edge 3px durability bar
    if item.max_durability > 0 {
        let pct = durability_pct(item);
        let dc = durability_color(pct);
        let track = Rect::from_min_max(
            Pos2::new(rect.left() + 4.0, rect.bottom() - 5.0),
            Pos2::new(rect.right() - 4.0, rect.bottom() - 2.0),
        );
        p.rect_filled(track, CornerRadius::same(1), Color32::from_black_alpha(190));
        let fill_w = (track.width() * (pct / 100.0)).max(2.0);
        let fill = Rect::from_min_size(track.min, Vec2::new(fill_w, track.height()));
        p.rect_filled(fill, CornerRadius::same(1), dc);
    }

    if resp.secondary_clicked() {
        actions.push(UiAction::WebSearch(item.base_name.clone()));
    }

    let out = resp.clone();
    let name = display_name(item);
    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_ui(|ui| {
            tooltip_cache.render_gear(
                ui,
                item,
                name,
                gear_fp,
                Some("Click to filter bag  •  Drag to bag to unequip  •  Right-click for market"),
            );
        });

    out
}

/// Draw an empty 72×72 paperdoll slot placeholder (click + drop target).
fn render_empty_paperdoll_slot(
    ui: &mut Ui,
    slot_idx: usize,
    selected: bool,
    hover_hint: Option<HoveredSlotHint>,
    dimmed: bool,
) -> egui::Response {
    let def = &CANONICAL_SLOTS[slot_idx];
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(SLOT_SIZE, SLOT_SIZE), Sense::click());

    let (border_col, border_w) = slot_border_style(
        selected,
        hover_hint,
        resp.hovered(),
        false,
        Color32::from_rgb(0x22, 0x26, 0x34),
    );

    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(8), Color32::from_rgb(0x11, 0x13, 0x1A));

    if let Some(hint) = hover_hint {
        let wash = match hint.kind {
            HoverSlotKind::Upgrade => Color32::from_rgba_unmultiplied(0x5F, 0xD3, 0x8D, 36),
            HoverSlotKind::FutureUpgrade => Color32::from_rgba_unmultiplied(0xF0, 0xA8, 0x58, 32),
            HoverSlotKind::Sidegrade => Color32::from_rgba_unmultiplied(0x6C, 0xD6, 0xC4, 30),
            HoverSlotKind::SameSlot => Color32::from_rgba_unmultiplied(0xE8, 0xBE, 0x6A, 24),
        };
        p.rect_filled(rect.shrink(1.0), CornerRadius::same(7), wash);
    } else if dimmed {
        p.rect_filled(
            rect.shrink(1.0),
            CornerRadius::same(7),
            Color32::from_black_alpha(100),
        );
    }

    p.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(border_w, border_col),
        StrokeKind::Inside,
    );

    let icon_col = if selected || hover_hint.is_some() {
        border_col
    } else if resp.hovered() {
        TEXT_DIM
    } else {
        Color32::from_rgb(0x46, 0x4D, 0x5E)
    };
    p.text(
        Pos2::new(rect.center().x, rect.center().y - 8.0),
        Align2::CENTER_CENTER,
        def.default_icon,
        FontId::proportional(22.0),
        icon_col,
    );
    p.text(
        Pos2::new(rect.center().x, rect.center().y + 16.0),
        Align2::CENTER_CENTER,
        def.name,
        FontId::proportional(10.0),
        if resp.hovered() || selected {
            TEXT_DIM
        } else {
            TEXT_FAINT
        },
    );

    let out = resp.clone();
    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_ui(|ui| { ui.label(format!(
            "{} (Empty)\nClick to filter inventory for {}",
            def.name, def.name
        )); });
    out
}

fn slot_border_style(
    selected: bool,
    hover_hint: Option<HoveredSlotHint>,
    hovered: bool,
    is_artifact: bool,
    base_col: Color32,
) -> (Color32, f32) {
    if let Some(hint) = hover_hint {
        return match hint.kind {
            HoverSlotKind::Upgrade => (GREEN, 2.4),
            HoverSlotKind::FutureUpgrade => (AMBER, 2.0),
            HoverSlotKind::Sidegrade => (TEAL, 1.9),
            HoverSlotKind::SameSlot => (GOLD, 1.8),
        };
    }
    if selected {
        (GOLD, 2.0)
    } else if hovered {
        (mix(BORDER_HI, GOLD, 0.5), 1.4)
    } else if is_artifact {
        (tint(GOLD, 0.65), 1.2)
    } else {
        (base_col, 1.0)
    }
}

/// Center Character Core spine between the left and right equipment columns.
fn render_character_core(
    ui: &mut Ui,
    snap: &GameSnapshot,
    summary: &GearSummary<'_>,
    active_build: BuildArchetype,
    size: Vec2,
) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();

    // Recessed obsidian pillar with subtle border and delicate gold top/bottom accents
    p.rect_filled(rect, CornerRadius::same(8), Color32::from_rgb(0x11, 0x13, 0x1A));
    p.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, Color32::from_rgb(0x20, 0x24, 0x31)),
        StrokeKind::Inside,
    );
    let accent = tint(GOLD, 0.35);
    p.line_segment(
        [
            Pos2::new(rect.left() + 18.0, rect.top() + 1.0),
            Pos2::new(rect.right() - 18.0, rect.top() + 1.0),
        ],
        Stroke::new(1.5_f32, accent),
    );
    p.line_segment(
        [
            Pos2::new(rect.left() + 18.0, rect.bottom() - 1.0),
            Pos2::new(rect.right() - 18.0, rect.bottom() - 1.0),
        ],
        Stroke::new(1.5_f32, accent),
    );

    // Vertically centered vitals inside the spine
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(Vec2::new(6.0, 10.0)))
            .layout(egui::Layout::top_down(egui::Align::Center)),
    );
    child.spacing_mut().item_spacing.y = 8.0;

    // Character Level
    child.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        label_nowrap(ui, RichText::new("LEVEL").size(9.0).color(TEXT_FAINT));
        label_nowrap(
            ui,
            RichText::new(format!("{}", snap.level))
                .size(18.0)
                .strong()
                .color(GOLD),
        );
    });

    core_divider(&mut child);

    // Average equipped item level
    let (ilvl_sum, ilvl_cnt) = snap
        .gear
        .iter()
        .filter(|g| g.item_level > 0)
        .fold((0i32, 0i32), |(s, c), g| (s + g.item_level, c + 1));
    if ilvl_cnt > 0 {
        let avg_ilvl = (ilvl_sum as f32 / ilvl_cnt as f32).round() as i32;
        let gap = snap.level - avg_ilvl;
        let ilvl_col = if gap <= 15 {
            GREEN
        } else if gap <= 35 {
            AMBER
        } else {
            RED
        };
        core_stat(&mut child, "AVG ILVL", &avg_ilvl.to_string(), ilvl_col);
    } else {
        core_stat(&mut child, "AVG ILVL", "—", TEXT_FAINT);
    }

    // Max HP
    if snap.stats.hp_total > 0 {
        let hp_str = fmt_compact_i32(snap.stats.hp_total);
        let resp = child
            .vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                label_nowrap(ui, RichText::new("HP").size(9.0).color(TEXT_FAINT));
                label_nowrap(
                    ui,
                    mono(hp_str, Color32::from_rgb(0xE0, 0x6C, 0x75))
                        .size(13.0)
                        .strong(),
                );
            })
            .response;
        resp.on_hover_ui(|ui| { ui.label(format!("Max HP: {}", snap.stats.hp_total)); });
    } else {
        core_stat(&mut child, "HP", "—", TEXT_FAINT);
    }

    // Dynamic build-specific combat stats (adapts to DEX / STR / Mage / Tank / Hybrid)
    let table_stat = |name: &str| -> i32 {
        snap.stats
            .table
            .iter()
            .find(|e| e.name == name)
            .map(|e| e.row.computed_total())
            .unwrap_or(0)
    };
    let min_dam = table_stat("MIN.DAM");
    let max_dam = table_stat("MAX.DAM");
    let min_mag = table_stat("MIN.MAG.DAM");
    let max_mag = table_stat("MAX.MAG.DAM");
    let chth = table_stat("CHTH");
    let ac = table_stat("AC");
    let abs = table_stat("ABS");
    let chtc = table_stat("CHTC");
    let mp_regen = table_stat("MP REGEN");

    match active_build {
        BuildArchetype::DexMelee => {
            core_range_stat(&mut child, "DAMAGE", min_dam, max_dam, AMBER, "Attack Damage");
            let dex = snap.stats.dex.computed_total();
            core_stat_tip(
                &mut child,
                "DEX",
                &fmt_compact_i32(dex),
                GREEN,
                &format!("Dexterity: {dex}"),
            );
            core_pair_stat(
                &mut child,
                "HIT / AC",
                chth,
                ac,
                TEAL,
                &format!("Chance to Hit: {chth}  ·  AC: {ac}  ·  ABS: {abs}"),
            );
        }
        BuildArchetype::StrMelee => {
            core_range_stat(&mut child, "DAMAGE", min_dam, max_dam, AMBER, "Attack Damage");
            let str_v = snap.stats.str_stat.computed_total();
            core_stat_tip(
                &mut child,
                "STR",
                &fmt_compact_i32(str_v),
                Color32::from_rgb(0xE0, 0x6C, 0x75),
                &format!("Strength: {str_v}"),
            );
            core_pair_stat(
                &mut child,
                "HIT / ABS",
                chth,
                abs,
                TEAL,
                &format!("Chance to Hit: {chth}  ·  ABS: {abs}  ·  AC: {ac}"),
            );
        }
        BuildArchetype::Mage => {
            if snap.stats.mp_total > 0 {
                core_stat_tip(
                    &mut child,
                    "MANA",
                    &fmt_compact_i32(snap.stats.mp_total),
                    BLUE,
                    &format!("Max Mana: {}  ·  MP Regen: +{mp_regen}", snap.stats.mp_total),
                );
            } else {
                core_stat(&mut child, "MANA", "—", TEXT_FAINT);
            }
            core_range_stat(
                &mut child,
                "MAG DAM",
                min_mag,
                max_mag,
                Color32::from_rgb(0xC6, 0x78, 0xDD),
                "Magic Damage",
            );
            let int_v = snap.stats.int_stat.computed_total();
            core_pair_stat(
                &mut child,
                "INT / CHTC",
                int_v,
                chtc,
                BLUE,
                &format!("Intelligence: {int_v}  ·  Chance to Cast: {chtc}"),
            );
        }
        BuildArchetype::Tank => {
            core_stat_tip(
                &mut child,
                "AC",
                &fmt_compact_i32(ac),
                BLUE,
                &format!("Armor Class: {ac}"),
            );
            core_stat_tip(
                &mut child,
                "ABS",
                &fmt_compact_i32(abs),
                TEAL,
                &format!("Absorption: {abs}"),
            );
            let con = snap.stats.con.computed_total();
            core_stat_tip(
                &mut child,
                "CON",
                &fmt_compact_i32(con),
                AMBER,
                &format!("Constitution: {con}"),
            );
        }
        BuildArchetype::Hybrid => {
            if snap.stats.mp_total > 0 {
                core_stat_tip(
                    &mut child,
                    "MANA",
                    &fmt_compact_i32(snap.stats.mp_total),
                    BLUE,
                    &format!("Max Mana: {}  ·  MP Regen: +{mp_regen}", snap.stats.mp_total),
                );
            } else {
                core_stat(&mut child, "MANA", "—", TEXT_FAINT);
            }
            if max_mag > max_dam {
                core_range_stat(
                    &mut child,
                    "MAG DAM",
                    min_mag,
                    max_mag,
                    Color32::from_rgb(0xC6, 0x78, 0xDD),
                    "Magic Damage",
                );
            } else {
                core_range_stat(&mut child, "DAMAGE", min_dam, max_dam, AMBER, "Attack Damage");
            }
            core_pair_stat(
                &mut child,
                "HIT / AC",
                chth,
                ac,
                TEAL,
                &format!("Chance to Hit: {chth}  ·  AC: {ac}  ·  ABS: {abs}"),
            );
        }
    }

    // Lowest durability
    let (dur_val, dur_col, dur_tip) = match summary.lowest_durability {
        Some((slot, pct)) => (
            format!("{pct:.0}%"),
            durability_color(pct),
            Some(format!("Lowest durability: {slot} ({pct:.0}%)")),
        ),
        None => ("—".to_string(), TEXT_FAINT, None),
    };
    let resp = child
        .vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            label_nowrap(ui, RichText::new("LOW DUR").size(9.5).color(TEXT_FAINT));
            label_nowrap(ui, mono(dur_val, dur_col).size(13.5).strong());
        })
        .response;
    if let Some(tip) = dur_tip {
        resp.on_hover_text(tip);
    }
}

fn core_divider(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(36.0, 1.0), Sense::hover());
    ui.painter()
        .rect_filled(r, 0, Color32::from_rgb(0x24, 0x29, 0x38));
}

fn core_stat(ui: &mut Ui, caption: &str, value: &str, color: Color32) {
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        label_nowrap(ui, RichText::new(caption).size(9.0).color(TEXT_FAINT));
        label_nowrap(ui, mono(value, color).size(13.0).strong());
    });
}

fn core_stat_tip(ui: &mut Ui, caption: &str, value: &str, color: Color32, tip: &str) {
    let resp = ui
        .vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            label_nowrap(ui, RichText::new(caption).size(9.0).color(TEXT_FAINT));
            label_nowrap(ui, mono(value, color).size(13.0).strong());
        })
        .response;
    resp.on_hover_text(tip);
}

fn core_range_stat(
    ui: &mut Ui,
    caption: &str,
    min_v: i32,
    max_v: i32,
    color: Color32,
    label: &str,
) {
    if max_v > 0 {
        let txt = format!("{}-{}", fmt_compact_i32(min_v), fmt_compact_i32(max_v));
        let resp = ui
            .vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                label_nowrap(ui, RichText::new(caption).size(9.0).color(TEXT_FAINT));
                label_nowrap(ui, mono(txt, color).size(11.0).strong());
            })
            .response;
        resp.on_hover_ui(|ui| { ui.label(format!("{label}: {min_v}–{max_v}")); });
    } else {
        core_stat(ui, caption, "—", TEXT_FAINT);
    }
}

fn core_pair_stat(ui: &mut Ui, caption: &str, a: i32, b: i32, color: Color32, tip: &str) {
    if a > 0 || b > 0 {
        let txt = format!("{}/{}", fmt_compact_i32(a), fmt_compact_i32(b));
        let resp = ui
            .vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                label_nowrap(ui, RichText::new(caption).size(9.0).color(TEXT_FAINT));
                label_nowrap(ui, mono(txt, color).size(11.5).strong());
            })
            .response;
        resp.on_hover_text(tip);
    } else {
        core_stat(ui, caption, "—", TEXT_FAINT);
    }
}

fn fmt_compact_i32(v: i32) -> String {
    if v >= 100_000 {
        format!("{}k", (v as f32 / 1_000.0).round() as i32)
    } else if v >= 1_000 {
        let k = v as f32 / 1_000.0;
        if (k * 10.0).round() as i32 % 10 == 0 {
            format!("{}k", k.round() as i32)
        } else {
            format!("{k:.1}k")
        }
    } else {
        v.to_string()
    }
}
