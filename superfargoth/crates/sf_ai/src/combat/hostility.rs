//! Who an actor will fight (ai-combat.md "Hostility", `AI15a`): **state**, never a score. Only the writers named by
//! [`HostileReason`] add an entry (no escalation ladder: comfort, needs and failed lawful options never do).
//!
//! - [`Hostilities`]: a bounded list per actor, one entry per target in target order. A full list evicts its weakest
//!   entry (lowest threat, then the longest unseen, then the highest target) for a newcomer.
//! - **Hit**: [`Hostilities::hit`] adds or refreshes an [`HostileReason::Attacked`] entry and raises its threat by the
//!   damage fraction; whether a victim fights back at all is [`answer_attack`] (the `attacked` concern row and the
//!   victim's temperament).
//! - **Forget and decay** ([`Hostilities::tick`]): an entry unseen for `forget_s` is dropped; threat halves every
//!   `threat_half_s`. A yielded or dead target is dropped at once ([`Hostilities::drop_target`]).
//! - **Saved** in the AI section (v6): an actor you attacked is still hostile after a reload (`OpenMW` saves its
//!   `AiCombat` packages).

use serde::{Deserialize, Serialize};
use sf_ids::ActorKey;

use super::CombatConfig;
use crate::concern_rules::{ConcernRelation, ConcernRules, Rung};
use crate::ids::ConcernKindId;
use crate::perception::{PerceptClock, PerceptTarget};
use crate::temperament::TemperamentId;

/// Why an actor is hostile to a target (ai-combat.md "Hostility").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostileReason {
    /// The target hit it.
    Attacked,
    /// An ally's shout named the target (alert sharing, `AI36b`).
    AllyCalled { by: ActorKey },
    /// The host's on-sight rule (the game's aggression rating).
    Rating,
    /// A script or quest ordered the fight.
    Script,
    /// The host's own reason (a wanted culprit, a faction war).
    Host,
}

/// One target an actor is hostile to.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hostile {
    pub target: PerceptTarget,
    /// The first reason (a later one never replaces it).
    pub reason: HostileReason,
    /// Perception tick the entry was made.
    pub since_tick: u64,
    /// Harm taken from it, in max-health fractions, decayed by half-life.
    pub threat: f32,
    /// Perception tick it was last seen, heard of or hit by.
    pub last_seen_tick: u64,
}

/// An actor's hostile targets (module docs), in target order.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Hostilities {
    entries: Vec<Hostile>,
    /// The tick threat was last decayed to.
    decayed_tick: u64,
}

/// How a victim answers a hit (ai-combat.md "Hostility").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttackAnswer {
    /// Fight back: the attacker becomes an `Attacked` hostile.
    FightBack,
    /// Get away (flight, `AI37`).
    Flee,
    /// Neither: cower, only awareness rises.
    Cower,
}

/// How a victim of `temperament` answers being hit: the `attacked` row for its owner (`attacked`, the kind's id in
/// `rules`) bent by its temperament. Confront fights back, Flee or Report gets away, any other rung cowers.
#[must_use]
pub fn answer_attack(rules: &ConcernRules, attacked: ConcernKindId, temperament: Option<TemperamentId>) -> AttackAnswer {
    let rung = rules.temperaments().apply(temperament, rules.rung(attacked, ConcernRelation::Owner, true));
    match rung {
        Rung::Confront => AttackAnswer::FightBack,
        Rung::Flee | Rung::Report => AttackAnswer::Flee,
        Rung::Ignore | Rung::Glance | Rung::Bark | Rung::Investigate | Rung::Tidy => AttackAnswer::Cower,
    }
}

impl Hostilities {
    /// Its entries, in target order.
    pub fn iter(&self) -> impl Iterator<Item = &Hostile> {
        self.entries.iter()
    }

    /// The entry for `target`, if hostile to it.
    #[must_use]
    pub fn get(&self, target: PerceptTarget) -> Option<&Hostile> {
        self.find(target).ok().map(|i| &self.entries[i])
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn find(&self, target: PerceptTarget) -> Result<usize, usize> {
        self.entries.binary_search_by(|h| h.target.cmp(&target))
    }

    /// Becomes hostile to `target` for `reason` at `now` (an existing entry keeps its reason and is refreshed as
    /// seen). Returns the entry's index, or `None` when `max_hostile` is 0.
    pub fn add(&mut self, target: PerceptTarget, reason: HostileReason, now: PerceptClock, cfg: &CombatConfig) -> Option<usize> {
        if let Ok(i) = self.find(target) {
            self.entries[i].last_seen_tick = self.entries[i].last_seen_tick.max(now.tick);
            return Some(i);
        }
        if cfg.max_hostile == 0 {
            return None;
        }
        while self.entries.len() >= cfg.max_hostile as usize {
            self.evict_weakest();
        }
        if self.entries.is_empty() {
            self.decayed_tick = now.tick;
        }
        // The eviction moved indices: look the slot up again.
        let at = self.find(target).err()?;
        self.entries.insert(at, Hostile { target, reason, since_tick: now.tick, threat: 0.0, last_seen_tick: now.tick });
        Some(at)
    }

    /// `by` hit this actor for `damage_frac` of its max health (ai-combat.md: threat += damage / max health).
    pub fn hit(&mut self, by: PerceptTarget, damage_frac: f32, now: PerceptClock, cfg: &CombatConfig) {
        if let Some(i) = self.add(by, HostileReason::Attacked, now, cfg) {
            let e = &mut self.entries[i];
            if damage_frac.is_finite() {
                e.threat += damage_frac.max(0.0);
            }
            e.last_seen_tick = e.last_seen_tick.max(now.tick);
        }
    }

    /// `target` was seen (or heard of) at `now`: its forget clock restarts.
    pub fn seen(&mut self, target: PerceptTarget, now: PerceptClock) {
        if let Ok(i) = self.find(target) {
            let e = &mut self.entries[i];
            e.last_seen_tick = e.last_seen_tick.max(now.tick);
        }
    }

    /// Drops `target` (it yielded or died); true if it was there.
    pub fn drop_target(&mut self, target: PerceptTarget) -> bool {
        match self.find(target) {
            Ok(i) => {
                self.entries.remove(i);
                true
            }
            Err(_) => false,
        }
    }

    /// Moves every clock reading to `now_tick` (a load: the perception clock is per session, so a saved tick means
    /// nothing in the next one). Each entry counts as seen at the load, so a reload never forgets a fight at once.
    pub fn rebase(&mut self, now_tick: u64) {
        for e in &mut self.entries {
            e.since_tick = now_tick;
            e.last_seen_tick = now_tick;
        }
        self.decayed_tick = now_tick;
    }

    /// Decays threat to `now` and forgets entries unseen for `forget_s`; returns the forgotten targets.
    pub fn tick(&mut self, now: PerceptClock, cfg: &CombatConfig) -> Vec<PerceptTarget> {
        let dt = seconds(self.decayed_tick, now);
        if dt > 0.0 && cfg.threat_half_s > 0.0 {
            let keep = (-dt / cfg.threat_half_s).exp2();
            for e in &mut self.entries {
                e.threat *= keep;
            }
        }
        self.decayed_tick = self.decayed_tick.max(now.tick);
        let mut forgotten = Vec::new();
        self.entries.retain(|e| {
            let gone = seconds(e.last_seen_tick, now) >= cfg.forget_s;
            if gone {
                forgotten.push(e.target);
            }
            !gone
        });
        forgotten
    }

    fn evict_weakest(&mut self) {
        let weakest = self
            .entries
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                a.threat
                    .total_cmp(&b.threat)
                    .then(a.last_seen_tick.cmp(&b.last_seen_tick))
                    .then(b.target.cmp(&a.target))
            })
            .map(|(i, _)| i);
        if let Some(i) = weakest {
            self.entries.remove(i);
        }
    }
}

/// Seconds from tick `earlier` to `now` (0 if `earlier` is later).
#[allow(clippy::cast_precision_loss)] // tick deltas are small; f32 seconds suffice
fn seconds(earlier: u64, now: PerceptClock) -> f32 {
    now.tick.saturating_sub(earlier) as f32 * now.tick_s
}
