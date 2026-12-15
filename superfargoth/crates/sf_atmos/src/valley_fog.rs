//! Valley fog (weather/fog.md "Valley fog"): fog that lies in the low ground, per place. The technique is
//! RDR2's fog map (Bauer, SIGGRAPH 2019 Advances, slides 20-21): one 2-D map around the player with the
//! fog's start height, falloff distance and density, dependent on weather and time of day, added to the
//! global height fog.
//!
//! - The start height comes from the terrain: [`low_ground`], the lowest ground within a radius, smoothed.
//! - The density is the weather's at the place (the world weather map), spread over a fade distance
//!   ([`spread`]), so a region's fog thins out sideways instead of stopping at its border.
//! - A view ray's optical depth is marched through the map ([`column`]) with the closed form of the layer
//!   per segment ([`FogMapTexel::optical_depth`]). It knows no scene depth, so every reader (solid and
//!   blended pixels, the sun visibility) takes the same column to its own distance ([`read`]).
//!
//! CPU twin of the shaders' valley fog: change both together.

/// A weather's valley fog, or the fog at a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ValleyFog {
    /// Extinction inside it, 1/m (0: none).
    pub density: f32,
    /// Height over which it thins to 1/e above its start height, meters.
    pub falloff: f32,
    /// Its start height above the low ground, meters.
    pub lift: f32,
}

impl Default for ValleyFog {
    fn default() -> Self {
        Self { density: 0.0, falloff: 25.0, lift: 10.0 } // tunables: const (no fog; the values are the weather records')
    }
}

impl ValleyFog {
    /// The fog map's texel over low ground at altitude `ground`.
    pub fn over(&self, ground: f32) -> FogMapTexel {
        FogMapTexel { start: ground + self.lift, density: self.density, falloff: self.falloff }
    }
}

/// One texel of the fog map.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FogMapTexel {
    /// Altitude up to which the fog is at its full density, meters.
    pub start: f32,
    /// Extinction up to `start`, 1/m.
    pub density: f32,
    /// Height over which it thins to 1/e above `start`, meters.
    pub falloff: f32,
}

impl FogMapTexel {
    /// Extinction at altitude `h`, 1/m.
    pub fn density_at(&self, h: f32) -> f32 {
        self.density * (-(h - self.start).max(0.0) / self.falloff.max(1.0)).exp()
    }

    /// Optical depth of a straight segment of `len` meters from altitude `h0` to `h1`: the layer's mean
    /// over the heights it crosses, in closed form.
    pub fn optical_depth(&self, h0: f32, h1: f32, len: f32) -> f32 {
        if self.density <= 0.0 || len <= 0.0 {
            return 0.0;
        }
        if (h1 - h0).abs() < 0.01 * self.falloff.max(1.0) {
            return self.density_at(f32::midpoint(h0, h1)) * len;
        }
        let k = self.falloff.max(1.0);
        // The antiderivative of min(1, e^(−(h − start) / k)), 0 at `start`.
        let sum = |h: f32| {
            let x = h - self.start;
            if x <= 0.0 { x } else { k * (1.0 - (-x / k).exp()) }
        };
        self.density * len * ((sum(h1) - sum(h0)) / (h1 - h0)).max(0.0)
    }
}

/// Distance of the far end of slice `s` of `slices`: quadratic, fine near the camera.
#[allow(clippy::cast_precision_loss)]
pub fn slice_end(s: usize, slices: usize, reach: f32) -> f32 {
    let u = (s + 1) as f32 / slices as f32;
    reach * u * u
}

/// The optical depth from the camera to each slice's end along a ray. `at(t)` is the fog map under the
/// ray at distance `t`; the camera is at altitude `h_cam`, `mu` the ray's vertical cosine; every slice
/// takes `steps` segments.
#[allow(clippy::cast_precision_loss)]
pub fn column(h_cam: f32, mu: f32, reach: f32, slices: usize, steps: usize, at: impl Fn(f32) -> FogMapTexel) -> Vec<f32> {
    let (mut tau, mut from) = (0.0, 0.0);
    (0..slices)
        .map(|s| {
            let len = (slice_end(s, slices, reach) - from) / steps as f32;
            for _ in 0..steps {
                let to = from + len;
                tau += at(f32::midpoint(from, to)).optical_depth(h_cam + mu * from, h_cam + mu * to, len);
                from = to;
            }
            tau
        })
        .collect()
}

/// The column's optical depth from the camera to `d`, as the shaders fetch it: linear between the slice
/// ends (in slices), constant past the reach.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn read(column: &[f32], reach: f32, d: f32) -> f32 {
    let n = column.len();
    let slice = (d / reach).clamp(0.0, 1.0).sqrt() * n as f32;
    let end = (slice - 1.0).clamp(0.0, (n - 1) as f32);
    let (i, f) = (end as usize, end.fract());
    let tau = column[i] + (column[(i + 1).min(n - 1)] - column[i]) * f;
    tau * slice.min(1.0)
}

/// A square grid of altitudes, `size` texels per side, row-major.
pub struct Grid<'a> {
    pub size: usize,
    pub values: &'a [f32],
}

/// Reads a grid at an offset from the current texel.
type At<'a> = &'a dyn Fn(isize) -> f32;

/// One separable pass over `values` along x (`stride` 1) or z (`stride` = size), edges repeated.
fn pass(size: usize, values: &[f32], along_x: bool, f: &dyn Fn(At<'_>) -> f32) -> Vec<f32> {
    let mut out = vec![0.0; values.len()];
    for z in 0..size {
        for x in 0..size {
            let at = |o: isize| {
                let (x, z) = if along_x {
                    (x.saturating_add_signed(o).min(size - 1), z)
                } else {
                    (x, z.saturating_add_signed(o).min(size - 1))
                };
                values[z * size + x]
            };
            out[z * size + x] = f(&at);
        }
    }
    out
}

/// The low ground of a terrain: the lowest altitude within `radius` texels (a square window), then
/// smoothed over the same radius (a triangle filter), so the fog's top has no steps. A ridge narrower
/// than the window stands on its valleys' level; a wide plateau keeps its own. Clamp the heights to the
/// water surface before, so fog over the sea lies on it.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_wrap)]
pub fn low_ground(heights: &Grid<'_>, radius: usize) -> Vec<f32> {
    let (n, r) = (heights.size, radius as isize);
    let lowest = |at: At<'_>| (-r..=r).map(at).fold(f32::INFINITY, f32::min);
    let smooth = |at: At<'_>| {
        let w = |o: isize| (r + 1 - o.abs()) as f32;
        (-r..=r).map(|o| at(o) * w(o)).sum::<f32>() / ((r + 1) * (r + 1)) as f32
    };
    let mut v = pass(n, heights.values, true, &lowest);
    v = pass(n, &v, false, &lowest);
    v = pass(n, &v, true, &smooth);
    pass(n, &v, false, &smooth)
}

/// Taps per side of [`spread`].
pub const SPREAD_TAPS: i32 = 7; // tunables: const (the filter's kernel; its width is `fade`)

/// The density at a place: the weather map's around it, weighted by a smooth kernel that reaches
/// `fade / 2` each way, so a border fades over `fade` meters. `at(dx, dz)` is the density at an offset.
#[allow(clippy::cast_precision_loss)]
pub fn spread(fade: f32, at: impl Fn(f32, f32) -> f32) -> f32 {
    let half = SPREAD_TAPS / 2;
    let step = 0.5 * fade / (half + 1) as f32;
    let w = |i: i32| (half + 1 - i.abs()) as f32;
    let (mut sum, mut total) = (0.0, 0.0);
    for z in -half..=half {
        for x in -half..=half {
            let k = w(x) * w(z);
            sum += k * at(x as f32 * step, z as f32 * step);
            total += k;
        }
    }
    sum / total
}
