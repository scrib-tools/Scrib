//! IN-THROW is reachable (scene `level-perception-throw`): the shipped level has things to pick up within a throw of the
//! guard, and an average player's throw of any of them passes the gates of `interact.impact.*`, falling included. The grab
//! by the prompt and the strike itself are tested in `mw_interaction_bevy` `carry` and `sf_interaction_bevy` `tests_strike`.

use bevy::math::Vec3;
use mw_physics::{DEFAULT_STRENGTH, holder_limits};
use sf_interaction_bevy::sf_interaction::{InteractParams, body_damage};
use sf_physics_bevy::sf_physics::CarryParams;

/// How far from the guard the player stands at the items, metres: a throw at chest height lands about this far.
const NEAR_M: f32 = 3.0;

#[test]
fn the_guard_has_things_to_throw_beside_him_and_a_throw_hurts() {
    let (_, level) = crate::level::find("perception-lab").expect("the level loads");
    let guard = level.spawn("guard-impacts").expect("the guard's place").at;
    let things: Vec<Vec3> =
        level.placed.iter().filter(|p| p.name.as_deref().is_some_and(|n| n.starts_with("throw-"))).map(|p| p.at).collect();
    assert_eq!(things.len(), 3);
    assert!(things.iter().all(|t| (1.0..NEAR_M).contains(&t.distance(guard)) && t.y.abs() < 0.01), "{things:?}");

    let (impulse, top) = (holder_limits(DEFAULT_STRENGTH).throw_impulse, CarryParams::default().max_throw_speed);
    // From a cup (0.25 kg, held back by the speed cap) to a bucket; the 5 kg crates fly too slowly.
    for (mass, hurts) in [(0.25, true), (0.5, true), (1.0, true), (5.0, false)] {
        let speed = (impulse / mass).min(top);
        assert_eq!(body_damage(mass * speed, speed, &InteractParams::default()) > 0.0, hurts, "{mass} kg at {speed} m/s");
    }
}
