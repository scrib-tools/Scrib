//! A side-effect-free impulse path for per-tick forces such as buoyancy (task
//! BY-3, spec `docs/specs/buoyancy.md` "Force path").
//!
//! [`PhysicsWorld::apply_impulse`] releases a held body and disturbs it, and
//! [`PhysicsWorld::set_velocity`] disturbs: right for a gameplay hit, wrong for
//! a force applied every fixed step. These calls touch only the engine body:
//! no release, no disturb, no wake. Waking stays [`PhysicsWorld::wake`] (the
//! water moving a resting body is a real disturbance).

use glam::Vec3;
use sf_coords::WorldPos;

use crate::body::{BodyId, BodyKind};
use crate::world::PhysicsWorld;

impl PhysicsWorld {
    /// Adds an impulse (N·s) at a world point to an awake dynamic body, without
    /// waking, releasing or disturbing it. False (nothing applied) for a body
    /// that is not dynamic, is asleep or settling, or for a non-finite input:
    /// rapier would store an impulse on a sleeping body and apply every skipped
    /// tick's at once when it wakes. One-shot `F dt`: nothing carries over.
    pub fn push_at(&mut self, id: BodyId, impulse: Vec3, at: WorldPos) -> bool {
        if !impulse.is_finite() {
            return false;
        }
        let Some(h) = self.pushable(id) else { return false };
        let point = self.to_local(at);
        if !point.is_finite() {
            return false;
        }
        let Some(rb) = self.engine.bodies.get_mut(h) else { return false };
        rb.apply_impulse_at_point(impulse, point, false);
        true
    }

    /// Scales an awake dynamic body's angular velocity by `factor` (clamped to
    /// 0..=1: a damping never adds energy), without waking or disturbing it.
    /// False for a body that is not dynamic, is asleep or settling, or for a
    /// non-finite factor.
    pub fn damp_angular(&mut self, id: BodyId, factor: f32) -> bool {
        if !factor.is_finite() {
            return false;
        }
        let Some(h) = self.pushable(id) else { return false };
        let Some(rb) = self.engine.bodies.get_mut(h) else { return false };
        let w = rb.angvel();
        rb.set_angvel(w * factor.clamp(0.0, 1.0), false);
        true
    }

    /// Puts a dynamic body to sleep now: velocities zeroed, asleep at once
    /// ([`Self::is_sleeping`]). A body alone in its island leaves the awake set
    /// in the next step (its `Slept` event, undisturbed again); one touching
    /// awake bodies stays listed awake, frozen as a read-only wall, until its
    /// island sleeps. False for a body that is not dynamic.
    pub fn put_to_sleep(&mut self, id: BodyId) -> bool {
        let Some(l) = self.live(id).filter(|l| matches!(l.kind, BodyKind::Dynamic { .. })) else { return false };
        let h = l.handle;
        let Some(rb) = self.engine.bodies.get_mut(h) else { return false };
        rb.sleep();
        true
    }

    /// The engine handle of an awake, not settling, dynamic body.
    fn pushable(&self, id: BodyId) -> Option<rapier3d::dynamics::RigidBodyHandle> {
        let l = self.live(id).filter(|l| matches!(l.kind, BodyKind::Dynamic { .. }) && !l.settling)?;
        let rb = self.engine.bodies.get(l.handle)?;
        (!rb.is_sleeping()).then_some(l.handle)
    }
}
