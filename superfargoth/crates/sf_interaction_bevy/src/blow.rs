//! Blows on placed objects (`docs/specs/interaction-destruction.md` "Blows (C14)"; `physics` feature): a weapon's way through this
//! tick ([`Blow`], written by who knows the weapon) against the bodies of the registered destructibles.
//!
//! - **Meets** ([`BlowSystems`], before `BashSystems::Hits`): each ray is a sphere cast to the first body of [`BLOW_LAYERS`]: what stands
//!   before an object (a wall, another object) keeps the blow off it. Light loose things count (they are `DEBRIS`); characters do not:
//!   who is hit is combat's.
//! - **Low**: a swing is level and a crate or a pot stands on the floor, so an object under the way ([`BlowWay::Swing`]), at most
//!   `interact.blow.low_m` below it, is met as well when nothing stands between it and the fighter: what a swing meets of objects is
//!   the upright fan under its blade. Only registered objects are asked, so nothing else changes.
//! - **Once**: a [`BlowId`] damages one object once, however many ticks it overlaps it. A swing may meet several objects, what flies only one.
//! - **Out**: [`PropDamage`] with the raw amount and the blow's kind ([`crate::DestructionRules`] scales it by the material), and a
//!   [`BlowLanded`] where the rules let the blow do something, for what it looks and sounds like.
//! - **Cost**: what is registered is gone through once per blow, for what lies near it ([`Met::near`]); each tick then asks only those.
//!   Without a blow nothing runs.
//! - Only registered destructibles: a swing at a locked door is no bash.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use glam::{Mat3, Vec2, Vec3};
use sf_controller::{GroundHit, ProbeQuery};
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction::{TagId, UserKey};
use sf_physics_bevy::sf_physics::{BodyId, Layer, PhysicsWorld};
use sf_physics_bevy::{Physics, PhysicsStreaming};
use sf_world::PlacementId;

use crate::{BashSystems, DestructionRules, Destructibles, InteractionSettings, InteractionTick, PropDamage};

/// Which blow: whose (any number that is theirs alone), which of theirs, and which part of it lands by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlowId {
    pub by: u64,
    pub nr: u64,
    pub part: u8,
}

/// How a blow meets objects (module docs).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlowWay {
    /// A blade in a hand: every object it passes, and what stands low under it.
    Swing,
    /// Something that flies: the first object on the way takes it.
    Flight,
}

/// A weapon's way through one tick; written before [`BlowSystems`], on every tick it can hit.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct Blow {
    pub id: BlowId,
    /// Raw damage.
    pub amount: f32,
    /// The damage tag ([`PropDamage::kind`]).
    pub kind: TagId,
    pub culprit: Option<UserKey>,
    pub rays: Vec<(WorldPos, Vec3)>,
    pub radius: f32,
    pub way: BlowWay,
}

/// A blow did something to an object (presentation).
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct BlowLanded {
    pub placement: PlacementId,
    pub point: WorldPos,
    /// Unit, out of the object.
    pub normal: Vec3,
    pub kind: TagId,
    pub material: Option<TagId>,
    pub culprit: Option<UserKey>,
}

/// `FixedUpdate`: the tick's [`Blow`]s into [`PropDamage`].
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BlowSystems;

/// What a blow can meet or be stopped by.
pub const BLOW_LAYERS: Layer = Layer::STATIC.union(Layer::TERRAIN).union(Layer::PROP).union(Layer::DEBRIS);

/// Ticks a blow is remembered after its last ray: past any pause inside a swing.
// tunables: const (memory, not feel: a blow's id is never used again)
const REMEMBER_TICKS: u64 = 600;
// tunables: const (broad phase: an object's middle is at most this far off its pose and the way)
const BROAD_M: f32 = 4.0;
/// How far a blow goes on before what is near it is gathered anew (a swing never does, what flies now and then).
// tunables: const (broad phase, no effect on what is met)
const GATHER_M: f32 = 8.0;

/// What is known of one blow.
#[derive(Default)]
struct Met {
    /// The last tick it had a way.
    seen: u64,
    hit: Vec<PlacementId>,
    /// The bodies of the registered destructibles around where it was then.
    near: Option<(WorldPos, BTreeMap<BodyId, PlacementId>)>,
}

/// The bodies of the registered destructibles that `b` can meet before it has gone [`GATHER_M`] on.
fn gather(b: &Blow, at: WorldPos, low: f32, world: &PhysicsWorld, bodies: impl Iterator<Item = (BodyId, PlacementId)>) -> BTreeMap<BodyId, PlacementId> {
    let reach = b.rays.iter().map(|(from, way)| at.delta_f32(*from).length() + way.length()).fold(0.0, f32::max);
    let far = reach + b.radius + low.max(0.0) + BROAD_M + GATHER_M;
    bodies.filter(|(body, _)| world.pose(*body).is_some_and(|p| at.delta_f32(p.pos).length() < far)).collect()
}

pub(crate) fn build(app: &mut bevy_app::App) {
    app.add_message::<Blow>()
        .add_message::<BlowLanded>()
        .configure_sets(
            bevy_app::FixedUpdate,
            BlowSystems.before(BashSystems::Hits).run_if(resource_exists::<Physics>).run_if(resource_exists::<PhysicsStreaming>),
        )
        .add_systems(bevy_app::FixedUpdate, meet.in_set(BlowSystems).run_if(on_message::<Blow>));
}

/// The bodies of the registered destructibles near a blow.
struct Targets<'a> {
    world: &'a PhysicsWorld,
    placements: &'a BTreeMap<BodyId, PlacementId>,
}

impl Targets<'_> {
    /// The first body on the way from `from`, if it is one of them.
    fn first(&self, from: WorldPos, way: Vec3, radius: f32) -> Option<(PlacementId, GroundHit)> {
        let dir = way.try_normalize()?;
        let (body, at) = self.world.probe(BLOW_LAYERS).cast(&ProbeQuery::sphere(from, dir, way.length(), radius))?;
        Some((*self.placements.get(&body)?, at))
    }

    /// Those under the way of a swing, at most `low` below it (module docs, "Low"), each with where it is met.
    fn below(&self, from: WorldPos, way: Vec3, radius: f32, low: f32) -> Vec<(PlacementId, GroundHit, Vec3)> {
        let reach = Vec2::new(way.x, way.z).length();
        let Some(ahead) = Vec3::new(way.x, 0.0, way.z).try_normalize().filter(|_| low > 0.0) else { return Vec::new() };
        let mut out = Vec::new();
        for (&body, &placement) in self.placements {
            let near = |p: WorldTransform| from.delta_f32(p.pos).length() < reach + low + BROAD_M;
            let Some(pose) = self.world.pose(body).filter(|p| near(*p)) else { continue };
            let Some((lo, hi)) = self.world.local_bounds(body) else { continue };
            let half = Mat3::from_quat(pose.rotation).abs() * ((hi - lo) / 2.0);
            let middle = from.delta_f32(pose.pos) + pose.rotation * ((lo + hi) / 2.0);
            let along = middle.dot(ahead);
            if along <= 0.0 {
                continue;
            }
            let on = ahead * along.min(reach);
            let off = (middle - on).with_y(0.0);
            let under = way.y * along.min(reach) / reach - (middle.y + half.y);
            if off.x.abs() > half.x + radius || off.z.abs() > half.z + radius || !(0.0..=low).contains(&under) {
                continue;
            }
            // Well inside it, so that a round thing in a square box is met too.
            let core = half * 0.5;
            let aim = on.with_y(middle.y).clamp(middle - core, middle + core);
            let Some((met, at)) = self.first(from, aim, radius).filter(|(p, _)| *p == placement) else { continue };
            if from.delta_f32(at.point).with_y(0.0).length() <= reach + radius {
                out.push((met, at, aim));
            }
        }
        out
    }
}

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn meet(
    mut blows: MessageReader<Blow>,
    (physics, streaming): (Res<Physics>, Res<PhysicsStreaming>),
    (registry, rules): (Res<Destructibles>, Res<DestructionRules>),
    (tick, settings): (Res<InteractionTick>, Res<InteractionSettings>),
    mut done: Local<BTreeMap<BlowId, Met>>,
    mut damage: MessageWriter<PropDamage>,
    mut landed: MessageWriter<BlowLanded>,
) {
    let now = tick.0.0;
    done.retain(|_, met| now.wrapping_sub(met.seen) < REMEMBER_TICKS);
    let Some((ws, world)) = physics.worlds.active().and_then(|ws| Some((ws, physics.world(ws)?))) else { return };
    let low = settings.0.blow_low_m;
    let stands = |p: PlacementId| registry.get(p).is_some_and(|d| !d.gone);
    for b in blows.read() {
        let Some(&(start, _)) = b.rays.first() else { continue };
        let Met { seen, hit, near } = done.entry(b.id).or_default();
        *seen = now;
        let (_, placements) = match near.take() {
            Some(n) if n.0.delta_f32(start).length() < GATHER_M => near.insert(n),
            _ => {
                let bodies = registry.iter().filter(|(_, d)| !d.gone).filter_map(|(p, _)| Some((streaming.body(ws, p)?, p)));
                near.insert((start, gather(b, start, low, world, bodies)))
            }
        };
        if placements.is_empty() {
            continue;
        }
        let targets = Targets { world, placements };
        for &(from, way) in &b.rays {
            let mut met: Vec<_> = targets.first(from, way, b.radius).map(|(p, at)| (p, at, way)).into_iter().collect();
            match b.way {
                BlowWay::Swing => met.extend(targets.below(from, way, b.radius, low)),
                BlowWay::Flight if !hit.is_empty() => break,
                BlowWay::Flight => {}
            }
            for (placement, at, way) in met {
                if hit.contains(&placement) || !stands(placement) {
                    continue;
                }
                hit.push(placement);
                // Interaction frames are f32 world metres.
                let (point, dir) = (at.point.to_f64().as_vec3(), way.normalize_or(-at.normal));
                damage.write(PropDamage { placement, amount: b.amount, kind: b.kind, point, dir, culprit: b.culprit });
                let material = registry.get(placement).and_then(|d| d.def.material);
                if b.amount * rules.factor(b.kind, material) > 0.0 {
                    landed.write(BlowLanded { placement, point: at.point, normal: at.normal, kind: b.kind, material, culprit: b.culprit });
                }
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::float_cmp)] // what nothing met is exactly as before
#[path = "tests_blow.rs"]
mod tests;
