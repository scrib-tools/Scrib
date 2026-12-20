//! Morrowind's lock rules (crime-adapter.md "Locks and traps (A5)"): [`MwLockRules`], the game's
//! whole part of the pick seam. The challenge kinds and slots stay the framework's records.
//!
//! Ported from `OpenMW` (GPL-3.0, fine in this repo) at commit `ca5e2576`:
//! `apps/openmw/mwmechanics/security.cpp` 19-27 (the picker's stats), 29-77 (`pickLock`), 79-128
//! (`probeTrap`), and `apps/openmw/mwmechanics/creaturestats.cpp` 39-54 (`getFatigueTerm`).
//!
//! - **Pick term** `x = (0.2 Agility + 0.1 Luck + Security) x quality x fatigueTerm + fPickLockMult x
//!   level` ([`MwLockRules::pick_term`]); a lock at level `<= 0` cannot be picked (`security.cpp`
//!   34: its term is `-inf`).
//! - **Chance**: `x <= 0` is `Impossible` (`sLockImpossible`); else the roll `roll0to99 <= x`
//!   succeeds, so the chance is `min(100, floor(x) + 1)` percent: the exact odds of the integer
//!   roll, for the framework's continuous `roll < chance`.
//! - **Probe term** `x = ((0.2 Agility + 0.1 Luck + Security) + fTrapCostMult x trapSpellCost) x
//!   quality x fatigueTerm`: the cost is added before the multiply (`security.cpp` 101-103). The
//!   host passes the trap spell's cost as `ProbeIn::difficulty`.
//! - **Fatigue term** `fFatigueBase - fFatigueMult x (1 - current / max)`, the ratio 1 when the max
//!   floors to 0.
//! - Tiers and force hp are the framework's (`lock.tier_levels`, `lock.hp_per_level`, bound by the
//!   host into [`LockConfig`]): Morrowind has no tiers of its own; the Modern prompt shows the five.
//! - One use per attempt (`setCharge(--uses)`); a pick that unlocks raises Security's
//!   `Security_PickLock` use, a probe that disarms its `Security_DisarmTrap` use
//!   ([`crate::security_use_kind`]).

use sf_crime::{
    AttemptKind, Chance, LockConfig, LockOutcome, LockRules, LockTier, PickIn, ProbeIn, SkillUse, StandardLockRules,
    StatId, StatView, Tool,
};

use crate::MwCrimeGmst;

/// The stats a pick and a probe read (`Security::Security`): their ids in the game's stat table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MwSecurityStats {
    pub agility: StatId,
    pub luck: StatId,
    /// The Security skill: read by the terms, raised by a success.
    pub security: StatId,
    /// Current fatigue.
    pub fatigue: StatId,
    /// Modified maximum fatigue.
    pub fatigue_max: StatId,
}

/// `security.cpp` 51 and 101: the attribute weights of the Security term (formula constants).
const AGILITY_WEIGHT: f32 = 0.2; // tunables: const (ported formula weight, security.cpp 51)
const LUCK_WEIGHT: f32 = 0.1; // tunables: const (ported formula weight, security.cpp 51)

/// Morrowind's pick and probe rules (module docs).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MwLockRules {
    pub gmst: MwCrimeGmst,
    pub stats: MwSecurityStats,
    /// The framework's tiers and force hp (the host's bound tunables); its `skill` is ignored.
    pub config: LockConfig,
}

impl MwLockRules {
    fn stat(view: &StatView, stat: StatId) -> f32 {
        view.get(stat).unwrap_or(0.0)
    }

    /// `getFatigueTerm` over the view's current and maximum fatigue.
    #[must_use]
    pub fn fatigue_term(&self, view: &StatView) -> f32 {
        let max = Self::stat(view, self.stats.fatigue_max);
        let current = Self::stat(view, self.stats.fatigue);
        let normalised = if max.floor() == 0.0 { 1.0 } else { (current / max).max(0.0) };
        self.gmst.fatigue_base - self.gmst.fatigue_mult * (1.0 - normalised)
    }

    /// `0.2 Agility + 0.1 Luck + Security`.
    fn skill_term(&self, view: &StatView) -> f32 {
        AGILITY_WEIGHT * Self::stat(view, self.stats.agility)
            + LUCK_WEIGHT * Self::stat(view, self.stats.luck)
            + Self::stat(view, self.stats.security)
    }

    /// `probeTrap`'s `x`; `difficulty` is the trap spell's cost.
    #[must_use]
    pub fn probe_term(&self, i: &ProbeIn<'_>) -> f32 {
        (self.skill_term(&i.prober) + self.gmst.trap_cost_mult * i.difficulty)
            * i.tool.quality
            * self.fatigue_term(&i.prober)
    }
}

/// The roll `roll0to99 <= x` as a percent chance (module docs).
fn chance(x: f32) -> Chance {
    if x <= 0.0 { Chance::Impossible } else { Chance::Percent((x.floor() + 1.0).min(100.0)) }
}

impl LockRules for MwLockRules {
    #[allow(clippy::cast_precision_loss)] // lock levels are small
    fn pick_term(&self, i: &PickIn<'_>) -> f32 {
        if i.lock.level <= 0 {
            return f32::NEG_INFINITY;
        }
        self.skill_term(&i.picker) * i.tool.quality * self.fatigue_term(&i.picker)
            + self.gmst.pick_lock_mult * i.lock.level as f32
    }

    fn pick_chance(&self, i: &PickIn<'_>) -> Chance {
        chance(self.pick_term(i))
    }

    fn probe_chance(&self, i: &ProbeIn<'_>) -> Chance {
        chance(self.probe_term(i))
    }

    fn tier(&self, level: i32) -> LockTier {
        StandardLockRules(self.config).tier(level)
    }

    fn max_hp(&self, level: i32) -> u32 {
        StandardLockRules(self.config).max_hp(level)
    }

    fn tool_wear(&self, _tool: &Tool) -> u32 {
        1
    }

    fn skill_use(&self, kind: AttemptKind, outcome: LockOutcome) -> Option<SkillUse> {
        let earned = matches!(
            (kind, outcome),
            (AttemptKind::Pick, LockOutcome::Unlocked) | (AttemptKind::Probe, LockOutcome::Disarmed)
        );
        earned.then_some(SkillUse { skill: self.stats.security, attempt: kind })
    }
}
