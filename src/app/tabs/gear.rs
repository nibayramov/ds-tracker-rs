//! Gear tab: summary stat strip, aggregated stat pills, and a responsive grid of
//! all 12 equipment slots (including empty slot placeholders).

use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Layout, Margin, RichText, Sense, Stroke, StrokeKind,
    Ui, Vec2,
};

use crate::reader::{GameSnapshot, GearItem, GearStats};
use crate::ui::icons;
use crate::ui::theme::{self, *};
use crate::ui::widgets::*;

use crate::app::state::UiAction;
use crate::app::TrackerApp;

const CANONICAL_SLOTS: [(u8, &str); 12] = [
    (0, "Head"),
    (1, "Neck"),
    (2, "Cloak"),
    (3, "Armor"),
    (4, "Gloves"),
    (5, "Belt"),
    (6, "Legs"),
    (7, "Boots"),
    (8, "Main Hand"),
    (9, "Off Hand"),
    (10, "Left Ring"),
    (11, "Right Ring"),
];

fn slot_color(slot: &str) -> Color32 {
    match slot {
        "Main Hand" | "Off Hand" => AMBER,
        "Left Ring" | "Right Ring" | "Neck" => VIOLET,
        _ => BLUE,
    }
}

fn item_icon(slot: &str, name: &str) -> &'static str {
    let n = name.to_lowercase();
    match slot {
        "Head" => icons::CROWN,
        "Neck" => icons::MEDAL,
        "Cloak" => icons::HOODIE,
        "Armor" => icons::SHIELD_CHEVRON,
        "Gloves" => icons::HAND,
        "Belt" => icons::BELT,
        "Legs" => icons::PANTS,
        "Boots" => icons::BOOT,
        "Left Ring" | "Right Ring" => icons::DIAMOND,
        "Main Hand" | "Off Hand" => {
            if n.contains("dagger") || n.contains("knife") || n.contains("fang") {
                icons::KNIFE
            } else if n.contains("axe") {
                icons::AXE
            } else if n.contains("staff") || n.contains("wand") {
                icons::MAGIC_WAND
            } else if n.contains("shield") {
                icons::SHIELD
            } else {
                icons::SWORD
            }
        }
        _ => icons::SHIELD,
    }
}

/// Exact native 75x75 in-game sprite box, returning its Response so we can attach the item tooltip.
fn item_icon_box(
    ui: &mut Ui,
    tex: Option<egui::TextureId>,
    fallback_icon: &str,
    color: Color32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(75.0, 75.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(8), Color32::from_rgb(0x10, 0x12, 0x18));
    if let Some(tid) = tex {
        p.image(
            tid,
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        p.rect_filled(rect, CornerRadius::same(8), tint(color, 0.14));
        p.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            fallback_icon,
            FontId::proportional(28.0),
            color,
        );
    }
    p.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, tint(color, 0.38)),
        StrokeKind::Inside,
    );
    resp
}

/// DarkSwords-style rich item inspection tooltip shown when hovering the item sprite or title.
fn render_item_tooltip(ui: &mut Ui, item: &GearItem, display_name: &str, dur_pct: f32) {
    ui.set_min_width(240.0);
    ui.set_max_width(290.0);

    // Centered header (matching in-game tooltip)
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(
            RichText::new(display_name)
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
            sub.push_str(&item.enchants);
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
        ui.label(small(&item.slot, TEXT_FAINT));
    });

    // Imbues section with 5-star visual rating + tier value
    let imbues = parse_imbues(&item.enchants);
    if !imbues.is_empty() {
        ui.separator();
        ui.spacing_mut().item_spacing.y = 3.0;
        for (name, tier) in &imbues {
            let tier_num: i32 = tier.trim_start_matches('+').parse().unwrap_or(0);
            let stars = ((tier_num + 15) / 16).clamp(1, 5) as usize;
            ui.horizontal(|ui| {
                label_nowrap(ui, small(name, TEXT));
                ui.add_space(6.0);
                for s in 0..5 {
                    let col = if s < stars { GOLD } else { TEXT_FAINT };
                    label_nowrap(ui, RichText::new(icons::STAR).size(11.0).color(col));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    label_nowrap(ui, mono(tier, GOLD).size(11.5));
                });
            });
        }
    }

    // Stat rows (left key, right value)
    let stat_rows = build_tooltip_stat_rows(&item.stats);
    if !stat_rows.is_empty() || item.item_level > 0 {
        ui.separator();
        ui.spacing_mut().item_spacing.y = 2.0;
        for (k, v, col) in stat_rows {
            ui.horizontal(|ui| {
                label_nowrap(ui, small(k, TEXT_DIM));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    label_nowrap(ui, mono(v, col).size(12.0).strong());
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

    // Footer: Weight (left) & Durability (right)
    ui.separator();
    ui.horizontal(|ui| {
        label_nowrap(ui, small(format!("Weight: {}", item.weight), TEXT_DIM));
        if item.max_durability > 0 {
            let dc = durability_color(dur_pct);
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

fn build_tooltip_stat_rows(s: &GearStats) -> Vec<(&'static str, String, Color32)> {
    let mut rows = Vec::new();
    if s.base_min_dam > 0 || s.base_max_dam > 0 {
        rows.push((
            "Base Damage:",
            format!("{}-{}", s.base_min_dam, s.base_max_dam),
            theme::stat_color("dmg"),
        ));
    }
    if s.bonus_dam != 0 {
        rows.push(("+ Damage:", format!("{}", s.bonus_dam), theme::stat_color("dmg")));
    }
    if s.str_stat != 0 {
        rows.push(("+ Strength:", format!("{}", s.str_stat), theme::stat_color("str")));
    }
    if s.dex != 0 {
        rows.push(("+ Dexterity:", format!("{}", s.dex), theme::stat_color("dex")));
    }
    if s.con != 0 {
        rows.push(("+ Constitution:", format!("{}", s.con), theme::stat_color("con")));
    }
    if s.int_stat != 0 {
        rows.push(("+ Intelligence:", format!("{}", s.int_stat), theme::stat_color("int")));
    }
    if s.chth != 0 {
        rows.push(("+ Chance to Hit:", format!("{}", s.chth), theme::stat_color("combat")));
    }
    if s.ac != 0 {
        rows.push(("+ Armor Class:", format!("{}", s.ac), theme::stat_color("combat")));
    }
    if s.abs != 0 {
        rows.push(("+ Absorption:", format!("{}", s.abs), theme::stat_color("combat")));
    }
    if s.chtc != 0 {
        rows.push(("+ Chance to Cast:", format!("{}", s.chtc), theme::stat_color("magic")));
    }
    if s.mag_dam != 0 {
        rows.push(("+ Magic Damage:", format!("{}", s.mag_dam), theme::stat_color("magic")));
    }
    if s.hp != 0 {
        rows.push(("+ Health:", format!("{}", s.hp), theme::stat_color("hp")));
    }
    if s.mp != 0 {
        rows.push(("+ Mana:", format!("{}", s.mp), theme::stat_color("mp")));
    }
    if s.hp_regen != 0 {
        rows.push(("+ HP Regen:", format!("{}", s.hp_regen), theme::stat_color("hp")));
    }
    if s.mp_regen != 0 {
        rows.push(("+ MP Regen:", format!("{}", s.mp_regen), theme::stat_color("mp")));
    }
    if s.fire_res != 0 {
        rows.push(("+ Fire Resist:", format!("{}", s.fire_res), theme::stat_color("fire")));
    }
    if s.cold_res != 0 {
        rows.push(("+ Cold Resist:", format!("{}", s.cold_res), theme::stat_color("cold")));
    }
    if s.light_res != 0 {
        rows.push((
            "+ Lightning Resist:",
            format!("{}", s.light_res),
            theme::stat_color("light"),
        ));
    }
    if s.vampire != 0 {
        rows.push(("+ % Vampire:", format!("{}%", s.vampire), theme::stat_color("special")));
    }
    if s.reflection != 0 {
        rows.push((
            "+ % Reflection:",
            format!("{}%", s.reflection),
            theme::stat_color("special"),
        ));
    }
    if s.soaking != 0 {
        rows.push((
            "+ % Mana Soaked:",
            format!("{}%", s.soaking),
            theme::stat_color("special"),
        ));
    }
    rows
}

fn modifier_tooltip(tag: &str) -> (&'static str, &'static str) {
    if tag.starts_with("Damage ") {
        (
            "Base Weapon Damage",
            "Minimum and maximum physical damage range dealt by this weapon before stat and skill multipliers.",
        )
    } else if tag.ends_with("Magic Damage") {
        (
            "Magic Damage",
            "Increases the raw damage dealt by elemental and offensive spells.",
        )
    } else if tag.ends_with("Damage") {
        (
            "Bonus Physical Damage",
            "Flat physical damage added directly to your melee attack range.",
        )
    } else if tag.ends_with("Strength") {
        (
            "Strength (STR)",
            "Increases physical melee damage, carrying capacity, and scales Strength-based combat skills.",
        )
    } else if tag.ends_with("Dexterity") {
        (
            "Dexterity (DEX)",
            "Increases accuracy (Chance to Hit), Armor Class / evasion, agile weapon damage (e.g. Daggers), and skills like Backstab.",
        )
    } else if tag.ends_with("Constitution") {
        (
            "Constitution (CON)",
            "Increases maximum Health (HP), natural HP recovery, and overall physical survivability.",
        )
    } else if tag.ends_with("Intelligence") {
        (
            "Intelligence (INT)",
            "Increases maximum Mana (MP), magical potency, Chance to Cast, and mental defenses.",
        )
    } else if tag.ends_with("Chance to Hit") {
        (
            "Chance to Hit (CHTH)",
            "Physical attack accuracy — lowers your chance to miss high-evasion or higher-level enemies.",
        )
    } else if tag.ends_with("Armor Class") {
        (
            "Armor Class (AC)",
            "Physical defense rating that makes enemies miss more often and mitigates incoming melee hits.",
        )
    } else if tag.ends_with("Absorption") {
        (
            "Absorption (ABS)",
            "Flat reduction subtracted from incoming physical damage on each hit.",
        )
    } else if tag.ends_with("Chance to Cast") {
        (
            "Chance to Cast (CHTC)",
            "Spell accuracy — increases the chance to successfully land offensive spells and debuffs.",
        )
    } else if tag.ends_with("HP Regen") {
        (
            "Health Regeneration",
            "Restores additional Health automatically each tick.",
        )
    } else if tag.ends_with("MP Regen") {
        (
            "Mana Regeneration",
            "Restores additional Mana automatically each tick.",
        )
    } else if tag.ends_with("Health") {
        (
            "Maximum Health (HP)",
            "Directly increases your maximum Hit Points pool.",
        )
    } else if tag.ends_with("Mana") {
        (
            "Maximum Mana (MP)",
            "Directly increases your maximum Mana Points pool for casting spells and abilities.",
        )
    } else if tag.starts_with("Fire Resist") {
        (
            "Fire Resistance",
            "Reduces incoming Fire-element magic damage.",
        )
    } else if tag.starts_with("Cold Resist") {
        (
            "Cold Resistance",
            "Reduces incoming Cold / Ice-element magic damage.",
        )
    } else if tag.starts_with("Lightning Resist") {
        (
            "Lightning Resistance",
            "Reduces incoming Lightning / Air-element magic damage.",
        )
    } else if tag.starts_with("Vampire") {
        (
            "Vampire (Lifesteal)",
            "Restores Health equal to a percentage of the physical damage you deal.",
        )
    } else if tag.starts_with("Reflection") {
        (
            "Damage Reflection",
            "Reflects a percentage of incoming melee damage back onto the attacker.",
        )
    } else if tag.starts_with("Soaking") {
        (
            "Mana Soaking",
            "Restores Mana from combat damage, helping sustain skills and spells during fights.",
        )
    } else {
        ("Gear Modifier", "Bonus granted by equipped gear.")
    }
}

fn parse_imbues(raw: &str) -> Vec<(String, String)> {
    let s = raw.trim();
    if s.is_empty() {
        return Vec::new();
    }
    // Split strings like "of Vampire +72 of Soaking +14" into individual imbues.
    let mut parts: Vec<String> = Vec::new();
    let stripped = s.strip_prefix("of ").unwrap_or(s);
    for chunk in stripped.split(" of ") {
        let c = chunk.trim();
        if !c.is_empty() {
            parts.push(c.to_string());
        }
    }

    parts
        .into_iter()
        .map(|entry| {
            // Split trailing "+72" / "-5" level token if present.
            if let Some(pos) = entry.rfind(' ') {
                let tail = entry[pos + 1..].trim();
                if (tail.starts_with('+') || tail.starts_with('-'))
                    && tail[1..].chars().all(|c| c.is_ascii_digit())
                {
                    return (entry[..pos].trim().to_string(), tail.to_string());
                }
            }
            (entry, String::new())
        })
        .collect()
}

fn imbue_tooltip(name: &str) -> (&'static str, &'static str) {
    match name.to_lowercase().as_str() {
        "gods" => (
            "Imbue: of Gods",
            "Forged weapon/armor suffix that grants Bonus Physical Damage. Higher +level increases the added damage.",
        ),
        "vampire" => (
            "Imbue: of Vampire",
            "Forged lifesteal suffix that grants Vampire %, restoring Health from physical damage dealt.",
        ),
        "soaking" => (
            "Imbue: of Soaking",
            "Forged mana-sustain suffix that grants Soaking %, restoring Mana during combat.",
        ),
        "reflection" => (
            "Imbue: of Reflection",
            "Forged defensive suffix that grants Reflection %, returning a portion of melee damage to attackers.",
        ),
        "quickness" | "agility" => (
            "Imbue: of Quickness / Agility",
            "Forged agility suffix that boosts Dexterity (DEX) for accuracy, evasion, and dagger/Backstab damage.",
        ),
        "lightness" => (
            "Imbue: of Lightness",
            "Forged mobility suffix that boosts Dexterity / combat agility and reduces item encumbrance.",
        ),
        "might" | "strength" | "power" | "titan" => (
            "Imbue: of Might / Power",
            "Forged physical suffix that increases Strength and/or Constitution for melee power and survivability.",
        ),
        "mind" | "understanding" | "wisdom" => (
            "Imbue: of Mind / Understanding",
            "Forged intellect suffix that increases Intelligence (INT) for Mana pool, spell accuracy, and magic defense.",
        ),
        "sorcery" => (
            "Imbue: of Sorcery",
            "Forged arcane suffix that increases Maximum Mana (MP) and spellcasting capacity.",
        ),
        "hatred" => (
            "Imbue: of Hatred",
            "Forged offensive magic suffix that increases Magic Damage for elemental and combat spells.",
        ),
        "mystic" => (
            "Imbue: of Mystic",
            "Forged regeneration suffix that grants Mana Regeneration (MP Regen) per tick.",
        ),
        "ice" | "cold" | "frost" => (
            "Imbue: of Ice",
            "Forged elemental ward suffix that grants Cold Resistance against Ice/Water magic.",
        ),
        "lightning" | "storm" | "air" => (
            "Imbue: of Lightning",
            "Forged elemental ward suffix that grants Lightning Resistance against Air/Lightning magic.",
        ),
        "fire" | "flame" => (
            "Imbue: of Fire",
            "Forged elemental ward suffix that grants Fire Resistance against Fire magic.",
        ),
        "life" | "health" | "blood" | "vitality" | "bear" => (
            "Imbue: of Life / Vitality",
            "Forged survivability suffix that increases Constitution and/or Maximum Health (HP).",
        ),
        "accuracy" | "precision" => (
            "Imbue: of Precision",
            "Forged combat suffix that increases Chance to Hit (CHTH) so attacks miss less often.",
        ),
        "defense" | "protection" | "shielding" | "stone" => (
            "Imbue: of Protection",
            "Forged defensive suffix that increases Armor Class (AC) or Damage Absorption (ABS).",
        ),
        _ => (
            "Forge Imbue / Enchant",
            "Imbue suffix forged onto this item. The +number indicates the imbue's upgrade tier; the final stat bonuses are shown in the pills below.",
        ),
    }
}

/// Distinct subtle tag for forged item imbues (`Vampire +72`), visually lighter than stat pills.
fn imbue_chip(ui: &mut Ui, name: &str, tier: &str) {
    let label = if tier.is_empty() {
        name.to_string()
    } else {
        format!("{name} {tier}")
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.clone(), FontId::proportional(11.0), BLUE);
    let size = galley.size() + Vec2::new(12.0, 4.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(5), tint(BLUE, 0.08));
    p.rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0_f32, tint(BLUE, 0.28)),
        StrokeKind::Inside,
    );
    p.galley(rect.center() - galley.size() / 2.0, galley, BLUE);

    let (title, desc) = imbue_tooltip(name);
    let sub = if tier.is_empty() {
        format!("of {name}")
    } else {
        format!("of {name} {tier}")
    };
    resp.on_hover_ui(|ui| {
        ui.set_max_width(280.0);
        label_nowrap(ui, RichText::new(title).strong().size(13.5).color(BLUE));
        ui.label(small(&sub, TEXT_DIM));
        ui.add_space(3.0);
        ui.label(small(desc, TEXT));
    });
}

fn modifier_pill(ui: &mut Ui, txt: &str, cat: &str) {
    let col = theme::stat_color(cat);
    let (title, desc) = modifier_tooltip(txt);
    pill(ui, txt, col).on_hover_ui(|ui| {
        ui.set_max_width(280.0);
        ui.horizontal(|ui| {
            label_nowrap(ui, RichText::new(title).strong().size(13.5).color(col));
        });
        ui.label(small(txt, TEXT_DIM));
        ui.add_space(3.0);
        ui.label(small(desc, TEXT));
    });
}

fn aggregate_stats(gear: &[GearItem]) -> GearStats {
    let mut totals = GearStats::default();
    for g in gear {
        totals.con += g.stats.con;
        totals.str_stat += g.stats.str_stat;
        totals.dex += g.stats.dex;
        totals.int_stat += g.stats.int_stat;
        totals.base_min_dam += g.stats.base_min_dam;
        totals.base_max_dam += g.stats.base_max_dam;
        totals.bonus_dam += g.stats.bonus_dam;
        totals.abs += g.stats.abs;
        totals.chth += g.stats.chth;
        totals.ac += g.stats.ac;
        totals.chtc += g.stats.chtc;
        totals.mag_dam += g.stats.mag_dam;
        totals.hp += g.stats.hp;
        totals.mp += g.stats.mp;
        totals.hp_regen += g.stats.hp_regen;
        totals.mp_regen += g.stats.mp_regen;
        totals.fire_res += g.stats.fire_res;
        totals.cold_res += g.stats.cold_res;
        totals.light_res += g.stats.light_res;
        totals.vampire += g.stats.vampire;
        totals.reflection += g.stats.reflection;
        totals.soaking += g.stats.soaking;
    }
    totals
}

impl TrackerApp {
    pub(crate) fn render_gear_tab(&mut self, ui: &mut Ui, snap: &GameSnapshot) {
        let total_weight: i32 = snap.gear.iter().map(|g| g.weight).sum();
        let enchanted_count = snap.gear.iter().filter(|g| !g.enchants.is_empty()).count();
        let lowest_dur = snap
            .gear
            .iter()
            .filter(|g| g.max_durability > 0)
            .min_by(|a, b| {
                let pa = a.durability as f32 / a.max_durability as f32;
                let pb = b.durability as f32 / b.max_durability as f32;
                pa.partial_cmp(&pb).unwrap_or(std::cmp::Ordering::Equal)
            });

        let totals = aggregate_stats(&snap.gear);
        let total_tags = totals.tags();

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);

                page_header(
                    ui,
                    "Equipped Gear",
                    &format!(
                        "{} of 12 slots filled  •  click {} on any item to check live market prices",
                        snap.gear.len(),
                        icons::GLOBE
                    ),
                    |_| {},
                );

                // 1. Summary Strip
                let (dur_val, dur_col) = match lowest_dur {
                    Some(low) => {
                        let pct = (low.durability as f32 / low.max_durability as f32 * 100.0)
                            .clamp(0.0, 100.0);
                        (format!("{pct:.0}% ({})", low.slot), durability_color(pct))
                    }
                    None => ("—".into(), TEXT_FAINT),
                };

                stat_strip(
                    ui,
                    &[
                        ("Slots", format!("{} / 12", snap.gear.len()), TEXT),
                        ("Weight", format!("{total_weight}"), TEXT_DIM),
                        ("Enchanted", format!("{enchanted_count}"), BLUE),
                        ("Lowest Dur", dur_val, dur_col),
                    ],
                );

                // 2. Aggregated Stat Pills
                if !total_tags.is_empty() {
                    card_titled(ui, "Total Gear Bonuses", |_| {}, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                            for (txt, cat) in &total_tags {
                                modifier_pill(ui, txt, cat);
                            }
                        });
                    });
                }

                // 3. Responsive Equipment Grid (all 12 canonical slots + any extra)
                let avail = ui.available_width();
                let cols = if avail >= 980.0 {
                    3
                } else if avail >= 580.0 {
                    2
                } else {
                    1
                };

                let mut slots: Vec<(String, Option<&GearItem>)> = CANONICAL_SLOTS
                    .iter()
                    .map(|(ord, name)| {
                        let item = snap.gear.iter().find(|g| g.slot_order == *ord);
                        ((*name).to_string(), item)
                    })
                    .collect();

                for g in &snap.gear {
                    if g.slot_order >= 12 {
                        slots.push((g.slot.clone(), Some(g)));
                    }
                }

                for chunk in slots.chunks(cols) {
                    ui.columns(cols, |columns| {
                        for (c_idx, (slot_name, item_opt)) in chunk.iter().enumerate() {
                            if let Some(item) = item_opt {
                                // Prefer raw in-game TJPEGImage directly from DarkSwords.exe memory!
                                let tex = self
                                    .reader
                                    .as_ref()
                                    .and_then(|r| r.get_cached_item_image(item.item_id))
                                    .and_then(|bytes| {
                                        self.item_icons.register_bytes(
                                            columns[c_idx].ctx(),
                                            item.item_id,
                                            &bytes,
                                        )
                                    })
                                    .or_else(|| self.item_icons.get_or_request(item.item_id));
                                render_gear_card(
                                    &mut columns[c_idx],
                                    item,
                                    tex,
                                    &mut self.pending,
                                );
                            } else {
                                render_empty_slot(&mut columns[c_idx], slot_name);
                            }
                        }
                    });
                }
            });
    }
}

fn render_gear_card(
    ui: &mut Ui,
    item: &GearItem,
    tex: Option<egui::TextureId>,
    actions: &mut Vec<UiAction>,
) {
    let dur_pct = if item.max_durability > 0 {
        (item.durability as f32 / item.max_durability as f32 * 100.0).clamp(0.0, 100.0)
    } else {
        100.0
    };
    card(ui, |ui| {
        let sc = slot_color(&item.slot);
        let icon = item_icon(&item.slot, &item.base_name);
        let display_name = if item.item_level > 0 {
            let suffix = format!(" [{}]", item.item_level);
            item.base_name
                .strip_suffix(&suffix)
                .unwrap_or(&item.base_name)
        } else {
            &item.base_name
        };

        // Native 75x75 in-game sprite on the left; item header, imbues & stats on the right
        ui.horizontal_top(|ui| {
            let icon_resp = item_icon_box(ui, tex, icon, sc);
            icon_resp.on_hover_ui(|ui| render_item_tooltip(ui, item, display_name, dur_pct));

            let right_w = ui.available_width().max(120.0);
            ui.allocate_ui(Vec2::new(right_w, 75.0), |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.horizontal(|ui| {
                        pill(ui, &item.slot, sc);
                        if item.is_artifact {
                            label_nowrap(
                                ui,
                                RichText::new(icons::STAR).size(13.0).strong().color(GOLD),
                            )
                            .on_hover_text("Enchanted / Artifact [*]");
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(ui, icons::GLOBE, "Search this item on darkswords.net")
                                .clicked()
                            {
                                actions.push(UiAction::WebSearch(item.base_name.clone()));
                            }
                            if item.item_level > 0 {
                                label_nowrap(
                                    ui,
                                    mono(format!("Lv.{}", item.item_level), TEXT_DIM),
                                );
                            }
                        });
                    });

                    ui.horizontal(|ui| {
                        label_trunc(
                            ui,
                            RichText::new(display_name).size(14.5).strong().color(TEXT),
                        )
                        .on_hover_ui(|ui| render_item_tooltip(ui, item, display_name, dur_pct));

                        if item.max_durability > 0 {
                            let dc = durability_color(dur_pct);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                label_nowrap(ui, mono(format!("{dur_pct:.0}%"), dc).size(11.5))
                                    .on_hover_text(format!(
                                        "Durability: {} / {} ({dur_pct:.1}%)",
                                        format_num(item.durability.max(0) as u64),
                                        format_num(item.max_durability.max(0) as u64)
                                    ));
                            });
                        }
                    });

                    // Imbues as hoverable chips
                    if !item.enchants.is_empty() {
                        let imbues = parse_imbues(&item.enchants);
                        if !imbues.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
                                for (name, tier) in &imbues {
                                    imbue_chip(ui, name, tier);
                                }
                            });
                        }
                    }

                    // Stat pills
                    let tags = item.stats.tags();
                    if !tags.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
                            for (txt, cat) in &tags {
                                modifier_pill(ui, txt, cat);
                            }
                        });
                    }
                });
            });
        });
    });
}

fn render_empty_slot(ui: &mut Ui, slot_name: &str) {
    egui::Frame::NONE
        .fill(Color32::from_rgb(0x13, 0x15, 0x1C))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x20, 0x24, 0x31)))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                pill(ui, slot_name, TEXT_FAINT);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    label_nowrap(ui, small("Empty slot", TEXT_FAINT));
                });
            });
        });
}
