//! Poise (combat.md "Poise", C3a; decision 2, owner Q2: heavy armour shrugs off light hits): one
//! system for players, NPCs, creatures and bosses, replacing "every unguarded hit staggers".
//!
//! A fighter with a poise pool (`Vitals::poise`) takes poise damage from each unguarded hit (the
//! rules' `Outcome::defender.poise`). While the pool holds, the hit only flinches (`Additive`); when
//! it empties, the hit breaks it: the fighter's `break_tier`, else the hit's tier one step up, a
//! knockdown when the hit overflows the pool by a share of its maximum. A break refills the pool and
//! leaves the fighter `poise_broken` for a while (riposte-eligible). A fighter without a pool (a
//! dummy, classic rules) reacts at the row's tier as before. Hyper-armour is a move's `armor`
//! window scaling the poise damage it takes. Regeneration starts `regen_delay` after the last
//! poise damage, through `CombatRules::regen` (`RegenState::Poise`).

use serde::{Deserialize, Serialize};
use sf_tunables::{Def, Net, Unit, def};

use crate::fighter::Pool;
use crate::react::Tier;

pub const PER_MV: Def<f32> = def!(float "combat.poise.per_mv" = 10.0)
    .range(0.0, 100.0)
    .help("Poise damage per unit of motion value, for hit rows that author no poise")
    .net(Net::Gameplay);

pub const REGEN_DELAY: Def<f32> = def!(float "combat.poise.regen_delay_s" = 2.0)
    .range(0.5, 5.0)
    .unit(Unit::Seconds)
    .help("Poise regeneration starts this long after the last poise damage (a fighter's default)")
    .net(Net::Gameplay);

pub const REGEN_PER_S: Def<f32> = def!(float "combat.poise.regen_per_s" = 0.25)
    .range(0.05, 1.0)
    .help("Poise regeneration, share of the maximum per second (a fighter's default)")
    .net(Net::Gameplay);

pub const BROKEN_S: Def<f32> = def!(float "combat.poise.broken_s" = 1.0)
    .range(0.3, 3.0)
    .unit(Unit::Seconds)
    .help("After a poise break the fighter stays poise-broken (riposte-eligible) this long")
    .net(Net::Gameplay);

pub const KNOCKDOWN_OVERFLOW: Def<f32> = def!(float "combat.poise.knockdown_overflow" = 0.5)
    .range(0.0, 2.0)
    .help("A breaking hit whose poise damage exceeds what was left by this share of the maximum knocks down")
    .net(Net::Gameplay);

/// The framework's poise tunables (`combat.poise.*`), read where the content loads them.
pub const TUNABLES: [&Def<f32>; 5] = [&PER_MV, &REGEN_DELAY, &REGEN_PER_S, &BROKEN_S, &KNOCKDOWN_OVERFLOW];

/// The pipeline's poise numbers (`Movesets::poise`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PoiseTuning {
    pub per_mv: f32,
    pub broken_s: f32,
    pub knockdown_overflow: f32,
}

impl Default for PoiseTuning {
    fn default() -> Self {
        Self { per_mv: PER_MV.default_value(), broken_s: BROKEN_S.default_value(), knockdown_overflow: KNOCKDOWN_OVERFLOW.default_value() }
    }
}

/// A fighter's poise behaviour (the pool's maximum is `Vitals::poise`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PoiseSpec {
    /// A break plays this tier (a boss's stance break: `Knockdown`); `None`: the hit's tier one up, at most `Large`.
    pub break_tier: Option<Tier>,
    /// Seconds after the last poise damage before regeneration.
    pub regen_delay: f32,
    /// Regeneration, share of the maximum per second.
    pub regen_per_s: f32,
}

impl Default for PoiseSpec {
    fn default() -> Self {
        Self { break_tier: None, regen_delay: REGEN_DELAY.default_value(), regen_per_s: REGEN_PER_S.default_value() }
    }
}

/// What an unguarded hit did to the defender's poise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PoiseResult {
    /// No pool: the row's tier (at least the fighter's `min_tier`).
    NoPool(Tier),
    /// The pool held: a flinch.
    Held,
    /// The pool broke: this tier plays.
    Broken(Tier),
}

impl PoiseResult {
    /// The reaction tier.
    pub fn tier(self) -> Tier {
        match self {
            Self::NoPool(t) | Self::Broken(t) => t,
            Self::Held => Tier::Additive,
        }
    }
}

/// The escalation: `pool` before the hit, `damage` the hit's poise damage (positive), `row` its
/// tier. A pool that ends at 0 or below breaks. Only how far below it ends knocks down (`knockdown_overflow`), never the kind of
/// attack: the step up stops at `Large` (owner 2026-12-26).
pub fn escalate(pool: Option<Pool>, damage: f32, row: Tier, min_tier: Tier, spec: &PoiseSpec, tuning: &PoiseTuning) -> PoiseResult {
    let base = row.max(min_tier);
    let Some(pool) = pool else { return PoiseResult::NoPool(base) };
    let damage = damage.max(0.0);
    if pool.cur - damage > 0.0 {
        return PoiseResult::Held;
    }
    let mut tier = spec.break_tier.unwrap_or_else(|| base.raise().min(Tier::Large.max(base)));
    if damage - pool.cur > tuning.knockdown_overflow * pool.max {
        tier = tier.max(Tier::Knockdown);
    }
    PoiseResult::Broken(tier)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn esc(cur: f32, damage: f32, row: Tier, break_tier: Option<Tier>) -> PoiseResult {
        let spec = PoiseSpec { break_tier, ..PoiseSpec::default() };
        escalate(Some(Pool { cur, max: 40.0 }), damage, row, Tier::Small, &spec, &PoiseTuning::default())
    }

    #[test]
    fn no_pool_keeps_the_row_tier_at_least_min_tier() {
        let t = PoiseTuning::default();
        let s = PoiseSpec::default();
        assert_eq!(escalate(None, 50.0, Tier::Medium, Tier::Small, &s, &t), PoiseResult::NoPool(Tier::Medium));
        assert_eq!(escalate(None, 50.0, Tier::Additive, Tier::Small, &s, &t), PoiseResult::NoPool(Tier::Small));
    }

    #[test]
    fn a_holding_pool_flinches_and_a_break_steps_one_tier_up() {
        assert_eq!(esc(40.0, 10.0, Tier::Large, None), PoiseResult::Held);
        assert_eq!(esc(10.5, 10.0, Tier::Small, None).tier(), Tier::Additive);
        // Exactly empty breaks.
        assert_eq!(esc(10.0, 10.0, Tier::Small, None), PoiseResult::Broken(Tier::Medium));
        // min_tier Small lifts an Additive row before the step.
        assert_eq!(esc(5.0, 10.0, Tier::Additive, None), PoiseResult::Broken(Tier::Medium));
        assert_eq!(esc(5.0, 10.0, Tier::Medium, None), PoiseResult::Broken(Tier::Large));
        assert_eq!(esc(5.0, 10.0, Tier::Large, None), PoiseResult::Broken(Tier::Large), "a heavy that empties it staggers");
        assert_eq!(esc(5.0, 25.5, Tier::Large, None), PoiseResult::Broken(Tier::Knockdown), "far below empty it knocks down");
        assert_eq!(esc(5.0, 10.0, Tier::Knockdown, None), PoiseResult::Broken(Tier::Knockdown));
    }

    #[test]
    fn break_tier_and_overflow() {
        // A boss's stance break.
        assert_eq!(esc(5.0, 10.0, Tier::Small, Some(Tier::Knockdown)), PoiseResult::Broken(Tier::Knockdown));
        assert_eq!(esc(5.0, 10.0, Tier::Small, Some(Tier::Large)), PoiseResult::Broken(Tier::Large));
        // Overflow 20 = 0.5 x 40 is not past it; 20.5 is.
        assert_eq!(esc(5.0, 25.0, Tier::Small, None), PoiseResult::Broken(Tier::Medium));
        assert_eq!(esc(5.0, 25.5, Tier::Small, None), PoiseResult::Broken(Tier::Knockdown));
        assert_eq!(esc(5.0, 25.5, Tier::Small, Some(Tier::Medium)), PoiseResult::Broken(Tier::Knockdown));
    }
}
