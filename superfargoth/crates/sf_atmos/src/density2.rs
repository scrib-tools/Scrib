//! Cloud density v2 (slices CL-2a/2b, `weather/clouds.md` Design 2 "Shape"): a port of
//! cloudscape's `cloudProfile`, `cloudBase`, `erodeOctave`, `cloudDetail` and the march's edge
//! sharpness (github.com/Fishypants/cloudscape, MIT (c) 2026 Michael Cook, commit 3bd765e1,
//! `index.html` :392-437, :1124-1129; `octW` :1745). Its km are our metres x 1000.
//!
//! CPU twin of the v2 functions in `sf_atmos_bevy/src/shaders/cloud_common.wesl` (`cloud_profile`,
//! `profile_gradient`, `cloud_base`, `erode_octave`, `sharpen`): change both together. The
//! texture fetches stay on the GPU; these take the fetched texels.

use crate::genus::{GenusEntry, GenusTable};
use crate::density::{combine_density_shaped, erode_density_shaped, ramp, remap, WeatherSample};

/// cloudscape `cloudProfile` genus knots (bottom in/out, top in/out as height fractions).
// tunables: const (cloudscape genus definition: the data `kind` lerps between, not a knob)
pub const PROFILE_STRATUS: [f32; 4] = [0.0, 0.07, 0.12, 0.25];
// tunables: const (cloudscape genus definition: the data `kind` lerps between, not a knob)
pub const PROFILE_STRATOCUMULUS: [f32; 4] = [0.0, 0.12, 0.35, 0.55];
// tunables: const (cloudscape genus definition: the data `kind` lerps between, not a knob)
pub const PROFILE_CUMULUS: [f32; 4] = [0.0, 0.10, 0.55, 1.0];

/// The mid octave's decorrelation offset from the fine one (cloudscape `vec3(17.3, 5.1, -9.7)` km).
// tunables: const (decorrelation offset between two reads of one texture: maths, no look)
pub const MID_OFFSET_M: [f64; 3] = [17_300.0, 5_100.0, -9_700.0];

/// Below this the mid stage already ate the sample and the fine fetch is skipped
/// (cloudscape `cloudDetail`): under one 8-bit texel step, so invisible.
// tunables: const (below the RGBA8 quantum 1/255: precision, not a trade-off)
pub const FINE_SKIP: f32 = 0.003;

/// The v2 knobs (`sky.clouds.noise.*`, `sky.clouds.shape.*`, `sky.clouds.extinction_per_m`; the
/// defaults are the tunables', `sf_atmos_bevy::shape2`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape2 {
    /// Shape texture tile, metres (a 16 384 / n divisor after [`Shape2::snapped`]).
    pub shape_tile_m: f32,
    /// Mid detail octave tile, metres.
    pub mid_tile_m: f32,
    /// Mid octave erosion amount, 0..1.
    pub mid_amount: f32,
    /// Fine detail octave tile, metres.
    pub fine_tile_m: f32,
    /// Fine octave erosion amount, 0..1.
    pub fine_amount: f32,
    /// Global erosion (cloudscape "Detail"), 0..1.
    pub erosion: f32,
    /// Detail octave weights' roughness, 0..1 ([`octave_weights`]).
    pub roughness: f32,
    /// How far the layer's top leans downwind of its base, metres.
    pub lean_m: f32,
    /// Coverage factor at the top of the genus profile (domes), 0..1.
    pub top_narrow: f32,
    /// Edge sharpness of primary samples, 0..1 ([`sharpen`]).
    pub sharpness: f32,
    /// Extinction per metre at density 1 on the v2 path.
    pub extinction_per_m: f32,
    /// Tile of the v2 weather field (cloudscape `WEATHER_SCALE`), metres; not snapped (its travel is
    /// unwrapped, `CloudScroll::field`).
    pub field_tile_m: f32,
    /// Curl texture tile, metres (CL-2b).
    pub curl_tile_m: f32,
    /// Curl displacement of the detail position at the base, metres (CL-2b).
    pub curl_m: f32,
    /// The cloud shadow map's optical depth factor (CL-2b, cloudscape `shadow_softness`).
    pub shadow_softness: f32,
    /// The cloud shadow map's samples through the layer (CL-2b, cloudscape `FS_CLOUDSHADOW`).
    pub shadow_steps: u32,
    /// Mip levels added to the footprint LOD of the shape and detail (CL-3).
    pub mip_bias: f32,
    /// The per-weather genus table (CL-7); the default is cloudscape's three anchors.
    pub genus: GenusTable,
}

impl Shape2 {
    /// The same knobs with every tile snapped to 16 384 / n m ([`crate::scroll::snap_tile`]).
    #[must_use]
    pub fn snapped(mut self) -> Self {
        use crate::scroll::snap_tile;
        self.shape_tile_m = snap_tile(self.shape_tile_m);
        self.mid_tile_m = snap_tile(self.mid_tile_m);
        self.fine_tile_m = snap_tile(self.fine_tile_m);
        self.curl_tile_m = snap_tile(self.curl_tile_m);
        self
    }

    /// The v2 extinction for a look whose v1 extinction is `look` (the default look's is
    /// `default_look`): `extinction_per_m` scaled by the look's ratio, so per-weather looks keep
    /// their relative thickness.
    #[must_use]
    pub fn extinction(&self, look: f32, default_look: f32) -> f32 {
        self.extinction_per_m * look / default_look.max(1e-9)
    }
}

/// WGSL `mix`: `a·(1 − t) + b·t`.
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a * (1.0 - t) + b * t
}

/// cloudscape `cloudProfile`: the genus knots for `kind` 0 stratus .. 0.5 stratocumulus .. 1 cumulus.
#[must_use]
pub fn cloud_profile(kind: f32) -> [f32; 4] {
    let (a, b, t) = if kind < 0.5 {
        (PROFILE_STRATUS, PROFILE_STRATOCUMULUS, kind * 2.0)
    } else {
        (PROFILE_STRATOCUMULUS, PROFILE_CUMULUS, kind * 2.0 - 1.0)
    };
    [mix(a[0], b[0], t), mix(a[1], b[1], t), mix(a[2], b[2], t), mix(a[3], b[3], t)]
}

/// The profile at height fraction `h`: `smoothstep(k0, k1, h) · (1 − smoothstep(k2, k3, h))`.
#[must_use]
pub fn profile_gradient(h: f32, g: [f32; 4]) -> f32 {
    ramp(g[0], g[1], h) * (1.0 - ramp(g[2], g[3], h))
}

/// cloudscape `cloudBase` on a fetched shape texel `n` (R Perlin-cell, GBA cell FBMs): the base
/// shape, the genus profile, coverage narrowing to the top (`top_narrow` at the top knot).
#[must_use]
pub fn cloud_base(n: [f32; 4], h: f32, kind: f32, coverage: f32, top_narrow: f32) -> f32 {
    cloud_base_profile(n, h, cloud_profile(kind), coverage, top_narrow, 0.0)
}

/// Height band (fractions of the deck) over which the anvil's coverage exponent falls from 1 to its
/// floor: Nubis (Schneider, SIGGRAPH 2017 "Nubis: Authoring Real-Time Volumetric Cloudscapes",
/// `pow(coverage, remap(h, 0.7, 0.8, 1, lerp(1, 0.5, anvil_bias)))`).
// tunables: const (Nubis anvil formula; how much anvil is the genus's `anvil`, data)
pub const ANVIL_BAND: [f32; 2] = [0.7, 0.8];

/// The coverage exponent at height fraction `h` for a genus `anvil` 0..1 (Nubis): 1 below the band,
/// `1 - 0.5 anvil` above it, so the top spreads into a flat anvil; 0 is no anvil at any height.
#[must_use]
pub fn anvil_exponent(h: f32, anvil: f32) -> f32 {
    let t = ((h - ANVIL_BAND[0]) / (ANVIL_BAND[1] - ANVIL_BAND[0])).clamp(0.0, 1.0);
    mix(1.0, 1.0 - 0.5 * anvil.clamp(0.0, 1.0), t)
}

/// [`cloud_base`] with the profile knots `g` given (a genus from the [`GenusTable`], CL-7).
#[must_use]
pub fn cloud_base_profile(n: [f32; 4], h: f32, g: [f32; 4], coverage: f32, top_narrow: f32, anvil: f32) -> f32 {
    if coverage <= 0.001 || !(0.0..=1.0).contains(&h) {
        return 0.0;
    }
    let fbm = n[1] * 0.625 + n[2] * 0.25 + n[3] * 0.125;
    let base = remap(n[0], fbm - 1.0, 1.0, 0.0, 1.0) * profile_gradient(h, g);
    let hn = ((h - g[1]) / (g[3] - g[1]).max(1e-3)).clamp(0.0, 1.0);
    let cov = (coverage * mix(1.0, top_narrow, hn * hn)).max(0.0).powf(anvil_exponent(h, anvil));
    (remap(base, 1.0 - cov, 1.0, 0.0, 1.0) * cov).clamp(0.0, 1.0)
}

/// cloudscape `octW`: detail octave weights from roughness, `(1, k, k²)/(1 + k + k²)`, `k = 0.15 + 0.85 r`.
#[must_use]
pub fn octave_weights(roughness: f32) -> [f32; 3] {
    let k = 0.15 + roughness * 0.85;
    let s = 1.0 + k + k * k;
    [1.0 / s, k / s, k * k / s]
}

/// cloudscape `erodeOctave` on a fetched detail texel `rgb`: wispy near the base, billowy above.
#[must_use]
pub fn erode_octave(b: f32, rgb: [f32; 3], weights: [f32; 3], h: f32, erosion: f32, amount: f32) -> f32 {
    let n = rgb[0] * weights[0] + rgb[1] * weights[1] + rgb[2] * weights[2];
    let m = mix(n, 1.0 - n, (h * 8.0).clamp(0.0, 1.0));
    remap(b, m * erosion * amount, 1.0, 0.0, 1.0).clamp(0.0, 1.0)
}

/// cloudscape `cloudDetail`'s two stages: the mid octave, then (unless it ate the sample,
/// [`FINE_SKIP`]) the fine one; `fine` fetches the fine texel only when needed.
#[must_use]
pub fn cloud_detail(base: f32, mid: [f32; 3], fine: impl FnOnce() -> [f32; 3], h: f32, s: &Shape2) -> f32 {
    cloud_detail_genus(base, mid, fine, h, s, 1.0)
}

/// [`cloud_detail`] with the genus's erosion multiplier (CL-7).
#[must_use]
pub fn cloud_detail_genus(base: f32, mid: [f32; 3], fine: impl FnOnce() -> [f32; 3], h: f32, s: &Shape2, erosion_mult: f32) -> f32 {
    let w = octave_weights(s.roughness);
    let erosion = s.erosion * erosion_mult;
    let b = erode_octave(base, mid, w, h, erosion, s.mid_amount);
    if b <= FINE_SKIP {
        return 0.0;
    }
    erode_octave(b, fine(), w, h, erosion, s.fine_amount)
}

/// The march's edge sharpness (cloudscape `marchClouds`): cuts the faint fringe and reaches full
/// opacity faster, `saturate((d − 0.05 s)/mix(1, 0.03, s^0.6))`.
#[must_use]
pub fn sharpen(d: f32, s: f32) -> f32 {
    let p = if s > 0.0 { s.powf(0.6) } else { 0.0 };
    ((d - s * 0.05) / mix(1.0, 0.03, p)).clamp(0.0, 1.0)
}

/// The curl displacement scale at height fraction `h` (cloudscape `uTurb · 0.18 · (1 − 0.7h)`).
#[must_use]
pub fn curl_scale(curl_m: f32, h: f32) -> f32 {
    curl_m * (1.0 - 0.7 * h.clamp(0.0, 1.0))
}

/// The texels one density sample reads (fetched by the caller): v1 shape/detail, v2 shape and the
/// two detail octaves.
#[derive(Clone, Copy, Debug, Default)]
pub struct Texels {
    pub shape: [f32; 4],
    pub detail: [f32; 4],
    pub mid: [f32; 3],
    pub fine: [f32; 3],
}

/// The whole `cloud_density_unit` of `cloud_density.wesl` (before the map's density `b.z`):
/// `v2` `None` (or a storm sample) is today's v1 path exactly; `Some` on a calm sample is the
/// cloudscape path.
#[must_use]
pub fn density_unit(v2: Option<&Shape2>, t: &Texels, h: f32, w: &WeatherSample, erosion_v1: f32, detailed: bool) -> f32 {
    if let Some(s) = v2.filter(|_| w.storm <= 0.0 && w.anvil <= 0.0) {
        let g: GenusEntry = s.genus.at(w.kind);
        let base = cloud_base_profile(t.shape, h, g.profile, w.coverage, s.top_narrow * g.top_narrow, g.anvil);
        if base <= 0.0 || !detailed {
            return base;
        }
        return cloud_detail_genus(base, t.mid, || t.fine, h, s, g.erosion);
    }
    if (w.coverage <= 0.0 && w.anvil <= 0.0) || !(0.0..=1.0).contains(&h) {
        return 0.0;
    }
    let mut d = combine_density_shaped(t.shape[0], t.shape[1], h, w.kind, w.coverage, w.storm, w.anvil);
    if d <= 0.0 {
        return 0.0;
    }
    if detailed {
        d = erode_density_shaped(d, t.detail[0], h, erosion_v1, w.storm);
    }
    d.clamp(0.0, 1.0)
}

/// The footprint LOD's per-texture offsets (CL-3, cloudscape :1111, :419): `log2(texels / tile)`
/// for the shape (`SHAPE2_SIZE` over `shape_tile_m`), the mid and the fine octave (`DETAIL2_SIZE`).
#[must_use]
pub fn lod_offsets(s: &Shape2) -> [f32; 3] {
    use crate::noise2::{DETAIL2_SIZE, SHAPE2_SIZE};
    #[allow(clippy::cast_precision_loss)]
    let (shape, detail) = (SHAPE2_SIZE as f32, DETAIL2_SIZE as f32);
    [(shape / s.shape_tile_m.max(1.0)).log2(), (detail / s.mid_tile_m.max(1.0)).log2(), (detail / s.fine_tile_m.max(1.0)).log2()]
}

/// The footprint base, `log2(pixel angle) − sharpness + mip_bias` (one level crisper at sharpness 1).
#[must_use]
pub fn lod_base(pixel_angle: f32, s: &Shape2) -> f32 {
    pixel_angle.max(1e-9).log2() - s.sharpness + s.mip_bias
}

/// The shape, mid and fine mip levels of a sample `t` metres from the camera: `clamp(log2(t) +
/// base + offset, 0, 5)` (cloudscape `lodS` and `erodeOctave`'s `lod`, in metres).
#[must_use]
pub fn footprint_lods(t: f32, base: f32, offsets: [f32; 3]) -> [f32; 3] {
    let fp = t.max(1.0).log2() + base;
    offsets.map(|o| (fp + o).clamp(0.0, 5.0))
}

/// cloudscape `cloudWeather` (index.html 387-393) on the v2 field texel `field` (R cloud field, G type
/// field): the local (coverage, type) from the weather's coverage and type scalars (our map's layer A, the
/// regional weather), so clouds form in broad soft areas and the 3-D shape carves them.
pub fn weather_v2(coverage: f32, cloud_type: f32, field: [f32; 2]) -> (f32, f32) {
    weather_v2_genus(coverage, cloud_type, field, 1.0)
}

/// [`weather_v2`] with the genus's cell variety `variety` (CL-7): the type jitter's amplitude
/// multiplier, `GenusTable::at(cloud_type).variety`.
pub fn weather_v2_genus(coverage: f32, cloud_type: f32, field: [f32; 2], variety: f32) -> (f32, f32) {
    let thr = 1.0 - coverage * 1.3;
    let cov = smoothstep(thr, thr + 0.45, field[0]);
    let kind = (cloud_type + (field[1] - 0.5) * 0.7 * variety).clamp(0.0, 1.0);
    (cov, kind)
}

/// GLSL `smoothstep`.
fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

