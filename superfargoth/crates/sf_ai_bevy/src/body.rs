//! An actor's body as the AI reads it (`AI15c`; ai-combat.md "The C6 seam"): a walker's `Mover`, or, once the
//! host promoted it to an action character (a fighter), its `ActionBody` on the same entity. Sight, hearing and the
//! combat drive read either, so a fighter keeps perceiving and deciding; the walker-only steps (routine executor,
//! discovery, tier allocation) keep reading `Mover` and skip a fighter, as the walkers' own systems do.

use bevy_ecs::query::AnyOf;
use sf_action_bevy::ActionBody;
use sf_controller::{Locomotion, MoverParams};
use sf_controller_bevy::Mover;

/// The actor walks its directives this many times faster than its walk (a guard after a thief); the host's directive drive
/// reads it, whoever gives the reason puts it on and takes it off.
#[derive(bevy_ecs::component::Component, Clone, Copy, Debug, PartialEq)]
pub struct AiHurry(pub f32);

/// The actor has come up to whom its `Investigate` leads it to: it stands where it is and turns to this point instead of
/// walking on. The host's directive drive reads it; whoever gives the reason keeps the point current and takes it off,
/// and the walk goes on.
#[derive(bevy_ecs::component::Component, Clone, Copy, Debug, PartialEq)]
pub struct AiStandBefore(pub sf_coords::WorldPos);

/// A walker's or a fighter's body (module docs).
pub type AiBody = AnyOf<(&'static Mover, &'static ActionBody)>;

/// The body's locomotion (feet, velocity, yaw), the walker's first.
#[must_use]
pub fn loco<'a>(body: (Option<&'a Mover>, Option<&'a ActionBody>)) -> &'a Locomotion {
    match body {
        (Some(m), _) => &m.loco,
        (None, Some(b)) => &b.loco,
        (None, None) => unreachable!("`AnyOf` matches at least one"),
    }
}

/// The body's shape and limits, the walker's first.
#[must_use]
pub fn params<'a>(body: (Option<&'a Mover>, Option<&'a ActionBody>)) -> &'a MoverParams {
    match body {
        (Some(m), _) => &m.params,
        (None, Some(b)) => &b.params,
        (None, None) => unreachable!("`AnyOf` matches at least one"),
    }
}
