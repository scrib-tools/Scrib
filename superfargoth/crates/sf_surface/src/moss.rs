//! Where moss grows (moss.md "The mask"): the CPU twin of `surface_moss_*` in `sf_surface_bevy`'s `layer.wesl`, for tests
//! and tools. One function for terrain and everything that stands on it, so stone and ground beside each other agree.
//!
//! - Facing: the top, and `side_share` of the shady side; nothing on faces that look down.
//! - Damp: the place (its climate's `moss`), more under leaves, none deep under a roof.
//! - Patches and age: world-fixed noise, so moss has an uneven edge that never moves.
//!
//! Then the cover's own height blend (`crate::layer::{cover_height, cover_blend}`): moss starts in the hollows.

/// The ramp of the top on the normal's Y: none from ~70°, full from ~32°.
// tunables: const (shape of the mask, twin of the shader; the live values are `MossLook`)
pub const MOSS_UP_LOW: f32 = 0.35;
// tunables: const (shape of the mask, twin of the shader; the live values are `MossLook`)
pub const MOSS_UP_HIGH: f32 = 0.85;
/// Faces that look down: from this Y of the normal to level nothing to all of the side's moss.
// tunables: const (shape of the mask, twin of the shader; the live values are `MossLook`)
pub const MOSS_DOWN: f32 = -0.3;
/// The share young growth has of full growth (age noise 0).
// tunables: const (shape of the mask, twin of the shader; the live values are `MossLook`)
pub const MOSS_YOUNG: f32 = 0.6;
/// How far the patch noise swings the amount up and down.
// tunables: const (shape of the mask, twin of the shader; the live values are `MossLook`)
pub const MOSS_RAGGED: f32 = 0.5;
/// Lattice cells of the patch noise across the noise picture (its G channel, `view::noise_atlas`): the picture's tile is
/// this many patches wide.
// tunables: const (shape of the mask, twin of the shader; the live values are `MossLook`)
pub const MOSS_PATCH_CELLS: f32 = 16.0;
/// The age noise is this much wider than the patches.
// tunables: const (shape of the mask, twin of the shader; the live values are `MossLook`)
pub const MOSS_AGE_SCALE: f32 = 4.0;
/// Pictures are read along an axis only where its weight is over this.
// tunables: const (shape of the mask, twin of the shader; the live values are `MossLook`)
pub const MOSS_AXIS_MIN: f32 = 0.02;

/// The shader's constants under their names there (a `sf_surface_bevy` test compares them).
pub const SHADER_CONSTANTS: [(&str, f32); 8] = [
    ("MOSS_UP_LOW", MOSS_UP_LOW),
    ("MOSS_UP_HIGH", MOSS_UP_HIGH),
    ("MOSS_DOWN", MOSS_DOWN),
    ("MOSS_YOUNG", MOSS_YOUNG),
    ("MOSS_RAGGED", MOSS_RAGGED),
    ("MOSS_PATCH_CELLS", MOSS_PATCH_CELLS),
    ("MOSS_AGE_SCALE", MOSS_AGE_SCALE),
    ("MOSS_AXIS_MIN", MOSS_AXIS_MIN),
];

/// The live values (`surface.moss.*`, `sf_surface_bevy::moss`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MossLook {
    /// Times the climates' own.
    pub amount: f32,
    /// How much a spot needs before any grows.
    pub threshold: f32,
    /// The shady side's share of the top's.
    pub side_share: f32,
    /// How much more grows under a whole leaf roof (1: twice as much).
    pub leaf_gain: f32,
}

/// One point of a surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MossPoint {
    /// How mossy the place is (0..1; the cells texture).
    pub place: f32,
    /// The surface's normal, Y up.
    pub normal: [f32; 3],
    /// Open to the sky past solid things: 1 open, 0 deep under a roof.
    pub open: f32,
    /// Leaves overhead, 0..1.
    pub leaves: f32,
    /// The world-fixed noises, 0..1.
    pub patch: f32,
    pub age: f32,
    /// 1, or the look's `ground_share` on terrain.
    pub share: f32,
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    crate::grid::smoothstep(e0, e1, x)
}

/// How far a face looks to where moss grows, 0..1 (`surface_moss_facing`). `shade`: X, Z of the side of the sky the sun
/// never reaches.
pub fn facing(normal: [f32; 3], shade: [f32; 2], side_share: f32) -> f32 {
    let [x, up, z] = normal;
    let side = side_share * smoothstep(0.0, 1.0, x * shade[0] + z * shade[1]) * (1.0 - up.abs());
    smoothstep(MOSS_UP_LOW, MOSS_UP_HIGH, up).max(side * smoothstep(MOSS_DOWN, 0.0, up))
}

/// How much moss grows at a point, 0..1 (`surface_moss_amount`).
pub fn amount(p: &MossPoint, shade: [f32; 2], look: &MossLook) -> f32 {
    let damp = (p.place * look.amount * (1.0 + look.leaf_gain * p.leaves)).clamp(0.0, 1.0) * p.open;
    let grown = damp * facing(p.normal, shade, look.side_share) * (MOSS_YOUNG + (1.0 - MOSS_YOUNG) * p.age);
    let ragged = grown * (1.0 + (2.0 * p.patch - 1.0) * MOSS_RAGGED);
    p.share * ((ragged - look.threshold) / (1.0 - look.threshold).max(0.01)).clamp(0.0, 1.0)
}

#[cfg(test)]
#[path = "moss_tests.rs"]
mod tests;
