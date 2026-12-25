//! Fighters, vitals and the per-character fight state (combat.md "Fighter and vitals").

use serde::{Deserialize, Serialize};
use sf_action::{CharacterId, ClassSet, ClockTime, MovesetKey, RuleKey, TargetId, Tick};
use smallvec::SmallVec;

use crate::hitstop::HitStop;
use crate::poise::PoiseSpec;
use crate::react::Tier;
use crate::rules::{PoolDelta, SwingPlan};
use crate::shape::{HurtShape, WeaponShape};

/// A bounded pool.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pool {
    pub cur: f32,
    pub max: f32,
}

impl Pool {
    pub fn full(max: f32) -> Self {
        Self { cur: max, max }
    }

    /// Adds `d`, clamped to `0..=max` (an overdraw stops at 0).
    pub fn add(&mut self, d: f32) {
        if d.is_finite() {
            self.cur = (self.cur + d).clamp(0.0, self.max);
        }
    }
}

/// The pools the framework knows; other pools stay content-side (`Outcome::events`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Vitals {
    pub health: Pool,
    pub stamina: Pool,
    pub poise: Option<Pool>,
}

impl Vitals {
    pub fn apply(&mut self, d: PoolDelta) {
        self.health.add(d.health);
        self.stamina.add(d.stamina);
        if let Some(p) = &mut self.poise {
            p.add(d.poise);
        }
    }
}

/// Offence numbers the content fills (classic rules ignore them).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Offense {
    pub attack: f32,
}

/// Defence numbers the content fills.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Defense {
    /// Share of damage absorbed, 0..1.
    pub absorb: f32,
    pub guard_absorb: f32,
    pub guard_stability: f32,
}

/// One combatant (the shell's `Combatant` component wraps it).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fighter {
    pub id: CharacterId,
    pub moveset: MovesetKey,
    pub vitals: Vitals,
    pub weapon: WeaponShape,
    pub hurt: HurtShape,
    pub offense: Offense,
    pub defense: Defense,
    pub hostile: bool,
    /// The least an unguarded hit staggers without a poise pool, and the base a poise break
    /// steps up from (player `Small`).
    pub min_tier: Tier,
    /// Poise behaviour (C3a; the pool is `vitals.poise`).
    pub poise: PoiseSpec,
}

impl Fighter {
    pub fn dead(&self) -> bool {
        self.vitals.health.cur <= 0.0
    }
}

/// The current swing of a combat move.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SwingState {
    pub mov: RuleKey,
    pub start: Tick,
    pub plan: SwingPlan,
    /// [`crate::Contact::drawn`].
    #[serde(default)]
    pub drawn: Option<f32>,
    /// `(hit row, defender)` pairs that landed: each lands once.
    pub landed: SmallVec<[(u8, CharacterId); 4]>,
    /// Hit rows whose window opened (their stamina is charged), a bit per row.
    pub charged: u32,
    /// The soft-aim target picked early in the swing (`crate::aim`), if any.
    #[serde(default)]
    pub aim: Option<TargetId>,
    /// What the sweep saw of the defenders it passed (diagnostics only: the whiff report when the
    /// swing ends, [`crate::CombatEvent::Whiff`]); never read by gameplay, never saved.
    #[serde(skip)]
    pub probes: SmallVec<[Probe; 4]>,
}

/// The sweep's closest approach to one defender for one hit row of a swing (diagnostics, the
/// whiff report). `hit == Probe::OUTSIDE`: the blade outside every hit window of the swing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Probe {
    pub hit: u8,
    pub defender: CharacterId,
    /// Closest surface gap, m (`INFINITY`: the defender stayed outside the blade's reach), and the
    /// hurt shape it was nearest (`None`: the body capsule or the head sphere).
    pub gap: f32,
    pub shape: Option<u16>,
    /// Feet-to-feet planar distance, and how far the blade reached from the attacker's feet
    /// (the reach prefilter's bound, m), when the defender came nearest.
    pub dist: f32,
    pub reach: f32,
    /// Where the blade was then, from the defender's feet, m: x to the attacker's left, y up, z beyond the defender as the
    /// attacker sees it (negative: short of it).
    pub blade: glam::Vec3,
}

impl Probe {
    /// The `hit` of the outside-the-window probe.
    pub const OUTSIDE: u8 = u8::MAX;
}

/// A character's combat state beside its `ActionState`: plain serde, replicated (host-only parts
/// in co-op: combat.md "Co-op").
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FightState {
    pub swing: Option<SwingState>,
    pub hit_stop: Option<HitStop>,
    /// Regeneration ran this tick.
    pub regen_open: bool,
    /// Stamina ran out: sprint is refused until it refills to [`FightState::SPRINT_RESUME`] of
    /// its maximum (hysteresis, so an empty pool doesn't flicker sprint on and off each tick).
    pub winded: bool,
    /// The tick of the last poise damage (poise regeneration waits `PoiseSpec::regen_delay`; C3a).
    #[serde(default)]
    pub poise_hit: Option<Tick>,
    /// Poise-broken (riposte-eligible) before this tick (C3a).
    #[serde(default)]
    pub poise_broken_until: Option<Tick>,
    /// An item-use move before its sip (C32).
    #[serde(default)]
    pub using: Option<crate::UseRun>,
    /// The draw move playing, and how long it has been held (move time).
    #[serde(default)]
    pub draw: Option<(RuleKey, ClockTime)>,
    /// Launchers being loaded again after a shot, one entry per sheet and classes.
    #[serde(default)]
    pub reloads: SmallVec<[Reload; 1]>,
    /// The trunk's bend toward the swing's target ([`crate::lean`]).
    #[serde(default)]
    pub lean: crate::Lean,
    /// The host's: a hit takes no health off this fighter, so none kills it ("god mode"). The rest of the hit stays.
    /// Never saved.
    #[serde(skip)]
    pub keeps_health: bool,
}

/// A launcher being loaded again ([`crate::DrawDef::reload`]): the draw's classes may not start anything while the
/// fighter carries its sheet. It runs on through other moves and other weapons.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reload {
    pub moveset: MovesetKey,
    pub classes: ClassSet,
    pub left: ClockTime,
    pub len: ClockTime,
}

impl Reload {
    /// How far it is, 0 (the shot just left) to 1 (ready).
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn share(&self) -> f32 {
        1.0 - self.left.0 as f32 / self.len.0.max(1) as f32
    }
}

impl FightState {
    /// The reload of the sheet `moveset`, if one runs (the longest left, of several).
    #[must_use]
    pub fn reload(&self, moveset: MovesetKey) -> Option<&Reload> {
        self.reloads.iter().filter(|r| r.moveset == moveset).max_by_key(|r| r.left)
    }

    /// A shot left the launcher of `new`: its reload starts over.
    pub fn start_reload(&mut self, new: Reload) {
        self.reloads.retain(|r| (r.moveset, r.classes) != (new.moveset, new.classes));
        self.reloads.push(new);
    }

    /// One tick of every reload.
    pub fn advance_reloads(&mut self) {
        for r in &mut self.reloads {
            r.left.0 = r.left.0.saturating_sub(ClockTime::TICK.0);
        }
        self.reloads.retain(|r| r.left > ClockTime::ZERO);
    }

    /// Poise-broken at `now` (C3a: riposte-eligible).
    pub fn poise_broken(&self, now: Tick) -> bool {
        self.poise_broken_until.is_some_and(|t| now.0 < t.0)
    }

    /// Share of the stamina maximum at which a winded fighter may sprint again.
    pub const SPRINT_RESUME: f32 = 0.15;

    /// Updates [`Self::winded`] from the pool after this tick's vitals.
    pub fn update_winded(&mut self, stamina: Pool) {
        if stamina.cur <= 0.0 {
            self.winded = true;
        } else if stamina.cur >= stamina.max * Self::SPRINT_RESUME {
            self.winded = false;
        }
    }
}
