//! The player and ladders (`IN43`; the ride: `sf_interaction_bevy::ladder`): who may not climb, with a reason (the words:
//! `mw_rpg_bevy` `use_outcome`), that a climber uses nothing but its ladder, and that its weapon goes away as it gets on.

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use mw_game_core::player::PlayerBody;
use mw_player_bevy::combat::PutAway;
use sf_interaction::{SlotKind, TagId};
use sf_interaction_bevy::{ActivationSystems, InteractionClaims, InteractionDefs, LadderReport, LadderStep, LadderUses, PendingUses, SeatUses};
use sf_physics_bevy::Holder;
use sf_script_bevy::PLAYER;
use sf_world::PlacementId;

use crate::input::PLAYER_USER;

/// The refusals (`UseRefused::reason`, as tags): both hands are full; the player sits; someone is on it; the player is on
/// a ladder and wants something else.
pub const CARRYING: &str = "climb_carrying";
pub const SEATED: &str = "climb_seated";
pub const IN_USE: &str = "climb_in_use";
pub const CLIMBING: &str = "climb_climbing";

pub(crate) fn add(app: &mut App) {
    app.add_message::<PutAway>().add_systems(Update, (gate.in_set(ActivationSystems::Gates).run_if(crate::uses_wait), hands_free));
}

/// The player got on a ladder: both hands are needed.
fn hands_free(mut steps: MessageReader<LadderReport>, mut out: MessageWriter<PutAway>) {
    if steps.read().any(|r| r.user == PLAYER_USER && matches!(r.step, LadderStep::On(_))) {
        out.write(PutAway);
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn gate(
    mut pending: ResMut<PendingUses>,
    defs: Res<InteractionDefs>,
    claims: Res<InteractionClaims>,
    (ladders, seats): (Res<LadderUses>, Res<SeatUses>),
    holders: Query<&Holder, With<PlayerBody>>,
) {
    for u in pending.uses_mut().iter_mut().filter(|u| u.activation.actor == PLAYER) {
        let target = PlacementId(u.activation.target.0);
        let on = ladders.get(PLAYER_USER).map(|l| l.slot.placement);
        let climbs = defs.get(target).is_some_and(|d| {
            d.slots.iter().any(|s| matches!(s.kind, SlotKind::Ladder(_)) && u.verb.is_none_or(|v| v == s.verb.verb))
        });
        let reason = match on {
            Some(ladder) if ladder == target && climbs => None,
            Some(_) => Some(CLIMBING),
            None if !climbs => None,
            None if holders.iter().any(|h| h.carrier.held().is_some()) => Some(CARRYING),
            None if seats.get(PLAYER_USER).is_some() => Some(SEATED),
            None => claims.0.held_slots(target).any(|s| claims.0.claim_on(s).is_some_and(|c| c.user != PLAYER_USER)).then_some(IN_USE),
        };
        if let Some(reason) = reason {
            u.refuse(TagId::of(reason));
        }
    }
}
