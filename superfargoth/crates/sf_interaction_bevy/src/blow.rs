//! Blows on placed objects (`docs/specs/interaction-destruction.md` "Blows (C14)"; `physics` feature): a weapon's way through this
//! tick ([`Blow`], written by who knows the weapon) against the bodies of the registered destructibles.
//!
//! - **Meets** ([`BlowSystems`], before `BashSystems::Hits`): each ray is a sphere cast to the first body of [`BLOW_LAYERS`]: what stands
//!   before an object (a wall, another object) keeps the blow off it. Light loose things count (they are `DEBRIS`); characters do not:
//!   who is hit is combat's.
//! - **Once**: a [`BlowId`] damages one object once, however many ticks it overlaps it. It may meet several objects.
//! - **Out**: [`PropDamage`] with the raw amount and the blow's kind ([`crate::DestructionRules`] scales it by the material), and a
//!   [`BlowLanded`] where the rules let the blow do something, for what it looks and sounds like.
//! - Only registered destructibles: a swing at a locked door is no bash.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use glam::Vec3;
use sf_controller::ProbeQuery;
use sf_coords::WorldPos;
use sf_interaction::{TagId, UserKey};
use sf_physics_bevy::sf_physics::{BodyId, Layer};
use sf_physics_bevy::{Physics, PhysicsStreaming};
use sf_world::PlacementId;

use crate::{BashSystems, DestructionRules, Destructibles, InteractionTick, PropDamage};

/// Which blow: whose (any number that is theirs alone), which of theirs, and which part of it lands by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlowId {
    pub by: u64,
    pub nr: u64,
    pub part: u8,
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

pub(crate) fn build(app: &mut bevy_app::App) {
    app.add_message::<Blow>()
        .add_message::<BlowLanded>()
        .configure_sets(
            bevy_app::FixedUpdate,
            BlowSystems.before(BashSystems::Hits).run_if(resource_exists::<Physics>).run_if(resource_exists::<PhysicsStreaming>),
        )
        .add_systems(bevy_app::FixedUpdate, meet.in_set(BlowSystems).run_if(on_message::<Blow>));
}

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn meet(
    mut blows: MessageReader<Blow>,
    (physics, streaming): (Res<Physics>, Res<PhysicsStreaming>),
    (registry, rules): (Res<Destructibles>, Res<DestructionRules>),
    tick: Res<InteractionTick>,
    mut done: Local<BTreeMap<BlowId, (u64, Vec<PlacementId>)>>,
    mut damage: MessageWriter<PropDamage>,
    mut landed: MessageWriter<BlowLanded>,
) {
    let now = tick.0.0;
    done.retain(|_, (seen, _)| now.wrapping_sub(*seen) < REMEMBER_TICKS);
    let Some((ws, world)) = physics.worlds.active().and_then(|ws| Some((ws, physics.world(ws)?))) else { return };
    let placements: BTreeMap<BodyId, PlacementId> =
        registry.iter().filter(|(_, d)| !d.gone).filter_map(|(p, _)| Some((streaming.body(ws, p)?, p))).collect();
    if placements.is_empty() {
        blows.clear();
        return;
    }
    let probe = world.probe(BLOW_LAYERS);
    for b in blows.read() {
        let (seen, hit) = done.entry(b.id).or_default();
        *seen = now;
        for &(from, way) in &b.rays {
            let Some(dir) = way.try_normalize() else { continue };
            let Some((body, at)) = probe.cast(&ProbeQuery::sphere(from, dir, way.length(), b.radius)) else { continue };
            let Some(&placement) = placements.get(&body).filter(|p| !hit.contains(p)) else { continue };
            hit.push(placement);
            // Interaction frames are f32 world metres.
            damage.write(PropDamage { placement, amount: b.amount, kind: b.kind, point: at.point.to_f64().as_vec3(), dir, culprit: b.culprit });
            let material = registry.get(placement).and_then(|d| d.def.material);
            if b.amount * rules.factor(b.kind, material) > 0.0 {
                landed.write(BlowLanded { placement, point: at.point, normal: at.normal, kind: b.kind, material, culprit: b.culprit });
            }
        }
    }
}

#[cfg(test)]
#[path = "tests_blow.rs"]
mod tests;
