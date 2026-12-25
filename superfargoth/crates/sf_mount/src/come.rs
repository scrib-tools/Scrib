//! A mount that was called: it takes the reins itself, along the way its host found, and stops beside its caller.

use glam::Vec2;

use crate::kinds::Mount;
use crate::reins::Reins;

/// Turned away further than this from its way it walks: a fast gait would carry it off in a wide arc (the cosine).
// tunables: const (geometry of the turn, not feel: how fast it turns is the gait's own `turn_deg`)
const FACES: f32 = 0.7;

/// The reins for one tick. `gait`: the one it has; `yaw`: the way it faces; `way`: where its path goes on, world x and z;
/// `left`: how far its caller is, m.
#[must_use]
pub fn come(mount: &Mount, gait: Option<usize>, yaw: f32, way: Vec2, left: f32) -> Reins {
    let halt = Reins { slower: true, ..Reins::default() };
    let room = left - mount.waits;
    let Some(way) = way.try_normalize().filter(|_| room > 0.0) else { return halt };
    let fits = |g: &usize| {
        let v = mount.gaits[*g].speed;
        // As hard as it can brake, but no sooner than its weight lets it slow down.
        let stops = (v * v / (2.0 * mount.brake)).max(v * mount.slow_down / std::f32::consts::LN_2);
        // Twice that: it slows gait by gait and arrives at a walk, it does not come to a halt from its fastest.
        2.0 * stops <= room
    };
    let fastest = mount.gait(&mount.comes).unwrap_or(0);
    let wanted = if Vec2::new(yaw.sin(), yaw.cos()).dot(way) < FACES { 0 } else { (0..=fastest).rev().find(fits).unwrap_or(0) };
    let has = gait.unwrap_or(0);
    Reins { stick: way, faster: has < wanted, urging: true, slower: has > wanted, jump: false }
}
