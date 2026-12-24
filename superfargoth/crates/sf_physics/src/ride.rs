//! A body that rides another (physics.md "Riders"): an item stuck in a door leaf, a crate or a lift.
//!
//! - **Pose**: [`PhysicsWorld::ride`] keeps the rider's place in the host's frame; the host's pose times that is the rider's, in
//!   every step the host moved in and for every teleport of it. Drawn between two steps ([`PhysicsWorld::pose_at`]) it is the
//!   host's drawn pose times the same place, so the two never part.
//! - **No contacts**: a rider touches nothing, its host least of all, so it holds and pushes nobody. Queries see it on its layer.
//! - **Cost**: by the riders of a body that moved in this step ([`PhysicsWorld::rides_moved`] counts them). A host at rest costs
//!   nothing, however many ride it.
//! - **Ends** when the rider is released ([`PhysicsWorld::release`]: a grab, an impulse), when it goes, or when its host goes: it
//!   is then a [`BodyKind::Held`] body where it was, for the owner to release or keep.

use glam::{Quat, Vec3};
use rapier3d::geometry::{Group, InteractionGroups, InteractionTestMode};
use rapier3d::math::Pose;
use sf_coords::WorldTransform;

use crate::body::{BodyId, BodyKind};
use crate::layer::Layer;
use crate::world::{Local, PhysicsWorld};

/// Where a thing is in the frame of another, which may turn and move but keeps its size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// m, along the host's axes; not scaled with it.
    pub pos: Vec3,
    pub rotation: Quat,
}

impl Place {
    /// Of `thing` in the frame of `host`.
    #[must_use]
    pub fn of(thing: &WorldTransform, host: &WorldTransform) -> Self {
        let back = host.rotation.inverse();
        Self { pos: back * host.pos.delta_f32(thing.pos), rotation: (back * thing.rotation).normalize() }
    }

    /// The pose this place has with the host at `host`, at a scale of 1.
    #[must_use]
    pub fn on(&self, host: &WorldTransform) -> WorldTransform {
        let rotation = (host.rotation * self.rotation).normalize();
        WorldTransform { pos: host.pos.offset(host.rotation * self.pos), rotation, ..WorldTransform::IDENTITY }
    }
}

/// A rider's host and its place in the host's frame (rigid: the host's scale is not in it).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Riding {
    host: BodyId,
    at: Local,
}

/// The bit of no [`Layer`]: queries, which are of every group, meet it, and no body does.
const QUERIES_ONLY: Group = Group::GROUP_32;

/// [`Layer::groups`] of a rider.
pub(crate) fn rider_groups(layer: Layer) -> InteractionGroups {
    InteractionGroups::new(Group::from_bits_truncate(layer.bits()), QUERIES_ONLY, InteractionTestMode::And)
}

impl PhysicsWorld {
    /// Lets `rider`, a [`BodyKind::Held`] body, ride `host` with its place `at` in the host's frame, from this call on; one that
    /// rides already changes hosts. False, and nothing changed, when it is no such body, has riders itself, or `host` is a rider,
    /// itself or gone.
    pub fn ride(&mut self, rider: BodyId, host: BodyId, at: Place) -> bool {
        let riding = |id| self.live(id).map(|l| l.riding.is_some());
        let fit = self.live(rider).is_some_and(|l| l.kind == BodyKind::Held && l.riders.is_empty());
        if !fit || rider == host || riding(host) != Some(false) {
            return false;
        }
        self.end_ride(rider);
        let at = Local { pos: at.pos, rot: at.rotation };
        let Some(l) = self.live_mut(rider) else { return false };
        l.riding = Some(Riding { host, at });
        let layer = l.layer;
        if let Some(h) = self.live_mut(host) {
            h.riders.push(rider);
        }
        self.set_groups(rider, rider_groups(layer));
        self.follow_host(rider);
        true
    }

    /// The body `rider` rides, if any.
    #[must_use]
    pub fn host(&self, rider: BodyId) -> Option<BodyId> {
        self.live(rider)?.riding.map(|r| r.host)
    }

    /// Where `rider` is in the frame of the body it rides.
    #[must_use]
    pub fn place_on_host(&self, rider: BodyId) -> Option<Place> {
        self.live(rider)?.riding.map(|r| Place { pos: r.at.pos, rotation: r.at.rot })
    }

    /// The bodies that ride `host`.
    #[must_use]
    pub fn riders(&self, host: BodyId) -> &[BodyId] {
        self.live(host).map_or(&[], |l| &l.riders)
    }

    /// How many poses of riders were written so far (a counter for tests and diagnostics).
    #[must_use]
    pub fn rides_moved(&self) -> u64 {
        self.rides_moved
    }

    /// `rider` rides no more: it stays where it is, with the contacts of its layer again.
    pub(crate) fn end_ride(&mut self, rider: BodyId) {
        let Some(l) = self.live_mut(rider) else { return };
        let Some(Riding { host, .. }) = l.riding.take() else { return };
        l.prev = l.curr;
        l.rest = l.curr;
        let layer = l.layer;
        if let Some(h) = self.live_mut(host) {
            h.riders.retain(|r| *r != rider);
        }
        self.set_groups(rider, layer.groups());
    }

    /// `id` goes: it rides no more, and nothing rides it.
    pub(crate) fn end_rides_of(&mut self, id: BodyId) {
        self.end_ride(id);
        for rider in self.live_mut(id).map(|l| std::mem::take(&mut l.riders)).unwrap_or_default() {
            self.end_ride(rider);
        }
    }

    /// `host` has a new pose: its riders come along.
    pub(crate) fn carry_riders(&mut self, host: BodyId) {
        let Some(l) = self.live_mut(host).filter(|l| !l.riders.is_empty()) else { return };
        let riders = std::mem::take(&mut l.riders);
        for &rider in &riders {
            self.follow_host(rider);
        }
        if let Some(l) = self.live_mut(host) {
            l.riders = riders;
        }
    }

    /// The pose of `rider` between the last two steps, from its host's.
    pub(crate) fn riding_at(&self, rider: Riding, alpha: f32) -> Option<Local> {
        let host = self.live(rider.host)?;
        Some(host.between(alpha).then(rider.at))
    }

    fn follow_host(&mut self, rider: BodyId) {
        let Some(Riding { host, at }) = self.live(rider).and_then(|l| l.riding) else { return };
        let Some(pose) = self.live(host).map(|h| h.curr.then(at)) else { return };
        let Some(l) = self.live_mut(rider) else { return };
        (l.prev, l.curr, l.rest) = (pose, pose, pose);
        self.place_in_engine(rider, Pose::from_parts(pose.pos, pose.rot));
        self.rides_moved += 1;
    }
}
