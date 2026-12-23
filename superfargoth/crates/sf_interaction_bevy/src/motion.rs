//! A used object moves, shell (`physics` feature; `docs/specs/interaction-outcomes.md` "As built (motion)"): what is
//! drawn of an object follows the `motions` of its def ([`crate::InteractionData::motions`]) as its states change.
//!
//! - **The host's part** is one [`Movers`] entry per object that may move: the entity it is drawn under, that entity's
//!   transform at rest, and its body if it has one. A swing door is not one (`door_body` moves it).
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
use sf_coords::WorldTransform;
use sf_interaction::motion::offset;
use sf_interaction::{Frame, Motion, MotionState};
use sf_physics_bevy::sf_physics::{BodyId, Layer};
use sf_physics_bevy::{Physics, PhysicsSystems};
use sf_world::{PlacementId, WorldspaceId};

use crate::{
    DoorRest, IndexChange, InteractionData, InteractionDefs, InteractionSettings, InteractionStateTags, LightRest,
    ObjectStateSystems, ObjectStatesRest,
};

/// One object that may move (module docs).
#[derive(Clone, Debug)]
pub struct Mover {
    drawn: Entity,
    rest: Transform,
    body: Option<(WorldspaceId, WorldTransform, BodyId)>,
    /// `None`: its def is not known yet.
    motions: Option<Vec<Motion>>,
    states: Vec<MotionState>,
    /// Its next look poses it at once.
    fresh: bool,
    moving: bool,
    body_due: bool,
}

impl Mover {
    /// An object drawn under `drawn`, whose transform is `rest` while no motion is out.
    #[must_use]
    pub fn new(drawn: Entity, rest: Transform) -> Self {
        Self { drawn, rest, body: None, motions: None, states: Vec::new(), fresh: true, moving: false, body_due: false }
    }

    /// Its body, which stands at `at` while no motion is out.
    #[must_use]
    pub fn with_body(mut self, worldspace: WorldspaceId, at: WorldTransform, body: BodyId) -> Self {
        self.body = Some((worldspace, at, body));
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

pub(crate) fn build(app: &mut App) {
    app.init_resource::<Movers>()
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

/// Poses what is in motion (module docs, "Move", "The body").
#[allow(clippy::needless_pass_by_value)] // system parameters
fn run(
    time: Option<Res<Time>>,
    settings: Res<InteractionSettings>,
    mut movers: ResMut<Movers>,
    mut drawn: Query<&mut Transform>,
    mut physics: Option<ResMut<Physics>>,
) {
    let Some(time) = time.filter(|_| movers.by_id.values().any(|m| m.moving || m.body_due)) else { return };
    for m in movers.bypass_change_detection().by_id.values_mut() {
        if !(m.moving || m.body_due) {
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
        let by = offset(motions, &m.states);
        if let Ok(mut t) = drawn.get_mut(m.drawn) {
            let translation = m.rest.translation + m.rest.rotation * by.translation;
            let rotation = m.rest.rotation * by.rotation;
            if t.translation != translation || t.rotation != rotation {
                t.translation = translation;
                t.rotation = rotation;
            }
        }
        if m.body_due
            && let Some((ws, at, body)) = &m.body
        {
            let Some(world) = physics.as_deref_mut().and_then(|p| p.world_mut(ws)) else { continue };
            let pose = moved(at, &by);
            let stands = world.pose(*body).is_none_or(|now| now.pos == pose.pos && now.rotation == pose.rotation);
            world.refresh_queries();
            if stands || world.body_gap_at(*body, pose, Layer::CHARACTER, 0.0).is_none() {
                world.set_pose(*body, pose);
                m.body_due = false;
            }
        }
    }
}
