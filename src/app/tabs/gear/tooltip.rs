//! DarkSwords-style rich item inspection tooltip shared by Equipped Gear and Inventory,
//! with optional vs-Equipped upgrade comparison section.
//!
//! Optimized for zero-lag hover tracking:
//! - `TooltipCache` caches the fully formatted `PreparedTooltip` keyed by
//!   `(source, unique_id, item_id, inv_gen, gear_fp, price_rev)` so repeated hover frames
//!   do zero parsing, zero `stat_deltas`, and zero `String`/`Vec` allocations.
//! - `draw_kv_row` paints left/right key-value rows in a single pass with `painter.galley`,
//!   eliminating 20–35 nested `ui.horizontal` + `right_to_left` child `Ui`s per frame.
//! - Imbue 5-star ratings render as a single 2-section `LayoutJob` instead of 5 separate widgets.

use eframe::egui::text::LayoutJob;
use eframe::egui::{Color32, FontId, Pos2, RichText, Sense, TextFormat, Ui, Vec2};

use crate::prices::ItemMarketInfo;
use crate::reader::{GearItem, GearStats, InventoryItem};
use crate::ui::icons;
use crate::ui::theme::*;
use crate::ui::widgets::*;

use super::build::{format_delta, weighted_stat_deltas, StatWeights, UpgradeStatus, UpgradeVerdict};
use super::model::{collect_stat_entries, display_name_str, durability_pct, parse_imbues};
use super::prefs::GearRecPrefs;

const TOOLTIP_WIDTH: f32 = 264.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TooltipSource {
    Gear,
    Inventory,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TooltipCacheKey {
    pub source: TooltipSource,
    pub unique_id: i32,
    pub item_id: i32,
    pub inv_gen: u64,
    pub gear_fp: u64,
    pub price_rev: u64,
    pub prefs_fp: u64,
}

pub(super) struct TooltipItem<'a> {
    pub display_name: &'a str,
    pub slot_label: &'a str,
    pub enchants: &'a str,
    pub is_artifact: bool,
    pub item_level: i32,
    pub durability: i32,
    pub max_durability: i32,
    pub dur_pct: f32,
    pub weight: i32,
    pub qty: usize,
    pub stats: &'a GearStats,
}

impl<'a> TooltipItem<'a> {
    pub fn from_gear(item: &'a GearItem, display_name: &'a str, dur_pct: f32) -> Self {
        Self {
            display_name,
            slot_label: &item.slot,
            enchants: &item.enchants,
            is_artifact: item.is_artifact,
            item_level: item.item_level,
            durability: item.durability,
            max_durability: item.max_durability,
            dur_pct,
            weight: item.weight,
            qty: 1,
            stats: &item.stats,
        }
    }

    pub fn from_inventory(item: &'a InventoryItem, slot_label: &'a str) -> Self {
        let dur_pct = if item.max_durability > 0 {
            (item.durability as f32 / item.max_durability as f32 * 100.0).clamp(0.0, 100.0)
        } else {
            100.0
        };
        Self {
            display_name: display_name_str(&item.base_name, item.item_level),
            slot_label,
            enchants: &item.enchants,
            is_artifact: item.is_artifact,
            item_level: item.item_level,
            durability: item.durability,
            max_durability: item.max_durability,
            dur_pct,
            weight: item.weight,
            qty: item.qty,
            stats: &item.stats,
        }
    }
}

pub(super) enum TooltipMarket<'a> {
    Hidden,
    Data(&'a ItemMarketInfo),
    NoData,
}

impl<'a> TooltipMarket<'a> {
    pub fn from_option(opt: Option<&'a ItemMarketInfo>) -> Self {
        match opt {
            Some(m) => Self::Data(m),
            None => Self::NoData,
        }
    }
}

#[derive(Default)]
pub(super) struct PreparedImbue {
    name: String,
    stars: usize,
    tier: String,
}

#[derive(Default)]
pub(super) struct PreparedComparison {
    header_text: String,
    header_size: f32,
    header_strong: bool,
    header_color: Color32,
    best_badge: Option<String>,
    warning_line: Option<String>,
    sub_line: String,
    sub_color: Color32,
    deltas: Vec<(String, Color32)>,
}

#[derive(Default)]
pub(super) enum PreparedMarket {
    #[default]
    Hidden,
    NoData,
    Data {
        buy_price: Option<String>,
        stack_label: Option<String>,
        stack_price: Option<String>,
        best_buyer_line: Option<String>,
        sell_price: Option<String>,
        lowest_shop_line: Option<String>,
    },
}

#[derive(Default)]
pub(super) struct PreparedTooltip {
    title: String,
    title_color: Color32,
    subtitle: String,
    slot_label: String,
    imbues: Vec<PreparedImbue>,
    stat_rows: Vec<(&'static str, String, Color32, bool)>,
    comparison: Option<PreparedComparison>,
    market: PreparedMarket,
    footer_weight: Option<String>,
    footer_dur: Option<(String, Color32)>,
    footer_hint: Option<&'static str>,
}

impl PreparedTooltip {
    fn rebuild(
        &mut self,
        item: &TooltipItem<'_>,
        verdict: Option<&UpgradeVerdict<'_>>,
        weights: Option<&StatWeights>,
        prefs: Option<&GearRecPrefs>,
        profile_label: Option<&str>,
        market: TooltipMarket<'_>,
        footer_hint: Option<&'static str>,
    ) {
        self.title.clear();
        if item.qty > 1 {
            use std::fmt::Write;
            let _ = write!(&mut self.title, "{}  ×{}", item.display_name, item.qty);
        } else {
            self.title.push_str(item.display_name);
        }
        self.title_color = if item.is_artifact { GREEN } else { TEXT };

        self.subtitle.clear();
        if item.item_level > 0 {
            use std::fmt::Write;
            let _ = write!(&mut self.subtitle, "[{}]", item.item_level);
        }
        if !item.enchants.is_empty() {
            if !self.subtitle.is_empty() {
                self.subtitle.push(' ');
            }
            self.subtitle.push_str(item.enchants);
        }
        if item.is_artifact {
            if !self.subtitle.is_empty() {
                self.subtitle.push(' ');
            }
            self.subtitle.push_str("[*]");
        }

        self.slot_label.clear();
        self.slot_label.push_str(item.slot_label);

        self.imbues.clear();
        for (name, tier) in parse_imbues(item.enchants) {
            let tier_num: i32 = tier.trim_start_matches('+').parse().unwrap_or(0);
            let stars = ((tier_num + 15) / 16).clamp(1, 5) as usize;
            self.imbues.push(PreparedImbue {
                name: name.to_string(),
                stars,
                tier: tier.to_string(),
            });
        }

        self.stat_rows.clear();
        for entry in collect_stat_entries(item.stats) {
            self.stat_rows.push((
                entry.kind.tooltip_label(),
                entry.value_text(),
                entry.kind.color(),
                true,
            ));
        }
        if item.item_level > 0 {
            self.stat_rows
                .push(("Min level:", item.item_level.to_string(), AMBER, false));
        }

        self.comparison = verdict.map(|v| {
            let pct_str = if v.pct_delta >= 0.0 {
                format!("+{:.1}%", v.pct_delta)
            } else {
                format!("{:.1}%", v.pct_delta)
            };
            let (header_text, header_size, header_strong, header_color) = match &v.status {
                UpgradeStatus::Upgrade => (
                    format!(
                        "{} Upgrade for {} ({pct_str} • {:+.1})",
                        icons::ARROW_FAT_UP,
                        v.target_slot_name,
                        v.score_delta
                    ),
                    12.5,
                    true,
                    GREEN,
                ),
                UpgradeStatus::FutureUpgrade { req_level } => (
                    format!(
                        "{} Future upgrade for {} (Lv.{req_level}, {pct_str})",
                        icons::ARROW_UP,
                        v.target_slot_name,
                    ),
                    12.0,
                    true,
                    AMBER,
                ),
                UpgradeStatus::Sidegrade => (
                    format!(
                        "≈ Sidegrade for {} ({pct_str} • {:+.1})",
                        v.target_slot_name, v.score_delta
                    ),
                    12.0,
                    true,
                    TEAL,
                ),
                UpgradeStatus::Incompatible { reason } => (
                    format!("Skipped: {reason}"),
                    11.5,
                    false,
                    TEXT_DIM,
                ),
                UpgradeStatus::NotUpgrade => (
                    format!(
                        "vs. equipped {} ({pct_str} • {:+.1})",
                        v.target_slot_name, v.score_delta
                    ),
                    12.0,
                    false,
                    TEXT_DIM,
                ),
            };

            let best_badge = if v.is_best_in_bag {
                Some(format!("{} #1 Best in bag for {}", icons::STAR, v.target_slot_name))
            } else {
                None
            };
            let warning_line = v.warning.as_ref().map(|w| format!("{} {w}", icons::WARNING));

            let (sub_line, sub_color, deltas) = if let Some(eq) = v.equipped {
                let eq_name = display_name_str(&eq.base_name, eq.item_level);
                let deltas = if let (Some(w), Some(p)) = (weights, prefs) {
                    weighted_stat_deltas(item.stats, &eq.stats, w, p)
                        .into_iter()
                        .take(8)
                        .map(|wd| {
                            if wd.ignored {
                                (format!("{} (off)", format_delta(wd.kind, wd.delta)), TEXT_FAINT)
                            } else {
                                let col = if wd.delta > 0 { GREEN } else { RED };
                                (format_delta(wd.kind, wd.delta), col)
                            }
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                let prof = profile_label.unwrap_or("");
                let sub = if prof.is_empty() {
                    format!("vs. {eq_name}")
                } else {
                    format!("{prof}  •  vs. {eq_name}")
                };
                (sub, TEXT_FAINT, deltas)
            } else {
                (
                    format!("{} slot is currently empty", v.target_slot_name),
                    GREEN,
                    Vec::new(),
                )
            };

            PreparedComparison {
                header_text,
                header_size,
                header_strong,
                header_color,
                best_badge,
                warning_line,
                sub_line,
                sub_color,
                deltas,
            }
        });

        self.market = match market {
            TooltipMarket::Hidden => PreparedMarket::Hidden,
            TooltipMarket::NoData => PreparedMarket::NoData,
            TooltipMarket::Data(m) => {
                let (buy_price, stack_label, stack_price, best_buyer_line) =
                    if let Some(ref b) = m.best_buy {
                        let (sl, sp) = if item.qty > 1 {
                            let stack_val = b.price.saturating_mul(item.qty as u64);
                            (Some(format!("Stack (×{}):", item.qty)), Some(gold(stack_val)))
                        } else {
                            (None, None)
                        };
                        let loc = if b.location_id > 0 {
                            format!(" (#{})", b.location_id)
                        } else {
                            String::new()
                        };
                        let extra = if m.buy_shops > 1 {
                            format!("  •  {} buyers", m.buy_shops)
                        } else {
                            String::new()
                        };
                        (
                            Some(gold(b.price)),
                            sl,
                            sp,
                            Some(format!("Best buyer: {}{}{}", b.shop_name, loc, extra)),
                        )
                    } else {
                        (None, None, None, None)
                    };

                let (sell_price, lowest_shop_line) = if let Some(ref s) = m.lowest_sell {
                    let loc = if s.location_id > 0 {
                        format!(" (#{})", s.location_id)
                    } else {
                        String::new()
                    };
                    let extra = if m.sell_shops > 1 {
                        format!("  •  {} shops", m.sell_shops)
                    } else {
                        String::new()
                    };
                    (
                        Some(gold(s.price)),
                        Some(format!("Lowest shop: {}{}{}", s.shop_name, loc, extra)),
                    )
                } else {
                    (None, None)
                };

                PreparedMarket::Data {
                    buy_price,
                    stack_label,
                    stack_price,
                    best_buyer_line,
                    sell_price,
                    lowest_shop_line,
                }
            }
        };

        self.footer_weight = if item.weight > 0 {
            Some(format!("Weight: {}", item.weight))
        } else {
            None
        };
        self.footer_dur = if item.max_durability > 0 {
            Some((
                format!(
                    "Durability: {}/{}",
                    format_num(item.durability.max(0) as u64),
                    format_num(item.max_durability.max(0) as u64)
                ),
                durability_color(item.dur_pct),
            ))
        } else {
            None
        };
        self.footer_hint = footer_hint;
    }
}

/// Single-entry hover cache: while the cursor remains on the same item and data
/// generations haven't changed, `get_or_build` is an O(1) hit with zero allocations.
#[derive(Default)]
pub(crate) struct TooltipCache {
    key: Option<TooltipCacheKey>,
    prepared: PreparedTooltip,
}

impl TooltipCache {
    pub(super) fn get_or_build<'a>(
        &'a mut self,
        key: TooltipCacheKey,
        build: impl FnOnce(&mut PreparedTooltip),
    ) -> &'a PreparedTooltip {
        if self.key != Some(key) {
            build(&mut self.prepared);
            self.key = Some(key);
        }
        &self.prepared
    }

    pub(super) fn render_gear(
        &mut self,
        ui: &mut Ui,
        item: &GearItem,
        display_name: &str,
        gear_fp: u64,
        footer_hint: Option<&'static str>,
    ) {
        let key = TooltipCacheKey {
            source: TooltipSource::Gear,
            unique_id: item.unique_id,
            item_id: item.item_id,
            inv_gen: 0,
            gear_fp,
            price_rev: 0,
            prefs_fp: 0,
        };
        let prepared = self.get_or_build(key, |prep| {
            let dur_pct = durability_pct(item);
            let view = TooltipItem::from_gear(item, display_name, dur_pct);
            prep.rebuild(&view, None, None, None, None, TooltipMarket::Hidden, footer_hint);
        });
        render_prepared_tooltip(ui, prepared);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_inventory(
        &mut self,
        ui: &mut Ui,
        item: &InventoryItem,
        slot_label: &str,
        verdict: Option<&UpgradeVerdict<'_>>,
        weights: &StatWeights,
        prefs: &GearRecPrefs,
        profile_label: &str,
        market: Option<&ItemMarketInfo>,
        inv_gen: u64,
        gear_fp: u64,
        price_rev: u64,
        prefs_fp: u64,
    ) {
        let key = TooltipCacheKey {
            source: TooltipSource::Inventory,
            unique_id: item.unique_id,
            item_id: item.item_id,
            inv_gen,
            gear_fp,
            price_rev,
            prefs_fp,
        };
        let prepared = self.get_or_build(key, |prep| {
            let view = TooltipItem::from_inventory(item, slot_label);
            prep.rebuild(
                &view,
                verdict,
                Some(weights),
                Some(prefs),
                Some(profile_label),
                TooltipMarket::from_option(market),
                None,
            );
        });
        render_prepared_tooltip(ui, prepared);
    }
}

/// Fast single-pass key-value row using direct `painter.galley` placement
/// (no nested `ui.horizontal` or `right_to_left` child `Ui`).
fn draw_kv_row(
    ui: &mut Ui,
    left_text: &str,
    left_color: Color32,
    right_text: &str,
    right_color: Color32,
    right_size: f32,
) {
    let row_w = ui.available_width().max(TOOLTIP_WIDTH);
    let left_font = FontId::proportional(11.5);
    let right_font = FontId::monospace(right_size);

    let (left_galley, right_galley) = {
        let p = ui.painter();
        let lg = p.layout_no_wrap(left_text.to_owned(), left_font, left_color);
        let rg = p.layout_no_wrap(right_text.to_owned(), right_font, right_color);
        (lg, rg)
    };

    let h = left_galley.size().y.max(right_galley.size().y).max(15.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(row_w, h), Sense::hover());
    let p = ui.painter();

    let ly = rect.center().y - left_galley.size().y * 0.5;
    let ry = rect.center().y - right_galley.size().y * 0.5;
    p.galley(Pos2::new(rect.left(), ly), left_galley, left_color);
    p.galley(
        Pos2::new((rect.right() - right_galley.size().x).max(rect.left()), ry),
        right_galley,
        right_color,
    );
}

/// Fast single-pass imbue row: name (left), 5-star single `LayoutJob` (middle), tier (right).
fn draw_imbue_row(ui: &mut Ui, imbue: &PreparedImbue) {
    let row_w = ui.available_width().max(TOOLTIP_WIDTH);
    let name_font = FontId::proportional(11.5);
    let tier_font = FontId::monospace(11.5);

    let mut star_job = LayoutJob::default();
    let filled = icons::STAR.repeat(imbue.stars);
    let empty = icons::STAR.repeat(5usize.saturating_sub(imbue.stars));
    if !filled.is_empty() {
        star_job.append(
            &filled,
            0.0,
            TextFormat {
                font_id: FontId::proportional(11.0),
                color: GOLD,
                ..Default::default()
            },
        );
    }
    if !empty.is_empty() {
        star_job.append(
            &empty,
            0.0,
            TextFormat {
                font_id: FontId::proportional(11.0),
                color: TEXT_FAINT,
                ..Default::default()
            },
        );
    }

    let (name_g, stars_g, tier_g) = {
        let p = ui.painter();
        (
            p.layout_no_wrap(imbue.name.clone(), name_font, TEXT),
            p.layout_job(star_job),
            p.layout_no_wrap(imbue.tier.clone(), tier_font, GOLD),
        )
    };

    let h = name_g
        .size()
        .y
        .max(stars_g.size().y)
        .max(tier_g.size().y)
        .max(15.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(row_w, h), Sense::hover());
    let p = ui.painter();

    let ny = rect.center().y - name_g.size().y * 0.5;
    let sy = rect.center().y - stars_g.size().y * 0.5;
    let ty = rect.center().y - tier_g.size().y * 0.5;

    let stars_x = rect.left() + name_g.size().x + 6.0;
    p.galley(Pos2::new(rect.left(), ny), name_g, TEXT);
    p.galley(Pos2::new(stars_x, sy), stars_g, GOLD);
    p.galley(
        Pos2::new((rect.right() - tier_g.size().x).max(rect.left()), ty),
        tier_g,
        GOLD,
    );
}

pub(super) fn render_prepared_tooltip(ui: &mut Ui, prep: &PreparedTooltip) {
    ui.set_min_width(TOOLTIP_WIDTH);
    ui.set_max_width(300.0);

    // Centered header (matching in-game tooltip)
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(
            RichText::new(&prep.title)
                .size(15.0)
                .strong()
                .color(prep.title_color),
        );
        if !prep.subtitle.is_empty() {
            ui.label(small(&prep.subtitle, TEXT_DIM));
        }
        if !prep.slot_label.is_empty() {
            ui.label(small(&prep.slot_label, TEXT_FAINT));
        }
    });

    // Imbues section
    if !prep.imbues.is_empty() {
        ui.separator();
        ui.spacing_mut().item_spacing.y = 3.0;
        for imbue in &prep.imbues {
            draw_imbue_row(ui, imbue);
        }
    }

    // Stat rows (left key, right value)
    if !prep.stat_rows.is_empty() {
        ui.separator();
        ui.spacing_mut().item_spacing.y = 2.0;
        for (lbl, val, col, _strong) in &prep.stat_rows {
            draw_kv_row(ui, lbl, TEXT_DIM, val, *col, 12.0);
        }
    }

    // Build comparison section (for equippable inventory items)
    if let Some(ref cmp) = prep.comparison {
        ui.separator();
        ui.spacing_mut().item_spacing.y = 3.0;
        let mut hdr = RichText::new(&cmp.header_text)
            .size(cmp.header_size)
            .color(cmp.header_color);
        if cmp.header_strong {
            hdr = hdr.strong();
        }
        label_nowrap(ui, hdr);
        if let Some(ref best) = cmp.best_badge {
            label_nowrap(ui, RichText::new(best).size(11.0).strong().color(GOLD));
        }
        if let Some(ref warn) = cmp.warning_line {
            label_nowrap(ui, small(warn, AMBER));
        }
        ui.label(small(&cmp.sub_line, cmp.sub_color));
        for (delta_txt, col) in &cmp.deltas {
            label_nowrap(ui, mono(delta_txt, *col).size(11.0));
        }
    }

    // Market Value section (for inventory items)
    match &prep.market {
        PreparedMarket::Hidden => {}
        PreparedMarket::NoData => {
            ui.separator();
            label_nowrap(
                ui,
                small("No market data  •  Click to search web", TEXT_FAINT),
            );
        }
        PreparedMarket::Data {
            buy_price,
            stack_label,
            stack_price,
            best_buyer_line,
            sell_price,
            lowest_shop_line,
        } => {
            ui.separator();
            ui.spacing_mut().item_spacing.y = 2.0;
            if let Some(ref bp) = buy_price {
                draw_kv_row(ui, "Buyers pay:", TEXT_DIM, bp, BUY, 12.0);
            }
            if let (Some(ref sl), Some(ref sp)) = (stack_label, stack_price) {
                draw_kv_row(ui, sl, TEXT_DIM, sp, GOLD, 12.0);
            }
            if let Some(ref line) = best_buyer_line {
                ui.label(small(line, TEXT_FAINT));
            }
            if let Some(ref sp) = sell_price {
                draw_kv_row(ui, "Selling for:", TEXT_DIM, sp, SELL, 12.0);
            }
            if let Some(ref line) = lowest_shop_line {
                ui.label(small(line, TEXT_FAINT));
            }
        }
    }

    // Footer: Weight (left) & Durability (right)
    if prep.footer_weight.is_some() || prep.footer_dur.is_some() {
        ui.separator();
        let left = prep.footer_weight.as_deref().unwrap_or("");
        let (right, rcol) = match &prep.footer_dur {
            Some((txt, col)) => (txt.as_str(), *col),
            None => ("", TEXT_DIM),
        };
        draw_kv_row(ui, left, TEXT_DIM, right, rcol, 11.0);
    }

    if let Some(hint) = prep.footer_hint {
        ui.add_space(4.0);
        label_nowrap(ui, small(hint, TEXT_FAINT));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tooltip_cache_hits_and_invalidates() {
        let mut cache = TooltipCache::default();
        let k1 = TooltipCacheKey {
            source: TooltipSource::Inventory,
            unique_id: 100,
            item_id: 50,
            inv_gen: 1,
            gear_fp: 999,
            price_rev: 2,
            prefs_fp: 42,
        };
        let mut builds = 0usize;
        let _ = cache.get_or_build(k1, |p| {
            builds += 1;
            p.title = "Sword".into();
        });
        assert_eq!(builds, 1);

        // Same key -> cache hit
        let prep = cache.get_or_build(k1, |_| {
            builds += 1;
        });
        assert_eq!(builds, 1);
        assert_eq!(prep.title, "Sword");

        // Price revision changed -> invalidates
        let mut k2 = k1;
        k2.price_rev = 3;
        let _ = cache.get_or_build(k2, |p| {
            builds += 1;
            p.title = "Sword v2".into();
        });
        assert_eq!(builds, 2);
    }
}
