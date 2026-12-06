//! Generation-keyed cache for inventory evaluation, pre-formatted tile labels,
//! pre-lowercased search haystacks, and filtered index lists.
//!
//! Recomputes evaluation ONLY when `(inventory_gen, gear_fingerprint, player_level, archetype)`
//! changes, and recomputes filtering ONLY when evaluation, filter tab, or search query changes.
//! On 99%+ of frames this does zero heap allocations and zero item evaluations.

use crate::app::state::{BuildArchetype, InvFilter};
use crate::prices::PriceDb;
use crate::reader::{GearItem, InventoryItem};
use crate::ui::icons;

use super::build::{
    evaluate_inventory_item_cached, CachedVerdict, EquippedScores,
};
use super::model::fallback_icon;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EvalKey {
    pub inv_gen: u64,
    pub gear_fp: u64,
    pub player_level: i32,
    pub archetype: BuildArchetype,
}

#[derive(Clone, Debug)]
pub(super) struct CachedInvItem {
    pub verdict: Option<CachedVerdict>,
    pub search_haystack: String,
    pub qty_label: Option<String>,
    pub lvl_label: Option<String>,
    pub fallback_icon: &'static str,
}

#[derive(Clone, Debug)]
pub(super) struct TopValuableItem {
    pub name: String,
    pub qty: usize,
    pub unit_price: u64,
    pub total_value: u64,
}

#[derive(Default)]
pub(crate) struct InventoryCache {
    eval_key: Option<EvalKey>,
    entries: Vec<CachedInvItem>,
    total_count: usize,
    equip_count: usize,
    upgrade_count: usize,
    bag_weight: i32,
    upgrade_indices: Vec<usize>,

    filter_dirty: bool,
    last_filter: Option<InvFilter>,
    last_slot_filter: Option<usize>,
    last_query: String,
    filtered_indices: Vec<usize>,

    val_key: Option<(u64, u64)>,
    est_sell_value: u64,
    priced_qty: usize,
    sellable_count: usize,
    has_buy_order: Vec<bool>,
    top_valuable: Vec<TopValuableItem>,
}

/// Fast FNV-1a fingerprint of equipped canonical slots so any gear swap or stat change
/// immediately invalidates the inventory evaluation cache.
pub(super) fn gear_fingerprint(canonical: &[Option<&GearItem>; 12]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mix = |h: &mut u64, v: u64| {
        *h ^= v;
        *h = h.wrapping_mul(0x100000001b3);
    };
    for (idx, slot) in canonical.iter().enumerate() {
        mix(&mut h, idx as u64);
        if let Some(g) = slot {
            mix(
                &mut h,
                ((g.item_id as u32 as u64) << 32) | (g.unique_id as u32 as u64),
            );
            mix(
                &mut h,
                ((g.item_level as u32 as u64) << 32) | (g.durability as u32 as u64),
            );
            let s = &g.stats;
            mix(&mut h, ((s.base_min_dam as u32 as u64) << 32) | (s.base_max_dam as u32 as u64));
            mix(&mut h, ((s.bonus_dam as u32 as u64) << 32) | (s.str_stat as u32 as u64));
            mix(&mut h, ((s.dex as u32 as u64) << 32) | (s.con as u32 as u64));
            mix(&mut h, ((s.int_stat as u32 as u64) << 32) | (s.ac as u32 as u64));
            mix(&mut h, ((s.abs as u32 as u64) << 32) | (s.mag_dam as u32 as u64));
            mix(&mut h, ((s.hp as u32 as u64) << 32) | (s.mp as u32 as u64));
            mix(&mut h, ((s.vampire as u32 as u64) << 32) | (s.reflection as u32 as u64));
            mix(&mut h, s.soaking as u32 as u64);
        } else {
            mix(&mut h, 0xFFFF_FFFF_FFFF_FFFF);
        }
    }
    h
}

impl InventoryCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Ensure cached evaluations match `(inv_gen, gear_fp, player_level, archetype)`.
    /// Returns `true` if a recomputation occurred, `false` on O(1) cache hit.
    pub fn sync_eval(
        &mut self,
        items: &[InventoryItem],
        canonical: &[Option<&GearItem>; 12],
        key: EvalKey,
    ) -> bool {
        if self.eval_key == Some(key) && self.entries.len() == items.len() {
            return false;
        }

        let eq_scores = EquippedScores::from_canonical(canonical, key.archetype);

        self.entries.clear();
        self.entries.reserve(items.len());
        self.upgrade_indices.clear();
        let mut equip_count = 0usize;
        let mut upgrade_count = 0usize;
        let mut bag_weight = 0i32;

        for (idx, item) in items.iter().enumerate() {
            let qty = item.qty.max(1) as i32;
            bag_weight = bag_weight.saturating_add(item.weight.max(0).saturating_mul(qty));

            let verdict = evaluate_inventory_item_cached(
                item,
                canonical,
                &eq_scores,
                key.player_level,
                key.archetype,
            );
            if let Some(ref v) = verdict {
                equip_count += 1;
                if v.status.is_any_upgrade() {
                    upgrade_count += 1;
                    self.upgrade_indices.push(idx);
                }
            }

            let mut haystack = String::with_capacity(item.base_name.len() + item.enchants.len() + 1);
            haystack.push_str(&item.base_name.to_ascii_lowercase());
            if !item.enchants.is_empty() {
                haystack.push('\0');
                haystack.push_str(&item.enchants.to_ascii_lowercase());
            }

            let qty_label = if item.qty > 1 {
                Some(format!("×{}", item.qty))
            } else {
                None
            };
            let lvl_label = if item.item_level > 0 {
                Some(item.item_level.to_string())
            } else {
                None
            };
            let fb = verdict
                .as_ref()
                .and_then(|v| v.slot.canonical_order())
                .map(|ord| fallback_icon(ord, "", &item.base_name))
                .unwrap_or(icons::BACKPACK);

            self.entries.push(CachedInvItem {
                verdict,
                search_haystack: haystack,
                qty_label,
                lvl_label,
                fallback_icon: fb,
            });
        }

        self.total_count = items.len();
        self.equip_count = equip_count;
        self.upgrade_count = upgrade_count;
        self.bag_weight = bag_weight;
        self.eval_key = Some(key);
        self.filter_dirty = true;
        true
    }

    /// Ensure cached filtered indices match `(filter, slot_filter, search)` and return the slice.
    pub fn sync_filter(
        &mut self,
        filter: InvFilter,
        slot_filter: Option<usize>,
        search: &str,
    ) -> &[usize] {
        let trimmed = search.trim();
        let query_changed = self.last_filter != Some(filter)
            || self.last_slot_filter != slot_filter
            || self.last_query.len() != trimmed.len()
            || !self.last_query.eq_ignore_ascii_case(trimmed);

        if self.filter_dirty || query_changed {
            self.last_filter = Some(filter);
            self.last_slot_filter = slot_filter;
            self.last_query.clear();
            self.last_query.push_str(&trimmed.to_ascii_lowercase());

            self.filtered_indices.clear();
            for (idx, entry) in self.entries.iter().enumerate() {
                let pass_filter = match filter {
                    InvFilter::All => true,
                    InvFilter::Equipment => entry.verdict.is_some(),
                    InvFilter::Upgrades => entry
                        .verdict
                        .as_ref()
                        .is_some_and(|v| v.status.is_any_upgrade()),
                    InvFilter::Sellable => self.has_buy_order.get(idx).copied().unwrap_or(false),
                };
                if !pass_filter {
                    continue;
                }
                if let Some(slot_idx) = slot_filter {
                    if !entry
                        .verdict
                        .as_ref()
                        .is_some_and(|v| v.slot.matches_canonical(slot_idx))
                    {
                        continue;
                    }
                }
                if !self.last_query.is_empty() && !entry.search_haystack.contains(&self.last_query)
                {
                    continue;
                }
                self.filtered_indices.push(idx);
            }
            self.filter_dirty = false;
        }
        &self.filtered_indices
    }

    #[inline]
    pub fn total_count(&self) -> usize {
        self.total_count
    }

    #[inline]
    pub fn equip_count(&self) -> usize {
        self.equip_count
    }

    #[inline]
    pub fn upgrade_count(&self) -> usize {
        self.upgrade_count
    }

    #[inline]
    pub fn bag_weight(&self) -> i32 {
        self.bag_weight
    }

    #[inline]
    pub fn upgrade_indices(&self) -> &[usize] {
        &self.upgrade_indices
    }

    /// Cached O(1)-per-frame inventory market valuation (highest buy order * qty).
    /// Recomputes only when `inv_gen` or `price_db.revision()` changes.
    pub fn sync_valuation(&mut self, items: &[InventoryItem], price_db: &PriceDb, inv_gen: u64) {
        let key = (inv_gen, price_db.revision());
        if self.val_key == Some(key) {
            return;
        }
        let best_buys = price_db.best_buy_map();
        let mut total: u64 = 0;
        let mut priced: usize = 0;
        let mut sellable_slots: usize = 0;
        self.has_buy_order.clear();
        self.has_buy_order.reserve(items.len());

        let mut agg: std::collections::HashMap<i32, TopValuableItem> =
            std::collections::HashMap::new();
        for item in items {
            if let Some(&price) = best_buys.get(&item.item_id) {
                let qty = item.qty.max(1);
                let val = price.saturating_mul(qty as u64);
                total = total.saturating_add(val);
                priced += qty;
                sellable_slots += 1;
                self.has_buy_order.push(true);

                agg.entry(item.item_id)
                    .and_modify(|e| {
                        e.qty = e.qty.saturating_add(qty);
                        e.total_value = e.total_value.saturating_add(val);
                    })
                    .or_insert_with(|| TopValuableItem {
                        name: item.base_name.clone(),
                        qty,
                        unit_price: price,
                        total_value: val,
                    });
            } else {
                self.has_buy_order.push(false);
            }
        }
        let mut top: Vec<TopValuableItem> = agg.into_values().collect();
        top.sort_by(|a, b| {
            b.total_value
                .cmp(&a.total_value)
                .then_with(|| a.name.cmp(&b.name))
        });
        top.truncate(8);
        self.top_valuable = top;
        self.est_sell_value = total;
        self.priced_qty = priced;
        self.sellable_count = sellable_slots;
        self.val_key = Some(key);
        self.filter_dirty = true;
    }

    #[inline]
    pub fn sellable_count(&self) -> usize {
        self.sellable_count
    }

    pub(super) fn top_valuable(&self) -> &[TopValuableItem] {
        &self.top_valuable
    }

    pub fn has_buy_order(&self, idx: usize) -> bool {
        self.has_buy_order.get(idx).copied().unwrap_or(false)
    }

    pub fn est_sell_value(&self) -> u64 {
        self.est_sell_value
    }

    pub fn priced_qty(&self) -> usize {
        self.priced_qty
    }

    #[inline]
    pub(super) fn entry(&self, idx: usize) -> &CachedInvItem {
        &self.entries[idx]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::GearStats;

    #[test]
    fn cache_hits_and_invalidates_cleanly() {
        let eq_helm = GearItem {
            slot_order: 0,
            slot: "Head".into(),
            item_id: 10,
            base_name: "Old Helm [200]".into(),
            stats: GearStats { dex: 10, ..Default::default() },
            ..Default::default()
        };
        let mut canonical: [Option<&GearItem>; 12] = [None; 12];
        canonical[0] = Some(&eq_helm);

        let items = vec![
            InventoryItem {
                item_id: 1,
                base_name: "Healing Potion".into(),
                qty: 12,
                ..Default::default()
            },
            InventoryItem {
                item_id: 2,
                base_name: "Elven Hood [280]".into(),
                item_level: 280,
                max_durability: 2000,
                stats: GearStats { dex: 45, ..Default::default() },
                ..Default::default()
            },
        ];

        let mut cache = InventoryCache::new();
        let fp = gear_fingerprint(&canonical);
        let key = EvalKey {
            inv_gen: 1,
            gear_fp: fp,
            player_level: 300,
            archetype: BuildArchetype::DexMelee,
        };

        // First call computes
        assert!(cache.sync_eval(&items, &canonical, key));
        assert_eq!(cache.total_count(), 2);
        assert_eq!(cache.equip_count(), 1);
        assert_eq!(cache.upgrade_count(), 1);
        assert_eq!(cache.entry(0).qty_label.as_deref(), Some("×12"));
        assert_eq!(cache.entry(1).lvl_label.as_deref(), Some("280"));

        // Second call with same key is O(1) cache hit
        assert!(!cache.sync_eval(&items, &canonical, key));

        // Filter & search
        assert_eq!(cache.sync_filter(InvFilter::All, None, ""), &[0, 1]);
        assert_eq!(cache.sync_filter(InvFilter::Equipment, None, ""), &[1]);
        assert_eq!(cache.sync_filter(InvFilter::Upgrades, None, ""), &[1]);
        assert_eq!(cache.sync_filter(InvFilter::All, None, "POTION"), &[0]);
        assert_eq!(cache.sync_filter(InvFilter::All, Some(0), ""), &[1]);
        assert!(cache.sync_filter(InvFilter::All, Some(7), "").is_empty());

        // Bumping inv_gen invalidates
        let key2 = EvalKey { inv_gen: 2, ..key };
        assert!(cache.sync_eval(&items, &canonical, key2));
    }
}
