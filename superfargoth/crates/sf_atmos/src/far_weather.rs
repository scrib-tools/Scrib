//! The far weather's own volume (weather/fog.md "Far weather as its own term", BG-291, BG-293): the
//! CPU twin of `far_weather_march.wesl` (the march) and `far_weather.wesl` (the one read).
//!
//! Distant rain curtains and fog by location are marched once per fog tile, with no scene depth, into
//! slices of (light, transmittance) and (key haze, distance). Every reader takes the column at its own
//! distance through [`read`]: the composite per solid pixel, the translucent media per slice. So a
//! silhouette can't show in it, and a surface inside a curtain takes the part of it in front.

use glam::Vec3;

use crate::fog::{FogSegment, compose_fog_split};
use crate::storm::{STORM_T0, sample_t};

/// The volume's slices: quadratic in distance between [`STORM_T0`] and `reach`, as the march's samples.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FarGrid {
    pub slices: u32,
    /// Where the march ends: half the weather map's width, meters.
    pub reach: f32,
}

impl FarGrid {
    /// The far end of slice `s`: the distance its texel holds the column to.
    #[must_use]
    pub fn boundary(&self, s: u32) -> f32 {
        sample_t(s + 1, self.slices, STORM_T0, self.reach)
    }

    /// The slice coordinate (0..1) of distance `d`.
    #[must_use]
    pub fn coord(&self, d: f32) -> f32 {
        ((d - STORM_T0) / (self.reach - STORM_T0).max(1e-3)).clamp(0.0, 1.0).sqrt()
    }
}

/// The far weather between the camera and a distance. Everything is linear in what the curtain
/// absorbed, so texels filter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FarColumn {
    /// In-scattered light with the haze in front of it, pre-exposed.
    pub light: Vec3,
    pub transmittance: f32,
    /// The key light's share of that haze (the sun visibility masks it).
    pub key_haze: Vec3,
    /// Distance × absorbed share, summed.
    pub distance: f32,
}

impl FarColumn {
    pub const CLEAR: Self = Self { light: Vec3::ZERO, transmittance: 1.0, key_haze: Vec3::ZERO, distance: 0.0 };

    fn mix(self, o: Self, f: f32) -> Self {
        Self {
            light: self.light.lerp(o.light, f),
            transmittance: self.transmittance + (o.transmittance - self.transmittance) * f,
            key_haze: self.key_haze.lerp(o.key_haze, f),
            distance: self.distance + (o.distance - self.distance) * f,
        }
    }
}

/// One ray's medium and the haze in front of it.
pub struct FarRay<'a> {
    /// (in-scattered radiance × extinction, extinction) at a distance (`storm_march.wesl` `storm_point`).
    pub point: &'a dyn Fn(f32) -> (Vec3, f32),
    /// The aerial perspective to a distance: (in-scatter, transmittance, the key light's share).
    pub haze: &'a dyn Fn(f32) -> (Vec3, Vec3, Vec3),
}

/// A tile's column: density linear between the slice ends, closed form per slice (Hillaire 2015).
#[must_use]
pub fn march(grid: &FarGrid, ray: &FarRay<'_>) -> Vec<FarColumn> {
    let mut c = FarColumn::CLEAR;
    let (mut t, mut prev) = (STORM_T0, (ray.point)(STORM_T0));
    (0..grid.slices)
        .map(|s| {
            let end = grid.boundary(s);
            let cur = (ray.point)(end);
            let sum = prev.1 + cur.1;
            let tau = 0.5 * sum * (end - t);
            if tau > 1e-9 {
                let absorbed = c.transmittance * (1.0 - (-tau).exp());
                let mid = f32::midpoint(t, end);
                let (light, through, key) = (ray.haze)(mid);
                c.light += absorbed * ((prev.0 + cur.0) / sum * through + light);
                c.key_haze += absorbed * key;
                c.distance += absorbed * mid;
                c.transmittance *= (-tau).exp();
            }
            (t, prev) = (end, cur);
            c
        })
        .collect()
}

/// The column to distance `d` (twin of `far_weather.wesl` `far_weather_at`: linear between slice ends,
/// from clear inside the first slice, the last slice past `reach`).
#[must_use]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn read(column: &[FarColumn], grid: &FarGrid, d: f32) -> FarColumn {
    let c = grid.coord(d) * grid.slices as f32;
    if c < 1.0 {
        return FarColumn::CLEAR.mix(column[0], c);
    }
    let last = column.len() - 1;
    let i = ((c - 1.0).floor() as usize).min(last);
    column[i].mix(column[(i + 1).min(last)], c - 1.0 - i as f32)
}

/// The far weather inside the fog column to `d` (twin of `far_weather.wesl` `far_weather_in_fog`): the fog
/// `fog_to` its mean distance in front of it, the rest behind; `split` off (`--off cloudfog`) puts the
/// whole fog in front. `v_atmo`: the lit share of the haze in front.
#[must_use]
pub fn in_fog(far: &FarColumn, fog_to: &dyn Fn(f32) -> FogSegment, d: f32, v_atmo: f32, split: bool) -> FogSegment {
    let full = fog_to(d);
    let opacity = 1.0 - far.transmittance;
    if opacity <= 1e-4 {
        return full;
    }
    let front = if split { fog_to((far.distance / opacity).min(d)) } else { full };
    let light = (far.light - (1.0 - v_atmo) * far.key_haze).max(Vec3::ZERO);
    let (light, transmittance) = compose_fog_split(light, far.transmittance, full, front);
    FogSegment { light, transmittance }
}
