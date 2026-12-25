//! The uploaded form of the wind (`WindParams`, the `WindSource` and the
//! `WindShelter` arrays in `shaders/sf_wind.wesl`) and its CPU sampler.

use glam::{Vec2, Vec3, Vec4};
use sf_coords::WorldPos;

use crate::field::{self, GustSample};
use crate::shelter::{MAX_SHELTERS, WindShelter};

/// WGSL `WindParams` (std140/std430-compatible: seven `vec4<f32>`, 112 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindParams {
    /// Prevailing direction (unit xz), mean speed, gustiness.
    pub axis_speed: Vec4,
    /// Fractional lattice offset (xz, cells in `[0, 1)`), 1 / cell size,
    /// cells per period.
    pub octave0: Vec4,
    pub octave1: Vec4,
    /// Whole lattice offsets (cells): octave 0 xz, octave 1 xz.
    pub cells: Vec4,
    /// Swirl, gust bias, gust band, source count.
    pub shape: Vec4,
    /// z0, 1 / ln(reference / z0 + 1), max profile, reference height.
    pub profile: Vec4,
    /// Shelter count, unused, unused, unused.
    pub counts: Vec4,
}

impl WindParams {
    /// The bytes to upload, as plain floats (`bytemuck`-castable).
    pub fn to_array(&self) -> [[f32; 4]; 7] {
        [
            self.axis_speed.to_array(),
            self.octave0.to_array(),
            self.octave1.to_array(),
            self.cells.to_array(),
            self.shape.to_array(),
            self.profile.to_array(),
            self.counts.to_array(),
        ]
    }
}

/// WGSL `WindSource` (three `vec4<f32>`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindSourceGpu {
    /// Origin-relative center, kind (0 directional, 1 radial, 2 vortex).
    pub a: Vec4,
    /// Direction or axis, strength (envelope applied).
    pub b: Vec4,
    /// Inner radius, radius, unused, unused.
    pub c: Vec4,
}

impl WindSourceGpu {
    pub fn to_array(&self) -> [[f32; 4]; 3] {
        [self.a.to_array(), self.b.to_array(), self.c.to_array()]
    }
}

/// WGSL `WindShelter` (three `vec4<f32>`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindShelterGpu {
    /// Origin-relative center, how much of the weather's wind is left inside.
    pub a: Vec4,
    /// Half extents, soft edge outside the box (m, > 0).
    pub b: Vec4,
    /// Cosine and sine of the yaw, unused, unused.
    pub c: Vec4,
}

impl WindShelterGpu {
    pub fn to_array(&self) -> [[f32; 4]; 3] {
        [self.a.to_array(), self.b.to_array(), self.c.to_array()]
    }
}

/// The wind for one frame around one floating origin: the GPU upload and
/// the CPU twin of `sf_wind.wesl` (cloth, particles, audio, tests).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindFrame {
    pub params: WindParams,
    /// At most [`crate::MAX_SOURCES`].
    pub sources: Vec<WindSourceGpu>,
    /// At most [`MAX_SHELTERS`]; [`WindFrame::with_shelters`] fills it.
    pub shelters: Vec<WindShelterGpu>,
}

impl WindFrame {
    /// The frame with these shelters, around the same `origin` it was made
    /// for. Only the first [`MAX_SHELTERS`] count:
    /// [`crate::nearest_shelters`] picks them.
    #[must_use]
    pub fn with_shelters(mut self, shelters: &[WindShelter], origin: WorldPos) -> Self {
        self.shelters.clear();
        self.shelters.extend(shelters.iter().take(MAX_SHELTERS).map(|s| s.upload(origin)));
        #[expect(clippy::cast_precision_loss, reason = "<= 16")]
        let count = self.shelters.len() as f32;
        self.params.counts.x = count;
        self
    }

    /// Total velocity (m/s) at an origin-relative position, `above_ground`
    /// meters over the ground: the weather's wind as far as
    /// shelter lets it in, plus every source.
    pub fn sample(&self, rel: Vec3, above_ground: f32) -> Vec3 {
        self.sources
            .iter()
            .fold(field::global(&self.params, rel, above_ground) * self.shelter(rel), |v, s| v + field::source(s, rel))
    }

    /// How much of the weather's wind reaches a point: 1 in the open, the
    /// calmest shelter's factor inside one (WGSL: the smallest `wind_shelter`).
    pub fn shelter(&self, rel: Vec3) -> f32 {
        self.shelters.iter().fold(1.0, |least, s| field::shelter(s, rel).min(least))
    }

    /// The weather's wind alone, in the open (WGSL `wind_global`).
    pub fn global(&self, rel: Vec3, above_ground: f32) -> Vec3 {
        field::global(&self.params, rel, above_ground)
    }

    /// The gust field (WGSL `wind_gust`).
    pub fn gust(&self, rel_xz: Vec2) -> GustSample {
        field::gust(&self.params, rel_xz)
    }

    /// The log-profile factor (WGSL `wind_profile`).
    pub fn profile(&self, above_ground: f32) -> f32 {
        field::profile(&self.params, above_ground)
    }

    /// Height (m) where the profile is 1: pass it when the height above
    /// ground is unknown.
    pub fn reference_height(&self) -> f32 {
        self.params.profile.w
    }
}
