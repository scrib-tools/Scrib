//! What cached shadow maps need to hear about static casters they cannot see change (shadow fix
//! F3, BG-72; spec `docs/specs/lamp-shadow-cache.md` "F3 as built").
//!
//! A GPU instance batch (`bevy_pbr::GpuBatchedMesh3d`) is one entity whose instances are rewritten
//! in place: a cell commit writes slots, a stream-out releases ranges, a placement promotion writes
//! a slot inactive. A shadow cache watching entities sees none of it. The batch's producer sends a
//! [`StaticCastersChanged`] around the instances it changed (the union of their old and new
//! bounds, as UE invalidates cached shadow pages under a changed primitive's bounds), in this
//! frame's render space of the rendered worldspace (the floating origin's cell), inside
//! [`StaticCastersReport`]; caches read it after that set and recapture the shadow faces it meets.
//!
//! [`NotLampShadowCaster`] keeps a caster out of lamp (point and spot) shadow views only: the sun's
//! maps still take it. Grass is the case: games keep it out of local-light shadow maps (contact
//! shadows cover it) since its instances follow the player.

use bevy_app::{App, Plugin};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;

/// Static casters changed inside this box (render space of this frame, the rendered worldspace).
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct StaticCastersChanged {
    pub min: Vec3,
    pub max: Vec3,
}

/// Where [`StaticCastersChanged`] is written (`PostUpdate`, after transform propagation): caches
/// order their readers after it so a change is read the frame it happens.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StaticCastersReport;

/// On a caster (or a GPU instance batch): never drawn into lamp shadow views; sun shadows keep it.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NotLampShadowCaster;

/// Registers [`StaticCastersChanged`] (also safe to add next to a cache that registers it).
pub struct StaticCastersPlugin;

impl Plugin for StaticCastersPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<StaticCastersChanged>();
    }
}
