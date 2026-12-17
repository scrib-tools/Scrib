//! Cloud forms (trial, `weather/cloud-forms.md`): the large shape of a cloud as a seeded cluster of ellipsoids, baked to a
//! small depth volume and placed over the sky, in place of "coverage x height profile" in the v2 density.
//!
//! The recipe idea, the surface billows and the smooth union are ported from cloud-lab (github.com/lovisdotio/cloud-lab, MIT
//! (c) 2026 Lovis Odin, commit ca81df11, `engine/forms.mjs` `scaffold` and `cumulus`' `head`), generalized to data: its
//! kilometres are our unit box, its functions per cloud are [`FormGroup`]s. Its renderer is not ported.
//!
//! CPU twin of `form_envelope`, `form_set`, `form_strength` and `form_base` in `sf_atmos_bevy/src/shaders/cloud_density.wesl`:
//! change both together.

use glam::{Vec2, Vec3};
use rayon::prelude::*;

use crate::density::remap;
use crate::noise2::hash33;

/// Texels of one form's volume (x, height, z).
// tunables: const (texture format: the atlas layout the shader divides by)
pub const FORM_SIZE: [usize; 3] = [96, 64, 96];
/// Variants baked of every recipe.
// tunables: const (atlas layout: slots per recipe)
pub const FORM_SEEDS: u32 = 4;
/// Most forms an atlas holds: the slots stack along z and a 3-D texture's side is at most 2048.
// tunables: const (GPU limit 2048 / 96)
pub const MAX_FORM_SLOTS: u32 = 21;
/// Staggered placement grids, half a cell apart.
// tunables: const (the two offset grids of the placement: a layout the shader unrolls)
pub const FORM_LAYERS: u32 = 2;
/// How much of the rank axis a cell takes to grow from nothing to its full form.
// tunables: const (shape of the growth ramp, twin of the shader's)
pub const GROWTH: f32 = 0.25;
/// The smallest scale of a placed form; the rest of its cell is where it may sit off centre.
// tunables: const (placement variety, twin of the shader's)
pub const MIN_SCALE: f32 = 0.75;

/// How a group's puffs spread around its centre.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FormSpread {
    /// Anywhere in the box of half-sizes `spread`.
    #[default]
    Box,
    /// In the upright elliptic cylinder of those half-sizes.
    Disc,
    /// On that cylinder's wall.
    Ring,
}

/// A group of puffs. Lengths: x and z in form radii, y in deck heights.
#[derive(Clone, Debug, PartialEq)]
pub struct FormGroup {
    pub count: u32,
    /// Centre of the group (y 0 the cloud base, 1 the top).
    pub at: Vec3,
    /// Half-sizes the puffs spread over.
    pub spread: Vec3,
    pub within: FormSpread,
    /// Radii of the smallest and the largest puff (one draw sizes all three axes).
    pub radius: [Vec3; 2],
    /// How much smaller puffs get toward the edge of the spread, 0..1.
    pub taper: f32,
    /// The puffs stand on the base (their centre is their own height up) instead of at `at.y`.
    pub grounded: bool,
    /// Width of the smooth union, form radii.
    pub blend: f32,
    /// Billows on each puff's surface, and their smallest and largest size as a share of its width.
    pub billows: u32,
    pub billow_size: [f32; 2],
}

/// One kind of cloud body: its groups, the deck height over the form radius it is meant for, and the depth under its
/// surface where the cloud is full (form radii).
#[derive(Clone, Debug, PartialEq)]
pub struct FormRecipe {
    pub aspect: f32,
    pub edge: f32,
    pub groups: Vec<FormGroup>,
}

/// A genus's forms: where they start in the atlas and how many slots they take; `count` 0 is none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FormSet {
    pub first: u32,
    pub count: u32,
}

impl FormSet {
    /// The set as the one float of the genus table the shader reads (`first * 64 + count`, exact).
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn packed(self) -> f32 {
        (self.first * 64 + self.count) as f32
    }
}

/// An ellipsoid in the metric space of the bake (form radii on every axis).
#[derive(Clone, Copy, Debug)]
struct Puff {
    at: Vec3,
    radius: Vec3,
    blend: f32,
}

/// cloud-lab's seeded generator (mulberry32), 0..1.
struct Draw(u32);

impl Draw {
    #[allow(clippy::cast_precision_loss)]
    fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x6D2B_79F5);
        let n = self.0;
        let mut v = (n ^ (n >> 15)).wrapping_mul(1 | n);
        v ^= v.wrapping_add((v ^ (v >> 7)).wrapping_mul(0x3D | v));
        ((v ^ (v >> 14)) >> 8) as f32 / 16_777_216.0
    }

    fn signed(&mut self) -> f32 {
        2.0 * self.unit() - 1.0
    }

    fn between(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
}

fn puffs(recipe: &FormRecipe, seed: u32) -> Vec<Puff> {
    let mut draw = Draw(seed);
    // Into the metric space: heights in form radii too, so a distance means the same on every axis.
    let metric = Vec3::new(1.0, recipe.aspect.max(0.01), 1.0);
    let mut out = Vec::new();
    for g in &recipe.groups {
        let blend = g.blend.max(1e-3);
        for _ in 0..g.count {
            // `far`: 0 at the group's axis .. 1 at the edge of its spread.
            let (off, far) = match g.within {
                FormSpread::Box => {
                    let o = Vec3::new(draw.signed(), draw.signed(), draw.signed());
                    (o, o.x.abs().max(o.z.abs()))
                }
                FormSpread::Disc | FormSpread::Ring => {
                    let angle = draw.unit() * std::f32::consts::TAU;
                    let r = if g.within == FormSpread::Ring { 1.0 } else { draw.unit().sqrt() };
                    (Vec3::new(r * angle.cos(), draw.signed(), r * angle.sin()), r)
                }
            };
            let size = draw.unit();
            let radius = (g.radius[0].lerp(g.radius[1], size) * (1.0 - g.taper.clamp(0.0, 1.0) * far) * metric).max(Vec3::splat(1e-3));
            let mut at = (g.at + g.spread * off) * metric;
            if g.grounded {
                at.y = radius.y;
            }
            out.push(Puff { at, radius, blend });
            for _ in 0..g.billows {
                // cloud-lab `head`: more billows on the upper side than below.
                let angle = draw.unit() * std::f32::consts::TAU;
                let up = draw.between(-0.52, 0.92);
                let around = (1.0 - up * up).max(0.0).sqrt();
                let share = draw.between(g.billow_size[0], g.billow_size[1]);
                let reach = 1.0 - share * 0.67 + draw.unit() * 0.23;
                let b = radius.x.min(radius.z) * share;
                out.push(Puff {
                    at: at + radius * Vec3::new(around * angle.cos(), up, around * angle.sin()) * reach,
                    radius: Vec3::new(b, b * draw.between(0.78, 1.29), b * draw.between(0.84, 1.14)).max(Vec3::splat(1e-3)),
                    blend: blend * 0.66,
                });
            }
        }
    }
    out
}

#[allow(clippy::cast_precision_loss)]
fn centre(i: usize, n: usize) -> f32 {
    (i as f32 + 0.5) / n as f32
}

/// One form: the depth under its surface at each texel, 0 outside and on the volume's faces, 255 from `edge` inwards.
/// Texel order x, height, z.
#[must_use]
#[allow(clippy::many_single_char_names, reason = "x, y, z and the texel i, j, k")]
pub fn bake_form(recipe: &FormRecipe, seed: u32) -> Vec<u8> {
    let [nx, ny, nz] = FORM_SIZE;
    let puffs = puffs(recipe, seed);
    let (aspect, edge) = (recipe.aspect.max(0.01), recipe.edge.max(1e-3));
    let mut out = vec![0u8; nx * ny * nz];
    out.par_chunks_mut(nx * ny).enumerate().for_each(|(k, slab)| {
        let z = centre(k, nz) * 2.0 - 1.0;
        let near: Vec<&Puff> = puffs.iter().filter(|p| (z - p.at.z).abs() < p.radius.z + p.blend).collect();
        for j in 0..ny {
            let y = centre(j, ny) * aspect;
            for i in 0..nx {
                let face = i == 0 || j == 0 || k == 0 || i == nx - 1 || j == ny - 1 || k == nz - 1;
                let x = centre(i, nx) * 2.0 - 1.0;
                // The volume's own walls: a flat base and top, and the circle a turned form must stay in.
                let wall = (1.0 - x.hypot(z)).min(y).min(aspect - y);
                if face || wall <= 0.0 {
                    continue;
                }
                let p = Vec3::new(x, y, z);
                let mut d = f32::MIN;
                for puff in &near {
                    // cloud-lab's ellipsoid distance: exact for a sphere, and what it needs near the surface.
                    let s = puff.radius.min_element() * (1.0 - ((p - puff.at) / puff.radius).length());
                    if s < -puff.blend {
                        continue;
                    }
                    let t = (puff.blend - (d - s).abs()).max(0.0);
                    d = d.max(s) + 0.25 * t * t / puff.blend;
                }
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let v = ((d.min(wall) / edge).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                slab[j * nx + i] = v;
            }
        }
    });
    out
}

/// Every form of a set of recipes, stacked along z: recipe `r`'s variants are slots `r * FORM_SEEDS ..`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormAtlas {
    pub data: Vec<u8>,
    pub slots: u32,
}

impl FormAtlas {
    /// Bakes as many recipes as fit ([`MAX_FORM_SLOTS`]).
    #[must_use]
    pub fn bake(recipes: &[FormRecipe]) -> Self {
        let fit = (MAX_FORM_SLOTS / FORM_SEEDS) as usize;
        let mut data = Vec::new();
        let mut slots = 0;
        for recipe in recipes.iter().take(fit) {
            for seed in 0..FORM_SEEDS {
                data.extend_from_slice(&bake_form(recipe, slots * 7919 + seed + 1));
            }
            slots += FORM_SEEDS;
        }
        Self { data, slots }
    }

    /// The form in `slot` at `u` (x, z in form radii, -1..1) and height fraction `h`: trilinear, 0 outside.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, clippy::many_single_char_names)]
    pub fn sample(&self, slot: u32, u: Vec2, h: f32) -> f32 {
        let [nx, ny, nz] = FORM_SIZE;
        if slot >= self.slots || u.length_squared() >= 1.0 || !(0.0..=1.0).contains(&h) {
            return 0.0;
        }
        let base = slot as usize * nx * ny * nz;
        let at = |v: f32, n: usize| (v * n as f32 - 0.5).clamp(0.0, n as f32 - 1.0);
        let q = [at(u.x * 0.5 + 0.5, nx), at(h, ny), at(u.y * 0.5 + 0.5, nz)];
        let lo = q.map(|v| v.floor() as usize);
        let t: [f32; 3] = std::array::from_fn(|i| q[i].fract());
        let mut sum = 0.0;
        for c in 0..8usize {
            let bit = [c & 1, (c >> 1) & 1, c >> 2];
            let i: [usize; 3] = std::array::from_fn(|a| (lo[a] + bit[a]).min(FORM_SIZE[a] - 1));
            let w: f32 = (0..3).map(|a| if bit[a] == 1 { t[a] } else { 1.0 - t[a] }).product();
            sum += w * f32::from(self.data[base + (i[2] * ny + i[1]) * nx + i[0]]) / 255.0;
        }
        sum
    }
}

/// Where the forms stand: whole cells per tile of the weather field (so they wrap with it) and how fast coverage fills them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FormPlacement {
    pub cells: u32,
    pub fill: f32,
}

impl FormPlacement {
    /// The placement for a cell of about `cell_m` in a field tile of `field_tile_m`.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn new(field_tile_m: f32, cell_m: f32, fill: f32) -> Self {
        Self { cells: ((field_tile_m / cell_m.max(1.0)).round() as u32).max(1), fill }
    }
}

/// How grown a cell of rank `rank` (0..1, its turn to fill) is at `coverage`: 0 empty .. 1 the whole form. At full
/// coverage every cell is whole, at none every cell is empty.
#[must_use]
pub fn form_strength(coverage: f32, fill: f32, rank: f32) -> f32 {
    let x = (coverage.clamp(0.0, 1.0) * fill).clamp(0.0, 1.0);
    ((x * (1.0 + GROWTH) - rank) / GROWTH).clamp(0.0, 1.0)
}

/// The forms over the point `q` (in field tiles, wrapped or not) at height fraction `h`, 0 no cloud .. 1 its core: the
/// larger of the two staggered grids' own cells. It stands where `coverage x profile` did.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, clippy::many_single_char_names)]
pub fn form_envelope(atlas: &FormAtlas, place: FormPlacement, set: FormSet, q: Vec2, h: f32, coverage: f32) -> f32 {
    if set.count == 0 {
        return 0.0;
    }
    let n = i64::from(place.cells.max(1));
    let mut best = 0.0_f32;
    for layer in 0..FORM_LAYERS {
        let x = q * n as f32 + Vec2::splat(layer as f32 * 0.5);
        let id = x.floor();
        let cell = [(id.x as i64).rem_euclid(n), (id.y as i64).rem_euclid(n)];
        let a = hash33([cell[0], cell[1], i64::from(layer) * 2]);
        let b = hash33([cell[0], cell[1], i64::from(layer) * 2 + 1]);
        let strength = form_strength(coverage, place.fill, a.x);
        if strength <= 0.0 {
            continue;
        }
        let scale = MIN_SCALE + (1.0 - MIN_SCALE) * b.x;
        let centred = (x - id) * 2.0 - Vec2::ONE - (Vec2::new(a.y, a.z) * 2.0 - Vec2::ONE) * (1.0 - scale);
        let (s, c) = (b.y * std::f32::consts::TAU).sin_cos();
        let u = Vec2::new(centred.x * c - centred.y * s, centred.x * s + centred.y * c) / scale;
        let slot = set.first + ((b.z * set.count as f32) as u32).min(set.count - 1);
        best = best.max(atlas.sample(slot, u, h) - (1.0 - strength));
    }
    best.max(0.0)
}

/// The base density of a form: the shape texel `n` carved by the envelope as `cloud_base` carves it by coverage.
#[must_use]
pub fn form_base(n: [f32; 4], envelope: f32) -> f32 {
    if envelope <= 0.001 {
        return 0.0;
    }
    let fbm = n[1] * 0.625 + n[2] * 0.25 + n[3] * 0.125;
    let base = remap(n[0], fbm - 1.0, 1.0, 0.0, 1.0);
    (remap(base, 1.0 - envelope, 1.0, 0.0, 1.0) * envelope).clamp(0.0, 1.0)
}
