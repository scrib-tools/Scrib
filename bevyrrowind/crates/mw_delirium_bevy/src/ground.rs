//! The real world under Delirium bodies (spec `bevyrrowind/docs/specs/delirium-reactions.md` D4; core
//! `mw_delirium::ground`): each takeover and tint asks the active physics world for the static triangles around its
//! pelvis (`sf_physics::PhysicsWorld::static_triangles`, the world's fixed `Layer::WORLD` bodies: statics and terrain),
//! on the frame (the query: ~30 us for ~700 triangles, ledger), turns them into its sim space and builds its new
//! collision world off the frame (`AsyncComputeTaskPool`), which the agent adopts whole a frame or two later; until then
//! it stands on its flat floor at the ground. Asked again once the pelvis is half a patch from the last one. No physics
//! world, or nothing static around (an empty patch): the flat floor stays.

use bevy_math::{Affine3A, Vec3};
use bevy_tasks::futures::check_ready;
use bevy_tasks::{AsyncComputeTaskPool, Task};
use mw_delirium::delirium::collision::Collision;
use mw_delirium::ground::{Ground, Patch, build};
use sf_physics_bevy::Physics;
use sf_physics_bevy::sf_physics::Layer;

use crate::{DeliriumStats, SimFrame};

/// One body's feed: the patch being built, if any.
#[derive(Default)]
pub(crate) struct GroundFeed {
    task: Option<Task<Option<(Collision, Ground)>>>,
    /// Whether the first patch was asked for.
    asked: bool,
}

/// The triangles of the active world's fixed statics and terrain within the patch around `at` (sim space of `sim`),
/// in sim space. Empty without a physics world.
pub(crate) fn patch(physics: &Physics, sim: &SimFrame, at: Vec3, stats: &mut DeliriumStats) -> Patch {
    let Some(world) = physics.worlds.active_world() else { return Patch::default() };
    let centre = sim.world_point(at);
    // The sim box in world axes (a turn about the vertical and an axis swap): its bounds hold it.
    let m = sim.world_from_sim.matrix3;
    let h = Ground::query_half();
    let half = m.x_axis.abs() * h.x + m.y_axis.abs() * h.y + m.z_axis.abs() * h.z;
    let mut triangles = Vec::new();
    let t0 = std::time::Instant::now();
    world.static_triangles(centre, half.into(), Layer::WORLD, &mut triangles);
    stats.ground_query_us = t0.elapsed().as_secs_f32() * 1e6;
    let to_sim: Affine3A = sim.world_from_sim.inverse() * Affine3A::from_translation(sim.anchor.delta_f32(centre));
    Patch { centre: at, triangles: triangles.into_iter().map(|t| t.map(|v| to_sim.transform_point3(v))).collect() }
}

impl GroundFeed {
    /// Asks for a patch around `at` (sim) when none is being built: the first one, or `wanted` (the agent's
    /// `ground_wanted`: the pelvis half a patch from the last).
    pub(crate) fn ask(&mut self, physics: Option<&Physics>, sim: &SimFrame, at: Vec3, wanted: Option<Vec3>, stats: &mut DeliriumStats) {
        if self.task.is_some() || (self.asked && wanted.is_none()) {
            return;
        }
        self.asked = true;
        let Some(physics) = physics else { return };
        let patch = patch(physics, sim, wanted.unwrap_or(at), stats);
        if patch.triangles.is_empty() {
            return;
        }
        stats.ground_triangles = patch.triangles.len();
        stats.ground_patches += 1;
        self.task = Some(AsyncComputeTaskPool::get().spawn(async move { build(&patch) }));
    }

    /// The built world, once ready (`None` while building, or for an empty patch).
    pub(crate) fn poll(&mut self) -> Option<(Collision, Ground)> {
        let task = self.task.as_mut()?;
        let done = check_ready(task)?;
        self.task = None;
        done
    }
}
