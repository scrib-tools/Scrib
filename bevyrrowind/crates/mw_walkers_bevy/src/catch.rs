//! Whose steps catch a pushed body (superfargoth `docs/specs/stumble.md` "Whose steps"): the game's physics layer
//! ([`RagdollTakeover`], kind [`TakeoverKind::Stumble`]: Delirium for human walkers) for the first few,
//! the engine's computed steps for everybody else: a build without the layer, a body it declines, the limit
//! (`body.stumble.active_max`) reached.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::debug;
use bevy_math::Vec3;
use bevy_time::Time;
use sf_action_bevy::ActionBody;
use sf_character_bevy::CharacterBody;
use sf_controller::balance::Footing;
use sf_controller_bevy::{Held, Mover};
use sf_physics_bevy::stumble::{CHEST_AT, Caught, Footings, Shove, StumbleSystems, Stumbling};

use crate::physics::{Dead, PhysicsTakeover, RagdollTakeover, TakeoverKind};

/// The layer holds a body two posed frames after it was asked; one it still doesn't hold after this long it never took, s.
const ASKED_FOR: f32 = 1.0; // tunables: const (a guard against a lost request, never felt)

/// A walker whose steps are the physics layer's: it counts towards the limit until it is handed back.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct LayerSteps {
    held: bool,
    waited: f32,
}

pub(crate) fn add(app: &mut App) {
    app.init_resource::<Caught>()
        .add_systems(FixedUpdate, claim.run_if(on_message::<Shove>).in_set(StumbleSystems::Claim))
        .add_systems(FixedUpdate, count_down.before(StumbleSystems::Claim));
}

/// Hands the pushes that cost a step to the layer, up to the limit.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
fn claim(
    mut shoves: MessageReader<Shove>,
    footings: Footings,
    layer: Option<Res<RagdollTakeover>>,
    bodies: Query<(&CharacterBody, &Mover, Option<&Stumbling>, Has<LayerSteps>), (Without<Held>, Without<ActionBody>)>,
    taken: Query<(), With<LayerSteps>>,
    mut caught: ResMut<Caught>,
    mut commands: Commands,
) {
    let Some(layer) = layer else {
        shoves.clear();
        return;
    };
    let mut left = footings.active_max().saturating_sub(taken.iter().count());
    for s in shoves.read() {
        let Ok((body, mover, now, asked)) = bodies.get(s.entity) else { continue };
        if asked || caught.0.contains(&s.entity) {
            // The layer has its push and takes hold in a moment: no computed step meanwhile.
            caught.0.insert(s.entity);
            continue;
        }
        if left == 0 || footings.ask(mover, now, s.push) != Some(Footing::Steps) {
            continue;
        }
        let point = s.at.unwrap_or_else(|| mover.loco.position.offset(Vec3::Y * (CHEST_AT * mover.params.height)));
        let request = PhysicsTakeover { root: s.entity, skeleton: &body.skeleton, placed: true, held: false, point, impulse: s.push, joint: None, kind: TakeoverKind::Stumble };
        if (layer.0)(&request, &mut commands) {
            left -= 1;
            caught.0.insert(s.entity);
            commands.entity(s.entity).try_insert(LayerSteps::default());
            debug!("stumble: {} by the physics layer ({:.0} N·s)", s.entity, s.push.length());
        }
    }
}

/// Handed back, dead (a corpse stays held), or never held: the next one may be taken.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn count_down(time: Res<Time>, mut taken: Query<(Entity, &mut LayerSteps, Has<Held>, Has<Dead>)>, mut commands: Commands) {
    for (entity, mut steps, held, dead) in &mut taken {
        steps.held |= held;
        steps.waited += time.delta_secs();
        if dead || !held && (steps.held || steps.waited > ASKED_FOR) {
            commands.entity(entity).try_remove::<LayerSteps>();
        }
    }
}

#[cfg(test)]
#[path = "catch_tests.rs"]
mod tests;
