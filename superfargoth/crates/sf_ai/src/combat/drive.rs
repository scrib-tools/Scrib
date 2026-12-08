//! The combat and flee drives' inputs and the combat root's method (`AI15b`; ai-combat.md "Combat and Flee drives",
//! "The combat root").
//!
//! - **Drives** (`superfargoth/base/framework/records/sf_ai_drives.ron`, row 1 of the interrupt contract, weight 5): `combat` = `combat.target` x
//!   `combat.willing`, `flee` = `morale.flee`. The host fills [`CombatInputs`] beside the notice inputs and runs the
//!   one arbiter: a directive (weight 1) never beats a fight.
//! - **`combat.target`**: the chosen target's score ([`super::target_score`]), > 0 only for a hostile whose band is
//!   Searching or Alerted. The shipped consideration saturates at a small score: *whether* to fight is hostility (state,
//!   never a score); the score only picks *which* target.
//! - **`combat.willing`** is 1 and **`morale.flee`** 0 until morale (`AI37a`).
//! - **Method** ([`combat_method`]): engage an Alerted target (its contact is fresh: Alerted holds only from a recent
//!   sight, touch or hit), search a Searching one (`AI8f`), else hold facing its last known position. Repositioning
//!   is the host's answer to an approach with no path (it knows the navmesh).

use crate::drive::Inputs;
use crate::ids::InputId;
use crate::perception::AwarenessBand;

/// The shipped combat drive's record id.
// tunables: const (a record id, not a trade-off)
pub const COMBAT_DRIVE: &str = "combat";
/// The shipped flee drive's record id.
// tunables: const (a record id, not a trade-off)
pub const FLEE_DRIVE: &str = "flee";
/// The chosen target's score (module docs).
// tunables: const (an input name, not a trade-off)
pub const COMBAT_TARGET_INPUT: &str = "combat.target";
/// 1 unless morale is Breaking or Fleeing (`AI37a`).
// tunables: const (an input name, not a trade-off)
pub const COMBAT_WILLING_INPUT: &str = "combat.willing";
/// 1 at Fleeing, `ai.morale.breaking_flee` at Breaking, else 0 (`AI37a`).
// tunables: const (an input name, not a trade-off)
pub const MORALE_FLEE_INPUT: &str = "morale.flee";

/// The combat and flee drives' inputs in a drive vocabulary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CombatInputs {
    pub target: InputId,
    pub willing: InputId,
    pub flee: InputId,
}

impl CombatInputs {
    /// Registers (or finds) the three inputs.
    pub fn register(inputs: &mut Inputs) -> Self {
        Self {
            target: inputs.add(COMBAT_TARGET_INPUT),
            willing: inputs.add(COMBAT_WILLING_INPUT),
            flee: inputs.add(MORALE_FLEE_INPUT),
        }
    }

    /// Writes this decision's values into `values` (indexed by [`InputId`]; grown if short).
    pub fn fill(&self, values: &mut Vec<f32>, target_score: f32, willing: f32, flee: f32) {
        for (id, v) in [(self.target, target_score), (self.willing, willing), (self.flee, flee)] {
            let i = usize::from(id.0);
            if values.len() <= i {
                values.resize(i + 1, 0.0);
            }
            values[i] = if v.is_finite() { v.max(0.0) } else { 0.0 };
        }
    }
}

/// What the combat root does about its target this tick (module docs).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CombatMethod {
    /// Close to ring range and face it (a fighter: hand over to combat's picker, `AI15c`).
    Engage,
    /// Search its last known position (`AI8f`).
    Search,
    /// Face its last known position and wait.
    #[default]
    Hold,
}

/// The method for a target whose awareness band is `band` (module docs).
#[must_use]
pub fn combat_method(band: AwarenessBand) -> CombatMethod {
    match band {
        AwarenessBand::Alerted => CombatMethod::Engage,
        AwarenessBand::Searching => CombatMethod::Search,
        _ => CombatMethod::Hold,
    }
}

/// Whether a target's band makes it engageable (a target candidate at all).
#[must_use]
pub fn engageable(band: AwarenessBand) -> bool {
    matches!(band, AwarenessBand::Alerted | AwarenessBand::Searching)
}
