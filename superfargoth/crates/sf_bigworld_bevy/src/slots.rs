//! The far forest's shader parameters: the slots `shaders/canopy.wesl` reads (`S_LEVELS` .. `S_LEVEL`).

use bevy_math::DVec3;
use sf_bigworld::{CROWNS, ClipSettings, ViewScale};
use sf_terrain_bevy::CANOPY_SLOTS;

use crate::CanopySettings;

/// Slots before the per-level ones.
// tunables: const (layout: shaders/canopy.wesl S_LEVEL)
const FIRST_LEVEL: usize = 4;
const _: () = assert!(FIRST_LEVEL + ClipSettings::MAX_LEVELS as usize == CANOPY_SLOTS);

/// The slots of a forest whose mean crown is `crown_m` wide, seen at `view`; `origin` is the world position of render
/// space (0, 0, 0). Texture offsets are worked out in f64, so a forest far from the world's origin does not swim.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss, reason = "f64 to a shader's f32; small counts")]
pub fn canopy_slots(
    clip: &ClipSettings,
    set: &CanopySettings,
    crown_m: f32,
    view: ViewScale,
    origin: DVec3,
) -> [[f32; 4]; CANOPY_SLOTS] {
    let offset = |inv: f64| [(origin.x * inv).rem_euclid(1.0) as f32, (origin.z * inv).rem_euclid(1.0) as f32];
    let (start, end) = set.change_over_m(crown_m, view);
    let crown_inv = 1.0 / (f64::from(CROWNS) * f64::from(crown_m));
    let crowns_at = offset(crown_inv);
    let mut out = [[0.0; 4]; CANOPY_SLOTS];
    out[0] = [clip.levels as f32, 1.0 / clip.size as f32, set.blend_texels, set.lift];
    out[1] = [start, end, crown_m, crown_inv as f32];
    out[2] = [crowns_at[0], crowns_at[1], set.roughness, set.tint];
    out[3] = [set.shade, set.shade_floor, set.hotspot_deg.to_radians(), clip.texel_m(0)];
    for (level, slot) in (0..clip.levels).zip(&mut out[FIRST_LEVEL..]) {
        let inv = 1.0 / (f64::from(clip.texel_m(level)) * f64::from(clip.size));
        let at = offset(inv);
        *slot = [inv as f32, at[0], at[1], clip.reach_m(level).min(set.radius_m)];
    }
    out
}
