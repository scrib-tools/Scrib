//! How far away the drawn sea is, for the choice of the mirrored level ([`crate::sspr::blended_level`]). The sea's level
//! goes on under all land and under every river above it, where nobody sees it: only a place where it is wet and no
//! higher water lies on it counts. A function of place alone, continuous, so the mirror never jumps.

use glam::{DVec2, Vec2, Vec3};

use crate::{ShoreField, WaterLevels, WetTiles};

/// Shore texels looked at around the eye, each way; farther off, what lies on the sea is not asked for.
const REACH: i32 = 32; // tunables: const (capacity: the side of the map below; past some 100 m a river's height over the sea slips the image by less than is seen)
const SIDE: usize = 2 * REACH as usize + 1; // tunables: const (maths: from REACH)

/// From `eye` (render space; world XZ = its XZ + `shift`) to the nearest place where the sea at `level` shows: wet in `field`
/// and without higher water of `rivers` (each with its origin's place, render space) on it. Within a texel of a river's
/// edge the sea counts as covered. `tiles`: the field's wet rectangles, for a sea beyond the texels looked at.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, clippy::cast_possible_wrap)]
pub fn sea_distance(eye: Vec3, level: f32, shift: DVec2, field: &ShoreField, tiles: Option<&WetTiles>, rivers: &[(&WaterLevels, Vec3)]) -> f32 {
    let texel = field.texel as f32;
    let at = (DVec2::new(f64::from(eye.x), f64::from(eye.z)) + shift - field.origin) / field.texel;
    let mid = at.round();
    // The eye from the middle texel, metres; texel (i, k) from the middle lies at (i, k) * texel.
    let off = ((at - mid) * field.texel).as_vec2();
    let reach = REACH as f32 * texel;
    let mut covered = [false; SIDE * SIDE];
    for (water, from) in rivers {
        let half = 0.5 * water.square() + texel;
        water.points_near(eye - *from, reach + half, |p| {
            let to = p + *from - eye;
            if to.y + eye.y <= level {
                return;
            }
            let c = Vec2::new(to.x, to.z) + off;
            let (lo, hi) = (((c - half) / texel).ceil().as_ivec2(), ((c + half) / texel).floor().as_ivec2());
            for k in lo.y.max(-REACH)..=hi.y.min(REACH) {
                for i in lo.x.max(-REACH)..=hi.x.min(REACH) {
                    covered[(k + REACH) as usize * SIDE + (i + REACH) as usize] = true;
                }
            }
        });
    }
    let wet = |i: i32, k: i32| {
        let (x, z) = (mid.x as i64 + i64::from(i), mid.y as i64 + i64::from(k));
        // Past the field's edge: open water (`ShoreField::sample`).
        x < 0 || z < 0 || x >= field.width as i64 || z >= field.height as i64 || field.distance[z as usize * field.width + x as usize] >= 0.0
    };
    let mut near = f32::MAX;
    for k in -REACH..=REACH {
        for i in -REACH..=REACH {
            let d = ((Vec2::new(i as f32, k as f32) * texel - off).abs() - 0.5 * texel).max(Vec2::ZERO).length();
            if d < near && !covered[(k + REACH) as usize * SIDE + (i + REACH) as usize] && wet(i, k) {
                near = d;
            }
        }
    }
    // (`near` meets `reach` from below, `far` is never under it: no step where the texels end.)
    let reach = reach - texel;
    let far = tiles.and_then(|t| t.nearest((at * field.texel + 0.5 * field.texel).as_vec2())).unwrap_or(0.0).max(reach);
    near.min(far).hypot(level - eye.y)
}

#[cfg(test)]
#[path = "mirror_sea_tests.rs"]
mod tests;
