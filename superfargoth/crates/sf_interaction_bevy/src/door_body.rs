//! A swing door's body and visuals follow its leaf (`physics` feature; crate docs, "Swing doors").
//!
//! The shell ([`crate::Doors`]) publishes the leaf's world frame; this module puts the door's
//! kinematic body there and hangs the visuals on that body. **The host's part** is two entries per
//! door: one in [`DoorBodies`] while the door is resident (its worldspace, its closed pose at full
//! precision, and its body when the host made it; a streamed placement's body is found in
//! [`PhysicsStreaming`]), and a [`DoorPivot`] on the entity its visuals hang under (no pivot:
//! nothing drawn follows). The host inserts the body as kinematic.
//!
//! - **Blocked sweeps** ([`block_sweeps`], `FixedUpdate`, between `DoorSystems::Plan` and
//!   `::Commit`): a moving swing door whose leaf's next pose would touch a character
//!   (`Layer::CHARACTER`), or come nearer to one it touches, is held for that tick
//!   (`DoorSweeps::block`): it pauses while someone stands in its path and resumes from the same
//!   point when they leave, so its kinematic body is never driven into a character (the core's
//!   rule, slice `IN33a`: blocked = pause). The capsule body is thinner than its mover (`PushParams::capsule_inset`), so touching
//!   counts from the mover's own surface: a test of the capsule alone lets a slow leaf push its
//!   character along. Only characters block: static walls and frames overlap leaves all the time,
//!   and props are pushed by the sweep.
//! - **Bodies** ([`move_bodies`], `FixedUpdate`, after `DoorSystems::Commit`, before
//!   `PhysicsSystems::Step`): each `DoorMoved` of a resident swing door whose body is in sets the
//!   body's kinematic target to the leaf pose (a swing step: the step sweeps it there and pushes
//!   characters) or, with `snap`, teleports it (a restored rest state).
//! - **Late bodies** ([`pose_new_bodies`], `Update`, after `PhysicsSystems::Stream`): a body that
//!   is new since the last frame is teleported to the leaf pose when the door is not at its closed
//!   frame (a rest restored before the body existed).
//! - **Visuals** ([`follow_pivots`], `Update`, after the late bodies): the
//!   [`DoorPivot`] of a resident swing door that has a cause ([`Following`]) takes its body's pose
//!   interpolated by the fixed step's overstep (as item pivots do); without a body (physics off, or
//!   not inserted yet) the shell's leaf now. A pivot's `Transform` is written only when it changed. A
//!   cause: a committed step or a rest, a new body, pivot or listing, an index change. A door at rest
//!   is not looked at.
//!
//! The leaf pose keeps the placement's full-precision position ([`leaf_pose`]): the f32 leaf frame
//! only gives the hinge's offset and the rotation. Every physics resource is optional: without
//! physics the bodies' systems do nothing and the pivots follow the shell.

use std::collections::{BTreeMap, BTreeSet};

use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time};
use bevy_transform::components::Transform;
use glam::Vec3;
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction::{Frame, Tick};
use sf_physics_bevy::sf_physics::{BodyId, Layer, PushParams};
use sf_physics_bevy::{Physics, PhysicsStreaming, PhysicsSystems};
use sf_world::{PlacementId, WorldspaceId};

use crate::door::DoorsRun;
use crate::{DoorMoved, DoorSweeps, DoorSystems, Doors, IndexChange, InteractionTick};

/// One resident swing door's place and body (module docs).
#[derive(Clone, Debug)]
pub struct DoorBody {
    worldspace: WorldspaceId,
    /// The closed placement, full precision.
    closed: WorldTransform,
    /// The host's own body (`None`: looked up in [`PhysicsStreaming`]).
    body: Option<BodyId>,
    /// The body last seen for this door (a new one is posed at the leaf).
    posed: Option<BodyId>,
}

impl DoorBody {
    /// A door whose body the placement streaming inserts.
    #[must_use]
    pub fn streamed(worldspace: WorldspaceId, closed: WorldTransform) -> Self {
        Self { worldspace, closed, body: None, posed: None }
    }

    /// A door whose kinematic body the host inserted itself.
    #[must_use]
    pub fn owned(worldspace: WorldspaceId, closed: WorldTransform, body: BodyId) -> Self {
        Self { worldspace, closed, body: Some(body), posed: None }
    }

    /// The body to move now, if it is in.
    fn find(&self, id: PlacementId, streaming: Option<&PhysicsStreaming>) -> Option<BodyId> {
        self.body.or_else(|| streaming?.body(&self.worldspace, id))
    }
}

/// The resident swing doors whose bodies and visuals this module moves, by placement: filled by
/// the host.
#[derive(Resource, Clone, Debug, Default)]
pub struct DoorBodies {
    all: BTreeMap<PlacementId, DoorBody>,
    /// Listed, or given another body, since [`follow_pivots`] last looked.
    fresh: BTreeSet<PlacementId>,
}

impl DoorBodies {
    pub fn insert(&mut self, id: PlacementId, door: DoorBody) {
        self.all.insert(id, door);
        self.fresh.insert(id);
    }

    #[must_use]
    pub fn contains(&self, id: PlacementId) -> bool {
        self.all.contains_key(&id)
    }

    pub fn remove(&mut self, id: PlacementId) {
        self.all.remove(&id);
    }
}

/// The pivot of a swing door's visuals: the placement's translation and rotation (the scale
/// stays on the visuals).
#[derive(Component, Clone, Debug)]
pub struct DoorPivot {
    pub worldspace: WorldspaceId,
    pub id: PlacementId,
    /// The world position of the pivot's parent.
    pub origin: WorldPos,
    /// The closed leaf's centre in the object's frame, metres, scale applied (zero: not known).
    pub doorway: Vec3,
}

/// The spawned pivot of each swing door, by placement (kept by [`track_pivot`], [`forget_pivot`]).
#[derive(Resource, Clone, Debug, Default)]
pub struct DoorPivots {
    all: BTreeMap<PlacementId, Entity>,
    /// Spawned since [`follow_pivots`] last looked.
    fresh: BTreeSet<PlacementId>,
}

impl DoorPivots {
    #[must_use]
    pub fn get(&self, id: PlacementId) -> Option<Entity> {
        self.all.get(&id).copied()
    }
}

/// The module's resources, observers and systems (module docs).
pub(crate) fn build(app: &mut App) {
    app.init_resource::<DoorBodies>()
        .init_resource::<DoorPivots>()
        .init_resource::<Following>()
        .add_observer(track_pivot)
        .add_observer(forget_pivot)
        .add_systems(FixedUpdate, block_sweeps.in_set(DoorsRun).after(DoorSystems::Plan).before(DoorSystems::Commit))
        .add_systems(FixedUpdate, move_bodies.in_set(DoorsRun).after(DoorSystems::Commit).before(PhysicsSystems::Step))
        .add_systems(Update, (pose_new_bodies, follow_pivots).chain().after(PhysicsSystems::Stream));
}

/// Lists a spawned pivot (the newest of a placement wins).
fn track_pivot(add: On<Add<DoorPivot>>, pivots: Query<&DoorPivot>, mut map: ResMut<DoorPivots>) {
    let Ok(pivot) = pivots.get(add.entity) else { return };
    map.all.insert(pivot.id, add.entity);
    map.fresh.insert(pivot.id);
}

/// Drops a pivot's entry when it loses [`DoorPivot`] (its host despawned it), unless a respawn
/// already replaced it.
fn forget_pivot(remove: On<Remove<DoorPivot>>, pivots: Query<&DoorPivot>, mut map: ResMut<DoorPivots>) {
    let Ok(pivot) = pivots.get(remove.entity) else { return };
    if map.all.get(&pivot.id) == Some(&remove.entity) {
        map.all.remove(&pivot.id);
    }
}

/// The body pose of a door closed at `closed` (full precision) whose shell frame is `object` and
/// whose leaf is at `leaf`: the closed position moved by the leaf's offset from the object, the
/// leaf's rotation, the placement's scale.
#[must_use]
pub fn leaf_pose(closed: &WorldTransform, object: &Frame, leaf: &Frame) -> WorldTransform {
    WorldTransform { pos: closed.pos.offset(leaf.translation - object.translation), rotation: leaf.rotation, scale: closed.scale }
}

/// Holds each moving swing door whose leaf's next pose overlaps a character (module docs).
#[allow(clippy::needless_pass_by_value)]
fn block_sweeps(
    mut sweeps: ResMut<DoorSweeps>,
    bodies: Res<DoorBodies>,
    doors: Res<Doors>,
    streaming: Option<Res<PhysicsStreaming>>,
    physics: Option<ResMut<Physics>>,
    mut blocked: Local<Vec<PlacementId>>,
) {
    let Some(mut physics) = physics else { return };
    if sweeps.iter().next().is_none() {
        return;
    }
    let push = PushParams::default();
    let touch = push.capsule_inset + push.reach;
    for (id, sweep) in sweeps.iter() {
        let (Some(door), Some(shell)) = (bodies.all.get(&id), doors.get(id)) else { continue };
        let Some(body) = door.find(id, streaming.as_deref()) else { continue };
        let Some(world) = physics.world_mut(&door.worldspace) else { continue };
        world.refresh_queries();
        let gap = |leaf: &Frame| world.body_gap_at(body, leaf_pose(&door.closed, &shell.object, leaf), Layer::CHARACTER, touch);
        // A leaf that leaves a character it touches is free to go.
        if gap(&sweep.next).is_some_and(|next| next <= 0.0 || gap(&shell.leaf()).is_none_or(|now| next < now)) {
            blocked.push(id);
        }
    }
    for id in blocked.drain(..) {
        sweeps.block(id);
    }
}

/// Each `DoorMoved` of a resident swing door moves its body (module docs).
#[allow(clippy::needless_pass_by_value)]
fn move_bodies(
    mut moved: MessageReader<DoorMoved>,
    bodies: Res<DoorBodies>,
    doors: Res<Doors>,
    streaming: Option<Res<PhysicsStreaming>>,
    physics: Option<ResMut<Physics>>,
) {
    let Some(mut physics) = physics else { return };
    for m in moved.read() {
        let (Some(door), Some(shell)) = (bodies.all.get(&m.placement), doors.get(m.placement)) else { continue };
        let Some(body) = door.find(m.placement, streaming.as_deref()) else { continue };
        let Some(world) = physics.world_mut(&door.worldspace) else { continue };
        let pose = leaf_pose(&door.closed, &shell.object, &m.leaf);
        if m.snap {
            world.set_pose(body, pose);
        } else {
            world.set_kinematic_target(body, pose);
        }
    }
}

/// A body inserted since the last frame is put at the door's leaf (module docs).
#[allow(clippy::needless_pass_by_value)]
fn pose_new_bodies(
    mut bodies: ResMut<DoorBodies>,
    doors: Res<Doors>,
    streaming: Option<Res<PhysicsStreaming>>,
    physics: Option<ResMut<Physics>>,
) {
    let Some(mut physics) = physics else { return };
    let DoorBodies { all, fresh } = bodies.bypass_change_detection();
    for (&id, door) in all {
        let body = door.find(id, streaming.as_deref());
        if body == door.posed {
            continue;
        }
        fresh.insert(id);
        let Some(body) = body else {
            door.posed = None;
            continue;
        };
        // Not registered by the shell yet: retried next frame.
        let Some(shell) = doors.get(id) else { continue };
        door.posed = Some(body);
        let leaf = shell.leaf();
        if leaf == shell.object {
            continue;
        }
        if let Some(world) = physics.world_mut(&door.worldspace) {
            world.set_pose(body, leaf_pose(&door.closed, &shell.object, &leaf));
        }
    }
}

/// Ticks a pivot is followed after its door's last cause: the body steps in the cause's tick, its last two poses are the
/// same one tick later, and an index change is registered in the tick after its message.
const FOLLOW_TICKS: u64 = 2; // tunables: const (the steps a pose takes to come to rest)

/// How near a body is to the shell's leaf to be at rest there: metres, and the cosine of half the angle between them.
const AT_LEAF: (f32, f32) = (1e-3, 1.0 - 1e-6); // tunables: const (rounding, not feel)

/// The doors whose pivots are followed now, each until this tick at least.
#[derive(Resource, Debug, Default)]
pub(crate) struct Following(pub(crate) BTreeMap<PlacementId, Tick>);

/// The pivot of each door that moved, or whose body, pivot or place is new, follows its body, else the shell's leaf
/// (module docs). A door at rest is not looked at.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
fn follow_pivots(
    mut bodies: ResMut<DoorBodies>,
    doors: Res<Doors>,
    mut map: ResMut<DoorPivots>,
    streaming: Option<Res<PhysicsStreaming>>,
    physics: Option<Res<Physics>>,
    time: Option<Res<Time<Fixed>>>,
    tick: Res<InteractionTick>,
    mut moved: MessageReader<DoorMoved>,
    mut changes: MessageReader<IndexChange>,
    mut following: ResMut<Following>,
    mut pivots: Query<(&DoorPivot, &mut Transform)>,
) {
    let until = tick.0.plus(FOLLOW_TICKS);
    let following = &mut following.bypass_change_detection().0;
    let bodies = bodies.bypass_change_detection();
    let fresh = std::mem::take(&mut bodies.fresh).into_iter().chain(std::mem::take(&mut map.bypass_change_detection().fresh));
    let causes = fresh.chain(moved.read().map(|m| m.placement)).chain(changes.read().map(IndexChange::placement));
    following.extend(causes.filter(|id| bodies.all.contains_key(id)).map(|id| (id, until)));
    if following.is_empty() {
        return;
    }
    let alpha = time.map_or(1.0, |t| t.overstep_fraction());
    following.retain(|&id, until| {
        let Some(door) = bodies.all.get(&id) else { return false };
        // A pivot that comes later is a cause of its own.
        let Some((pivot, mut t)) = map.get(id).and_then(|entity| pivots.get_mut(entity).ok()) else { return false };
        let leaf = doors.get(id).map(|shell| leaf_pose(&door.closed, &shell.object, &shell.leaf()));
        let body = door.find(id, streaming.as_deref());
        let world = physics.as_ref().and_then(|p| p.world(&door.worldspace));
        let pose = match (body, world) {
            (Some(body), Some(world)) => world.pose_at(body, alpha),
            _ => leaf,
        };
        let waits = tick.0 < *until;
        let Some(pose) = pose else { return waits };
        let translation = pivot.origin.delta_f32(pose.pos);
        if t.translation != translation || t.rotation != pose.rotation {
            t.translation = translation;
            t.rotation = pose.rotation;
        }
        // A body whose world stands still has its step to the leaf still before it.
        waits || leaf.is_some_and(|leaf| !at_leaf(&pose, &leaf))
    });
}

/// Whether a body stands at its door's leaf (module docs).
fn at_leaf(pose: &WorldTransform, leaf: &WorldTransform) -> bool {
    leaf.pos.delta_f32(pose.pos).length() <= AT_LEAF.0 && pose.rotation.dot(leaf.rotation).abs() >= AT_LEAF.1
}
