//! Data model, cross-system enrichment, and filtering/sorting helpers for the Quests tab.

use std::collections::{HashMap, HashSet};

use crate::app::state::{QuestFilter, QuestGroupMode, QuestSort, QuestTypeFilter};
use crate::bestiary::BestiaryDb;
use crate::db::CachedQuest;
use crate::reader::{BagItem, GameSnapshot, QuestInfo, QuestStatus, QuestType};
use crate::world_db::WorldDb;

#[derive(Clone, Debug, Default)]
pub struct RegionEntry {
    pub region: String,
    pub kingdom: String,
    pub entry_loc_id: i32,
}

#[derive(Default)]
pub struct QuestsUiState {
    pub filter: QuestFilter,
    pub type_filter: QuestTypeFilter,
    pub sort: QuestSort,
    pub sort_asc: bool,
    pub group_mode: QuestGroupMode,
    pub search: String,
    pub selected_id: Option<i32>,
    pub compact_detail: bool,
    pub collapsed_groups: HashSet<String>,
    pub note_draft_id: Option<i32>,
    pub note_draft: String,
}

#[derive(Clone, Debug)]
pub struct EnrichedQuest {
    pub info: QuestInfo,
    pub is_live: bool,
    pub is_mission: bool,
    pub user_pinned: bool,
    pub user_notes: String,
    pub mob_target: Option<String>,
    pub mob_level: Option<(i32, i32)>,
    pub in_room_target_idx: Option<usize>,
    pub bag_match: Option<(i32, usize)>,
    pub region_name: String,
    pub kingdom_name: String,
    pub location_name: String,
    pub travel_loc_id: Option<i32>,
    pub travel_label: String,
    pub is_here: bool,
    pub is_same_region: bool,
    pub reward_xp: u64,
    pub reward_item_query: Option<String>,
    pub progress_ratio: f32,
}

impl EnrichedQuest {
    pub fn display_title(&self) -> &str {
        self.info
            .name
            .strip_prefix("!Mission:")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.info.name)
    }

    pub fn has_countable_progress(&self) -> bool {
        self.info.required_count > 0
    }

    pub fn has_details(&self) -> bool {
        !self.info.description.is_empty()
            || !self.info.target_name.is_empty()
            || !self.info.reward.is_empty()
    }
}

/// Extract the mob name from a `!Mission: <Mob>` title or explicit `target_name`.
pub fn extract_mission_mob(name: &str, target_name: &str, qtype: QuestType) -> Option<String> {
    if let Some(rest) = name.strip_prefix("!Mission:") {
        let trimmed = rest.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    if matches!(qtype, QuestType::Kill | QuestType::DropHunt) && !target_name.trim().is_empty() {
        return Some(target_name.trim().to_string());
    }
    None
}

/// Parse XP reward from strings like `"24192 experience"` or `"221,600 experience"`.
pub fn parse_reward_xp(reward: &str) -> u64 {
    let lo = reward.to_ascii_lowercase();
    if !lo.contains("experience") && !lo.contains("exp") {
        return 0;
    }
    let digits: String = reward
        .split_whitespace()
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect();
    digits.parse::<u64>().unwrap_or(0)
}

/// Parse an item name from a reward string like `"10 Sapphire"` or `"1 Sphere Spirit Bottle"`.
/// Returns `None` for pure XP or currency rewards.
pub fn parse_reward_item_name(reward: &str) -> Option<String> {
    let trimmed = reward.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lo = trimmed.to_ascii_lowercase();
    if lo.contains("experience")
        || lo.ends_with(" gold")
        || lo.ends_with(" platinum")
        || lo.ends_with(" palladium")
    {
        return None;
    }
    // Strip leading numeric count: "10 Sapphire" -> "Sapphire"
    let stripped = match trimmed.split_once(' ') {
        Some((first, rest))
            if !first.is_empty() && first.chars().all(|c| c.is_ascii_digit()) =>
        {
            rest.trim()
        }
        _ => trimmed,
    };
    if stripped.is_empty() {
        None
    } else {
        Some(stripped.to_string())
    }
}

/// Format NPC dialogue: normalize line endings and substitute `%0:s` with the player's name.
pub fn format_quest_dialogue(raw: &str, player_name: &str) -> String {
    let clean = raw.replace("\r\n", "\n").replace('\r', "\n");
    let pname = if player_name.trim().is_empty() {
        "Adventurer"
    } else {
        player_name.trim()
    };
    clean.replace("%0:s", pname)
}

/// Build the enriched quest list from live snapshot (or offline SQLite cache when disconnected).
pub fn build_enriched_quests(
    snap: Option<&GameSnapshot>,
    quest_cache: &HashMap<i32, CachedQuest>,
    region_id_map: &HashMap<i32, RegionEntry>,
    world_db: &WorldDb,
    bestiary_db: &BestiaryDb,
    bag_items: &[BagItem],
) -> Vec<EnrichedQuest> {
    let cur_loc_id = snap.map(|s| s.location.location_id).unwrap_or(0);
    let cur_region_id = snap.map(|s| s.location.region_id).unwrap_or(0);
    let cur_region_name = snap
        .map(|s| s.location.region.as_str())
        .unwrap_or("");

    let raw_list: Vec<(QuestInfo, bool, bool, String)> = if let Some(s) = snap {
        s.quests
            .iter()
            .map(|q| {
                let (pinned, notes) = quest_cache
                    .get(&q.quest_id)
                    .map(|c| (c.user_pinned, c.user_notes.clone()))
                    .unwrap_or_default();
                (q.clone(), true, pinned, notes)
            })
            .collect()
    } else {
        quest_cache
            .values()
            .map(|c| {
                let info = QuestInfo {
                    quest_id: c.quest_id,
                    is_active: true,
                    details_loaded: !c.description.is_empty(),
                    quest_type: QuestType::from_raw(c.quest_type),
                    name: c.name.clone(),
                    description: c.description.clone(),
                    display_text: c.display_text.clone(),
                    current_count: c.current_count,
                    required_count: c.required_count,
                    target_name: c.target_name.clone(),
                    reward: c.reward.clone(),
                    status: QuestStatus::from_raw(c.status),
                    tracked: c.tracked,
                    target_loc_or_region: c.target_loc_or_region,
                };
                (info, false, c.user_pinned, c.user_notes.clone())
            })
            .collect()
    };

    raw_list
        .into_iter()
        .map(|(info, is_live, user_pinned, user_notes)| {
            let is_mission = info.name.starts_with("!Mission:");
            let mob_target = extract_mission_mob(&info.name, &info.target_name, info.quest_type);

            // Resolve mob level & best spawn tile in region from world_db / bestiary_db
            let mut mob_level: Option<(i32, i32)> = None;
            let mut best_mob_loc: Option<(i32, String, u32)> = None;

            // Resolve destination from target_loc_or_region
            let mut region_name = String::new();
            let mut kingdom_name = String::new();
            let mut location_name = String::new();
            let mut exact_loc_id: Option<i32> = None;
            let mut region_entry_loc_id: Option<i32> = None;

            if info.target_loc_or_region < 0 {
                let lid = -info.target_loc_or_region;
                exact_loc_id = Some(lid);
                if let Some(loc) = world_db.locations.get(&lid) {
                    location_name = loc.location_name.clone();
                    region_name = loc.region.clone();
                    kingdom_name = loc.kingdom.clone();
                }
            } else if info.target_loc_or_region > 0 {
                if let Some(reg) = region_id_map.get(&info.target_loc_or_region) {
                    region_name = reg.region.clone();
                    kingdom_name = reg.kingdom.clone();
                    if reg.entry_loc_id > 0 {
                        region_entry_loc_id = Some(reg.entry_loc_id);
                    }
                }
            }

            if let Some(ref mob_name) = mob_target {
                let mob_lo = mob_name.to_ascii_lowercase();
                for ((mname, lid), sighting) in &world_db.mobs {
                    if mname.eq_ignore_ascii_case(mob_name)
                        || mname.to_ascii_lowercase() == mob_lo
                    {
                        if sighting.min_level > 0 {
                            mob_level = Some(match mob_level {
                                Some((lo, hi)) => {
                                    (lo.min(sighting.min_level), hi.max(sighting.max_level))
                                }
                                None => (sighting.min_level, sighting.max_level),
                            });
                        }
                        let region_ok = region_name.is_empty()
                            || sighting.region.eq_ignore_ascii_case(&region_name);
                        if region_ok && *lid > 0 {
                            let replace = match &best_mob_loc {
                                None => true,
                                Some((_, _, best_seen)) => sighting.seen_count > *best_seen,
                            };
                            if replace {
                                best_mob_loc = Some((
                                    *lid,
                                    sighting.location_name.clone(),
                                    sighting.seen_count,
                                ));
                            }
                        }
                    }
                }
                if mob_level.is_none() {
                    if let Some(bm) = bestiary_db
                        .mobs
                        .values()
                        .find(|m| m.name.eq_ignore_ascii_case(mob_name))
                    {
                        if bm.level > 0 {
                            mob_level = Some((bm.level, bm.level));
                        }
                    }
                }
            }

            // Priority: exact quest room -> best mob spawn tile in target region -> region entry tile
            let (travel_loc_id, travel_label) = if let Some(lid) = exact_loc_id {
                let lbl = if !location_name.is_empty() {
                    format!("{location_name} (#{lid})")
                } else {
                    format!("Location #{lid}")
                };
                (Some(lid), lbl)
            } else if let Some((lid, lname, _)) = best_mob_loc {
                let lbl = if !lname.is_empty() {
                    format!("{lname} (#{lid})")
                } else if !region_name.is_empty() {
                    format!("{region_name} (#{lid})")
                } else {
                    format!("Location #{lid}")
                };
                (Some(lid), lbl)
            } else if let Some(lid) = region_entry_loc_id {
                let lbl = if !region_name.is_empty() {
                    format!("{region_name} (#{lid})")
                } else {
                    format!("Location #{lid}")
                };
                (Some(lid), lbl)
            } else {
                (None, String::new())
            };

            let is_here = exact_loc_id.is_some() && exact_loc_id == Some(cur_loc_id) && cur_loc_id > 0;
            let is_same_region = is_here
                || (info.target_loc_or_region > 0 && info.target_loc_or_region == cur_region_id)
                || (!region_name.is_empty()
                    && !cur_region_name.is_empty()
                    && region_name.eq_ignore_ascii_case(cur_region_name));

            // Check if target mob is currently in the player's room
            let in_room_target_idx = snap.and_then(|s| {
                let mob = mob_target.as_deref()?;
                s.targets.iter().position(|t| {
                    t.is_mob && t.label.to_ascii_lowercase().contains(&mob.to_ascii_lowercase())
                })
            });

            // Check if collect target item is in the player's bag
            let bag_match = if matches!(info.quest_type, QuestType::Collect)
                && !info.target_name.is_empty()
            {
                bag_items
                    .iter()
                    .find(|b| b.name.eq_ignore_ascii_case(&info.target_name))
                    .map(|b| (b.item_id, b.count))
            } else {
                None
            };

            let reward_xp = parse_reward_xp(&info.reward);
            let reward_item_query = parse_reward_item_name(&info.reward);

            let progress_ratio = if info.status == QuestStatus::ReadyToTurnIn {
                1.0
            } else if info.required_count > 0 {
                (info.current_count.max(0) as f32 / info.required_count as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };

            EnrichedQuest {
                info,
                is_live,
                is_mission,
                user_pinned,
                user_notes,
                mob_target,
                mob_level,
                in_room_target_idx,
                bag_match,
                region_name,
                kingdom_name,
                location_name,
                travel_loc_id,
                travel_label,
                is_here,
                is_same_region,
                reward_xp,
                reward_item_query,
                progress_ratio,
            }
        })
        .collect()
}

pub fn matches_filters(
    q: &EnrichedQuest,
    filter: QuestFilter,
    type_filter: QuestTypeFilter,
    search: &str,
) -> bool {
    let status_ok = match filter {
        QuestFilter::All => true,
        QuestFilter::Active => q.info.status == QuestStatus::InProgress,
        QuestFilter::Ready => q.info.status == QuestStatus::ReadyToTurnIn,
        QuestFilter::Nearby => q.is_same_region || q.in_room_target_idx.is_some(),
        QuestFilter::Other => matches!(q.info.status, QuestStatus::Story | QuestStatus::Failed),
    };
    if !status_ok {
        return false;
    }

    let type_ok = match type_filter {
        QuestTypeFilter::All => true,
        QuestTypeFilter::Missions => q.is_mission,
        QuestTypeFilter::Story => !q.is_mission,
        QuestTypeFilter::Kill => q.info.quest_type == QuestType::Kill,
        QuestTypeFilter::Collect => q.info.quest_type == QuestType::Collect,
        QuestTypeFilter::DropHunt => q.info.quest_type == QuestType::DropHunt,
        QuestTypeFilter::Talk => q.info.quest_type == QuestType::Talk,
        QuestTypeFilter::Tracked => q.info.tracked,
        QuestTypeFilter::Pinned => q.user_pinned,
    };
    if !type_ok {
        return false;
    }

    let s = search.trim().to_ascii_lowercase();
    if s.is_empty() {
        return true;
    }
    q.info.name.to_ascii_lowercase().contains(&s)
        || q.info.target_name.to_ascii_lowercase().contains(&s)
        || q.region_name.to_ascii_lowercase().contains(&s)
        || q.location_name.to_ascii_lowercase().contains(&s)
        || q.info.reward.to_ascii_lowercase().contains(&s)
        || q.info.description.to_ascii_lowercase().contains(&s)
        || q.user_notes.to_ascii_lowercase().contains(&s)
}

fn status_rank(s: QuestStatus) -> u8 {
    match s {
        QuestStatus::ReadyToTurnIn => 0,
        QuestStatus::InProgress => 1,
        QuestStatus::Story => 2,
        QuestStatus::Failed => 3,
    }
}

pub fn sort_quests(list: &mut [EnrichedQuest], sort: QuestSort, asc: bool) {
    list.sort_by(|a, b| {
        // User-pinned quests always float to the top within their group/list
        let pin_ord = b.user_pinned.cmp(&a.user_pinned);
        if pin_ord != std::cmp::Ordering::Equal {
            return pin_ord;
        }
        let ord = match sort {
            QuestSort::Status => status_rank(a.info.status)
                .cmp(&status_rank(b.info.status))
                .then_with(|| {
                    b.progress_ratio
                        .partial_cmp(&a.progress_ratio)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| a.display_title().cmp(b.display_title())),
            QuestSort::Progress => b
                .progress_ratio
                .partial_cmp(&a.progress_ratio)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.display_title().cmp(b.display_title())),
            QuestSort::Region => {
                let ra = if a.region_name.is_empty() { "zzz" } else { &a.region_name };
                let rb = if b.region_name.is_empty() { "zzz" } else { &b.region_name };
                ra.to_ascii_lowercase()
                    .cmp(&rb.to_ascii_lowercase())
                    .then_with(|| status_rank(a.info.status).cmp(&status_rank(b.info.status)))
            }
            QuestSort::Name => a
                .display_title()
                .to_ascii_lowercase()
                .cmp(&b.display_title().to_ascii_lowercase()),
            QuestSort::Reward => b
                .reward_xp
                .cmp(&a.reward_xp)
                .then_with(|| b.info.reward.cmp(&a.info.reward)),
        };
        if asc { ord } else { ord.reverse() }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_mission_mob_names() {
        assert_eq!(
            extract_mission_mob("!Mission: Robber Archer", "", QuestType::Kill).as_deref(),
            Some("Robber Archer")
        );
        assert_eq!(
            extract_mission_mob("Skinning (1.1)", "Wolf Pelt", QuestType::Collect),
            None
        );
        assert_eq!(
            extract_mission_mob("Hunt Crabs", "Heras Crab", QuestType::Kill).as_deref(),
            Some("Heras Crab")
        );
    }

    #[test]
    fn parses_xp_and_item_rewards() {
        assert_eq!(parse_reward_xp("24192 experience"), 24192);
        assert_eq!(parse_reward_xp("221,600 experience"), 221600);
        assert_eq!(parse_reward_xp("10 Sapphire"), 0);

        assert_eq!(parse_reward_item_name("24192 experience"), None);
        assert_eq!(parse_reward_item_name("5000 gold"), None);
        assert_eq!(
            parse_reward_item_name("10 Sapphire").as_deref(),
            Some("Sapphire")
        );
        assert_eq!(
            parse_reward_item_name("1 Sphere Spirit Bottle").as_deref(),
            Some("Sphere Spirit Bottle")
        );
    }

    #[test]
    fn formats_npc_dialogue_placeholder() {
        let out = format_quest_dialogue("Be unbroken, %0:s.\r\nGo to the mine.", "Nicat");
        assert_eq!(out, "Be unbroken, Nicat.\nGo to the mine.");
    }
}
