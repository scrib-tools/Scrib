//! Impact damage shell (`docs/specs/interaction-destruction.md` "Impacts (IN4)", slice `IN4b`;
//! `physics` feature). Gameplay (clients get `Destroyed`): a hard physics contact damages the
//! registered placements it touches, through the same [`PropDamage`] path as a blow. The maths is
//! the core's ([`impact_damage`]); damage only, no noise (IN18 reads the same contacts itself).
//!
//! - **This step's events only**: [`PhysicsEvents`] holds the frame's steps (cleared in `First`);
//!   [`ImpactCursor`] (reset in `First`) marks how far this frame's steps were read, so two steps
//!   in one frame never read the same event.
//! - **Trigger**: each `PhysicsEvent::Contact` (solver normal impulse + the speed change it caused,
//!   each pair once) with a nonzero [`impact_damage`]. Only on a step with one does the shell map
//!   bodies to placements: [`Destructibles`] (not `gone`) through `PhysicsStreaming::body` in the
//!   active world.
//! - **Filters**: a pair with a debris-shell piece ([`DebrisPiece`], cosmetic), a `PROJECTILE` body
//!   (combat's hit path) or a `HELD` one (the carry spring pushing) gives nothing. Not the `DEBRIS`
//!   layer: light loose items stream in on it, and they are what this is for.
//! - **Out**: per registered side, `PropDamage { amount: impact_damage(impulse, speed), kind:
//!   DAMAGE_IMPACT, point, dir, culprit }`, `dir` the normal into that side (`normal` for `b`,
//!   `-normal` for `a`). Both sides take the same raw amount (one impulse); [`DestructionRules`]'
//!   `(impact, material)` factor and each def's health split it. The damage step's sort makes the
//!   result independent of event order.
//! - **Culprit** (`IN4c`): [`Thrown`] maps a body thrown by a holder with an [`InteractionUser`]
//!   (`CarryFeedback { outcome: Thrown { body, .. } }`) to that user and the throw's tick, until the
//!   body sleeps, is held again (`HELD`), leaves its world or the active world changes. A side's
//!   culprit is the other body's thrower, else its own (a thrown jar breaking on a wall); a body
//!   dropped, knocked or never thrown has none.
//!
//! - **People** (`IN36`, `interact.impact.hurts_people`, off): a body that hits a character
//!   ([`ImpactOnCharacter`]) is one [`CharacterStruck`] when [`body_damage`] gives something; the
//!   host takes the health and blames the culprit. Its speed is the hit's momentum over the body's
//!   mass. [`hitters`] notes mass and thrower on the step of the hit: a jug breaks on whom it hits,
//!   and is gone when `Update` reports the impact ([`strikes`]). Not from debris, a `PROJECTILE`, a
//!   `HELD` body (a carried crate pushed into someone), a ragdoll, nor the thrower's own throw. Capsule
//!   and proxies may both report, and a body may hit twice: the strongest hit of one report counts,
//!   once until the body rests, is held or leaves ([`Struck`]).
//!
//! Order: `FixedUpdate`, [`ImpactSystems`] after `PhysicsSystems::Step`, before
//! `DestroySystems::Damage`; only with `Physics`, `PhysicsEvents` and `PhysicsStreaming`. Without
//! `PhysicsParams::contact_report_layers` there are no contacts and nothing to do.
//!
//! [`DestructionRules`]: crate::DestructionRules

use std::collections::{BTreeMap, BTreeSet};

use bevy_ecs::prelude::*;
use sf_coords::WorldPos;
use sf_interaction::{DAMAGE_IMPACT, body_damage, impact_damage};
use sf_physics_bevy::sf_physics::{BodyId, Layer, PhysicsEvent, PhysicsWorld};
use sf_interaction::{Tick, UserKey};
use sf_physics_bevy::{ShapeSystems, CarryFeedback, CarryOutcome, ImpactOnCharacter, Physics, PhysicsBody, PhysicsEvents, PhysicsStreaming, PhysicsSystems};
use sf_world::{PlacementId, WorldspaceId};

use crate::{
    DebrisPiece, DestroySystems, Destructibles, InteractionSettings, InteractionTick, InteractionUser, PropDamage,
};

/// How many of this frame's [`PhysicsEvents`] the impact step has read (reset in `First`).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImpactCursor(pub usize);

/// Who threw a body still in flight (module docs, "Culprit").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThrownBy {
    pub user: UserKey,
    /// The interaction tick the shell saw the throw on.
    pub tick: Tick,
}

/// Bodies thrown by a user, in the world they were thrown in, until they rest (module docs).
#[derive(Resource, Clone, Debug, Default)]
pub struct Thrown {
    world: Option<WorldspaceId>,
    bodies: BTreeMap<BodyId, ThrownBy>,
}

impl Thrown {
    /// The thrower of `body` in `ws`, while it flies.
    pub fn get(&self, ws: &WorldspaceId, body: BodyId) -> Option<ThrownBy> {
        if self.world.as_ref() != Some(ws) {
            return None;
        }
        self.bodies.get(&body).copied()
    }

    pub fn len(&self) -> usize {
        self.bodies.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bodies.is_empty()
    }
}

/// A body hit a character hard enough to hurt (`IN36`, module docs "People"); the host applies it.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct CharacterStruck {
    /// The struck character (its mover's entity).
    pub entity: Entity,
    /// Raw damage, [`body_damage`].
    pub amount: f32,
    pub point: WorldPos,
    /// The hit's direction on the character (unit, world; zero if unknown).
    pub dir: glam::Vec3,
    /// Who threw the body, if anyone did.
    pub culprit: Option<UserKey>,
}

/// A body that hit something this frame, as it was on that step.
#[derive(Clone, Copy, Debug)]
struct Hitter {
    mass: f32,
    culprit: Option<UserKey>,
}

/// The frame's bodies that may hurt a character (cleared in `First`).
#[derive(Resource, Debug, Default)]
pub(crate) struct Hitters(BTreeMap<BodyId, Hitter>);

/// Whom each body still moving has hurt, in the world it is in (module docs, "People").
#[derive(Resource, Debug, Default)]
pub(crate) struct Struck {
    world: Option<WorldspaceId>,
    pairs: BTreeSet<(BodyId, Entity)>,
}

/// Where [`CharacterStruck`] is written: `Update`, after the physics' impacts.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StrikeSystems;

/// The impact step, `FixedUpdate` (module docs).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ImpactSystems;

/// Layers whose contacts are never impacts (module docs).
const NOT_IMPACTS: Layer = Layer::PROJECTILE.union(Layer::HELD);

/// Layers of bodies that never hurt a character (module docs, "People").
const NOT_STRIKES: Layer = NOT_IMPACTS.union(Layer::RAGDOLL).union(Layer::POWERED);

pub(crate) fn build(app: &mut bevy_app::App) {
    use bevy_app::{First, FixedUpdate, Update};
    // Idempotent: the carry plugin registers it too (an app without carry reads none).
    app.add_message::<CarryFeedback>()
        .add_message::<ImpactOnCharacter>()
        .add_message::<CharacterStruck>()
        .init_resource::<Hitters>()
        .init_resource::<Struck>()
        .configure_sets(Update, StrikeSystems.after(PhysicsSystems::WriteBack).after(ShapeSystems::Activate))
        .add_systems(Update, strikes.in_set(StrikeSystems))
        .init_resource::<ImpactCursor>()
        .init_resource::<Thrown>()
        .configure_sets(
            FixedUpdate,
            ImpactSystems
                .after(PhysicsSystems::Step)
                .before(DestroySystems::Damage)
                .run_if(any_impact),
        )
        .add_systems(First, reset_cursor)
        .add_systems(FixedUpdate, (record_throws, hitters, impacts, forget_landed).chain().in_set(ImpactSystems));
}

/// Run condition: something was thrown, still flies or hit something. An app without physics (tests, tools) runs the shell
/// without impacts.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn any_impact(
    (physics, streaming): (Option<Res<Physics>>, Option<Res<PhysicsStreaming>>),
    events: Option<Res<PhysicsEvents>>,
    cursor: Res<ImpactCursor>,
    mut feedback: MessageReader<CarryFeedback>,
    (thrown, struck): (Res<Thrown>, Res<Struck>),
) -> bool {
    let Some(events) = events.filter(|_| physics.is_some() && streaming.is_some()) else { return false };
    feedback.read().count() > 0 || events.0.len() != cursor.0 || !thrown.bodies.is_empty() || !struck.pairs.is_empty()
}

fn reset_cursor(mut cursor: ResMut<ImpactCursor>, mut hitters: ResMut<Hitters>) {
    cursor.0 = 0;
    hitters.0.clear();
}

/// This step's bodies that hit a character, before anything they hit or they themselves break
/// (reads from the cursor [`impacts`] then moves).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
fn hitters(
    settings: Res<InteractionSettings>,
    physics: Res<Physics>,
    events: Res<PhysicsEvents>,
    thrown: Res<Thrown>,
    pieces: Query<&PhysicsBody, With<DebrisPiece>>,
    cursor: Res<ImpactCursor>,
    mut out: ResMut<Hitters>,
) {
    if !settings.0.impact_hurts_people {
        return;
    }
    let Some(ws) = physics.worlds.active() else { return };
    let Some(world) = physics.world(ws) else { return };
    for e in events.0.get(cursor.0..).unwrap_or_default() {
        let PhysicsEvent::Hit { by, .. } = *e else { continue };
        if world.layer(by).is_none_or(|l| l.intersects(NOT_STRIKES)) || pieces.iter().any(|p| p.id == by && &p.worldspace == ws) {
            continue;
        }
        if let Some(mass) = world.mass(by).filter(|m| *m > 0.0) {
            out.0.insert(by, Hitter { mass, culprit: thrown.get(ws, by).map(|t| t.user) });
        }
    }
}

/// The frame's impacts of [`Hitters`] into [`CharacterStruck`] (module docs, "People").
#[allow(clippy::needless_pass_by_value)]
fn strikes(
    settings: Res<InteractionSettings>,
    physics: Option<Res<Physics>>,
    hitters: Res<Hitters>,
    users: Query<&InteractionUser>,
    mut impacts: MessageReader<ImpactOnCharacter>,
    mut struck: ResMut<Struck>,
    mut out: MessageWriter<CharacterStruck>,
) {
    let mut worst: BTreeMap<(BodyId, Entity), CharacterStruck> = BTreeMap::new();
    for i in impacts.read() {
        let Some((by, hitter)) = i.by.and_then(|by| Some((by, hitters.0.get(&by)?))) else { continue };
        if hitter.culprit.is_some() && users.get(i.entity).is_ok_and(|u| Some(u.user) == hitter.culprit) {
            continue;
        }
        let amount = body_damage(i.impulse, i.impulse / hitter.mass, &settings.0);
        if amount > 0.0 && worst.get(&(by, i.entity)).is_none_or(|w| w.amount < amount) {
            let hit = CharacterStruck { entity: i.entity, amount, point: i.point, dir: i.direction, culprit: hitter.culprit };
            worst.insert((by, i.entity), hit);
        }
    }
    if worst.is_empty() {
        return;
    }
    let ws = physics.as_ref().and_then(|p| p.worlds.active());
    if struck.world.as_ref() != ws {
        struck.world = ws.cloned();
        struck.pairs.clear();
    }
    for (pair, hit) in worst {
        if struck.pairs.insert(pair) {
            out.write(hit);
        }
    }
}

/// This step's throws by a user into [`Thrown`] (a body thrown again takes the new thrower).
#[allow(clippy::needless_pass_by_value)]
fn record_throws(
    mut feedback: MessageReader<CarryFeedback>,
    users: Query<&InteractionUser>,
    physics: Res<Physics>,
    tick: Res<InteractionTick>,
    mut thrown: ResMut<Thrown>,
) {
    for f in feedback.read() {
        let CarryOutcome::Thrown { body, .. } = f.outcome else { continue };
        let Some(ws) = physics.worlds.active() else { continue };
        if thrown.world.as_ref() != Some(ws) {
            thrown.world = Some(ws.clone());
            thrown.bodies.clear();
        }
        if let Ok(u) = users.get(f.holder) {
            thrown.bodies.insert(body, ThrownBy { user: u.user, tick: tick.0 });
        } else {
            // A holder that is no user (a dev camera): the body flies without a culprit.
            thrown.bodies.remove(&body);
        }
    }
}

/// Bodies at rest, held again or gone leave [`Thrown`]; a changed active world clears it.
#[allow(clippy::needless_pass_by_value)]
fn forget_landed(physics: Res<Physics>, mut thrown: ResMut<Thrown>, mut struck: ResMut<Struck>) {
    if !struck.pairs.is_empty() {
        let world = physics.worlds.active().filter(|ws| struck.world.as_ref() == Some(*ws)).and_then(|ws| physics.world(ws));
        struck.pairs.retain(|&(id, _)| world.is_some_and(|w| in_flight(w, id)));
    }
    if thrown.bodies.is_empty() {
        return;
    }
    let ws = physics.worlds.active().filter(|ws| thrown.world.as_ref() == Some(*ws));
    let Some(world) = ws.and_then(|ws| physics.world(ws)) else {
        thrown.bodies.clear();
        return;
    };
    thrown.bodies.retain(|&id, _| in_flight(world, id));
}

/// Whether `id` still moves by itself: there, awake and not held.
fn in_flight(world: &PhysicsWorld, id: BodyId) -> bool {
    world.is_sleeping(id) == Some(false) && world.layer(id).is_some_and(|l| !l.contains(Layer::HELD))
}

/// One gated contact: both bodies, the raw damage, where and the normal from `a` to `b`.
struct Hit {
    a: BodyId,
    b: BodyId,
    amount: f32,
    point: glam::Vec3,
    normal: glam::Vec3,
}

/// This step's contacts into [`PropDamage`] (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
fn impacts(
    settings: Res<InteractionSettings>,
    physics: Res<Physics>,
    events: Res<PhysicsEvents>,
    streaming: Res<PhysicsStreaming>,
    registry: Res<Destructibles>,
    thrown: Res<Thrown>,
    pieces: Query<&PhysicsBody, With<DebrisPiece>>,
    mut cursor: ResMut<ImpactCursor>,
    mut out: MessageWriter<PropDamage>,
) {
    let from = cursor.0.min(events.0.len());
    cursor.0 = events.0.len();
    let p = settings.0;
    let hits: Vec<Hit> = events.0[from..]
        .iter()
        .filter_map(|e| match *e {
            PhysicsEvent::Contact { a, b, impulse, speed, point, normal, .. } => {
                let amount = impact_damage(impulse, speed, &p);
                // `as_vec3`: interaction frames are f32 world metres (the inverse of debris' `world_pos`).
                (amount > 0.0).then(|| Hit { a, b, amount, point: point.to_f64().as_vec3(), normal })
            }
            _ => None,
        })
        .collect();
    if hits.is_empty() {
        return;
    }
    let Some(ws) = physics.worlds.active() else { return };
    let Some(world) = physics.world(ws) else { return };
    let placements: BTreeMap<BodyId, PlacementId> = registry
        .iter()
        .filter(|(_, d)| !d.gone)
        .filter_map(|(placement, _)| Some((streaming.body(ws, placement)?, placement)))
        .collect();
    let debris: BTreeSet<BodyId> = pieces.iter().filter(|b| &b.worldspace == ws).map(|b| b.id).collect();
    let skip = |id: BodyId| debris.contains(&id) || world.layer(id).is_some_and(|l| l.intersects(NOT_IMPACTS));
    for h in hits {
        if skip(h.a) || skip(h.b) {
            continue;
        }
        let by = |id: BodyId| thrown.get(ws, id).map(|t| t.user);
        for (body, other, dir) in [(h.a, h.b, -h.normal), (h.b, h.a, h.normal)] {
            let Some(&placement) = placements.get(&body) else { continue };
            let culprit = by(other).or_else(|| by(body));
            out.write(PropDamage { placement, amount: h.amount, kind: DAMAGE_IMPACT, point: h.point, dir, culprit });
        }
    }
}
