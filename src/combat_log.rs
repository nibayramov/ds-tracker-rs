//! Combat log parsed from DarkSwords' live chat (`TdsChatView` runs, one message per run).
//! Measures real hit / Backstab / proc numbers so the Stats page can compare them with the
//! formula estimates in `stats/calc.rs`.

use std::collections::VecDeque;
use std::time::Instant;

/// One parsed combat message, from the player's point of view.
#[derive(Clone, Debug, PartialEq)]
pub enum CombatEvent {
    /// "You hit X for N HP." / "You hit for N HP and kill X."
    Hit { dmg: u64, kill: bool },
    /// "You miss X."
    Miss,
    /// "You sneak around and suddenly stab X for N HP." / "... kill X with your stab, that deals N damage."
    Backstab { dmg: u64, kill: bool },
    /// "You try to sneak behind X, but fail."
    BackstabFail,
    /// "Your swing makes a gaping wound on X." (Open Wounds proc)
    Wound,
    /// "X's wounds are bleeding, causing N damage."
    Bleed(u64),
    /// "You brutally massacre X!"
    Massacre,
    /// "You riposte the attack of X."
    Riposte,
    /// "You skillfully parry the attack of X."
    Parry,
    /// "You tumble away from X's special move (Name)."
    Tumble,
    /// "X misses you."
    MobMiss,
    /// "X hits you for N HP."
    Taken(u64),
    /// "Your damage shield reflects N damage."
    Reflect(u64),
    /// "Your vampire modifier draws N life from X."
    Vampire(u64),
    /// "Your understanding modifier draws N mana from X."
    ManaSteal(u64),
    /// "You receive N experience points."
    Exp(u64),
    /// "Your Heroic Shield dissipates."
    ShieldBroken,
}

/// Strip an optional "HH:MM:SS " prefix (copied chat text has it; memory runs do not).
fn strip_time(line: &str) -> &str {
    let s = line.trim();
    let b = s.as_bytes();
    if b.len() > 9
        && b[2] == b':'
        && b[5] == b':'
        && b[8] == b' '
        && b[..8].iter().enumerate().all(|(i, c)| i == 2 || i == 5 || c.is_ascii_digit())
    {
        s[9..].trim_start()
    } else {
        s
    }
}

/// First run of ASCII digits after `after` in `s`.
fn num_after(s: &str, after: &str) -> Option<u64> {
    let rest = &s[s.find(after)? + after.len()..];
    let digits: String = rest
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

pub fn parse_combat_line(line: &str) -> Option<CombatEvent> {
    let s = strip_time(line);
    // Player / clan chat: "[Name]: text"
    if s.starts_with('[') {
        return None;
    }
    use CombatEvent::*;
    if let Some(rest) = s.strip_prefix("You hit ") {
        if rest.starts_with("for ") {
            return Some(Hit { dmg: num_after(rest, "for")?, kill: rest.contains(" and kill ") });
        }
        return Some(Hit { dmg: num_after(rest, " for ")?, kill: false });
    }
    if s.starts_with("You sneak around and suddenly stab ") {
        return Some(Backstab { dmg: num_after(s, " for ")?, kill: false });
    }
    if s.starts_with("You sneak around and kill ") {
        return Some(Backstab { dmg: num_after(s, "that deals")?, kill: true });
    }
    if s.starts_with("You try to sneak behind ") {
        return Some(BackstabFail);
    }
    if s.starts_with("You miss ") {
        return Some(Miss);
    }
    if s.starts_with("Your swing makes a gaping wound on ") {
        return Some(Wound);
    }
    if s.contains("'s wounds are bleeding, causing ") {
        return Some(Bleed(num_after(s, "causing")?));
    }
    if s.starts_with("You brutally massacre ") {
        return Some(Massacre);
    }
    if s.starts_with("You riposte the attack of ") {
        return Some(Riposte);
    }
    if s.starts_with("You skillfully parry the attack of ") {
        return Some(Parry);
    }
    if s.starts_with("You tumble away from ") {
        return Some(Tumble);
    }
    if s.starts_with("Your damage shield reflects ") {
        return Some(Reflect(num_after(s, "reflects")?));
    }
    if s.starts_with("Your vampire modifier draws ") {
        return Some(Vampire(num_after(s, "draws")?));
    }
    if s.starts_with("Your understanding modifier draws ") {
        return Some(ManaSteal(num_after(s, "draws")?));
    }
    if s.starts_with("You receive ") && s.contains(" experience points") {
        return Some(Exp(num_after(s, "receive")?));
    }
    if s.starts_with("Your Heroic Shield dissipates") {
        return Some(ShieldBroken);
    }
    if s.ends_with(" misses you.") && !s.starts_with("You") {
        return Some(MobMiss);
    }
    if s.contains(" hits you for ") && !s.starts_with("You") {
        return Some(Taken(num_after(s, " hits you for ")?));
    }
    None
}

/// Running min / max / sum of a damage figure.
#[derive(Clone, Debug, Default)]
pub struct DmgStat {
    pub n: u64,
    pub sum: u64,
    pub min: u64,
    pub max: u64,
}

impl DmgStat {
    fn add(&mut self, v: u64) {
        self.min = if self.n == 0 { v } else { self.min.min(v) };
        self.max = self.max.max(v);
        self.n += 1;
        self.sum += v;
    }
    pub fn avg(&self) -> f32 {
        if self.n == 0 { 0.0 } else { self.sum as f32 / self.n as f32 }
    }
}

fn pct(a: u64, b: u64) -> f32 {
    if b == 0 { 0.0 } else { a as f32 * 100.0 / b as f32 }
}

/// Session totals measured from the chat log.
#[derive(Clone, Debug, Default)]
pub struct CombatLog {
    pub hits: DmgStat,
    pub misses: u64,
    pub backstabs: DmgStat,
    /// Backstabs that did not kill: full damage, not capped by the mob's remaining HP.
    pub backstabs_full: DmgStat,
    pub backstab_fails: u64,
    pub bleeds: DmgStat,
    pub wounds: u64,
    pub massacres: u64,
    pub ripostes: u64,
    pub parries: u64,
    pub tumbles: u64,
    pub mob_misses: u64,
    pub taken: DmgStat,
    pub reflected: u64,
    pub vampire: u64,
    pub mana_steal: u64,
    pub exp: u64,
    pub kills: u64,
    pub shield_breaks: u64,
    pub started: Option<Instant>,
    pub last_event: Option<Instant>,
    /// Recent parsed combat lines (newest last).
    pub recent: VecDeque<String>,
}

const RECENT_MAX: usize = 40;
/// Normal hits needed before measured numbers replace the formula estimates.
pub const MIN_SAMPLES: u64 = 10;

impl CombatLog {
    pub fn push_line(&mut self, line: &str) -> bool {
        let Some(ev) = parse_combat_line(line) else {
            return false;
        };
        self.apply(&ev);
        let now = Instant::now();
        self.started.get_or_insert(now);
        self.last_event = Some(now);
        if self.recent.len() >= RECENT_MAX {
            self.recent.pop_front();
        }
        self.recent.push_back(strip_time(line).to_string());
        true
    }

    pub fn apply(&mut self, ev: &CombatEvent) {
        use CombatEvent::*;
        match *ev {
            Hit { dmg, kill } => {
                self.hits.add(dmg);
                self.kills += kill as u64;
            }
            Miss => self.misses += 1,
            Backstab { dmg, kill } => {
                self.backstabs.add(dmg);
                if !kill {
                    self.backstabs_full.add(dmg);
                }
                self.kills += kill as u64;
            }
            BackstabFail => self.backstab_fails += 1,
            Wound => self.wounds += 1,
            Bleed(d) => self.bleeds.add(d),
            Massacre => self.massacres += 1,
            Riposte => self.ripostes += 1,
            Parry => self.parries += 1,
            Tumble => self.tumbles += 1,
            MobMiss => self.mob_misses += 1,
            Taken(d) => self.taken.add(d),
            Reflect(d) => self.reflected += d,
            Vampire(d) => self.vampire += d,
            ManaSteal(d) => self.mana_steal += d,
            Exp(d) => self.exp += d,
            ShieldBroken => self.shield_breaks += 1,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.started.is_none()
    }

    /// Normal swings that landed / all swings (misses are rare vs mobs).
    pub fn hit_rate_pct(&self) -> f32 {
        pct(self.hits.n, self.hits.n + self.misses)
    }
    pub fn backstab_rate_pct(&self) -> f32 {
        pct(self.backstabs.n, self.backstabs.n + self.backstab_fails)
    }
    /// Open Wounds procs per swing (normal hits and Backstabs both can open wounds).
    pub fn wound_rate_pct(&self) -> f32 {
        pct(self.wounds, self.hits.n + self.backstabs.n)
    }
    /// Combat rounds with a normal swing: every hit line minus the extra riposte hits.
    pub fn swing_rounds(&self) -> u64 {
        self.hits.n.saturating_sub(self.ripostes).max(1)
    }
    /// Measured normal damage per round (main swing + riposte + massacre), once there is data.
    pub fn round_avg(&self) -> Option<f32> {
        (self.hits.n >= MIN_SAMPLES).then(|| self.hits.sum as f32 / self.swing_rounds() as f32)
    }
    /// Measured full Backstab damage (min, avg, max), once there is data.
    pub fn backstab_measured(&self) -> Option<(f32, f32, f32)> {
        let b = &self.backstabs_full;
        (b.n >= 3).then(|| (b.min as f32, b.avg(), b.max as f32))
    }
    pub fn massacre_rate_pct(&self) -> f32 {
        pct(self.massacres, self.hits.n)
    }
    /// Mob melee attacks seen: hits + misses + parries.
    pub fn mob_attacks(&self) -> u64 {
        self.taken.n + self.mob_misses + self.parries
    }
    pub fn mob_hit_rate_pct(&self) -> f32 {
        pct(self.taken.n, self.mob_attacks())
    }
    pub fn parry_rate_pct(&self) -> f32 {
        pct(self.parries, self.mob_attacks())
    }
    pub fn riposte_rate_pct(&self) -> f32 {
        pct(self.ripostes, self.mob_attacks())
    }
    pub fn damage_dealt(&self) -> u64 {
        self.hits.sum + self.backstabs.sum + self.bleeds.sum + self.reflected
    }
    pub fn active_secs(&self) -> f32 {
        match (self.started, self.last_event) {
            (Some(a), Some(b)) => b.duration_since(a).as_secs_f32().max(1.0),
            _ => 0.0,
        }
    }
    pub fn dps(&self) -> f32 {
        let t = self.active_secs();
        if t <= 0.0 { 0.0 } else { self.damage_dealt() as f32 / t }
    }
    pub fn exp_per_hour(&self) -> f32 {
        let t = self.active_secs();
        if t <= 0.0 { 0.0 } else { self.exp as f32 * 3600.0 / t }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use CombatEvent::*;

    #[test]
    fn parses_sample_fight_lines() {
        let cases: &[(&str, Option<CombatEvent>)] = &[
            ("23:23:06 You hit Serpent Shaman for 21098 HP.", Some(Hit { dmg: 21098, kill: false })),
            ("You hit for 19424 HP and kill Serpent Shaman.", Some(Hit { dmg: 19424, kill: true })),
            ("You sneak around and suddenly stab Sea Dragon for 366273 HP.", Some(Backstab { dmg: 366273, kill: false })),
            ("You sneak around and kill Sokar with your stab, that deals 50524 damage.", Some(Backstab { dmg: 50524, kill: true })),
            ("You try to sneak behind Scylla, but fail.", Some(BackstabFail)),
            ("Your swing makes a gaping wound on Sea Dragon.", Some(Wound)),
            ("Sea Dragon's wounds are bleeding, causing 97772 damage.", Some(Bleed(97772))),
            ("You brutally massacre Sea Dragon!", Some(Massacre)),
            ("You riposte the attack of Scylla.", Some(Riposte)),
            ("You skillfully parry the attack of Hydra.", Some(Parry)),
            ("You tumble away from Serpent Shaman's special move (Bloody Carnage).", Some(Tumble)),
            ("Serpent Shaman misses you.", Some(MobMiss)),
            ("Sea Dragon hits you for 6783 HP.", Some(Taken(6783))),
            ("Your damage shield reflects 476 damage.", Some(Reflect(476))),
            ("Your vampire modifier draws 843 life from Serpent Shaman.", Some(Vampire(843))),
            ("Your understanding modifier draws 632 mana from Serpent Shaman.", Some(ManaSteal(632))),
            ("You receive 8484 experience points.", Some(Exp(8484))),
            ("Your Heroic Shield dissipates.", Some(ShieldBroken)),
            ("23:23:31 [Imash]: салам", None),
            ("Sea Dragon's wounds have stopped bleeding.", None),
            ("You loot the corpse of Hydra and pick Hydras Head.", None),
            ("Wise Elder leaves east.", None),
        ];
        for (line, want) in cases {
            assert_eq!(&parse_combat_line(line), want, "{line}");
        }
    }

    #[test]
    fn aggregates_rates() {
        let mut log = CombatLog::default();
        for l in [
            "You sneak around and suddenly stab Hydra for 117360 HP.",
            "You try to sneak behind Scylla, but fail.",
            "You hit Hydra for 24736 HP.",
            "Your swing makes a gaping wound on Hydra.",
            "You hit for 24418 HP and kill Hydra.",
            "Hydra hits you for 4000 HP.",
            "Hydra misses you.",
            "You skillfully parry the attack of Hydra.",
            "[Imash]: hi",
        ] {
            log.push_line(l);
        }
        assert_eq!(log.backstab_rate_pct(), 50.0);
        assert_eq!(log.hits.n, 2);
        assert_eq!(log.kills, 1);
        // 1 wound over 2 hits + 1 backstab
        assert!((log.wound_rate_pct() - 100.0 / 3.0).abs() < 0.01);
        assert_eq!(log.backstabs_full.n, 1);
        assert_eq!(log.round_avg(), None);
        assert_eq!(log.mob_attacks(), 3);
        assert_eq!(log.recent.len(), 8);
    }
}
