//! The water level map's layout (`water-seams.md` "1. The map", M1): `levels` camera-centred
//! toroidal levels of `texels`² texels, the finest `finest` metres per texel, each level double
//! the one before so coarse levels nest finer ones. Each level is snapped to its own texel grid
//! around the eye. This module is the CPU layout only: snapped origins, world <-> texel maths,
//! toroidal addressing, the strips to rewrite after a move and the level for a pixel footprint.
//! The GPU textures and the compose pass are `sf_water_bevy` (M2).

use glam::DVec2;
use sf_tunables::{AnyDef, Def, Group, Lifetime, Scope, Source, Tunables, Unit, def};

/// `water.level_map.levels`: the number of nested levels of the water level map.
pub const LEVELS: Def<u32> = def!(count "water.level_map.levels" = 10)
    .range(4, 14)
    .unit(Unit::Count)
    .help("Water level map: nested levels, each double the last (the coarsest is finest × 2^(levels-1) × texels wide)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// `water.level_map.texels`: texels along a side of each level (the Low preset uses 256).
pub const TEXELS: Def<u32> = def!(count "water.level_map.texels" = 512)
    .range(128, 1024)
    .unit(Unit::Texels)
    .help("Water level map: texels along a side of each level (Low 256); more = a finer map at four times the memory per doubling")
    .source(Source::Reference("water.md \"Water bodies at any height\" (512 squared)"))
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// `water.level_map.finest_m`: metres per texel of the finest level (level 0).
pub const FINEST_M: Def<f32> = def!(float "water.level_map.finest_m" = 0.05)
    .range(0.02, 0.5)
    .unit(Unit::Meters)
    .help("Water level map: metres per texel of the finest level; each coarser level doubles it")
    .source(Source::Reference("Swash 339d120 src/app/contracts.ts:7 DOMAIN 72 m / 1536 cells (High)"))
    .scope(Scope::Dev)
    .lifetime(Lifetime::Live)
    .group(Group::Water);

/// The water level map's tunables (`water.level_map.*`); the host registers and binds them when
/// the map is built (M2).
pub const TUNABLES: &[&dyn AnyDef] = &[&LEVELS, &TEXELS, &FINEST_M];

/// Bytes per texel of the map: channel A `Rgba32Float` (level, ground, weight, mesh share) is 16
/// and channel B `Rgba16Float` (flow x, flow z, foam, sea share) is 8.
// tunables: const (format: texel channel sizes, water-seams.md "1. The map")
pub const TEXEL_BYTES: usize = 16 + 8;

/// The water level map's layout (`water-seams.md` "1. The map"): `levels` nested toroidal grids
/// of `texels`² texels, the finest `finest` metres per texel, each level double the one before.
/// Level 0 is the finest; level `l` has texels of `finest × 2^l` metres and covers
/// `texels × finest × 2^l` metres along a side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LevelMapLayout {
    /// Number of levels (>= 1).
    pub levels: u32,
    /// Texels along a side of every level (>= 2; even so the eye's texel is the centre one).
    pub texels: u32,
    /// Metres per texel of level 0 (> 0).
    pub finest: f64,
}

impl Default for LevelMapLayout {
    /// The `water.level_map.*` defaults: 10 levels, 512² texels, 0.05 m finest (Low uses 256²).
    fn default() -> Self {
        Self {
            levels: LEVELS.default_value(),
            texels: TEXELS.default_value(),
            finest: f64::from(FINEST_M.default_value()),
        }
    }
}

#[allow(clippy::cast_possible_truncation)] // texel coordinates of a world position (far under 2^53)
fn floor_i64(v: f64) -> i64 {
    v.floor() as i64
}

#[allow(clippy::cast_precision_loss)] // world texel counts at this map's scale (far under 2^53)
fn corner_f64(corner: [i64; 2]) -> DVec2 {
    DVec2::new(corner[0] as f64, corner[1] as f64)
}

impl LevelMapLayout {
    /// The layout from the `water.level_map.*` tunables, registering them first if the store does
    /// not know them yet.
    pub fn from_tunables(store: &mut Tunables) -> Result<Self, sf_tunables::RegisterError> {
        for d in TUNABLES {
            if store.id(d.name()).is_none() {
                store.register_any(*d)?;
            }
        }
        let levels = store.read(store.id_of(&LEVELS)?);
        let texels = store.read(store.id_of(&TEXELS)?);
        let finest = f64::from(store.read(store.id_of(&FINEST_M)?));
        Ok(Self { levels, texels, finest })
    }

    /// Metres per texel of `level` (`finest × 2^level`).
    #[must_use]
    pub fn texel_size(&self, level: u32) -> f64 {
        self.finest * 2f64.powi(i32::try_from(level).unwrap_or(i32::MAX))
    }

    /// Metres along a side of `level`'s square (`texels × texel_size(level)`).
    #[must_use]
    pub fn side(&self, level: u32) -> f64 {
        self.texel_size(level) * f64::from(self.texels)
    }

    /// Bytes of both channels over every level (`levels × texels² × 24`: 63 MB at 512² × 10).
    #[must_use]
    pub fn bytes(&self) -> usize {
        let n = (self.levels as usize) * (self.texels as usize) * (self.texels as usize);
        n * TEXEL_BYTES
    }

    /// World texel coordinates of the local (0, 0) texel at `level` for an eye at `eye` (world
    /// XZ): the level is snapped to its own texel grid, with the texel holding the eye placed at
    /// the window's centre texel (`texels / 2`, `texels / 2`).
    #[must_use]
    pub fn origin(&self, level: u32, eye: DVec2) -> [i64; 2] {
        let t = self.texel_size(level);
        let half = i64::from(self.texels / 2);
        [floor_i64(eye.x / t) - half, floor_i64(eye.y / t) - half]
    }

    /// World XZ of the low corner of local texel (0, 0) at `level`.
    #[must_use]
    pub fn low_corner(&self, level: u32, eye: DVec2) -> DVec2 {
        corner_f64(self.origin(level, eye)) * self.texel_size(level)
    }

    /// Continuous local texel coordinates at `level` of world XZ `p` for an eye at `eye`: local
    /// texel (0, 0) covers `[0, 1)²`, texel centres are at +0.5, and the window covers
    /// `[0, texels]²`. Points outside the window fall outside that range.
    #[must_use]
    pub fn world_to_texel(&self, level: u32, eye: DVec2, p: DVec2) -> DVec2 {
        let t = self.texel_size(level);
        let origin = corner_f64(self.origin(level, eye));
        DVec2::new(p.x / t - origin.x, p.y / t - origin.y)
    }

    /// World XZ of continuous local texel coordinates `local` at `level` (the inverse of
    /// [`Self::world_to_texel`]).
    #[must_use]
    pub fn texel_to_world(&self, level: u32, eye: DVec2, local: DVec2) -> DVec2 {
        (corner_f64(self.origin(level, eye)) + local) * self.texel_size(level)
    }

    /// The local texel cell of `level` holding world XZ `p` (unwrapped; pass through
    /// [`Self::address`] for a texture address).
    #[must_use]
    pub fn texel_at(&self, level: u32, eye: DVec2, p: DVec2) -> [i64; 2] {
        let local = self.world_to_texel(level, eye, p);
        [floor_i64(local.x), floor_i64(local.y)]
    }

    /// World XZ of the centre of local texel `cell` at `level` (unwrapped).
    #[must_use]
    pub fn texel_centre(&self, level: u32, eye: DVec2, cell: [i64; 2]) -> DVec2 {
        self.texel_to_world(level, eye, corner_f64(cell) + DVec2::splat(0.5))
    }

    /// Texel coordinates wrapped onto a level's texture: each into `0..texels`.
    #[must_use]
    pub fn toroidal(&self, local: [i64; 2]) -> [u32; 2] {
        let n = i64::from(self.texels);
        let wrap = |v: i64| u32::try_from(v.rem_euclid(n)).unwrap_or(0);
        [wrap(local[0]), wrap(local[1])]
    }

    /// Linear index of toroidal texel `cell` in a level's `texels × texels` texture (`z × texels + x`).
    #[must_use]
    pub fn texel_index(&self, cell: [u32; 2]) -> usize {
        (cell[1] as usize) * (self.texels as usize) + (cell[0] as usize)
    }

    /// The texture address of local texel `local` at `level` for an eye at `eye`: its world texel coordinates wrapped
    /// into `0..texels`. A world texel keeps its address while it stays in the window, so a move of the eye rewrites
    /// only the texels that enter ([`Self::dirty_strips`]) and nothing is copied.
    #[must_use]
    pub fn address(&self, level: u32, eye: DVec2, local: [i64; 2]) -> [u32; 2] {
        let origin = self.origin(level, eye);
        self.toroidal([origin[0] + local[0], origin[1] + local[1]])
    }

    /// Texels `level`'s snapped origin moved between two eyes (`new_origin - old_origin`):
    /// what [`Self::dirty_strips`] is built from.
    #[must_use]
    pub fn shift(&self, level: u32, old_eye: DVec2, new_eye: DVec2) -> [i64; 2] {
        let old = self.origin(level, old_eye);
        let new = self.origin(level, new_eye);
        [new[0] - old[0], new[1] - old[1]]
    }

    /// The strips to fill on every level after the eye moves from `old_eye` to `new_eye`, in
    /// level order (finest first) and X before Z. A level that did not move contributes nothing;
    /// one that moved by `d` texels on an axis has `|d|` new texels entering at that side of the
    /// window; one that moved by its whole side or more is refreshed whole (one X strip of
    /// `texels`, `count == texels`).
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0 < |d| < texels (<= 1024) after the full test
    pub fn dirty_strips(&self, old_eye: DVec2, new_eye: DVec2) -> Vec<Strip> {
        let mut out = Vec::new();
        let n = i64::from(self.texels);
        for level in 0..self.levels {
            let d = self.shift(level, old_eye, new_eye);
            if d == [0, 0] {
                continue;
            }
            if d[0].abs() >= n || d[1].abs() >= n {
                out.push(Strip { level, axis: Axis::X, start: 0, count: self.texels });
                continue;
            }
            if d[0] > 0 {
                let count = d[0] as u32;
                out.push(Strip { level, axis: Axis::X, start: self.texels - count, count });
            } else if d[0] < 0 {
                out.push(Strip { level, axis: Axis::X, start: 0, count: (-d[0]) as u32 });
            }
            if d[1] > 0 {
                let count = d[1] as u32;
                out.push(Strip { level, axis: Axis::Z, start: self.texels - count, count });
            } else if d[1] < 0 {
                out.push(Strip { level, axis: Axis::Z, start: 0, count: (-d[1]) as u32 });
            }
        }
        out
    }

    /// The strips to recompose once because an input stopped covering them (S4): `old` are the texel rectangles
    /// `(level, [x0, z0, x1, z1])` (local texels, exclusive end) an input wrote at `old_eye`, `new` the ones it writes
    /// at `new_eye` (empty when it stopped). Each old rectangle, carried by the level's move, that no new rectangle of
    /// its level contains gets one strip across its narrower side (the sea default rewrites it, then the inputs that
    /// still cover it write again). A level that moved by its whole side is refreshed by [`Self::dirty_strips`].
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to 0..=texels
    pub fn uncovered_strips(&self, old_eye: DVec2, new_eye: DVec2, old: &[(u32, [u32; 4])], new: &[(u32, [u32; 4])]) -> Vec<Strip> {
        let side = i64::from(self.texels);
        let mut out = Vec::new();
        for &(level, r) in old {
            if level >= self.levels {
                continue;
            }
            let moved = self.shift(level, old_eye, new_eye);
            if moved[0].abs() >= side || moved[1].abs() >= side {
                continue;
            }
            let clamp = |v: i64| v.clamp(0, side) as u32;
            let m = [
                clamp(i64::from(r[0]) - moved[0]),
                clamp(i64::from(r[1]) - moved[1]),
                clamp(i64::from(r[2]) - moved[0]),
                clamp(i64::from(r[3]) - moved[1]),
            ];
            if m[2] <= m[0] || m[3] <= m[1] {
                continue;
            }
            if new.iter().any(|&(l, c)| l == level && c[0] <= m[0] && c[1] <= m[1] && c[2] >= m[2] && c[3] >= m[3]) {
                continue;
            }
            let (w, h) = (m[2] - m[0], m[3] - m[1]);
            out.push(if w <= h { Strip { level, axis: Axis::X, start: m[0], count: w } } else { Strip { level, axis: Axis::Z, start: m[1], count: h } });
        }
        out
    }

    /// The level whose texel size best matches a pixel footprint of `footprint_m` metres: the
    /// level whose texel (`finest × 2^level`) is nearest in ratio, clamped to the layout's levels.
    /// A footprint at or below the finest texel (or non-finite negative) picks level 0; a huge
    /// one picks the coarsest level.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to 0..levels-1
    pub fn level_for_footprint(&self, footprint_m: f64) -> u32 {
        let last = self.levels.saturating_sub(1);
        if !footprint_m.is_finite() {
            return if footprint_m > 0.0 { last } else { 0 };
        }
        if footprint_m <= 0.0 {
            return 0;
        }
        let l = (footprint_m / self.finest).log2().round().clamp(0.0, f64::from(last));
        l as u32
    }
}

/// Which way a dirty strip runs: X = a column strip (all z, `x in start..start+count`), Z = a row
/// strip (all x, `z in start..start+count`), in the new window's local texel coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Axis {
    /// A column strip: local `x in start..start+count`, every z.
    X,
    /// A row strip: local `z in start..start+count`, every x.
    Z,
}

/// One strip of a level's map to fill after a move ([`LevelMapLayout::dirty_strips`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Strip {
    /// The level (0 = finest).
    pub level: u32,
    /// The direction the strip runs across.
    pub axis: Axis,
    /// First local texel index along `axis` in the new window, `0..texels`.
    pub start: u32,
    /// Texels across, `>= 1`; equal to the layout's `texels` means the level is refreshed whole.
    pub count: u32,
}

impl Strip {
    /// Whether this strip covers the whole level (`count >= texels`).
    #[must_use]
    pub fn covers_whole(&self, texels: u32) -> bool {
        self.count >= texels
    }
}

/// One sample of the water level map: the CPU twin of `water_common.wesl` `map_sample` (M4,
/// `water-seams.md` "2. The draw"). Level and ground are world heights (the stored values plus
/// the map's sea level), `weight` 0 = the sea's analytic function answers and 1 = the map's water,
/// and the flow, foam and sea share `S` come from channel B.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapSample {
    /// Water surface height, world metres.
    pub level: f32,
    /// Ground height, world metres.
    pub ground: f32,
    /// Map weight: 0 = the sea's function, 1 = the map's water.
    pub weight: f32,
    /// Surface flow XZ, m/s.
    pub flow: [f32; 2],
    /// Foam amount.
    pub foam: f32,
    /// Sea share `S`: 1 = open sea water, 0 = held water.
    pub sea_share: f32,
}

/// The drawn height around the map: the sea's analytic height where the weight is 0, the map's
/// water where it is 1 (the vertical part of `water_common.wesl` `surface_at`'s mix).
#[must_use]
pub fn surface_height(ocean_height: f32, map_level: f32, weight: f32) -> f32 {
    ocean_height * (1.0 - weight) + map_level * weight
}

/// Depth under which mapped water is a thin film on its ground, m: the surface rides [`FILM_LIFT`] above the ground
/// there (Swash `render/materials/water.wgsl:130`, `s.y < 0.02`).
pub const FILM_THIN: f32 = 0.02; // tunables: const (Swash verbatim, render/materials/water.wgsl:130)
/// Height of a thin film's surface above its ground, m (Swash `water.wgsl:130`, `bed + 0.0008`).
pub const FILM_LIFT: f32 = 0.0008; // tunables: const (Swash verbatim, render/materials/water.wgsl:130)
/// Depths over which the water's cover of its ground fades in, m (Swash `water.wgsl:167`).
pub const FILM_COVER: [f32; 2] = [0.0012, 0.0045]; // tunables: const (Swash verbatim, render/materials/water.wgsl:167)
/// Cover (and foam) under which a pixel draws nothing, the ground shows (Swash `water.wgsl:171`).
pub const FILM_MIN: f32 = 0.004; // tunables: const (Swash verbatim, render/materials/water.wgsl:171)

/// The drawn level of mapped water over `ground` (render-space Y both): a thin film rides [`FILM_LIFT`] above its ground,
/// deeper water is its level (Swash `water.wgsl:130`; the CPU twin of `water_thin_film.wesl` `film_level`).
#[must_use]
pub fn film_level(level: f32, ground: f32) -> f32 {
    if level - ground < FILM_THIN { level.max(ground + FILM_LIFT) } else { level }
}

/// How much of its ground mapped water `depth` m deep covers, 0-1 (Swash `water.wgsl:167`; the CPU twin of
/// `water_thin_film.wesl` `film_cover`): 0 on dry ground, 1 from 4.5 mm.
#[must_use]
pub fn film_cover(depth: f32) -> f32 {
    let t = ((depth - FILM_COVER[0]) / (FILM_COVER[1] - FILM_COVER[0])).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Whether a pixel of mapped water with `cover` and `foam` draws at all (Swash `water.wgsl:171`).
#[must_use]
pub fn film_shows(cover: f32, foam: f32) -> bool {
    cover >= FILM_MIN || foam >= FILM_MIN
}

/// Uniform cubic B-spline weights of the four taps around fraction `f` (Swash `render/common.wgsl:26-29`
/// `sample_smooth`; the twin of `water_common.wesl` `bspline_weights`).
#[must_use]
pub fn bspline_weights(f: f64) -> [f64; 4] {
    let (f2, f3) = (f * f, f * f * f);
    let w0 = (1.0 - f) * (1.0 - f) * (1.0 - f) / 6.0;
    let w1 = (4.0 - 6.0 * f2 + 3.0 * f3) / 6.0;
    let w3 = f3 / 6.0;
    [w0, w1, 1.0 - w0 - w1 - w3, w3]
}

/// The map's channels on the CPU, for the twin of the clipmap's map draw (M4): per level, `texels²`
/// texels row-major (`z * texels + x`) of channel A `(level, ground, weight, mesh share)` and
/// channel B `(flow x, flow z, foam, sea share)`, relative to `sea_level`. Bilinear sampling wraps
/// toroidally and blends the two levels around a footprint exactly as `water_common.wesl`
/// `map_sample` does (`textureLoad` taps, smoothstep LOD blend).
#[derive(Clone, Debug)]
pub struct MapGrid {
    pub layout: LevelMapLayout,
    pub a: Vec<Vec<[f32; 4]>>,
    pub b: Vec<Vec<[f32; 4]>>,
    /// World height the stored levels and grounds are relative to.
    pub sea_level: f32,
}

impl MapGrid {
    /// New channels of `layout` holding the sea default: weight 0, level 0, ground 0, sea share 1.
    #[must_use]
    pub fn new(layout: LevelMapLayout, sea_level: f32) -> Self {
        let n = (layout.texels as usize) * (layout.texels as usize);
        let a = vec![vec![[0.0, 0.0, 0.0, -1.0]; n]; layout.levels as usize];
        let b = vec![vec![[0.0, 0.0, 0.0, 1.0]; n]; layout.levels as usize];
        Self { layout, a, b, sea_level }
    }

    /// Writes one texel of `level` (toroidal cell).
    pub fn write(&mut self, level: u32, cell: [u32; 2], a: [f32; 4], b: [f32; 4]) {
        let i = self.layout.texel_index(cell);
        self.a[level as usize][i] = a;
        self.b[level as usize][i] = b;
    }

    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::many_single_char_names)]
    fn texel(&self, level: u32, eye: DVec2, p: DVec2) -> ([f32; 4], [f32; 4]) {
        let local = self.layout.world_to_texel(level, eye, p) - DVec2::splat(0.5);
        let i = [floor_i64(local.x), floor_i64(local.y)];
        #[allow(clippy::cast_possible_truncation)]
        let f = [local.x - i[0] as f64, local.y - i[1] as f64];
        let at = |dx: i64, dz: i64| {
            let c = self.layout.toroidal([i[0] + dx, i[1] + dz]);
            let idx = self.layout.texel_index(c);
            (self.a[level as usize][idx], self.b[level as usize][idx])
        };
        let lerp = |a: [f32; 4], b: [f32; 4], w: f64| {
            let w = w as f32;
            std::array::from_fn(|k| a[k] * (1.0 - w) + b[k] * w)
        };
        let (a00, b00) = at(0, 0);
        let (a10, b10) = at(1, 0);
        let (a01, b01) = at(0, 1);
        let (a11, b11) = at(1, 1);
        let mix = |c00: [f32; 4], c10: [f32; 4], c01: [f32; 4], c11: [f32; 4]| {
            lerp(lerp(c00, c10, f[0]), lerp(c01, c11, f[0]), f[1])
        };
        (mix(a00, a10, a01, a11), mix(b00, b10, b01, b11))
    }

    /// The mapped water's depth over its ground at world XZ `p`: a cubic B-spline (16 taps) over the finest level whose
    /// window holds `p` with two texels to spare, `None` where none does. The twin of `water_common.wesl`
    /// `map_depth_smooth`, which the thin film's cover reads: Swash reads its depth per pixel through `sample_smooth`
    /// (`render/materials/water.wgsl:9,167`), so the wet edge is a smooth curve, not the bilinear map's polyline.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap, clippy::many_single_char_names)]
    pub fn depth_smooth(&self, eye: DVec2, p: DVec2) -> Option<f32> {
        let n = f64::from(self.layout.texels);
        (0..self.layout.levels).find_map(|level| {
            let q = self.layout.world_to_texel(level, eye, p) - DVec2::splat(0.5);
            if !(q.x >= 2.0 && q.y >= 2.0 && q.x <= n - 3.0 && q.y <= n - 3.0) {
                return None;
            }
            let i = [floor_i64(q.x), floor_i64(q.y)];
            #[allow(clippy::cast_precision_loss)]
            let (wx, wz) = (bspline_weights(q.x - i[0] as f64), bspline_weights(q.y - i[1] as f64));
            let mut depth = 0.0_f64;
            for (dz, wz) in wz.iter().enumerate() {
                for (dx, wx) in wx.iter().enumerate() {
                    let c = self.layout.toroidal([i[0] + dx as i64 - 1, i[1] + dz as i64 - 1]);
                    let a = self.a[level as usize][self.layout.texel_index(c)];
                    depth += wz * wx * f64::from(a[0] - a[1]);
                }
            }
            Some(depth as f32)
        })
    }

    /// Samples the map at world XZ `p` for an eye at `eye` with vertex `footprint` metres, blended
    /// across the two levels around the footprint, never finer than the first level holding `p` and
    /// weight 0 past the coarsest (as `water_common.wesl` `map_sample`).
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss, clippy::cast_sign_loss, clippy::many_single_char_names)]
    pub fn sample(&self, eye: DVec2, p: DVec2, footprint: f32) -> MapSample {
        let last = self.layout.levels.saturating_sub(1);
        // M2: never finer than the first level whose window holds `p` with a texel to spare (no toroidal tap from the
        // far side); past the coarsest, the sea default.
        let n = f64::from(self.layout.texels);
        let holds = |level: u32| {
            let q = self.layout.world_to_texel(level, eye, p) - DVec2::splat(0.5);
            q.x >= 1.0 && q.y >= 1.0 && q.x <= n - 2.0 && q.y <= n - 2.0
        };
        let Some(first) = (0..self.layout.levels).find(|&l| holds(l)) else {
            return MapSample { level: self.sea_level, ground: self.sea_level, weight: 0.0, flow: [0.0, 0.0], foam: 0.0, sea_share: 1.0 };
        };
        let ratio = (f64::from(footprint) / self.layout.finest).max(1e-6);
        let lod = ratio.log2().clamp(f64::from(first), f64::from(last));
        let lo = lod.floor() as u32;
        let hi = (lo + 1).min(last);
        let t = (lod - f64::from(lo)) as f32;
        let w = t * t * (3.0 - 2.0 * t);
        let (a0, b0) = self.texel(lo, eye, p);
        let (a1, b1) = if hi == lo { (a0, b0) } else { self.texel(hi, eye, p) };
        let a: [f32; 4] = std::array::from_fn(|k| a0[k] * (1.0 - w) + a1[k] * w);
        let b: [f32; 4] = std::array::from_fn(|k| b0[k] * (1.0 - w) + b1[k] * w);
        MapSample {
            level: self.sea_level + a[0],
            ground: self.sea_level + a[1],
            weight: a[2].clamp(0.0, 1.0),
            flow: [b[0], b[1]],
            foam: b[2],
            sea_share: b[3],
        }
    }
}
