//! Hostile on sight: whoever would fight a target ([`AiFightsOnSight`]) and has fully noticed it ([`AwarenessBand::Alerted`])
//! becomes hostile to it, once, for [`HostileReason::Rating`]. The combat drive then makes it engage ([`crate::combat`]).
//!
//! - **Who would fight** is the host's rule (a rating, a faction, a creature that always does): it puts the mark on and
//!   takes it off, before [`AiOnSightSystems`]. The dead carry none.
//! - **Noticing**: a target an actor has no concern about never raises its awareness that far, so the host also puts it on
//!   watch ([`crate::AiWatchful`]).
//! - **Left out**: who is hostile to the target already (its first reason stays), who is in flight from it
//!   ([`crate::flight`]), and a target that has fallen ([`Fallen`]).
//! - **Order**: after [`AiPerceptionSystems::Damage`], before [`AiCombatSystems`]: noticed and hostile on the same tick.
//! - Tunables: none (the awareness and combat ones apply).

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use sf_ai::{AwarenessBand, HostileReason, PerceptTarget};

use crate::combat::{AiCombatConfig, AiCombatSystems, AiHostilities, Fallen};
use crate::flight::AiFlight;
use crate::perception::AiAwareness;
use crate::sight::{AiPerceptClock, AiPerceptionSystems};
use crate::AiActor;

/// This actor would fight this target if it noticed it (module docs, "Who would fight").
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AiFightsOnSight(pub PerceptTarget);

/// The on-sight verdict on `FixedUpdate` (module docs, "Order").
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AiOnSightSystems;

/// Adds the verdict (called by [`crate::AiConcernPlugin`]).
pub(crate) fn add(app: &mut App) {
    app.configure_sets(
        FixedUpdate,
        AiOnSightSystems.in_set(crate::AiThinkSystems).after(AiPerceptionSystems::Damage).before(AiCombatSystems),
    )
    .add_systems(FixedUpdate, hostile_on_sight.in_set(AiOnSightSystems).run_if(any_with_component::<AiFightsOnSight>));
}

/// Whoever would fight what it noticed becomes hostile to it (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn hostile_on_sight(
    clock: Res<AiPerceptClock>,
    cfg: Res<AiCombatConfig>,
    mut book: ResMut<AiHostilities>,
    actors: Query<(&AiActor, &AiAwareness, &AiFightsOnSight, Option<&AiFlight>)>,
    fallen: Fallen,
) {
    let fallen = fallen.targets();
    for (actor, meter, &AiFightsOnSight(target), flight) in &actors {
        let flees = flight.is_some_and(|f| f.flees(target));
        if !flees && !fallen.contains(&target) && meter.0.band(target) == AwarenessBand::Alerted && !book.hostile(actor.0, target) {
            let _ = book.entry(actor.0).add(target, HostileReason::Rating, clock.clock(), &cfg.0);
        }
    }
}
