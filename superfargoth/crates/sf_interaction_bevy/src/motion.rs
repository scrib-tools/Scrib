//! A used object moves, shell (`physics` feature; `docs/specs/interaction-outcomes.md` "As built (motion)"): what is
//! drawn of an object follows the `motions` of its def ([`crate::InteractionData::motions`]) as its states change.
//!
//! - **The host's part** is one [`Movers`] entry per object that may move: the entity it is drawn under, that entity's
//!   transform at rest, and its body if it has one. A swing door is not one (`door_body` moves it).
//! - **A streamed placement** ([`Mover::streamed`]) is listed while it is resident; its body is found in
//!   [`PhysicsStreaming`] and its visuals by the [`MotionPivot`] the host spawns them under. Pivot, entry and body come
//!   in any order: each is put where the object stands once it is there. Without a pivot neither is moved. Outside
//!   residency the host puts the pivot where [`stands`] says, so entering or leaving changes nothing visible.
//! - **Scale**: a motion is in the model's metres, so a placement of twice the size moves twice as far.
//! - **Follow** ([`follow`], `FixedUpdate`, after [`ObjectStateSystems`]): when tags changed, each object's `while`
//!   filters are read again. One that entered the index, or whose saved state was put back, in this tick is posed at
//!   the end of its motions at once: nobody saw it move. So is every one after a data rebuild or a flip of
//!   `interact.motion.enabled`.
//! - **Move** ([`run`], `Update`): only objects in motion are touched; one that settled is not looked at again.
//! - **The body** stays where the object stood while it moves, then is put where it now stands, once no character is in
//!   the way: the aim meets what is seen, and nobody is pushed. So a motion never carries or shoves anything.

use std::collections::BTreeMap;

use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::prelude::*;
use bevy_time::Time;
use bevy_transform::components::Transform;
use glam::Vec3;
use sf_coords::WorldTransform;
use sf_interaction::motion::offset;
use sf_interaction::data::ObjectFacts;
use sf_interaction::{Frame, Motion, MotionState};
use sf_physics_bevy::sf_physics::{BodyId, Layer};
use sf_physics_bevy::{Physics, PhysicsStreaming, PhysicsSystems};
use sf_world::{PlacementId, WorldspaceId};

use crate::{
    DoorRest, IndexChange, InteractionData, InteractionDefs, InteractionSettings, InteractionStateTags, LightRest,
    ObjectStateSystems, ObjectStatesRest, blob_tags,
};

/// One object that may move (module docs).
#[derive(Clone, Debug)]
pub struct Mover {
    /// The entity it is drawn under and its transform at rest; `None`: its [`MotionPivot`].
    drawn: Option<(Entity, Transform)>,
    scale: Vec3,
    body: Option<Body>,
    /// `None`: its def is not known yet.
    motions: Option<Vec<Motion>>,
    states: Vec<MotionState>,
    /// Its next look poses it at once.
    fresh: bool,
    moving: bool,
    body_due: bool,
}

#[derive(Clone, Debug)]
struct Body {
    worldspace: WorldspaceId,
    /// Where it stands while no motion is out.
    at: WorldTransform,
    /// `None`: looked up in [`PhysicsStreaming`].
    id: Option<BodyId>,
}

impl Mover {
    /// An object drawn under `drawn`, whose transform is `rest` while no motion is out.
    #[must_use]
    pub fn new(drawn: Entity, rest: Transform) -> Self {
        Self::of(Some((drawn, rest)), rest.scale, None)
    }

    /// A placement that stands at `at` while no motion is out, whose body the placement streaming inserts and whose
    /// visuals hang under its [`MotionPivot`].
    #[must_use]
    pub fn streamed(worldspace: WorldspaceId, at: WorldTransform) -> Self {
        Self::of(None, at.scale, Some(Body { worldspace, at, id: None }))
    }

    fn of(drawn: Option<(Entity, Transform)>, scale: Vec3, body: Option<Body>) -> Self {
        Self { drawn, scale, body, motions: None, states: Vec::new(), fresh: true, moving: false, body_due: false }
    }

    /// Its body, which stands at `at` while no motion is out.
    #[must_use]
    pub fn with_body(mut self, worldspace: WorldspaceId, at: WorldTransform, body: BodyId) -> Self {
        self.scale = at.scale;
        self.body = Some(Body { worldspace, at, id: Some(body) });
        self
    }

    /// Whether it moves now.
    #[must_use]
    pub fn moving(&self) -> bool {
        self.moving
    }
}

/// The resident objects that may move, by placement: filled by the host.
#[derive(Resource, Clone, Debug, Default)]
pub struct Movers {
    by_id: BTreeMap<PlacementId, Mover>,
    /// The data and the switch [`follow`] last read.
    seen: Option<(u64, bool)>,
}

impl Movers {
    pub fn insert(&mut self, id: PlacementId, mover: Mover) {
        self.by_id.insert(id, mover);
    }

    pub fn remove(&mut self, id: PlacementId) {
        self.by_id.remove(&id);
    }

    #[must_use]
    pub fn get(&self, id: PlacementId) -> Option<&Mover> {
        self.by_id.get(&id)
    }
}

/// What a streamed placement that may move is drawn under: its translation and rotation at rest (the scale stays on the
/// visuals).
#[derive(Component, Clone, Copy, Debug)]
pub struct MotionPivot {
    pub id: PlacementId,
    pub rest: Transform,
    /// The placement's scale.
    pub scale: Vec3,
}

/// The spawned pivot of each placement (kept by [`track_pivot`], [`forget_pivot`]).
#[derive(Resource, Clone, Debug, Default)]
pub struct MotionPivots(BTreeMap<PlacementId, Entity>);

impl MotionPivots {
    #[must_use]
    pub fn get(&self, id: PlacementId) -> Option<Entity> {
        self.0.get(&id).copied()
    }
}

/// Lists a spawned pivot (the newest of a placement wins), which is posed next if its placement is resident.
fn track_pivot(add: On<Add<MotionPivot>>, pivots: Query<&MotionPivot>, mut map: ResMut<MotionPivots>, mut movers: ResMut<Movers>) {
    let Ok(pivot) = pivots.get(add.entity) else { return };
    map.0.insert(pivot.id, add.entity);
    if let Some(m) = movers.bypass_change_detection().by_id.get_mut(&pivot.id) {
        m.moving = true;
    }
}

/// Drops a pivot's entry with it, unless a respawn already replaced it.
fn forget_pivot(remove: On<Remove<MotionPivot>>, pivots: Query<&MotionPivot>, mut map: ResMut<MotionPivots>) {
    let Ok(pivot) = pivots.get(remove.entity) else { return };
    if map.0.get(&pivot.id) == Some(&remove.entity) {
        map.0.remove(&pivot.id);
    }
}

pub(crate) fn build(app: &mut App) {
    app.init_resource::<Movers>()
        .init_resource::<MotionPivots>()
        .add_observer(track_pivot)
        .add_observer(forget_pivot)
        .add_systems(FixedUpdate, follow.after(ObjectStateSystems))
        .add_systems(Update, run.after(PhysicsSystems::Stream));
}

/// Which motions are out now (module docs, "Follow").
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn follow(
    (data, defs, tags, settings): (Res<InteractionData>, Res<InteractionDefs>, Res<InteractionStateTags>, Res<InteractionSettings>),
    mut index: MessageReader<IndexChange>,
    mut states: MessageReader<ObjectStatesRest>,
    mut doors: MessageReader<DoorRest>,
    mut lights: MessageReader<LightRest>,
    mut movers: ResMut<Movers>,
) {
    let entered = index.read().filter_map(|c| if let IndexChange::Insert { placement, .. } = c { Some(*placement) } else { None });
    let back = states.read().map(|r| r.placement).chain(doors.read().map(|r| r.placement)).chain(lights.read().map(|r| r.placement));
    let fresh: Vec<PlacementId> = entered.chain(back).collect();
    let on = settings.0.motion_enabled;
    let now = Some((data.generation(), on));
    if movers.by_id.is_empty() || (fresh.is_empty() && !tags.is_changed() && !movers.is_changed() && movers.seen == now) {
        return;
    }
    let all = movers.seen != now;
    // Its own writes are no news to it: only a host's insert is.
    let movers = movers.bypass_change_detection();
    movers.seen = now;
    for id in fresh {
        if let Some(m) = movers.by_id.get_mut(&id) {
            m.fresh = true;
        }
    }
    for (&id, m) in &mut movers.by_id {
        if all {
            m.motions = None;
        }
        let Some(def) = defs.get(id) else { continue };
        let motions = m.motions.get_or_insert_with(|| {
            m.fresh = true;
            data.motions(def)
        });
        let out = |motion: &Motion| on && motion.during.matches(tags.tags(id));
        if std::mem::take(&mut m.fresh) {
            m.states = motions.iter().map(|motion| MotionState::settled_at(out(motion))).collect();
            m.moving = true;
            continue;
        }
        for (motion, state) in motions.iter().zip(&mut m.states) {
            m.moving |= state.set(motion, out(motion));
        }
    }
}

/// `at` moved by `by`, an offset in its own frame.
fn moved(at: &WorldTransform, by: &Frame) -> WorldTransform {
    WorldTransform { pos: at.pos.offset(at.rotation * by.translation), rotation: at.rotation * by.rotation, scale: at.scale }
}

/// `rest` moved by `by`, an offset in its own frame.
fn posed(rest: &Transform, by: &Frame) -> Transform {
    Transform { translation: rest.translation + rest.rotation * by.translation, rotation: rest.rotation * by.rotation, scale: rest.scale }
}

/// An offset of the model at `scale`.
fn scaled(by: Frame, scale: Vec3) -> Frame {
    Frame { translation: by.translation * scale, ..by }
}

/// Where the visuals under `pivot`, an object of `facts`, belong while it is not resident: at the end of its motions, its
/// states as its `saved` blob ([`crate::ObjectStatesChanged`]) has them. A state another owner keeps (a lit lamp, a door)
/// is not in that blob.
#[must_use]
pub fn stands(world: &World, facts: &ObjectFacts, pivot: &MotionPivot, saved: &[u8]) -> Transform {
    let on = world.get_resource::<InteractionSettings>().is_none_or(|s| s.0.motion_enabled);
    let Some(data) = world.get_resource::<InteractionData>().filter(|_| on && !saved.is_empty()) else { return pivot.rest };
    let tags = blob_tags(pivot.id, saved);
    let motions = data.motions_of(facts);
    let states: Vec<MotionState> = motions.iter().map(|m| MotionState::settled_at(m.during.matches(&tags))).collect();
    posed(&pivot.rest, &scaled(offset(&motions, &states), pivot.scale))
}

/// Poses what is in motion (module docs, "Move", "The body").
#[allow(clippy::needless_pass_by_value)] // system parameters
fn run(
    time: Option<Res<Time>>,
    settings: Res<InteractionSettings>,
    mut movers: ResMut<Movers>,
    (map, pivots): (Res<MotionPivots>, Query<&MotionPivot>),
    mut drawn: Query<&mut Transform>,
    streaming: Option<Res<PhysicsStreaming>>,
    mut physics: Option<ResMut<Physics>>,
) {
    let Some(time) = time.filter(|_| movers.by_id.values().any(|m| m.moving || m.body_due)) else { return };
    for (&id, m) in &mut movers.bypass_change_detection().by_id {
        // A fresh one waits for its def and states: posed now, it would jump.
        if m.fresh || !(m.moving || m.body_due) {
            continue;
        }
        let motions = m.motions.as_deref().unwrap_or_default();
        if m.moving {
            m.moving = false;
            for (motion, state) in motions.iter().zip(&mut m.states) {
                m.moving |= state.advance(motion, time.delta_secs(), settings.0.motion_move_s);
            }
            m.body_due = !m.moving && m.body.is_some();
        }
        let by = scaled(offset(motions, &m.states), m.scale);
        let under = m.drawn.or_else(|| map.get(id).and_then(|e| Some((e, pivots.get(e).ok()?.rest))));
        let Some((entity, rest)) = under else {
            // Nothing is drawn of it that could move: its pivot, when it comes, asks again ([`track_pivot`]).
            m.body_due = false;
            continue;
        };
        if let Ok(mut t) = drawn.get_mut(entity) {
            let to = posed(&rest, &by);
            if t.translation != to.translation || t.rotation != to.rotation {
                t.translation = to.translation;
                t.rotation = to.rotation;
            }
        }
        if m.body_due
            && let Some(Body { worldspace, at, id: owned }) = &m.body
        {
            let Some(body) = owned.or_else(|| streaming.as_ref()?.body(worldspace, id)) else {
                // Still in the streaming's queue: it goes in at rest.
                m.body_due = by != Frame::default();
                continue;
            };
            let Some(world) = physics.as_deref_mut().and_then(|p| p.world_mut(worldspace)) else { continue };
            let pose = moved(at, &by);
            let stands = world.pose(body).is_none_or(|now| now.pos == pose.pos && now.rotation == pose.rotation);
            world.refresh_queries();
            if stands || world.body_gap_at(body, pose, Layer::CHARACTER, 0.0).is_none() {
                world.set_pose(body, pose);
                m.body_due = false;
            }
        }
    }
}
