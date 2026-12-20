//! Rest and wait (`superfargoth/docs/specs/rest.md`): whether a player may pass hours here, and how.
//! Bevy-free and game-agnostic: the host measures the [`RestConditions`] (water, ground, enemies, the place's
//! rule, a bed) and owns the screen, the time skip and the stat rules (`sf_stats` `DerivedModel::rest`).
//!
//! Ported from `OpenMW` (commit `4e718b5`): `apps/openmw/mwworld/worldimp.cpp` `World::canRest` (the flags) and
//! `apps/openmw/mwgui/waitdialog.cpp` `WaitDialog::setPtr` (the verdict):
//! - underwater, or in the air without a bed, refuses ([`RestRefusal::NotOnGround`], `sNotifyMessage1`);
//! - enemies nearby refuse ([`RestRefusal::EnemiesNear`], `sNotifyMessage2`); both may be given at once, in that order;
//! - otherwise the screen opens; sleeping is offered on a bed, or where the place allows it (Morrowind's
//!   `RESTING_IS_ILLEGAL` cell flag is the game's rule for "allows"); else only Wait.
//!
//! **Interruptions** (`OpenMW`'s sleep list rolls a creature at some hour) are a seam: [`RestPlan::interrupt_at`]
//! stops the skip early when a host sets it; nothing sets it yet.

use serde::{Deserialize, Serialize};
use sf_ids::clock::MS_PER_HOUR;

/// What the host measured about the player when the rest was asked for.
#[allow(clippy::struct_excessive_bools, reason = "independent facts the host measured, read by one rule")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RestConditions {
    /// The body is under water or walks on it (`OpenMW` `isUnderwater || isWalkingOnWater`).
    pub underwater: bool,
    /// Not on solid ground: falling, jumping or flying.
    pub in_air: bool,
    /// A living enemy is near (the host's own range and hostility rule).
    pub enemies_near: bool,
    /// The place allows sleeping (a game's rule; Morrowind: the cell has no `RESTING_IS_ILLEGAL` flag).
    pub sleep_allowed: bool,
    /// Asked from a bed: sleep is always offered, and lying on it counts as on the ground.
    pub bed: bool,
}

/// Why a rest is refused, in the order the messages show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RestRefusal {
    /// Under water or in the air (`sNotifyMessage1`).
    NotOnGround,
    /// Enemies nearby (`sNotifyMessage2`).
    EnemiesNear,
}

/// What the screen offers when the rest is allowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestOffer {
    /// Rest (sleep) is offered beside Wait; false: Wait only.
    pub can_sleep: bool,
}

/// The verdict on `c` (module docs): an offer, or every reason it is refused.
pub fn rest_offer(c: &RestConditions) -> Result<RestOffer, Vec<RestRefusal>> {
    let mut refused = Vec::new();
    if c.underwater || (c.in_air && !c.bed) {
        refused.push(RestRefusal::NotOnGround);
    }
    if c.enemies_near {
        refused.push(RestRefusal::EnemiesNear);
    }
    if refused.is_empty() { Ok(RestOffer { can_sleep: c.bed || c.sleep_allowed }) } else { Err(refused) }
}

/// Sleep restores what the game's rules say a night does; waiting only what time awake does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RestKind {
    Sleep,
    Wait,
}

/// One chosen rest: how many whole hours, sleeping or waiting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestPlan {
    pub hours: u32,
    pub kind: RestKind,
    /// The seam for an interruption (module docs): the skip stops after this many hours. `None`: the whole plan.
    pub interrupt_at: Option<u32>,
}

impl RestPlan {
    /// `hours` clamped to `1..=max_hours` (`OpenMW`'s slider runs 1 to 24).
    #[must_use]
    pub fn new(hours: u32, kind: RestKind, max_hours: u32) -> Self {
        Self { hours: hours.clamp(1, max_hours.max(1)), kind, interrupt_at: None }
    }

    /// Whether this is a sleep.
    #[must_use]
    pub fn sleep(&self) -> bool {
        self.kind == RestKind::Sleep
    }

    /// The hours that actually pass (the plan, or up to its interruption).
    #[must_use]
    pub fn passed_hours(&self) -> u32 {
        self.interrupt_at.map_or(self.hours, |at| at.min(self.hours))
    }

    /// The game time that passes, in the clock's milliseconds.
    #[must_use]
    pub fn span_ms(&self) -> u64 {
        u64::from(self.passed_hours()) * MS_PER_HOUR
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ground() -> RestConditions {
        RestConditions { sleep_allowed: true, ..RestConditions::default() }
    }

    #[test]
    fn rest_is_refused_under_water_in_the_air_and_near_enemies() {
        let under = RestConditions { underwater: true, ..ground() };
        assert_eq!(rest_offer(&under), Err(vec![RestRefusal::NotOnGround]));
        let air = RestConditions { in_air: true, ..ground() };
        assert_eq!(rest_offer(&air), Err(vec![RestRefusal::NotOnGround]));
        let foes = RestConditions { enemies_near: true, ..ground() };
        assert_eq!(rest_offer(&foes), Err(vec![RestRefusal::EnemiesNear]));
        let both = RestConditions { underwater: true, enemies_near: true, ..ground() };
        assert_eq!(rest_offer(&both), Err(vec![RestRefusal::NotOnGround, RestRefusal::EnemiesNear]));
        // A bed lifts the in-air refusal (`WaitDialog::setPtr`), never the water or the enemies.
        assert_eq!(rest_offer(&RestConditions { bed: true, ..air }), Ok(RestOffer { can_sleep: true }));
        assert!(rest_offer(&RestConditions { bed: true, ..under }).is_err());
        assert!(rest_offer(&RestConditions { bed: true, ..foes }).is_err());
    }

    #[test]
    fn a_place_that_forbids_sleep_offers_wait_only_unless_on_a_bed() {
        assert_eq!(rest_offer(&ground()), Ok(RestOffer { can_sleep: true }));
        let town = RestConditions { sleep_allowed: false, ..ground() };
        assert_eq!(rest_offer(&town), Ok(RestOffer { can_sleep: false }));
        assert_eq!(rest_offer(&RestConditions { bed: true, ..town }), Ok(RestOffer { can_sleep: true }));
    }

    #[test]
    fn a_plan_clamps_its_hours_and_spans_whole_hours() {
        assert_eq!(RestPlan::new(0, RestKind::Wait, 24).hours, 1);
        assert_eq!(RestPlan::new(30, RestKind::Sleep, 24).hours, 24);
        let plan = RestPlan::new(8, RestKind::Sleep, 24);
        assert!(plan.sleep());
        assert_eq!(plan.span_ms(), 8 * 3_600_000);
        let cut = RestPlan { interrupt_at: Some(3), ..plan };
        assert_eq!((cut.passed_hours(), cut.span_ms()), (3, 3 * 3_600_000));
    }
}
