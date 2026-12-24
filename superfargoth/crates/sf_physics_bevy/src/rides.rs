//! Items that ride another placement (physics.md "Riders"): what sticks in a door leaf, a crate or a lift.
//!
//! - **The word** ([`RIDES_STATE_OWNER`], [`Ride`]): which placement carries the item, and where it is in that one's frame. Whoever
//!   puts the item in the world writes it before the item loads ([`PhysicsStreaming::ride_on`]). It is saved with the overlay; the
//!   item's own pose, written as any moved item's, only says which cell loads it.
//! - **The body** is held, small ([`Layer::DEBRIS`]), and rides its host's ([`sf_physics::PhysicsWorld::ride`]): exact, without
//!   contacts, and paid for by the riders of a host that moves.
//! - **Host not loaded**: the rider waits where it is, held; when the host's body comes, it takes its place on it.
//! - **Host gone** (broken, taken, removed, hidden; a spawned one forgotten): the word goes and the item falls, an ordinary dropped
//!   one from then on. [`settle`] asks that of a host whose body left, once; of one still awaited, at the 4 Hz of the coverage check.
//! - **Let go**: a rider that is grabbed or gets an impulse rides no more; its word goes when it is next written to the overlay.

use std::collections::{HashMap, HashSet};
use std::sync::PoisonError;

use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec3};
use sf_coords::WorldTransform;
use sf_physics::{BodyId, BodyKind, Layer, PhysicsWorld, Place};
use sf_world::{PlacementId, PlacementOverlay, WorldspaceId};
use sf_world_bevy::WorldOverlay;

use crate::stream::Key;
use crate::{ItemMotion, Physics, PhysicsStreaming, STATE_OWNER};

/// Overlay state owner of the [`Ride`] of an item (`PlacementOverlay::set_state`).
pub const RIDES_STATE_OWNER: &str = "physics.rides";
const VERSION: u8 = 1;
/// Version, spawned flag, host id, 7 × f32.
const LEN: usize = 2 + 16 + 7 * 4;

/// What an item rides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ride {
    pub host: PlacementId,
    /// The host was spawned in play: it is gone once the overlay knows it no more.
    pub spawned: bool,
    /// In the host's frame.
    pub place: Place,
}

impl Ride {
    /// `[1, spawned u8, host u128, position xyz, rotation xyzw (f32)]`, little endian.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut blob = Vec::with_capacity(LEN);
        blob.extend_from_slice(&[VERSION, u8::from(self.spawned)]);
        blob.extend_from_slice(&self.host.0.to_le_bytes());
        for x in self.place.pos.to_array().into_iter().chain(self.place.rotation.to_array()) {
            blob.extend_from_slice(&x.to_le_bytes());
        }
        blob
    }

    /// `None` for another version, a wrong length or a place that is none.
    #[must_use]
    pub fn decode(blob: &[u8]) -> Option<Self> {
        if blob.len() != LEN || blob[0] != VERSION {
            return None;
        }
        let host = PlacementId(u128::from_le_bytes(blob[2..18].try_into().ok()?));
        let f = |i: usize| {
            let at = 18 + i * 4;
            f32::from_le_bytes([blob[at], blob[at + 1], blob[at + 2], blob[at + 3]])
        };
        let (pos, rotation) = (Vec3::new(f(0), f(1), f(2)), Quat::from_xyzw(f(3), f(4), f(5), f(6)));
        let rotation = Quat::from_vec4(bevy_math::Vec4::from(rotation).try_normalize()?);
        pos.is_finite().then_some(Self { host, spawned: blob[1] != 0, place: Place { pos, rotation } })
    }

    /// Whether the host will never come back from `overlay` (hidden counts: what hung on it does not hang in the air).
    #[must_use]
    pub fn host_gone(&self, overlay: &PlacementOverlay) -> bool {
        overlay.is_removed(self.host) || overlay.is_disabled(self.host) || (self.spawned && !overlay.is_spawned(self.host))
    }
}

/// A placement an item can ride, as it was at one moment ([`PhysicsStreaming::host_of`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RideHost {
    pub body: BodyId,
    pub placement: PlacementId,
    /// [`Ride::spawned`].
    pub spawned: bool,
    /// Of its body, at that moment.
    pub pose: WorldTransform,
}

impl RideHost {
    /// What an item at `pose` at that same moment says to ride this.
    #[must_use]
    pub fn ride(&self, pose: &WorldTransform) -> Ride {
        Ride { host: self.placement, spawned: self.spawned, place: Place::of(pose, &self.pose) }
    }
}

/// The riders whose bodies are in the world, and what of their hosts is open.
#[derive(Default)]
pub(crate) struct Rides {
    /// With the layer each has when it rides no more.
    of: HashMap<Key, (Ride, Layer)>,
    on: HashMap<Key, Vec<PlacementId>>,
    /// Hosts to ask about: their body left, or was not there for a rider that came.
    ask: Vec<Key>,
    /// Hosts that may still come.
    waiting: HashSet<Key>,
}

impl Rides {
    pub(crate) fn contains(&self, key: &Key) -> bool {
        self.of.contains_key(key)
    }

    /// The rider `key` came, as `body`; `host` is its host's, if that is there.
    pub(crate) fn came(&mut self, key: &Key, ride: Ride, layer: Layer, w: &mut PhysicsWorld, body: BodyId, host: Option<BodyId>) {
        let host_key = (key.0.clone(), ride.host);
        if !host.is_some_and(|h| w.ride(body, h, ride.place)) {
            self.ask.push(host_key.clone());
        }
        self.on.entry(host_key).or_default().push(key.1);
        self.of.insert(key.clone(), (ride, layer));
    }

    /// The body `host` of placement `key` came: its riders take their places.
    pub(crate) fn host_came(&mut self, key: &Key, w: &mut PhysicsWorld, host: BodyId, placed: &HashMap<Key, BodyId>) {
        let Some(riders) = self.on.get(key) else { return };
        self.waiting.remove(key);
        for id in riders {
            let rider = (key.0.clone(), *id);
            if let (Some(&body), Some((ride, _))) = (placed.get(&rider), self.of.get(&rider)) {
                w.ride(body, host, ride.place);
            }
        }
    }

    /// The body of placement `key` was put in by the host app: [`settle`] seats its riders.
    pub(crate) fn came_by_hand(&mut self, key: &Key) {
        if self.on.contains_key(key) {
            self.ask.push(key.clone());
        }
    }

    /// The body of placement `key` left, a rider's or a host's.
    pub(crate) fn left(&mut self, key: &Key) {
        if let Some((ride, _)) = self.of.remove(key) {
            let host = (key.0.clone(), ride.host);
            if let Some(riders) = self.on.get_mut(&host) {
                riders.retain(|r| *r != key.1);
                if riders.is_empty() {
                    self.on.remove(&host);
                    self.waiting.remove(&host);
                }
            }
        }
        if self.on.contains_key(key) {
            self.ask.push(key.clone());
        }
    }

    /// Asks again about the hosts that did not come yet.
    pub(crate) fn ask_again(&mut self) {
        self.ask.extend(self.waiting.drain());
    }
}

impl PhysicsStreaming {
    /// The placement whose body is `body`. Looks through all of them: for a single hit, not for every tick.
    #[must_use]
    pub fn placement_of(&self, worldspace: &WorldspaceId, body: BodyId) -> Option<PlacementId> {
        self.placed.iter().find(|((ws, _), b)| **b == body && ws == worldspace).map(|((_, id), _)| *id)
    }

    /// The placement of `body` with its pose now, for an item that comes later than the moment it was stopped ([`RideHost::ride`]);
    /// `None` when `body` is no placement's, or rides itself.
    #[must_use]
    pub fn host_of(&self, physics: &Physics, overlay: &PlacementOverlay, worldspace: &WorldspaceId, body: BodyId) -> Option<RideHost> {
        let w = physics.worlds.get(worldspace)?;
        let pose = w.pose(body).filter(|_| w.host(body).is_none())?;
        let placement = self.placement_of(worldspace, body)?;
        Some(RideHost { body, placement, spawned: overlay.is_spawned(placement), pose })
    }

    /// What an item at `pose` says to ride `body` ([`RIDES_STATE_OWNER`]); `None` as for [`Self::host_of`].
    #[must_use]
    pub fn ride_on(&self, physics: &Physics, overlay: &PlacementOverlay, worldspace: &WorldspaceId, body: BodyId, pose: &WorldTransform) -> Option<Ride> {
        Some(self.host_of(physics, overlay, worldspace, body)?.ride(pose))
    }
}

/// Whether [`settle`] has something to do.
pub(crate) fn asks(streaming: Res<PhysicsStreaming>) -> bool {
    !streaming.rides.ask.is_empty()
}

/// Decides about the hosts whose bodies are not there: the riders of one that is gone fall, the others wait.
pub(crate) fn settle(streaming: ResMut<PhysicsStreaming>, mut physics: ResMut<Physics>, overlay: Option<Res<WorldOverlay>>) {
    let s = streaming.into_inner();
    for host in std::mem::take(&mut s.rides.ask) {
        if let Some(&body) = s.placed.get(&host) {
            if let Some(w) = physics.world_mut(&host.0) {
                s.rides.host_came(&host, w, body, &s.placed);
            }
            continue;
        }
        let Some(ids) = s.rides.on.get(&host).cloned() else { continue };
        let mut waits = false;
        for id in ids {
            let key = (host.0.clone(), id);
            let Some((ride, layer)) = s.rides.of.get(&key).copied() else { continue };
            let Some(overlay) = overlay.as_ref().filter(|o| ride.host_gone(&o.0.read().unwrap_or_else(PoisonError::into_inner))) else {
                waits = true;
                continue;
            };
            let body = s.placed.get(&key).copied();
            let falls = body.zip(physics.world_mut(&key.0)).is_some_and(|(body, w)| fall(w, body, layer));
            let mut overlay = overlay.0.write().unwrap_or_else(PoisonError::into_inner);
            overlay.clear_state(id, RIDES_STATE_OWNER);
            if falls {
                overlay.set_state(id, STATE_OWNER, ItemMotion::DROPPED.encode());
            }
            s.rides.left(&key);
        }
        if waits {
            s.rides.waiting.insert(host);
        }
    }
}

/// Lets a held `body` go, on the `layer` it has as an ordinary item. False when somebody did already.
fn fall(w: &mut PhysicsWorld, body: BodyId, layer: Layer) -> bool {
    let held = w.kind(body) == Some(BodyKind::Held);
    if held {
        w.release(body);
        w.set_layer(body, layer);
        w.wake(body);
    }
    held
}
