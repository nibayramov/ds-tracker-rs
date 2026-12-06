//! DarkSwords-style rich item inspection tooltip shared by Equipped Gear and Inventory,
//! with optional vs-Equipped upgrade comparison section.

use eframe::egui::{Align, Layout, RichText, Ui};

use crate::prices::ItemMarketInfo;
use crate::reader::{GearItem, GearStats, InventoryItem};
use crate::ui::icons;
use crate::ui::theme::*;
use crate::ui::widgets::*;

use super::build::{format_delta, stat_deltas, UpgradeStatus, UpgradeVerdict};
use super::model::{collect_stat_entries, display_name_str, durability_pct, parse_imbues};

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

pub(super) fn render_item_tooltip(
    ui: &mut Ui,
    item: &TooltipItem<'_>,
    verdict: Option<&UpgradeVerdict<'_>>,
    market: TooltipMarket<'_>,
) {
    ui.set_min_width(240.0);
    ui.set_max_width(300.0);

    // Centered header (matching in-game tooltip)
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let title = if item.qty > 1 {
            format!("{}  ×{}", item.display_name, item.qty)
        } else {
            item.display_name.to_string()
        };
        ui.label(
            RichText::new(title)
                .size(15.0)
                .strong()
                .color(if item.is_artifact { GREEN } else { TEXT }),
        );
        let mut sub = String::new();
        if item.item_level > 0 {
            sub.push_str(&format!("[{}]", item.item_level));
        }
        if !item.enchants.is_empty() {
            if !sub.is_empty() {
                sub.push(' ');
            }
            sub.push_str(item.enchants);
        }
        if item.is_artifact {
            if !sub.is_empty() {
                sub.push(' ');
            }
            sub.push_str("[*]");
        }
        if !sub.is_empty() {
            ui.label(small(sub, TEXT_DIM));
        }
        if !item.slot_label.is_empty() {
            ui.label(small(item.slot_label, TEXT_FAINT));
        }
    });

    // Imbues section with 5-star visual rating + tier value
    let imbues = parse_imbues(item.enchants);
    if !imbues.is_empty() {
        ui.separator();
        ui.spacing_mut().item_spacing.y = 3.0;
        for (name, tier) in &imbues {
            let tier_num: i32 = tier.trim_start_matches('+').parse().unwrap_or(0);
            let stars = ((tier_num + 15) / 16).clamp(1, 5) as usize;
            ui.horizontal(|ui| {
                label_nowrap(ui, small(*name, TEXT));
                ui.add_space(6.0);
                for s in 0..5 {
                    let col = if s < stars { GOLD } else { TEXT_FAINT };
                    label_nowrap(ui, RichText::new(icons::STAR).size(11.0).color(col));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    label_nowrap(ui, mono(*tier, GOLD).size(11.5));
                });
            });
        }
    }

    // Stat rows (left key, right value)
    let entries = collect_stat_entries(item.stats);
    if !entries.is_empty() || item.item_level > 0 {
        ui.separator();
        ui.spacing_mut().item_spacing.y = 2.0;
        for entry in &entries {
            let col = entry.kind.color();
            ui.horizontal(|ui| {
                label_nowrap(ui, small(entry.kind.tooltip_label(), TEXT_DIM));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    label_nowrap(ui, mono(entry.value_text(), col).size(12.0).strong());
                });
            });
        }
        if item.item_level > 0 {
            ui.horizontal(|ui| {
                label_nowrap(ui, small("Min level:", TEXT_DIM));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    label_nowrap(ui, mono(item.item_level.to_string(), AMBER).size(12.0));
                });
            });
        }
    }

    // Build comparison section (for equippable inventory items)
    if let Some(v) = verdict {
        ui.separator();
        ui.spacing_mut().item_spacing.y = 3.0;
        match v.status {
            UpgradeStatus::Upgrade => {
                label_nowrap(
                    ui,
                    RichText::new(format!(
                        "{} Upgrade for {} (+{:.1})",
                        icons::ARROW_FAT_UP,
                        v.target_slot_name,
                        v.score_delta
                    ))
                    .size(12.5)
                    .strong()
                    .color(GREEN),
                );
            }
            UpgradeStatus::FutureUpgrade { req_level } => {
                label_nowrap(
                    ui,
                    RichText::new(format!(
                        "{} Future upgrade for {} (Req Lv.{req_level}, +{:.1})",
                        icons::ARROW_UP,
                        v.target_slot_name,
                        v.score_delta
                    ))
                    .size(12.0)
                    .strong()
                    .color(AMBER),
                );
            }
            UpgradeStatus::NotUpgrade => {
                label_nowrap(
                    ui,
                    RichText::new(format!(
                        "vs. equipped {} ({:+.1})",
                        v.target_slot_name, v.score_delta
                    ))
                    .size(12.0)
                    .color(TEXT_DIM),
                );
            }
        }
        if let Some(eq) = v.equipped {
            let eq_name = display_name_str(&eq.base_name, eq.item_level);
            ui.label(small(format!("Comparing to: {eq_name}"), TEXT_FAINT));
            let deltas = stat_deltas(item.stats, &eq.stats);
            for (kind, d) in deltas.into_iter().take(6) {
                let col = if d > 0 { GREEN } else { RED };
                label_nowrap(ui, mono(format_delta(kind, d), col).size(11.0));
            }
        } else {
            ui.label(small(format!("{} slot is currently empty", v.target_slot_name), GREEN));
        }
    }

    // Market Value section (for inventory items)
    match market {
        TooltipMarket::Hidden => {}
        TooltipMarket::NoData => {
            ui.separator();
            label_nowrap(
                ui,
                small("No market data  •  Click to search web", TEXT_FAINT),
            );
        }
        TooltipMarket::Data(m) => {
            ui.separator();
            ui.spacing_mut().item_spacing.y = 2.0;
            if let Some(ref b) = m.best_buy {
                ui.horizontal(|ui| {
                    label_nowrap(ui, small("Buyers pay:", TEXT_DIM));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        label_nowrap(ui, mono(gold(b.price), BUY).size(12.0).strong());
                    });
                });
                if item.qty > 1 {
                    let stack_val = b.price.saturating_mul(item.qty as u64);
                    ui.horizontal(|ui| {
                        label_nowrap(ui, small(format!("Stack (×{}):", item.qty), TEXT_DIM));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            label_nowrap(ui, mono(gold(stack_val), GOLD).size(12.0).strong());
                        });
                    });
                }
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
                ui.label(small(
                    format!("Best buyer: {}{}{}", b.shop_name, loc, extra),
                    TEXT_FAINT,
                ));
            }
            if let Some(ref s) = m.lowest_sell {
                ui.horizontal(|ui| {
                    label_nowrap(ui, small("Selling for:", TEXT_DIM));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        label_nowrap(ui, mono(gold(s.price), SELL).size(12.0).strong());
                    });
                });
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
                ui.label(small(
                    format!("Lowest shop: {}{}{}", s.shop_name, loc, extra),
                    TEXT_FAINT,
                ));
            }
        }
    }

    // Footer: Weight (left) & Durability (right)
    if item.weight > 0 || item.max_durability > 0 {
        ui.separator();
        ui.horizontal(|ui| {
            if item.weight > 0 {
                label_nowrap(ui, small(format!("Weight: {}", item.weight), TEXT_DIM));
            }
            if item.max_durability > 0 {
                let dc = durability_color(item.dur_pct);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    label_nowrap(
                        ui,
                        mono(
                            format!(
                                "Durability: {}/{}",
                                format_num(item.durability.max(0) as u64),
                                format_num(item.max_durability.max(0) as u64)
                            ),
                            dc,
                        )
                        .size(11.0),
                    );
                });
            }
        });
    }
}

pub(super) fn render_gear_tooltip(ui: &mut Ui, item: &GearItem, display_name: &str) {
    let dur_pct = durability_pct(item);
    let view = TooltipItem::from_gear(item, display_name, dur_pct);
    render_item_tooltip(ui, &view, None, TooltipMarket::Hidden);
}
