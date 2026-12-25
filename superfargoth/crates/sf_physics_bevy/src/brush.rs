//! People brush past each other (feature `controller`; brush.md): the host of [`sf_controller::brush`] for [`Mover`]s and
//! [`ActionBody`]s.
//!
//! After both kinds have moved, the pairs whose outlines touch are looked up, with the speeds they came at one tick earlier (this
//! tick's were already cut by `body_block`). Both get a [`Brushed`]: the trunk and what the game makes of it. A mover's feet get a
//! [`Shove`]. The player and fighters take a share of it as speed ([`brush::STEERED`]), which their own steering slows again,
//! and none in the middle of a move; a [`Rooted`] body keeps its feet. Two fighters are their game's.
//! Off ([`brush::ENABLED`]): the systems don't run.

use std::collections::HashMap;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::entity::EntityHashMap;
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems, NoClip, PhysicsHeld};
use sf_controller::balance;
use sf_controller::brush::{self, BrushParams};
use sf_controller_bevy::{ControllerSystems, Dormant, Mover};
use sf_coords::WorldPos;
use sf_tunables::Def;
use sf_tunables_bevy::{Tunables, TunablesAppExt};
use sf_world::WorldspaceId;
use sf_world_bevy::ActiveWorldspace;

use crate::body_block::BodySpace;
use crate::stumble::Shove;

/// Something holds this body in its place (a chair, a bed): a touch doesn't move its feet.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rooted;

/// Somebody was touched by another in passing. One for each of the two.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct Brushed {
    pub entity: Entity,
    pub by: Entity,
    /// On `entity`, N·s, world, level.
    pub push: Vec3,
    /// The touched shoulder.
    pub point: WorldPos,
}

/// Height of the shoulders as a share of the body's height.
const SHOULDER_AT: f32 = 0.8; // tunables: const (body measure)

struct Body {
    entity: Entity,
    at: Vec3,
    position: WorldPos,
    came: Vec3,
    radius: f32,
    height: f32,
    /// Its feet can be pushed.
    pushed: bool,
    mover: bool,
}

/// What the last tick left.
#[derive(Default)]
struct Memory {
    /// How fast each body went.
    went: EntityHashMap<Vec3>,
    /// Pairs that touched, and how long until they can again, s.
    met: HashMap<(Entity, Entity), f32>,
}

pub(crate) fn add(app: &mut App) {
    app.register_tunables(brush::TUNABLES)
        .add_message::<Brushed>()
        .add_message::<Shove>()
        .add_systems(FixedUpdate, meet.run_if(on).after(ControllerSystems::Step).after(ActionSystems::Move));
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn on(tunables: Option<Res<Tunables>>) -> bool {
    tunables.is_some_and(|t| t.id_of(&brush::ENABLED).is_ok_and(|id| t.read(id)))
}

fn params(t: &Tunables) -> BrushParams {
    let float = |d: &Def<f32>| t.id_of(d).map_or(d.default_value(), |id| t.read(id));
    BrushParams {
        give: float(&brush::GIVE),
        least: float(&brush::LEAST_MPS),
        gap: float(&brush::GAP_M),
        again: float(&brush::AGAIN_S),
        steered: float(&brush::STEERED),
        mass: float(&balance::MASS_KG),
    }
}

/// Whether an action body's feet can be pushed: they are on the ground and no move of its own leads them.
fn free_feet(b: &ActionBody, c: Option<&ActionCharacter>) -> bool {
    b.loco.grounded.is_some() && !b.loco.traversing && c.is_none_or(|c| c.output.clip.is_none() && c.output.warp.is_none())
}

/// An action body that stands in the world: no ghost, none a physics layer holds.
type Standing = (Without<NoClip>, Without<PhysicsHeld>, Without<Mover>);

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::type_complexity)] // system parameters
fn meet(
    time: Res<bevy_time::Time>,
    tunables: Res<Tunables>,
    active: Option<Res<ActiveWorldspace>>,
    movers: Query<(Entity, &Mover, Option<&BodySpace>, Has<Rooted>), Without<Dormant>>,
    mut others: Query<(Entity, &mut ActionBody, Option<&ActionCharacter>, Has<Rooted>), Standing>,
    mut memory: Local<Memory>,
    mut bodies: Local<Vec<Body>>,
    mut brushed: MessageWriter<Brushed>,
    mut shoves: MessageWriter<Shove>,
) {
    let p = params(&tunables);
    let here: Option<&WorldspaceId> = active.as_deref().and_then(|a| a.0.as_ref());
    let memory = &mut *memory;
    bodies.clear();
    let mut origin = None;
    let mut body = |entity, position: WorldPos, velocity: Vec3, radius, height, pushed, mover| {
        let at = origin.get_or_insert(position).delta_f32(position);
        let came = memory.went.get(&entity).copied().unwrap_or(velocity);
        Body { entity, at, position, came, radius, height, pushed, mover }
    };
    for (e, m, space, rooted) in &movers {
        if space.is_none_or(|s| here == Some(&s.0)) {
            bodies.push(body(e, m.loco.position, m.loco.motion.velocity, m.params.radius, m.params.height, !rooted, true));
        }
    }
    for (e, b, c, rooted) in &others {
        bodies.push(body(e, b.loco.position, b.loco.motion.velocity, b.params.radius, b.params.height, !rooted && free_feet(b, c), false));
    }
    memory.went.clear();
    memory.went.extend(movers.iter().map(|(e, m, ..)| (e, m.loco.motion.velocity)));
    memory.went.extend(others.iter().map(|(e, b, ..)| (e, b.loco.motion.velocity)));

    // Swept along x: a pair further apart than the two widest never meets.
    bodies.sort_unstable_by(|a, b| a.at.x.total_cmp(&b.at.x).then(a.entity.cmp(&b.entity)));
    let widest = bodies.iter().map(|b| b.radius).fold(0.0, f32::max);
    for (i, a) in bodies.iter().enumerate() {
        for b in bodies[i + 1..].iter().take_while(|b| b.at.x - a.at.x <= a.radius + widest + p.gap) {
            let to = b.at - a.at;
            if !(a.mover || b.mover) || !brush::near(to, a.radius + b.radius, p.gap) {
                continue;
            }
            let pair = (a.entity.min(b.entity), a.entity.max(b.entity));
            if let Some(left) = memory.met.get_mut(&pair) {
                *left = p.again;
                continue;
            }
            let Some(t) = brush::touch(to, [a.came, b.came], &p) else { continue };
            memory.met.insert(pair, p.again);
            for (one, other, way, feet) in [(a, b, -t.way, t.feet[0]), (b, a, t.way, t.feet[1])] {
                let point = one.position.offset(Vec3::Y * (SHOULDER_AT * one.height) - way * one.radius);
                brushed.write(Brushed { entity: one.entity, by: other.entity, push: way * t.push, point });
                if !one.pushed || feet <= 0.0 {
                    continue;
                }
                if !one.mover {
                    if let Ok((_, mut body, ..)) = others.get_mut(one.entity) {
                        body.loco.motion.velocity += way * (feet * p.steered / p.mass);
                    }
                } else {
                    shoves.write(Shove { entity: one.entity, push: way * feet, at: Some(point) });
                }
            }
        }
    }
    let dt = time.delta_secs();
    memory.met.retain(|_, left| {
        *left -= dt;
        *left > 0.0
    });
}

#[cfg(test)]
#[path = "brush_tests.rs"]
mod tests;
