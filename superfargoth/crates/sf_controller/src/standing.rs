//! Where a body can stand, and whether a level way leads there: the tests behind putting a body somewhere else than it is.

use glam::Vec3;
use sf_coords::WorldPos;

use crate::{GroundProbe, MoverParams, ProbeQuery};

/// The casts start this far above the feet, meters: over a doorstep, under a table.
// tunables: const (a cast's start, clear of the ground it looks for)
const ABOVE_M: f32 = 1.0;
/// ... and end this far below them, meters.
// tunables: const (a cast's end, for ground that a mesh or a map gives a little off)
const BELOW_M: f32 = 0.5;
/// A hit nearer than this is the solid the cast starts in, meters.
// tunables: const (numeric)
const STARTED_OUT_M: f32 = 1e-3;
/// A way is looked at every this many meters.
// tunables: const (under a body's width, so that no gap a body falls into lies between)
const WAY_STEP_M: f32 = 0.4;

/// Flat ground at `feet` that reaches under every side of the body, and nothing within its height over the middle.
pub fn stands_on(probe: &(impl GroundProbe + ?Sized), feet: WorldPos, params: &MoverParams) -> bool {
    let over = feet.offset(Vec3::Y * ABOVE_M);
    let on = ProbeQuery::sphere(over, Vec3::NEG_Y, ABOVE_M + BELOW_M, params.radius);
    let flat = probe.probe_one(on).is_some_and(|h| h.distance > STARTED_OUT_M && h.walkable(params.min_normal_y()));
    // At an edge the body would slide off.
    let held = || {
        [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z]
            .into_iter()
            .all(|side| probe.probe_one(ProbeQuery::down(over.offset(side * params.radius), ABOVE_M + BELOW_M)).is_some())
    };
    let room = || probe.probe_one(ProbeQuery::ray(feet.offset(Vec3::Y * params.skin.max(0.02)), Vec3::Y, params.height)).is_none();
    flat && held() && room()
}

/// The ground under or just over `feet`.
pub fn ground_at(probe: &(impl GroundProbe + ?Sized), feet: WorldPos) -> Option<WorldPos> {
    let hit = probe.probe_one(ProbeQuery::down(feet.offset(Vec3::Y * ABOVE_M), ABOVE_M + BELOW_M))?;
    (hit.distance > STARTED_OUT_M).then_some(hit.point)
}

/// Whether nothing stands between the two bodies' middles, and the ground from `from` to `to` goes on without a gap: down by
/// at most `drop_m` in all, up by no more than a step at a time. So not through a wall, out of a closed room, or over to a roof.
pub fn open_way(probe: &(impl GroundProbe + ?Sized), from: WorldPos, to: WorldPos, params: &MoverParams, drop_m: f32) -> bool {
    let middle = Vec3::Y * (params.height * 0.5);
    let sight = from.delta_f32(to);
    let length = sight.length();
    if length < STARTED_OUT_M {
        return true;
    }
    // Both ways: a mesh can be open to a ray from behind.
    let (a, b, dir) = (from.offset(middle), to.offset(middle), sight / length);
    if probe.probe_one(ProbeQuery::ray(a, dir, length)).is_some() || probe.probe_one(ProbeQuery::ray(b, -dir, length)).is_some() {
        return false;
    }
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a few dozen steps")]
    let steps = (length / WAY_STEP_M).ceil() as u16;
    let mut last = 0.0;
    for i in 1..=steps {
        let on_line = from.offset(sight * (f32::from(i) / f32::from(steps)));
        let start = from.delta_f32(on_line).y.max(last) + params.height * 0.5;
        let flat = Vec3::new(from.delta_f32(on_line).x, start, from.delta_f32(on_line).z);
        let Some(hit) = probe.probe_one(ProbeQuery::down(from.offset(flat), start + drop_m)) else { return false };
        let height = from.delta_f32(hit.point).y;
        // As steep as a walkable slope between two looks, or one step.
        let rise = params.step_up.max(WAY_STEP_M * params.max_slope_deg.to_radians().tan());
        if height > last + rise {
            return false;
        }
        last = height;
    }
    (from.delta_f32(to).y - last).abs() <= BELOW_M
}
