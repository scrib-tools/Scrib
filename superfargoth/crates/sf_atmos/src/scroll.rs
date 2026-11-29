//! Wind scroll, shape evolution and floating-origin phase for the cloud
//! textures.
//!
//! Shaders see origin-relative positions. A texture with tile `T` is read
//! at `rel / T + offset`, where `offset = frac((origin − wind_travel) / T)`
//! is computed here in f64. Each texture keeps its **own** offset, wrapped
//! in its own tile (Megalophobia's rule: one shared offset rescaled per
//! texture wraps them at different moments, and coverage jumps). The wind
//! travel itself is wrapped at 16 384 m, a multiple of every tile, so the
//! wrap is invisible for all of them.
//!
//! **Evolution** (clouds form, grow and dissolve instead of sliding by as
//! frozen stamps): the cloud field is two octaves of the weather map that
//! drift at slightly different velocities (`evolve` of the wind apart), as in
//! advected-noise weather maps (Schneider 2017), and the billows rise
//! through the shape volume (its vertical axis tiles, so a `rise` phase
//! scrolls it upward).

use glam::Vec2;

use crate::density2::{Shape2, MID_OFFSET_M};
use crate::settings::CloudLook;

/// The common period every tile divides (the floating origin's phase period).
pub const SCROLL_PERIOD: f64 = 16_384.0;

/// The high layer's speed relative to the low layer's wind (winds grow
/// with altitude; the parallax between the layers reads as depth).
pub const CIRRUS_WIND: f32 = 2.0;

/// How fast the billows rise through the shape volume, in shape tiles per
/// meter of relative (evolution) drift.
const RISE_RATE: f64 = 0.5;

/// Accumulated travel (world X, Z), meters, each wrapped at [`SCROLL_PERIOD`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CloudScroll {
    /// The cloud layer (weather map, shape, detail).
    pub travel: [f64; 2],
    /// The weather map's second, slower octave (evolution).
    pub evolve: [f64; 2],
    /// The high (cirrus) layer.
    pub cirrus: [f64; 2],
    /// Upward phase of the shape volume, in its tiles, 0..1.
    pub rise: f64,
    /// The v2 (cloudscape) weather field: [`FIELD_WIND`] of the wind, unwrapped (f64 keeps the
    /// phase exact for any tile, so the 45 km field tile needn't divide [`SCROLL_PERIOD`]).
    pub field: [f64; 2],
}

/// The v2 weather field drifts at this fraction of the cloud wind (cloudscape `cloudWeather`:
/// `W.xz - uWind.xz * 0.6`).
pub const FIELD_WIND: f64 = 0.6;

/// Per-texture offsets, each in units of its own tile, in 0..1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TileOffsets {
    pub weather: Vec2,
    /// The weather map's second octave, sampled transposed (`uv.yx`), so
    /// this offset is already (z, x).
    pub weather2: Vec2,
    pub shape: Vec2,
    pub detail: Vec2,
    pub cirrus: Vec2,
    /// Vertical phase of the shape volume, 0..1.
    pub rise: f32,
}

/// The v2 textures' offsets (CL-2a/2b, `density2`), each in its own tile, 0..1: the shape, the
/// mid detail octave (its decorrelation offset folded in, `mid_y` the vertical phase), the fine
/// octave and the curl. Every one follows the cloud layer's wind (`travel`), as v1's detail.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TileOffsets2 {
    pub shape: Vec2,
    pub mid: Vec2,
    pub mid_y: f32,
    pub fine: Vec2,
    pub curl: Vec2,
    /// The v2 weather field (cloudscape `FS_WEATHER`).
    pub field: Vec2,
}

/// The nearest tile that divides [`SCROLL_PERIOD`] a whole number of times (`16 384 / n` m), so
/// the wrapped travel and origin phase never jump.
#[must_use]
pub fn snap_tile(tile: f32) -> f32 {
    let n = (SCROLL_PERIOD / f64::from(tile.abs().max(1.0))).round().max(1.0);
    #[allow(clippy::cast_possible_truncation)]
    let t = (SCROLL_PERIOD / n) as f32;
    t
}

/// `frac((origin − travel) / tile)` per axis, in f64.
fn phase(origin_xz: [f64; 2], travel: [f64; 2], tile: f32) -> Vec2 {
    let t = f64::from(tile.abs().max(1e-3));
    #[allow(clippy::cast_possible_truncation)]
    let f = |o: f64, w: f64| ((o - w) / t).rem_euclid(1.0) as f32;
    Vec2::new(f(origin_xz[0], travel[0]), f(origin_xz[1], travel[1]))
}

fn wrap(v: f64) -> f64 {
    v.rem_euclid(SCROLL_PERIOD)
}

impl CloudScroll {
    /// Advances by `wind` (m/s) over `dt` seconds. `evolve` is
    /// [`CloudLook::evolve`]: the second weather octave drifts that fraction
    /// of the wind slower and a little sideways, so the field re-forms at
    /// about `evolve × |wind|`; the billows rise with it.
    pub fn advance(&mut self, wind: Vec2, evolve: f32, dt: f64, shape_tile: f32) {
        let (wx, wz) = (f64::from(wind.x), f64::from(wind.y));
        let e = f64::from(evolve.clamp(0.0, 1.0));
        self.travel = [wrap(self.travel[0] + wx * dt), wrap(self.travel[1] + wz * dt)];
        self.field = [self.field[0] + FIELD_WIND * wx * dt, self.field[1] + FIELD_WIND * wz * dt];
        // (1 − e)·wind + e/2·perp(wind): relative drift ≈ 1.1·e·|wind|.
        let (ex, ez) = ((1.0 - e) * wx - 0.5 * e * wz, (1.0 - e) * wz + 0.5 * e * wx);
        self.evolve = [wrap(self.evolve[0] + ex * dt), wrap(self.evolve[1] + ez * dt)];
        let c = f64::from(CIRRUS_WIND);
        self.cirrus = [wrap(self.cirrus[0] + c * wx * dt), wrap(self.cirrus[1] + c * wz * dt)];
        let speed = wx.hypot(wz);
        self.rise = (self.rise + RISE_RATE * e * speed * dt / f64::from(shape_tile.abs().max(1.0))).rem_euclid(1.0);
    }

    /// Offsets for an origin at world `(x, z)` meters (the absolute position
    /// that origin-relative coordinates are measured from).
    pub fn offsets(&self, origin_xz: [f64; 2], look: &CloudLook) -> TileOffsets {
        let off = |tile: f32, travel: [f64; 2]| phase(origin_xz, travel, tile);
        #[allow(clippy::cast_possible_truncation)]
        TileOffsets {
            weather: off(look.weather_tile, self.travel),
            weather2: { let o = off(look.weather_tile, self.evolve); Vec2::new(o.y, o.x) },
            shape: off(look.shape_tile, self.travel),
            detail: off(look.detail_tile, self.travel),
            cirrus: off(look.cirrus_tile, self.cirrus),
            rise: self.rise as f32,
        }
    }

    /// The v2 textures' offsets for an origin at world `(x, z)` (`s` already
    /// [`Shape2::snapped`]).
    pub fn offsets2(&self, origin_xz: [f64; 2], s: &Shape2) -> TileOffsets2 {
        let mid_origin = [origin_xz[0] + MID_OFFSET_M[0], origin_xz[1] + MID_OFFSET_M[2]];
        #[allow(clippy::cast_possible_truncation)]
        let mid_y = (MID_OFFSET_M[1] / f64::from(s.mid_tile_m.abs().max(1e-3))).rem_euclid(1.0) as f32;
        TileOffsets2 {
            shape: phase(origin_xz, self.travel, s.shape_tile_m),
            mid: phase(mid_origin, self.travel, s.mid_tile_m),
            mid_y,
            fine: phase(origin_xz, self.travel, s.fine_tile_m),
            curl: phase(origin_xz, self.travel, s.curl_tile_m),
            field: phase(origin_xz, self.field, s.field_tile_m),
        }
    }
}
