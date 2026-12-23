//! Home poses (`physics` feature; `interaction-activities.md` "Home poses"): where a piece of furniture or a loose prop
//! belongs, so a use that was cut short (a chair left out, a cup dropped in a fight) does not make a new place for it.
//!
//! - **Stored** as the [`HOME_STATE_OWNER`] state blob of its placement in the world overlay, which saves it and drops it
//!   with the placement's reset. A thing nobody moved has none: its home is where it is.
//! - **A piece** (`crate::furniture`): its first move by a use stores where it stood; later ones leave that alone. One
//!   carried away (`LoosenFurniture`) belongs where it comes to rest. One moved before homes were kept (an older save)
//!   belongs where the world has it authored, when a slide can have left it where it is ([`adopt`]).
//! - **A prop** that a [`KeepsHome`] carrier takes ([`Homes::keep`]): where its body went into the world, so one knocked
//!   off its table still belongs on it.
//! - **A hand that moves on purpose** is every other carrier (the player's): what it takes has no home until it lies
//!   still, then that is its home ([`MovedByHand`]). A host whose carrier keeps homes sets a prop's new place itself
//!   ([`Homes::set`]: an errand's destination).

use std::collections::BTreeSet;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use glam::{IVec3, Quat, Vec3};
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction::object_use::{ObjectUse, PropMotion, Then};
use sf_physics_bevy::sf_physics::{BodyId, BodyKind};
use sf_physics_bevy::{Holder, ItemPivot, Physics, PhysicsStreaming, PhysicsSystems};
use sf_world::{Placement, PlacementId, PlacementOverlay, WorldspaceId};
use sf_world_bevy::{AuthoredPoses, WorldOverlay};

use crate::InteractionSettings;

/// The overlay state blob of a home pose.
pub const HOME_STATE_OWNER: &str = "home";

/// A carrier whose takes do not move a prop's home (module docs): an NPC's.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct KeepsHome;

/// Props a hand moved on purpose that do not lie still yet: home is wherever they are.
#[derive(Resource, Clone, Debug, Default)]
pub struct MovedByHand(BTreeSet<(WorldspaceId, PlacementId)>);

/// Cell, local offset and rotation, little endian.
fn encode(pose: &WorldTransform) -> Vec<u8> {
    let (c, o, r) = (pose.pos.cell, pose.pos.local, pose.rotation);
    let ints = [c.x, c.y, c.z].into_iter().flat_map(i32::to_le_bytes);
    ints.chain([o.x, o.y, o.z, r.x, r.y, r.z, r.w].into_iter().flat_map(f32::to_le_bytes)).collect()
}

fn decode(bytes: &[u8]) -> Option<WorldTransform> {
    let (words, rest) = bytes.as_chunks::<4>();
    let &[cx, cy, cz, ox, oy, oz, rx, ry, rz, rw] = words else { return None };
    let cell = IVec3::from_array([cx, cy, cz].map(i32::from_le_bytes));
    let local = Vec3::from_array([ox, oy, oz].map(f32::from_le_bytes));
    let rotation = Quat::from_array([rx, ry, rz, rw].map(f32::from_le_bytes));
    (rest.is_empty() && local.is_finite() && rotation.is_normalized()).then_some(WorldTransform { pos: WorldPos { cell, local }, rotation, scale: Vec3::ONE })
}

/// The stored home of `id`.
#[must_use]
pub fn stored(overlay: &WorldOverlay, id: PlacementId) -> Option<WorldTransform> {
    decode(overlay.0.read().unwrap_or_else(std::sync::PoisonError::into_inner).state(id, HOME_STATE_OWNER)?)
}

/// `id` belongs at `pose` from now on.
pub fn store(overlay: &WorldOverlay, id: PlacementId, pose: &WorldTransform) {
    store_in(&mut overlay.0.write().unwrap_or_else(std::sync::PoisonError::into_inner), id, pose);
}

/// [`store`] in an overlay the caller holds (a save's copy).
pub(crate) fn store_in(overlay: &mut PlacementOverlay, id: PlacementId, pose: &WorldTransform) {
    overlay.set_state(id, HOME_STATE_OWNER, encode(pose));
}

/// How far a piece that only slid may be turned, radians.
// tunables: const (numeric noise: a slide turns nothing, a piece carried off and put down faces as its carrier did)
const SLID_TURN: f32 = 0.01;

/// The moved `piece` is resident with no home: one a use slid there belongs where the index has it, so a chair left out in
/// a save from before homes is pushed in, not pulled out further. One that is turned was carried off: home is where it is.
pub fn adopt(world: &World, piece: &Placement) {
    let Some(overlay) = world.get_resource::<WorldOverlay>() else { return };
    if stored(overlay, piece.id).is_some() || overlay.0.read().unwrap_or_else(std::sync::PoisonError::into_inner).placed(piece.id).is_none() {
        return;
    }
    let authored = world.get_resource::<AuthoredPoses>().and_then(|a| a.get(piece.id));
    if let Some(authored) = authored.filter(|a| a.rotation.angle_between(piece.transform.rotation) <= SLID_TURN) {
        store(overlay, piece.id, &authored);
    }
}

/// How far `u` slides a piece at `now` whose home is `home` (`seat`: the use's prop frame), m, at most its record's
/// distance: a use that leads into a slot pulls it as far out of its home as the record says, counting what it is out
/// already; any other brings it home. `None`: the record's distance (no slide, no home).
#[must_use]
pub fn travel(u: &ObjectUse, seat: Quat, now: &WorldTransform, home: Option<&WorldTransform>) -> Option<f32> {
    let PropMotion::Slide { axis, distance } = u.prop_motion else { return None };
    let most = distance.abs();
    let along = home?.pos.delta_f32(now.pos).dot(seat * axis * distance.signum());
    let left = if matches!(u.then, Some(Then::Slot(_))) { most - along } else { -along };
    Some(left.clamp(0.0, most))
}

/// Homes as a host reads and keeps them.
#[derive(SystemParam)]
pub struct Homes<'w> {
    overlay: Option<Res<'w, WorldOverlay>>,
    settings: Option<Res<'w, InteractionSettings>>,
    physics: Option<Res<'w, Physics>>,
    streaming: Option<Res<'w, PhysicsStreaming>>,
    by_hand: Option<Res<'w, MovedByHand>>,
}

impl Homes<'_> {
    /// The stored home of `id` (a piece's; `None`: where it is).
    #[must_use]
    pub fn stored(&self, id: PlacementId) -> Option<WorldTransform> {
        stored(self.overlay.as_deref()?, id)
    }

    /// Where the item `id` belongs (module docs); `None`: it has no body here.
    #[must_use]
    pub fn item(&self, worldspace: &WorldspaceId, id: PlacementId) -> Option<WorldTransform> {
        let streaming = self.streaming.as_deref()?;
        let now = self.physics.as_deref()?.worlds.get(worldspace)?.pose(streaming.body(worldspace, id)?)?;
        if let Some(home) = self.stored(id) {
            return Some(WorldTransform { scale: now.scale, ..home });
        }
        if self.by_hand.as_deref().is_some_and(|m| m.0.contains(&(worldspace.clone(), id))) {
            return Some(now);
        }
        // It settled a little after it went in: the settled pose.
        let start = streaming.item_start(worldspace, id).filter(|s| s.pos.delta_f32(now.pos).length() > self.near_m());
        Some(start.map_or(now, |s| WorldTransform { scale: now.scale, ..s }))
    }

    /// A [`KeepsHome`] carrier takes the item `id`: its home is stored, unless one is.
    pub fn keep(&self, worldspace: &WorldspaceId, id: PlacementId) {
        if self.stored(id).is_none()
            && let Some(home) = self.item(worldspace, id)
        {
            self.set(id, &home);
        }
    }

    /// `id` belongs at `pose` from now on.
    pub fn set(&self, id: PlacementId, pose: &WorldTransform) {
        if let Some(overlay) = self.overlay.as_deref() {
            store(overlay, id, pose);
        }
    }

    /// `interact.home.near_m`.
    #[must_use]
    pub fn near_m(&self) -> f32 {
        self.settings.as_deref().copied().unwrap_or_default().0.home_near_m
    }
}

pub(crate) fn build(app: &mut App) {
    app.init_resource::<WorldOverlay>().init_resource::<MovedByHand>().add_systems(Update, by_hand.after(PhysicsSystems::Carry));
}

/// What a hand that moves on purpose takes loses its home, and gets a new one where it lies still (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn by_hand(
    mut moved: ResMut<MovedByHand>,
    overlay: Res<WorldOverlay>,
    (physics, streaming): (Option<Res<Physics>>, Option<Res<PhysicsStreaming>>),
    hands: Query<(Entity, &Holder), Without<KeepsHome>>,
    holders: Query<&Holder>,
    items: Query<&ItemPivot>,
    mut seen: Local<Vec<(Entity, BodyId)>>,
) {
    let (Some(physics), Some(streaming)) = (physics, streaming) else { return };
    let holding: Vec<(Entity, BodyId)> = hands.iter().filter_map(|(e, h)| Some((e, h.carrier.held()?))).collect();
    for (_, body) in holding.iter().filter(|h| !seen.contains(h)) {
        let Some(ws) = physics.worlds.active() else { continue };
        if let Some(item) = items.iter().find(|p| &p.worldspace == ws && streaming.body(ws, p.id) == Some(*body)) {
            overlay.0.write().unwrap_or_else(std::sync::PoisonError::into_inner).clear_state(item.id, HOME_STATE_OWNER);
            moved.0.insert((ws.clone(), item.id));
        }
    }
    *seen = holding;
    if moved.0.is_empty() {
        return;
    }
    moved.0.retain(|(ws, id)| {
        // Gone, or a carrier that keeps homes took it meanwhile and stored where it was.
        let Some((world, body)) = physics.worlds.get(ws).zip(streaming.body(ws, *id)) else { return false };
        if stored(&overlay, *id).is_some() {
            return false;
        }
        let free = matches!(world.kind(body), Some(BodyKind::Dynamic { .. })) && !holders.iter().any(|h| h.carrier.held() == Some(body));
        let Some(pose) = world.pose(body).filter(|_| free && world.is_sleeping(body) == Some(true)) else { return true };
        store(&overlay, *id, &pose);
        false
    });
}
