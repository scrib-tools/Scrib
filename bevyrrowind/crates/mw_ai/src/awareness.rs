//! `MA5`: Morrowind's awareness check, the Classic sight rule (`docs/specs/ai-adapter.md` "AI settings",
//! **Awareness** and **Perception profile**; crime-adapter.md "Stealth and awareness").
//!
//! Ported from `OpenMW` (GPL-3.0, fine in this repo) at commit `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f`:
//! - [`awareness_check`] is `MechanicsManager::awarenessCheck` (`apps/openmw/mwmechanics/mechanicsmanagerimp.cpp`
//!   1603-1674): a dead or disabled observer never notices; a sneaking target's term is
//!   `fSneakSkillMult × Sneak + 0.2 × Agility + 0.1 × Luck + bootWeight × fSneakBootMult` (boot weight only for
//!   an NPC on the ground; the caller passes 0 otherwise), else 0;
//!   `x = sneakTerm × (fSneakDistanceBase + fSneakDistanceMultiplier × distance) × fatigueTerm + Chameleon`,
//!   `+ 100` under any Invisibility; the observer's `obsTerm = Sneak + 0.2 × Agility + 0.1 × Luck - Blind`,
//!   `y = obsTerm × its fatigueTerm × (fSneakNoViewMult` when the target is more than 90 degrees off its facing,
//!   else `fSneakViewMult)`, and `y = 0` for an observer with no facing (no scene node); noticed when
//!   `roll0to99 >= x - y`. The `useCache` variant (the observer's stored roll) is the same test on that roll.
//! - [`AwarenessGmst::fatigue_term`] is `CreatureStats::getFatigueTerm` (`apps/openmw/mwmechanics/creaturestats.cpp`
//!   39-53): `fFatigueBase - fFatigueMult × (1 - current / max)`, the ratio 1 when the max floors to 0, never
//!   below 0.
//! - The vanilla fallbacks are `OpenMW`'s editor defaults (`apps/opencs/model/world/defaultgmsts.cpp` 1707, 1712,
//!   1801-1809); the game reads the records ([`AwarenessGmst::from_db`]).
//!
//! Classic uses `x - y` ([`classic_concealment`]) against one roll per sight check. Modern's meter keeps only
//! the target half ([`target_term`]): the observer half is its perception profile (ai-adapter.md "Perception
//! profile"). Distances are game units, as `OpenMW` measures them; inputs are plain numbers the caller reads from
//! the sheet and the world.

use sf_records::RecordDb;

use crate::wander::gmst_float;

/// Vanilla `fSneakSkillMult`.
pub const SNEAK_SKILL_MULT: f32 = 1.0; // tunables: const (vanilla GMST fallback; the game reads its records)
/// Vanilla `fSneakBootMult`, per weight unit of the boots (heavier boots are louder).
pub const SNEAK_BOOT_MULT: f32 = -1.0; // tunables: const (vanilla GMST fallback; the game reads its records)
/// Vanilla `fSneakDistanceBase`.
pub const SNEAK_DISTANCE_BASE: f32 = 0.5; // tunables: const (vanilla GMST fallback; the game reads its records)
/// Vanilla `fSneakDistanceMultiplier`, per game unit.
pub const SNEAK_DISTANCE_MULTIPLIER: f32 = 0.002; // tunables: const (vanilla GMST fallback; the game reads its records)
/// Vanilla `fSneakViewMult` (the target in front of the observer).
pub const SNEAK_VIEW_MULT: f32 = 1.5; // tunables: const (vanilla GMST fallback; the game reads its records)
/// Vanilla `fSneakNoViewMult` (the target behind the observer).
pub const SNEAK_NO_VIEW_MULT: f32 = 0.5; // tunables: const (vanilla GMST fallback; the game reads its records)
/// Vanilla `fFatigueBase`.
pub const FATIGUE_BASE: f32 = 1.25; // tunables: const (vanilla GMST fallback; the game reads its records)
/// Vanilla `fFatigueMult`.
pub const FATIGUE_MULT: f32 = 0.5; // tunables: const (vanilla GMST fallback; the game reads its records)

/// Concealment any Invisibility adds (`x += 100`).
pub const INVISIBILITY_TERM: f32 = 100.0; // tunables: const (OpenMW formula term, not a knob)
/// Agility's weight in both sneak terms.
const AGILITY_WEIGHT: f32 = 0.2; // tunables: const (OpenMW formula weight)
/// Luck's weight in both sneak terms.
const LUCK_WEIGHT: f32 = 0.1; // tunables: const (OpenMW formula weight)
/// The angle off the observer's facing past which the target is behind it, degrees.
pub const BEHIND_DEG: f32 = 90.0; // tunables: const (OpenMW formula threshold)

/// The game settings the awareness check reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AwarenessGmst {
    /// `fSneakSkillMult`.
    pub skill_mult: f32,
    /// `fSneakBootMult`.
    pub boot_mult: f32,
    /// `fSneakDistanceBase`.
    pub distance_base: f32,
    /// `fSneakDistanceMultiplier`, per game unit.
    pub distance_mult: f32,
    /// `fSneakViewMult`.
    pub view_mult: f32,
    /// `fSneakNoViewMult`.
    pub no_view_mult: f32,
    /// `fFatigueBase`.
    pub fatigue_base: f32,
    /// `fFatigueMult`.
    pub fatigue_mult: f32,
}

impl Default for AwarenessGmst {
    /// The vanilla values.
    fn default() -> Self {
        Self {
            skill_mult: SNEAK_SKILL_MULT,
            boot_mult: SNEAK_BOOT_MULT,
            distance_base: SNEAK_DISTANCE_BASE,
            distance_mult: SNEAK_DISTANCE_MULTIPLIER,
            view_mult: SNEAK_VIEW_MULT,
            no_view_mult: SNEAK_NO_VIEW_MULT,
            fatigue_base: FATIGUE_BASE,
            fatigue_mult: FATIGUE_MULT,
        }
    }
}

impl AwarenessGmst {
    /// Reads the settings from the records, each missing one at its vanilla value.
    #[must_use]
    pub fn from_db(db: &RecordDb) -> Self {
        let d = Self::default();
        Self {
            skill_mult: gmst_float(db, "fSneakSkillMult", d.skill_mult),
            boot_mult: gmst_float(db, "fSneakBootMult", d.boot_mult),
            distance_base: gmst_float(db, "fSneakDistanceBase", d.distance_base),
            distance_mult: gmst_float(db, "fSneakDistanceMultiplier", d.distance_mult),
            view_mult: gmst_float(db, "fSneakViewMult", d.view_mult),
            no_view_mult: gmst_float(db, "fSneakNoViewMult", d.no_view_mult),
            fatigue_base: gmst_float(db, "fFatigueBase", d.fatigue_base),
            fatigue_mult: gmst_float(db, "fFatigueMult", d.fatigue_mult),
        }
    }

    /// `getFatigueTerm` of a fatigue pool at `current` of `max` (module docs).
    #[must_use]
    pub fn fatigue_term(&self, current: f32, max: f32) -> f32 {
        let ratio = if max.floor() == 0.0 { 1.0 } else { (current / max).max(0.0) };
        self.fatigue_base - self.fatigue_mult * (1.0 - ratio)
    }
}

/// The target the observer may notice (modified values).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sneaker {
    /// In the sneak stance (`OpenMW` `isSneaking`).
    pub sneaking: bool,
    pub sneak: f32,
    pub agility: f32,
    pub luck: f32,
    /// Weight of the boots worn, for an NPC on the ground; 0 otherwise.
    pub boot_weight: f32,
    pub fatigue: f32,
    pub fatigue_max: f32,
    /// Chameleon magnitude.
    pub chameleon: f32,
    /// Invisibility magnitude.
    pub invisibility: f32,
}

/// The observer (modified values).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Observer {
    /// Dead or disabled: never notices.
    pub out: bool,
    pub sneak: f32,
    pub agility: f32,
    pub luck: f32,
    /// Blind magnitude.
    pub blind: f32,
    pub fatigue: f32,
    pub fatigue_max: f32,
}

/// Where the target is from the observer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    /// Observer to target, game units.
    pub distance_units: f32,
    /// The angle between the observer's facing and the target, radians; `None`: the observer has no facing.
    pub angle_rad: Option<f32>,
}

/// The target half, `x` (module docs): what the Modern meter keeps as concealment.
#[must_use]
pub fn target_term(g: &AwarenessGmst, t: &Sneaker, distance_units: f32) -> f32 {
    let sneak_term = if t.sneaking {
        g.skill_mult * t.sneak + AGILITY_WEIGHT * t.agility + LUCK_WEIGHT * t.luck + t.boot_weight * g.boot_mult
    } else {
        0.0
    };
    let dist_term = g.distance_base + g.distance_mult * distance_units;
    let x = sneak_term * dist_term * g.fatigue_term(t.fatigue, t.fatigue_max) + t.chameleon;
    if t.invisibility > 0.0 { x + INVISIBILITY_TERM } else { x }
}

/// The observer half, `y` (module docs).
#[must_use]
pub fn observer_term(g: &AwarenessGmst, o: &Observer, angle_rad: Option<f32>) -> f32 {
    let Some(angle) = angle_rad else { return 0.0 };
    let obs = o.sneak + AGILITY_WEIGHT * o.agility + LUCK_WEIGHT * o.luck - o.blind;
    let view = if angle > BEHIND_DEG.to_radians() { g.no_view_mult } else { g.view_mult };
    obs * g.fatigue_term(o.fatigue, o.fatigue_max) * view
}

/// Classic concealment `x - y`: the observer notices on a roll (0..=99) at or above it.
#[must_use]
pub fn classic_concealment(g: &AwarenessGmst, t: &Sneaker, o: &Observer, at: &Geometry) -> f32 {
    target_term(g, t, at.distance_units) - observer_term(g, o, at.angle_rad)
}

/// `awarenessCheck` with the roll given (0..=99): whether `o` notices `t` (module docs).
///
/// Not called by the game: its Sneak use (`mw_player_bevy::sneak_use`) and sneak eye take noticing from the `sf_ai`
/// awareness meter the sight runs, not a second roll. Kept for a classic arm.
#[must_use]
pub fn awareness_check(g: &AwarenessGmst, t: &Sneaker, o: &Observer, at: &Geometry, roll: u8) -> bool {
    !o.out && f32::from(roll) >= classic_concealment(g, t, o, at)
}
