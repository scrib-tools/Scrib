//! Leaving a world for good (the main menu, a new game): every resident object goes at once, with nobody left to unload it
//! one by one. [`forget_world`] empties what the shell keeps per placement, body or user, and the messages about them that
//! no tick has read yet, so the next world's objects enter fresh and get only what its save kept. It writes nothing: an
//! [`IndexChange::unload`] here would be read in the next world's first tick, whose save it could then overwrite.
//!
//! Kept: data, rules, settings, probes of the host and the tick. A save loaded in place does not come here: its cells
//! unload by themselves.

use bevy_ecs::message::Message;

#[allow(clippy::wildcard_imports)] // every table of the crate
use crate::*;

fn fresh<R: Resource + Default>(world: &mut World) {
    if world.contains_resource::<R>() {
        world.insert_resource(R::default());
    }
}

fn unread<M: Message>(world: &mut World) {
    if let Some(mut m) = world.get_resource_mut::<Messages<M>>() {
        m.clear();
    }
}

/// Forgets every object of the world just left (module docs).
pub fn forget_world(world: &mut World) {
    ladder::forget(world);
    held::forget(world);
    macro_rules! each {
        ($f:ident: $($t:ty),* $(,)?) => { $($f::<$t>(world);)* };
    }
    // What is there, who holds it.
    each!(fresh: InteractionIndex, InteractionDefs, InteractionFrames, InteractionClaims, ChangeOwners, PlayerFocus, SeatUses);
    // What it became.
    each!(fresh: InteractionObjectStates, InteractionStateTags, states::WrittenStates, InteractionFire, Doors, Lights, Destructibles);
    each!(fresh: FireCandidates, FireCulprits, BurningObjects, fire::FireTick, DoorSweeps, GameplayLights);
    // What was about to happen.
    each!(fresh: PendingUses, activate::ActivationSlots, BashPending, PendingBreaks, InteractionRuleQueue, ChangeInbox);
    each!(fresh: outcome::UsedBy, outcome::UsesTaken, link::LinkRuns, link::Waiting);
    #[cfg(feature = "physics")]
    each!(fresh: Furniture, home::MovedByHand, DoorBodies, DoorPivots, door_body::Following, Movers, MotionPivots, Thrown, impact::Hitters, impact::Struck);
    #[cfg(feature = "physics")]
    each!(unread: CharacterStruck);
    each!(unread: IndexChange, ObjectStatesChanged, ObjectStatesRest, DoorChanged, DoorRest, LightChanged, LightRest);
    each!(unread: DestructChanged, DestructRest, PropDamage, LinkPended, LinkPendingRest, LinkSettled, HeldUseEnded, ClaimRequest, UseApproved);
}
