//! Underwater caustics, the Bevy-free side (spec `water-caustics.md` "U5: caustics", slice U5a):
//! the CPU twin of the GPU raster (Wallace's area ratio), the receiver lookup, the plane depths, the
//! fades, the sun share and the key light. `sf_water_bevy` (U5b-U5d) draws and applies the same.
//!
//! The light through the finest drawn cascade's tile refracts at each grid point and lands on `P`
//! horizontal planes below the mean level. The grid's two triangles per cell, drawn at their landing
//! points, each carry the light that fell on their rest area `A0 = h²/2` (`h = L/N`); where a
//! triangle shrinks the light concentrates (`A0 / |A|`), where it grows the light spreads. The tile's
//! mean stays 1 (energy conservation). Landings are stored anchored: minus the flat sea's offset
//! `t0.xz · z / (−t0.y)`, so flat water lands every point on itself and the pattern is fixed to the
//! surface; the lookup adds the sun's offset back.
//!
//! Convention shared with the raster (U5b): grid point `(i, j)` sits at tile point `x0 = (i, j)·h`
//! (row-major, `i` along x, `j` along z), its displacement and slopes are the cascade texel
//! `(i, j)`; target texel `(i, j)` covers `[i, i+1) × [j, j+1)·h`. A vertex at anchored `u` lands at
//! target uv `u / L`.
//!
//! Two depth modes (spec "Depth modes"): `P` planes blended in `log d` ([`PlaneMix`]), or one plane
//! with a mip chain, each receiver reading the mip its depth picks ([`MipBlend`]), the form of
//! Unity HDRP's Water System.
//!
//! Industry: Evan Wallace's WebGL water (2011, area ratio through screen-space derivatives), Crest 4
//! (scrolling caustics texture, no ratio), HDRP water (caustics from a refracted grid); research
//! `superfargoth/docs/research/underwater-caustics-2026-11-28.md` and
//! `caustics-industry-2026-12-14.md`. The one-plane mode is HDRP's technique, read as a reference
//! only (Unity Companion License, no code or tables copied): HDRP 17.7.0, Unity-Technologies/Graphics
//! `09e812d2`, `Runtime/Water/WaterSurface/WaterSurface.cs` (`virtualPlaneDistance`,
//! `causticsPlaneBlendDistance`), `Runtime/Water/Shaders/UnderWaterUtilities.hlsl`
//! (`EvaluateSimulationCaustics`: weight and LOD), `Runtime/Water/HDRenderPipeline.WaterSystem.Utilities.cs`
//! (the max LOD per resolution).

use glam::{DVec2, Vec2, Vec3, Vec4};
use sf_tunables::{Def, Group, Lifetime, Scope, Source, Unit, def};

use crate::underwater::{WATER_IOR, sun_term};

/// Look metadata shared by the caustics tunables (dev scope, live, water group).
const fn look(d: Def<f32>) -> Def<f32> {
    d.scope(Scope::Dev).lifetime(Lifetime::Live).group(Group::Water)
}

/// `water.caustics.depth_min_m`: [`CausticsSettings::depth_min_m`].
pub const DEPTH_MIN_M: Def<f32> = look(
    def!(float "water.caustics.depth_min_m" = 0.5)
        .range(0.1, 2.0)
        .unit(Unit::Meters)
        .help("Caustics: depth of the shallowest caustics plane below the mean water level")
        .source(Source::Guess),
);

/// `water.caustics.depth_max_m`: [`CausticsSettings::depth_max_m`].
pub const DEPTH_MAX_M: Def<f32> = look(
    def!(float "water.caustics.depth_max_m" = 12.0)
        .range(4.0, 30.0)
        .unit(Unit::Meters)
        .help("Caustics: depth of the deepest caustics plane; beds deeper show no caustics")
        .source(Source::Guess),
);

/// `water.caustics.fade_in_m`: [`CausticsSettings::fade_in_m`].
pub const FADE_IN_M: Def<f32> = look(
    def!(float "water.caustics.fade_in_m" = 0.3)
        .range(0.0, 1.0)
        .unit(Unit::Meters)
        .help("Caustics: depth over which the pattern fades in below the surface (no caustics at the waterline)")
        .source(Source::Industry("shallow-water caustics fade (dualheights; water-caustics.md, U)")),
);

/// `water.caustics.fade_start_m`: [`CausticsSettings::fade_start_m`].
pub const FADE_START_M: Def<f32> = look(
    def!(float "water.caustics.fade_start_m" = 6.0)
        .range(1.0, 30.0)
        .unit(Unit::Meters)
        .help("Caustics: depth where the pattern starts fading out, reaching 0 at the deepest plane")
        .source(Source::Guess),
);

/// `water.caustics.view_fade_start_m`: [`CausticsSettings::view_fade_start_m`].
pub const VIEW_FADE_START_M: Def<f32> = look(
    def!(float "water.caustics.view_fade_start_m" = 35.0)
        .range(10.0, 200.0)
        .unit(Unit::Meters)
        .help("Caustics: view distance where the pattern starts fading out (no shimmer on far beds)")
        .source(Source::Industry("Abyssal Garden shaders.js: caustics fade 35-100 m")),
);

/// `water.caustics.view_fade_end_m`: [`CausticsSettings::view_fade_end_m`].
pub const VIEW_FADE_END_M: Def<f32> = look(
    def!(float "water.caustics.view_fade_end_m" = 100.0)
        .range(20.0, 400.0)
        .unit(Unit::Meters)
        .help("Caustics: view distance past which no caustics are drawn")
        .source(Source::Industry("Abyssal Garden shaders.js: caustics fade 35-100 m")),
);

/// `water.caustics.mip.plane_m`: [`CausticsSettings::mip_plane_m`].
pub const MIP_PLANE_M: Def<f32> = look(
    def!(float "water.caustics.mip.plane_m" = 5.0)
        .range(0.5, 30.0)
        .unit(Unit::Meters)
        .help("Caustics, one-plane mode: depth of the one plane the pattern is drawn on (deeper = sharper, wider-spread light, more fill)")
        .source(Source::Industry("Unity HDRP 17.7.0 WaterSurface.cs virtualPlaneDistance, default 5 (Graphics 09e812d2)")),
);

/// `water.caustics.mip.blend_m`: [`CausticsSettings::mip_blend_m`].
pub const MIP_BLEND_M: Def<f32> = look(
    def!(float "water.caustics.mip.blend_m" = 1.0)
        .range(0.05, 10.0)
        .unit(Unit::Meters)
        .help("Caustics, one-plane mode: depth over which a receiver goes from the blurriest mip and no pattern at the surface to the sharp plane")
        .source(Source::Industry("Unity HDRP 17.7.0 WaterSurface.cs causticsPlaneBlendDistance, default 1 (Graphics 09e812d2)")),
);

/// `water.caustics.sun_disc_deg`: [`CausticsSettings::sun_disc_deg`].
pub const SUN_DISC_DEG: Def<f32> = look(
    def!(float "water.caustics.sun_disc_deg" = 0.53)
        .range(0.0, 2.0)
        .unit(Unit::Degrees)
        .help("Caustics: how wide the sun is in the sky; its light spreads over a small disc on the bed, which softens the pattern more the deeper it is drawn (0.53 = the real sun and moon; 0 = a point, no softening)")
        .source(Source::Industry("GPU Gems 1 ch. 2 (Guardado 2004): the sun disc covers 0.53 degrees; look passed 2026-12-26 (WA-52), +0.014 ms")),
);

/// The caustics tunables of this crate (the host registers and binds them with the caustics pass,
/// U5b2; strength, planes, clamp, margin, the depth mode and the switch `water.caustics` live in
/// `sf_water_bevy`).
pub const TUNABLES: &[&dyn sf_tunables::AnyDef] =
    &[&DEPTH_MIN_M, &DEPTH_MAX_M, &FADE_IN_M, &FADE_START_M, &VIEW_FADE_START_M, &VIEW_FADE_END_M, &MIP_PLANE_M, &MIP_BLEND_M, &SUN_DISC_DEG];

/// The caustics settings this crate's maths reads (bound live from [`TUNABLES`] by the host).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CausticsSettings {
    /// Shallowest plane, m below the mean level ([`DEPTH_MIN_M`]).
    pub depth_min_m: f32,
    /// Deepest plane, m; the depth fade reaches 0 there ([`DEPTH_MAX_M`]).
    pub depth_max_m: f32,
    /// Fade-in depth below the surface, m ([`FADE_IN_M`]).
    pub fade_in_m: f32,
    /// Depth where the fade-out starts, m ([`FADE_START_M`]).
    pub fade_start_m: f32,
    /// View distance where the view fade starts, m ([`VIEW_FADE_START_M`]).
    pub view_fade_start_m: f32,
    /// View distance where the view fade reaches 0, m ([`VIEW_FADE_END_M`]).
    pub view_fade_end_m: f32,
    /// One-plane mode: the plane's depth, m ([`MIP_PLANE_M`]).
    pub mip_plane_m: f32,
    /// One-plane mode: the receiver's blend depth, m ([`MIP_BLEND_M`]).
    pub mip_blend_m: f32,
    /// The sun's angular diameter, degrees ([`SUN_DISC_DEG`]; 0 = a point).
    pub sun_disc_deg: f32,
}

impl Default for CausticsSettings {
    fn default() -> Self {
        Self {
            depth_min_m: DEPTH_MIN_M.default_value(),
            depth_max_m: DEPTH_MAX_M.default_value(),
            fade_in_m: FADE_IN_M.default_value(),
            fade_start_m: FADE_START_M.default_value(),
            view_fade_start_m: VIEW_FADE_START_M.default_value(),
            view_fade_end_m: VIEW_FADE_END_M.default_value(),
            mip_plane_m: MIP_PLANE_M.default_value(),
            mip_blend_m: MIP_BLEND_M.default_value(),
            sun_disc_deg: SUN_DISC_DEG.default_value(),
        }
    }
}

/// A refracted ray climbing or running flatter than this never reaches a plane: the landing
/// formula's `−t.y` is floored here (steep back-lit facets only).
pub const MIN_DESCENT: f32 = 1e-4; // tunables: const (maths: a division guard on t.y)

/// Rec. 709 luminance weights (linear RGB).
const LUMA: Vec3 = Vec3::new(0.2126, 0.7152, 0.0722); // tunables: const (maths: colour-space constants)

/// GLSL/WGSL `refract(i, n, eta)`: `i` the unit incident direction, `n` the unit normal facing
/// against it, `eta` the ratio of indices (`1/n_w` from air into water). `None` under total internal
/// reflection (never from air into water).
#[must_use]
pub fn refract(i: Vec3, n: Vec3, eta: f32) -> Option<Vec3> {
    let cos = n.dot(i);
    let k = 1.0 - eta * eta * (1.0 - cos * cos);
    (k >= 0.0).then(|| eta * i - (eta * cos + k.sqrt()) * n)
}

/// The surface normal as the water material builds it from a cascade's slopes `s`
/// (`water_material.wesl:360`): `normalize(−s.x / max(1 + s.z, 0.2), 1, −s.y / max(1 + s.w, 0.2))`,
/// `s.xy` = ∂η/∂x, ∂η/∂z and `s.zw` the choppy Jacobian terms ∂Dx/∂x, ∂Dz/∂z.
#[must_use]
pub fn normal_from_slopes(s: Vec4) -> Vec3 {
    // tunables: const (the material's own Jacobian floor, matched by its twin)
    Vec3::new(-s.x / (1.0 + s.z).max(0.2), 1.0, -s.y / (1.0 + s.w).max(0.2)).normalize()
}

/// The flat sea's refracted direction `t0 = refract(−ℓ, up, 1/n_w)` for `to_sun` = unit `ℓ`.
#[must_use]
pub fn flat_refracted(to_sun: Vec3) -> Vec3 {
    refract(-to_sun, Vec3::Y, 1.0 / WATER_IOR).unwrap_or(Vec3::NEG_Y)
}

/// The anchored landing of grid point `x0` (tile metres) with displacement `disp` (dx, η, dz) and
/// normal `normal` on the plane `z` metres below the mean level: `q = x0 + D.xz + t.xz·(z + η)/(−t.y)`,
/// stored as `u = q − t0.xz·z/(−t0.y)` (spec "Refraction").
#[must_use]
pub fn landing(x0: Vec2, disp: Vec3, normal: Vec3, to_sun: Vec3, z: f32) -> Vec2 {
    let eta = 1.0 / WATER_IOR;
    let t = refract(-to_sun, normal, eta).unwrap_or(Vec3::NEG_Y);
    let t0 = flat_refracted(to_sun);
    // The refracted offset minus the flat one first: exactly 0 on flat water, whatever x0.
    let run = Vec2::new(t.x, t.z) * ((z + disp.y) / (-t.y).max(MIN_DESCENT))
        - Vec2::new(t0.x, t0.z) * (z / (-t0.y).max(MIN_DESCENT));
    x0 + Vec2::new(disp.x, disp.z) + run
}

/// [`landing`] split into what does not depend on the plane, so a grid point is refracted once
/// for every plane (the raster's landing pass, `water.caustics.land_once`): `(offset, per_metre)`
/// with `landing(x0, .., z) = x0 + offset + z · per_metre`; `offset = D.xz + s·η`,
/// `per_metre = s − f`, where `s = t.xz/max(−t.y, MIN_DESCENT)` and `f` the same of `t0`.
#[must_use]
pub fn landing_parts(disp: Vec3, normal: Vec3, to_sun: Vec3) -> (Vec2, Vec2) {
    let eta = 1.0 / WATER_IOR;
    let t = refract(-to_sun, normal, eta).unwrap_or(Vec3::NEG_Y);
    let t0 = flat_refracted(to_sun);
    let s = Vec2::new(t.x, t.z) / (-t.y).max(MIN_DESCENT);
    let f = Vec2::new(t0.x, t0.z) / (-t0.y).max(MIN_DESCENT);
    (Vec2::new(disp.x, disp.z) + s * disp.y, s - f)
}

/// Widest sun disc the resolve sums, texels of radius: `ceil(r + 0.5) − 1` rings of taps.
pub const MAX_DISC_TEXELS: f32 = 8.0; // tunables: const (capacity: the resolve's tap count, 17² at most)

/// Radius on the plane `z` metres down of the disc a sun `disc_deg` wide lights through one surface point, metres:
/// half the angle, narrowed `n_w` times by the refraction (Snell's law for small angles), over the slant way down
/// `z / (−t0.y)`. `t0` = [`flat_refracted`]. A circle: exact across the sun's bearing, and along it for a high sun.
#[must_use]
pub fn sun_disc_radius(disc_deg: f32, z: f32, t0: Vec3) -> f32 {
    (0.5 * disc_deg.max(0.0)).to_radians() / WATER_IOR * z.max(0.0) / (-t0.y).max(MIN_DESCENT)
}

/// The share of the texel `offset` texels off that a disc of `radius` texels round a texel's centre covers, before
/// normalising: 1 inside, 0 outside, a one-texel ramp at the rim. A disc of half a texel or less leaves the texel as it is.
#[must_use]
pub fn disc_weight(offset: Vec2, radius: f32) -> f32 {
    (radius + 0.5 - offset.length()).clamp(0.0, 1.0)
}

/// The sun disc over one plane of an `n × n` tile (the resolve's sum in `water_caustics.wesl`): each texel the mean of
/// the texels its disc covers, wrapped at the tile.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap, clippy::cast_sign_loss, clippy::cast_precision_loss)]
pub fn soften(plane: &[f32], n: usize, radius: f32) -> Vec<f32> {
    let radius = radius.clamp(0.0, MAX_DISC_TEXELS);
    if radius <= 0.5 {
        return plane.to_vec();
    }
    let rings = (radius + 0.5).ceil() as i32 - 1;
    let wrap = |i: usize, o: i32| (i as i32 + o).rem_euclid(n as i32) as usize;
    let taps: Vec<(i32, i32, f32)> = (-rings..=rings)
        .flat_map(|b| (-rings..=rings).map(move |a| (a, b, disc_weight(Vec2::new(a as f32, b as f32), radius))))
        .filter(|t| t.2 > 0.0)
        .collect();
    let total: f32 = taps.iter().map(|t| t.2).sum();
    (0..n * n).map(|k| taps.iter().map(|&(a, b, w)| w * plane[wrap(k / n, b) * n + wrap(k % n, a)]).sum::<f32>() / total).collect()
}

/// One cascade tile as the raster reads it: `n × n` texels over `size` metres, displacement
/// (dx, η, dz) and slopes (∂η/∂x, ∂η/∂z, ∂Dx/∂x, ∂Dz/∂z) per texel, row-major (`j·n + i`).
#[derive(Clone, Debug, PartialEq)]
pub struct CausticsSurface {
    pub n: usize,
    pub size: f32,
    pub displacement: Vec<Vec3>,
    pub slopes: Vec<Vec4>,
}

impl CausticsSurface {
    /// A tile sampled from `f(x0) -> (displacement, slopes)` at every grid point `x0 = (i, j)·L/N`.
    #[allow(clippy::cast_precision_loss)]
    pub fn from_fn(n: usize, size: f32, f: impl Fn(Vec2) -> (Vec3, Vec4)) -> Self {
        let h = size / n as f32;
        let (displacement, slopes) =
            (0..n * n).map(|k| f(Vec2::new((k % n) as f32 * h, (k / n) as f32 * h))).unzip();
        Self { n, size, displacement, slopes }
    }

    /// The anchored landing of grid point `(i, j)` (either may equal `n`: the wrapped corner, same
    /// texel as 0, at `x0 = L`) on the plane at depth `z`.
    #[allow(clippy::cast_precision_loss)]
    fn land(&self, col: usize, row: usize, to_sun: Vec3, depth: f32) -> Vec2 {
        let texel = (row % self.n) * self.n + col % self.n;
        let spacing = self.size / self.n as f32;
        let x0 = Vec2::new(col as f32 * spacing, row as f32 * spacing);
        landing(x0, self.displacement[texel], normal_from_slopes(self.slopes[texel]), to_sun, depth)
    }

    /// The landed corners of every triangle (two per cell: `(i,j) (i+1,j) (i+1,j+1)` and
    /// `(i,j) (i+1,j+1) (i,j+1)`, both counter-clockwise in x-z at rest), tile metres.
    fn triangles(&self, to_sun: Vec3, z: f32) -> Vec<[Vec2; 3]> {
        let n = self.n;
        let mut out = Vec::with_capacity(2 * n * n);
        for j in 0..n {
            for i in 0..n {
                let c00 = self.land(i, j, to_sun, z);
                let c10 = self.land(i + 1, j, to_sun, z);
                let c11 = self.land(i + 1, j + 1, to_sun, z);
                let c01 = self.land(i, j + 1, to_sun, z);
                out.push([c00, c10, c11]);
                out.push([c00, c11, c01]);
            }
        }
        out
    }

    /// The signed landed area of every triangle on the plane at depth `z`, m² (positive: same
    /// orientation as at rest; ≤ 0: the plane lies past a focus).
    #[must_use]
    pub fn landed_areas(&self, to_sun: Vec3, z: f32) -> Vec<f32> {
        self.triangles(to_sun, z).iter().map(|t| signed_area(t[0], t[1], t[2])).collect()
    }
}

fn signed_area(a: Vec2, b: Vec2, c: Vec2) -> f32 {
    0.5 * (b - a).perp_dot(c - a)
}

/// The CPU twin of the raster + resolve (spec "Test"): for each plane depth, the `n × n` ratio
/// field (row-major), each landed triangle depositing `A0` of light into the texels by exact
/// polygon coverage (the integral of what the raster point-samples), folded modulo the tile. No
/// `max_ratio` clamp and no margin: the twin keeps every landing. A degenerate triangle (`A = 0`)
/// deposits nothing.
#[must_use]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
pub fn splat(surface: &CausticsSurface, to_sun: Vec3, depths: &[f32]) -> Vec<Vec<f32>> {
    let n = surface.n;
    let h = f64::from(surface.size) / n as f64;
    depths
        .iter()
        .map(|&z| {
            let mut field = vec![0.0_f64; n * n];
            for tri in surface.triangles(to_sun, z) {
                // Texel units (one texel = 1 × 1), double precision for the clip.
                let p = tri.map(|v| DVec2::new(f64::from(v.x) / h, f64::from(v.y) / h));
                let area = 0.5 * (p[1] - p[0]).perp_dot(p[2] - p[0]);
                if area == 0.0 {
                    continue;
                }
                let ratio = 0.5 / area.abs();
                let lo = p[0].min(p[1]).min(p[2]).floor();
                let hi = p[0].max(p[1]).max(p[2]).ceil();
                for ty in lo.y as i64..hi.y as i64 {
                    for tx in lo.x as i64..hi.x as i64 {
                        let cover = clipped_area(&p, tx as f64, ty as f64);
                        if cover > 0.0 {
                            let k = ty.rem_euclid(n as i64) as usize * n + tx.rem_euclid(n as i64) as usize;
                            field[k] += ratio * cover;
                        }
                    }
                }
            }
            field.into_iter().map(|v| v as f32).collect()
        })
        .collect()
}

/// The area of triangle `p` inside the unit square at `(x, y)` (Sutherland-Hodgman; either winding).
fn clipped_area(p: &[DVec2; 3], x: f64, y: f64) -> f64 {
    let mut poly: Vec<DVec2> = p.to_vec();
    // Each edge: keep points with `dot(axis, v) * sign >= bound * sign`.
    let edges = [(DVec2::X, x, 1.0), (DVec2::X, x + 1.0, -1.0), (DVec2::Y, y, 1.0), (DVec2::Y, y + 1.0, -1.0)];
    for (axis, bound, sign) in edges {
        if poly.is_empty() {
            return 0.0;
        }
        let inside = |v: DVec2| (axis.dot(v) - bound) * sign >= 0.0;
        let mut next = Vec::with_capacity(poly.len() + 2);
        for (k, &a) in poly.iter().enumerate() {
            let b = poly[(k + 1) % poly.len()];
            let (ia, ib) = (inside(a), inside(b));
            if ia {
                next.push(a);
            }
            if ia != ib {
                let da = axis.dot(a) - bound;
                let db = axis.dot(b) - bound;
                next.push(a + (b - a) * (da / (da - db)));
            }
        }
        poly = next;
    }
    if poly.len() < 3 {
        return 0.0;
    }
    let twice: f64 = (0..poly.len()).map(|k| poly[k].perp_dot(poly[(k + 1) % poly.len()])).sum();
    0.5 * twice.abs()
}

/// The `planes` plane depths, geometric from `depth_min` to `depth_max`
/// (`z_k = min·(max/min)^(k/(P−1))`, spec "Planes"). One plane: `[depth_min]`.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn plane_depths(planes: usize, depth_min: f32, depth_max: f32) -> Vec<f32> {
    if planes <= 1 {
        return vec![depth_min; planes];
    }
    let steps = (planes - 1) as f32;
    (0..planes).map(|k| depth_min * (depth_max / depth_min).powf(k as f32 / steps)).collect()
}

/// Which planes a receiver `d` metres deep reads and how (spec "Planes"): `lo` the plane above it
/// (`None` above the first plane: the value 1 at `d = 0`), `hi` the plane below it, `t` the blend
/// toward `hi`. Between two planes the blend is linear in `log d`; above the first, linear in `d`;
/// past the last, the last plane alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaneMix {
    pub lo: Option<usize>,
    pub hi: usize,
    pub t: f32,
}

impl PlaneMix {
    /// The mix for depth `d` over `depths` (ascending, non-empty, positive).
    #[must_use]
    pub fn at(d: f32, depths: &[f32]) -> Self {
        let last = depths.len() - 1;
        if d <= depths[0] {
            return Self { lo: None, hi: 0, t: (d / depths[0]).clamp(0.0, 1.0) };
        }
        if d >= depths[last] {
            return Self { lo: Some(last), hi: last, t: 1.0 };
        }
        let hi = depths.iter().position(|&z| z >= d).unwrap_or(last);
        let (a, b) = (depths[hi - 1], depths[hi]);
        Self { lo: Some(hi - 1), hi, t: (d / a).ln() / (b / a).ln() }
    }

    /// The blended ratio from per-plane `values` (1 stands in for the surface).
    #[must_use]
    pub fn apply(self, values: &[f32]) -> f32 {
        let a = self.lo.map_or(1.0, |k| values[k]);
        a + (values[self.hi] - a) * self.t
    }
}

/// The one-plane mode's coarsest mip a receiver reads on a `grid`² plane (spec "Depth modes"):
/// `log2(grid) − 6`, at least 0 (256² → 2, 128² → 1), HDRP's mapping (2, 3, 4 for 256, 512, 1024:
/// the blurriest mip keeps 64² texels over the tile).
#[must_use]
pub fn mip_max_lod(grid: u32) -> u32 {
    // tunables: const (HDRP's resolution-to-LOD mapping, read in HDRenderPipeline.WaterSystem.Utilities.cs)
    grid.max(1).ilog2().saturating_sub(6)
}

/// How a receiver `d` metres deep reads the one-plane mode (spec "Depth modes", HDRP's
/// `EvaluateSimulationCaustics`): `weight = saturate(d / blend_m)` and the mip `lod = (1 − weight)
/// · max_lod`, so a shallow receiver reads a blurred mip and little of the pattern, one deeper than
/// `blend_m` the sharp plane in full.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MipBlend {
    pub weight: f32,
    pub lod: f32,
}

impl MipBlend {
    /// The blend at depth `d` for a blend depth `blend_m` (> 0) and the plane's `max_lod`.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn at(d: f32, blend_m: f32, max_lod: u32) -> Self {
        let weight = (d / blend_m.max(f32::MIN_POSITIVE)).clamp(0.0, 1.0);
        Self { weight, lod: (1.0 - weight) * max_lod as f32 }
    }

    /// The receiver's ratio from the plane's `value` read at [`Self::lod`]: `1 + weight · (value − 1)`
    /// (HDRP scales the pattern by the weight; ours is a ratio around 1).
    #[must_use]
    pub fn apply(self, value: f32) -> f32 {
        1.0 + self.weight * (value - 1.0)
    }
}

/// The receiver lookup (`caustics_at` in `water_common.wesl`, spec "Lookup"): the uv in the
/// caustics array of render-space `xz` at depth `d`, `fract((xz + phase − t0.xz·d/(−t0.y)
/// − d·(1 − 1/n_w)·grad_long) / size)`. `phase` the finest cascade's origin phase
/// ([`crate::twin::origin_phase`]), `size` its tile, `t0` [`flat_refracted`], `grad_long` the sum
/// of the other drawn cascades' slopes (∂η/∂x, ∂η/∂z) at `xz`.
#[must_use]
pub fn lookup_uv(xz: Vec2, d: f32, phase: Vec2, size: f32, t0: Vec3, grad_long: Vec2) -> Vec2 {
    let sun_offset = Vec2::new(t0.x, t0.z) * (d / (-t0.y).max(MIN_DESCENT));
    let swell = grad_long * (d * (1.0 - 1.0 / WATER_IOR));
    let uv = (xz + phase - sun_offset - swell) / size;
    uv - uv.floor()
}

/// `smoothstep` as WGSL defines it, with a hard step when the edges meet.
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    if e1 <= e0 {
        return if x < e0 { 0.0 } else { 1.0 };
    }
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The depth fade (spec "Apply"): `smoothstep(0, fade_in, d)·(1 − smoothstep(fade_start, depth_max, d))`.
#[must_use]
pub fn fade(d: f32, s: &CausticsSettings) -> f32 {
    smoothstep(0.0, s.fade_in_m, d) * (1.0 - smoothstep(s.fade_start_m, s.depth_max_m, d))
}

/// The view-distance fade (spec "Apply"): `1 − smoothstep(view_fade_start, view_fade_end, distance)`.
#[must_use]
pub fn view_fade(distance: f32, s: &CausticsSettings) -> f32 {
    1.0 - smoothstep(s.view_fade_start_m, s.view_fade_end_m, distance)
}

/// The direct share of the light (spec "Apply", `s_dir`): `|S| / (|S| + |A|)` by luminance, `sun`
/// the summed [`sun_term`]s and `ambient` the view's ambient + sky fill (the underwater post's
/// inputs). No light at all: 0.
#[must_use]
pub fn sun_share(sun: Vec3, ambient: Vec3) -> f32 {
    let s = sun.dot(LUMA).max(0.0);
    let a = ambient.dot(LUMA).max(0.0);
    if s + a > 0.0 { s / (s + a) } else { 0.0 }
}

/// The key light (spec "Apply", `V_csm`): the index of the directional light, given as
/// `(illuminance × colour, unit direction toward it)`, whose [`sun_term`] has the largest luminance
/// (by day the sun, at night the moon). `None` when none is above the horizon.
#[must_use]
pub fn key_light(lights: &[(Vec3, Vec3)]) -> Option<usize> {
    lights
        .iter()
        .enumerate()
        .map(|(k, &(e, l))| (k, sun_term(e, l).dot(LUMA)))
        .filter(|&(_, y)| y > 0.0)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(k, _)| k)
}
