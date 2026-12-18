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
use crate::noise2::{alligator, hash33, perlin};

/// Texels of one form's volume (x, height, z).
// tunables: const (texture format: the atlas layout the shader divides by)
pub const FORM_SIZE: [usize; 3] = [96, 64, 96];
/// Variants baked of every recipe.
// tunables: const (atlas layout: slots per recipe)
pub const FORM_SEEDS: u32 = 4;
/// Slots side by side along x in the atlas; the rows of them stack along z.
// tunables: const (atlas layout, twin of the shader's)
pub const FORM_COLUMNS: u32 = 3;
/// Most forms an atlas holds: a 3-D texture's side is at most 2048.
// tunables: const (GPU limit 2048 / 96, in whole rows)
pub const MAX_FORM_SLOTS: u32 = 21 * FORM_COLUMNS;
/// Staggered placement grids, half a cell apart.
// tunables: const (the two offset grids of the placement: a layout the shader unrolls)
pub const FORM_LAYERS: u32 = 2;
/// How much of the rank axis a cell takes to grow from nothing to its full form.
// tunables: const (shape of the growth ramp, twin of the shader's)
pub const GROWTH: f32 = 0.25;
/// The smallest scale of a placed form; the rest of its cell is where it may sit off centre.
// tunables: const (placement variety, twin of the shader's)
pub const MIN_SCALE: f32 = 0.75;

/// How far aligned forms stray from the wind's direction, radians over both sides.
// tunables: const (placement variety, twin of the shader's)
pub const ALIGNED_SPREAD: f32 = 0.35;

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
    /// On the nodes of [`FormGroup::grid`] over the box, `count` at each.
    Grid,
}

/// A group of puffs. Lengths: x and z in form radii, y in deck heights.
#[derive(Clone, Debug, PartialEq)]
pub struct FormGroup {
    /// Puffs in all, or at each node of a grid.
    pub count: u32,
    /// Centre of the group (y 0 the cloud base, 1 the top).
    pub at: Vec3,
    /// Half-sizes the puffs spread over.
    pub spread: Vec3,
    pub within: FormSpread,
    /// Nodes across and along the box, for [`FormSpread::Grid`].
    pub grid: [u32; 2],
    /// How far every other row of the grid is set off, how far a puff strays from its node (both in node distances), and the
    /// share of nodes left empty.
    pub stagger: f32,
    pub stray: f32,
    pub skip: f32,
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

impl Default for FormGroup {
    fn default() -> Self {
        Self {
            count: 1,
            at: Vec3::ZERO,
            spread: Vec3::ZERO,
            within: FormSpread::Box,
            grid: [1, 1],
            stagger: 0.0,
            stray: 0.0,
            skip: 0.0,
            radius: [Vec3::splat(0.2); 2],
            taper: 0.0,
            grounded: false,
            blend: 0.02, // tunables: const (one plain puff; the shapes are data)
            billows: 0,
            billow_size: [0.19, 0.53], // tunables: const (one plain puff; the shapes are data)
        }
    }
}

/// One kind of cloud body: its groups, the deck height over the form radius it is meant for, and the depth under its
/// surface where the cloud is full (form radii).
#[derive(Clone, Debug, PartialEq)]
pub struct FormRecipe {
    pub aspect: f32,
    pub edge: f32,
    /// How far the whole body is bent out of its round shapes, form radii (0: not).
    pub warp: f32,
    /// How deep the creases between the cauliflower lumps of its surface cut, form radii (0: smooth puffs), and the width of
    /// the largest lumps (two finer sizes ride on them).
    pub lumps: f32,
    pub lump_size: f32,
    /// How far the body's ends hang below its middle, along x and z: deck heights at one form radius.
    pub bow: Vec2,
    /// A deck without gaps or walls that repeats across the sky, instead of one body in its place.
    pub sheet: bool,
    /// Solid cloud between two heights of the deck, its top moved up and down by a long swell (bottom, top, swell; deck heights).
    pub layer: Option<[f32; 3]>,
    pub groups: Vec<FormGroup>,
}

impl Default for FormRecipe {
    fn default() -> Self {
        // tunables: const (an empty body; the shapes are data)
        Self { aspect: 1.0, edge: 0.1, warp: 0.0, lumps: 0.0, lump_size: 0.2, bow: Vec2::ZERO, sheet: false, layer: None, groups: Vec::new() }
    }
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

/// The forms a weather brings itself, in place of its genus's, and how they stand and are finished.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OwnForms {
    pub set: FormSet,
    /// Width of a form's place against the common one.
    pub size: f32,
    /// The set's recipes are sheets ([`FormRecipe::sheet`]).
    pub sheet: bool,
    /// They lie along the cloud wind (the form's x downwind) instead of turned at random.
    pub aligned: bool,
    /// How much the shape noise carves them, and the detail noise their edges (1: as any cloud).
    pub carve: f32,
    pub detail: f32,
    /// How many times longer than wide the carving noise is along the form's x: fibres (1: round).
    pub stretch: f32,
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

#[allow(clippy::cast_precision_loss)]
fn puffs(recipe: &FormRecipe, seed: u32) -> Vec<Puff> {
    let mut draw = Draw(seed);
    // Into the metric space: heights in form radii too, so a distance means the same on every axis.
    let metric = Vec3::new(1.0, recipe.aspect.max(0.01), 1.0);
    let mut out = Vec::new();
    for g in &recipe.groups {
        if g.within == FormSpread::Grid {
            for node in 0..g.grid[0] * g.grid[1] {
                if draw.unit() < g.skip {
                    continue;
                }
                let off = grid_node(g, [node % g.grid[0], node / g.grid[0]]);
                for _ in 0..g.count {
                    let stray = Vec3::new(draw.signed() / g.grid[0] as f32, 0.0, draw.signed() / g.grid[1] as f32) * 2.0 * g.stray;
                    let at = off + stray + Vec3::Y * draw.signed();
                    push_puff(&mut out, &mut draw, g, metric, at, 0.0);
                }
            }
            continue;
        }
        for _ in 0..g.count {
            // `far`: 0 at the group's axis .. 1 at the edge of its spread.
            let (off, far) = match g.within {
                FormSpread::Box | FormSpread::Grid => {
                    let o = Vec3::new(draw.signed(), draw.signed(), draw.signed());
                    (o, o.x.abs().max(o.z.abs()))
                }
                FormSpread::Disc | FormSpread::Ring => {
                    let angle = draw.unit() * std::f32::consts::TAU;
                    let r = if g.within == FormSpread::Ring { 1.0 } else { draw.unit().sqrt() };
                    (Vec3::new(r * angle.cos(), draw.signed(), r * angle.sin()), r)
                }
            };
            push_puff(&mut out, &mut draw, g, metric, off, far);
        }
    }
    if recipe.sheet { wrapped(&out, recipe.warp.max(0.0) * 1.5) } else { out }
}

/// Where a grid's node lies in its box, -1..1; every other row is set off.
#[allow(clippy::cast_precision_loss)]
fn grid_node(g: &FormGroup, [i, k]: [u32; 2]) -> Vec3 {
    let shift = if k % 2 == 1 { g.stagger } else { 0.0 };
    Vec3::new((i as f32 + 0.5 + shift) / g.grid[0] as f32 * 2.0 - 1.0, 0.0, (k as f32 + 0.5) / g.grid[1] as f32 * 2.0 - 1.0)
}

/// One puff of `g` at `off` in its spread, with its billows.
fn push_puff(out: &mut Vec<Puff>, draw: &mut Draw, g: &FormGroup, metric: Vec3, off: Vec3, far: f32) {
    let blend = g.blend.max(1e-3);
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

/// A sheet's puffs and their copies in the neighbouring tiles that reach into this one (it repeats every 2 form radii).
fn wrapped(puffs: &[Puff], reach: f32) -> Vec<Puff> {
    let mut out = Vec::new();
    for p in puffs {
        let home = Vec3::new((p.at.x + 1.0).rem_euclid(2.0) - 1.0, p.at.y, (p.at.z + 1.0).rem_euclid(2.0) - 1.0);
        for (dx, dz) in (0..9u8).map(|i| (f32::from(i % 3) - 1.0, f32::from(i / 3) - 1.0)) {
            let at = home + Vec3::new(dx, 0.0, dz) * 2.0;
            if at.x.abs() < 1.0 + p.radius.x + p.blend + reach && at.z.abs() < 1.0 + p.radius.z + p.blend + reach {
                out.push(Puff { at, ..*p });
            }
        }
    }
    out
}

/// The bend, the lumps and the swell of a recipe's surface at `p` (metric space), from the form's own patch of noise.
struct Surface {
    warp: f32,
    lumps: f32,
    /// Noise cells per form radius and the noise's period in cells, for the bends and the lumps.
    bends: (f32, i64),
    creases: (f32, i64),
    /// The finer lumps' frequencies over the first: whole numbers for a sheet, so that they repeat with it.
    finer: [f32; 2],
    patch: Vec3,
}

/// The noises' period: far past any form, so nothing repeats inside one.
// tunables: const (no wrap inside a form)
const PERIOD: i64 = 4096;

/// Long swells of a sheet's layer across its tile.
// tunables: const (a whole number, so that the sheet repeats)
const SWELLS: i64 = 3;

impl Surface {
    fn new(recipe: &FormRecipe, seed: u32) -> Self {
        let patch = hash33([i64::from(seed), 17, 5]) * 1_000.0 + Vec3::splat(500.0);
        let size = recipe.lump_size.max(0.02);
        // A sheet is 2 form radii wide and takes whole noise cells.
        let cells = |size: f32| {
            if recipe.sheet {
                #[allow(clippy::cast_possible_truncation)]
                let n = ((2.0 / size).round() as i64).max(1);
                #[allow(clippy::cast_precision_loss)]
                (n as f32 / 2.0, n)
            } else {
                (1.0 / size, PERIOD)
            }
        };
        Self {
            warp: recipe.warp.max(0.0),
            lumps: recipe.lumps.max(0.0),
            bends: cells(size * 2.5),
            creases: cells(size),
            finer: if recipe.sheet { [2.0, 4.0] } else { [2.1, 4.3] },
            patch,
        }
    }

    /// Where the round body is read for the point `p`: bends a few lumps wide, none at the base (it stays flat).
    fn bend(&self, p: Vec3) -> Vec3 {
        if self.warp <= 0.0 {
            return p;
        }
        let (scale, period) = self.bends;
        let q = p * scale + self.patch;
        let off = |o: f32| perlin(q + Vec3::splat(o), period) + 0.5 * perlin(q * 2.0 + Vec3::splat(o), period * 2);
        p + Vec3::new(off(0.0), off(31.7) * 0.5, off(67.3)) * self.warp
    }

    /// How much the creases take at `p`: 0 on top of a lump .. `lumps` deep between them.
    fn crease(&self, p: Vec3) -> f32 {
        let (scale, period) = self.creases;
        let q = p * scale + self.patch;
        let [b, c] = self.finer;
        let bumps = 0.55 * alligator(q, period) + 0.3 * alligator(q * b, period * 2) + 0.15 * alligator(q * c, period * 4);
        self.lumps * (1.0 - bumps).max(0.0)
    }

    /// The long swell over a sheet's layer at `p`, about -1..1.
    fn swell(&self, p: Vec3) -> f32 {
        #[allow(clippy::cast_precision_loss)]
        let q = Vec3::new(p.x, 0.0, p.z) * (SWELLS as f32 / 2.0) + self.patch;
        perlin(q, SWELLS) + 0.5 * perlin(q * 2.0, SWELLS * 2)
    }
}

#[allow(clippy::cast_precision_loss)]
fn centre(i: usize, n: usize) -> f32 {
    (i as f32 + 0.5) / n as f32
}

/// The centre of texel `i` of `n` across a sheet, -1..1: its tile sits inside one texel of its own other side, so filtering
/// at the seam reads the sheet and not the next slot.
#[allow(clippy::cast_precision_loss)]
fn sheet_centre(i: usize, n: usize) -> f32 {
    (i as f32 - 0.5) / (n - 2) as f32 * 2.0 - 1.0
}

/// One form: the depth under its surface at each texel, 0 outside and on the volume's faces (a sheet:
/// its top and bottom only), 255 from `edge` inwards.
/// Texel order x, height, z.
#[must_use]
#[allow(clippy::many_single_char_names, reason = "x, y, z and the texel i, j, k")]
pub fn bake_form(recipe: &FormRecipe, seed: u32) -> Vec<u8> {
    let [nx, ny, nz] = FORM_SIZE;
    let puffs = puffs(recipe, seed);
    let surface = Surface::new(recipe, seed);
    let (aspect, edge) = (recipe.aspect.max(0.01), recipe.edge.max(1e-3));
    let sheet = recipe.sheet;
    let across = |i: usize, n: usize| if sheet { sheet_centre(i, n) } else { centre(i, n) * 2.0 - 1.0 };
    let bow = recipe.bow * aspect;
    // How far off its own height a point may be read: the bends and the bow.
    let lift = surface.warp + (bow.x.abs() + bow.y.abs()) * if sheet { 0.0 } else { 1.0 };
    let reach = surface.warp * 1.5;
    let mut out = vec![0u8; nx * ny * nz];
    out.par_chunks_mut(nx * ny).enumerate().for_each(|(k, slab)| {
        let z = across(k, nz);
        let near: Vec<&Puff> = puffs.iter().filter(|p| (z - p.at.z).abs() < p.radius.z + p.blend + reach).collect();
        for j in 0..ny {
            let y = centre(j, ny) * aspect;
            let row: Vec<&Puff> = near.iter().copied().filter(|p| (y - p.at.y).abs() < p.radius.y + p.blend + lift).collect();
            if row.is_empty() && recipe.layer.is_none() {
                continue;
            }
            for i in 0..nx {
                let side = !sheet && (i == 0 || k == 0 || i == nx - 1 || k == nz - 1);
                let face = side || j == 0 || j == ny - 1;
                let x = across(i, nx);
                // The volume's own walls: a flat base and top, and the circle a turned form must stay in.
                let wall = if sheet { y.min(aspect - y) } else { (1.0 - x.hypot(z)).min(y).min(aspect - y) };
                if face || wall <= 0.0 {
                    continue;
                }
                let here = Vec3::new(x, y, z);
                if recipe.layer.is_none() && !row.iter().any(|p| (x - p.at.x).abs() < p.radius.x + p.blend + reach) {
                    continue;
                }
                let p = surface.bend(here + Vec3::Y * if sheet { 0.0 } else { bow.x * x * x + bow.y * z * z });
                let mut d = recipe.layer.map_or(f32::MIN, |[bottom, top, swell]| (y - bottom * aspect).min((top + swell * surface.swell(here)) * aspect - y));
                for puff in &row {
                    // cloud-lab's ellipsoid distance: exact for a sphere, and what it needs near the surface.
                    let s = puff.radius.min_element() * (1.0 - ((p - puff.at) / puff.radius).length());
                    if s < -puff.blend {
                        continue;
                    }
                    let t = (puff.blend - (d - s).abs()).max(0.0);
                    d = d.max(s) + 0.25 * t * t / puff.blend;
                }
                if d <= 0.0 {
                    continue;
                }
                // Past the deepest crease the noise changes nothing.
                if surface.lumps > 0.0 && d < edge + surface.lumps {
                    d -= surface.crease(here);
                }
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let v = ((d.min(wall) / edge).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                slab[j * nx + i] = v;
            }
        }
    });
    out
}

/// Every form of a set of recipes, [`FORM_COLUMNS`] to a row along x, the rows stacked along z: recipe `r`'s variants are
/// slots `r * FORM_SEEDS ..`.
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
        let mut forms = Vec::new();
        let mut slots = 0;
        for recipe in recipes.iter().take(fit) {
            for seed in 0..FORM_SEEDS {
                forms.push(bake_form(recipe, slots * 7919 + seed + 1));
            }
            slots += FORM_SEEDS;
        }
        // A row of slots shares each line of x; what the last row lacks stays empty.
        let columns = FORM_COLUMNS as usize;
        let one = FORM_SIZE.iter().product::<usize>();
        let mut data = vec![0u8; forms.len().div_ceil(columns) * columns * one];
        for (slot, form) in forms.iter().enumerate() {
            let start = (slot / columns) * columns * one + (slot % columns) * FORM_SIZE[0];
            for (line, texels) in form.chunks(FORM_SIZE[0]).enumerate() {
                let at = start + line * columns * FORM_SIZE[0];
                data[at..at + FORM_SIZE[0]].copy_from_slice(texels);
            }
        }
        Self { data, slots }
    }

    /// The atlas texture's size in texels.
    #[must_use]
    pub fn size(&self) -> [u32; 3] {
        let [x, y, z] = FORM_SIZE.map(|n| u32::try_from(n).expect("a small texture"));
        [x * FORM_COLUMNS, y, z * self.slots.div_ceil(FORM_COLUMNS)]
    }

    /// The form in `slot` at `u` (x, z in form radii, -1..1) and height fraction `h`: trilinear, 0 outside.
    #[must_use]
    pub fn sample(&self, slot: u32, u: Vec2, h: f32) -> f32 {
        if u.length_squared() >= 1.0 { 0.0 } else { self.fetch(slot, u * 0.5 + Vec2::splat(0.5), h) }
    }

    /// The sheet in `slot` at `f` across its tile (0..1) and height fraction `h`.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn sample_sheet(&self, slot: u32, f: Vec2, h: f32) -> f32 {
        let inside = |v: f32, n: usize| (1.0 + v * (n - 2) as f32) / n as f32;
        self.fetch(slot, Vec2::new(inside(f.x, FORM_SIZE[0]), inside(f.y, FORM_SIZE[2])), h)
    }

    /// `slot`'s volume at `uv` across and `h` up, all 0..1: trilinear.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, clippy::many_single_char_names)]
    fn fetch(&self, slot: u32, uv: Vec2, h: f32) -> f32 {
        let [nx, ny, nz] = FORM_SIZE;
        if slot >= self.slots || !(0.0..=1.0).contains(&h) {
            return 0.0;
        }
        let (columns, column) = (FORM_COLUMNS as usize, (slot % FORM_COLUMNS) as usize);
        let base = (slot as usize / columns) * columns * nx * ny * nz + column * nx;
        let at = |v: f32, n: usize| (v * n as f32 - 0.5).clamp(0.0, n as f32 - 1.0);
        let q = [at(uv.x, nx), at(h, ny), at(uv.y, nz)];
        let lo = q.map(|v| v.floor() as usize);
        let t: [f32; 3] = std::array::from_fn(|i| q[i].fract());
        let mut sum = 0.0;
        for c in 0..8usize {
            let bit = [c & 1, (c >> 1) & 1, c >> 2];
            let i: [usize; 3] = std::array::from_fn(|a| (lo[a] + bit[a]).min(FORM_SIZE[a] - 1));
            let w: f32 = (0..3).map(|a| if bit[a] == 1 { t[a] } else { 1.0 - t[a] }).product();
            sum += w * f32::from(self.data[base + (i[2] * ny + i[1]) * nx * columns + i[0]]) / 255.0;
        }
        sum
    }
}

/// Where the forms stand: whole cells per tile of the weather field (so they wrap with it) and how fast coverage fills them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FormPlacement {
    pub cells: u32,
    pub fill: f32,
    /// The forms are sheets: two sizes of the tile laid over each other, so that neither's repeat shows.
    pub sheet: bool,
    /// The angle every form is turned to (its x along the wind), give or take [`ALIGNED_SPREAD`]; `None`: any.
    pub turn: Option<f32>,
}

impl FormPlacement {
    /// The placement for a cell of about `cell_m` in a field tile of `field_tile_m`.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn new(field_tile_m: f32, cell_m: f32, fill: f32) -> Self {
        Self { cells: ((field_tile_m / cell_m.max(1.0)).round() as u32).max(1), fill, sheet: false, turn: None }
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
    if place.sheet {
        return sheet_envelope(atlas, place, set, q, h, coverage);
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
        let (s, c) = place.turn.map_or(b.y * std::f32::consts::TAU, |turn| turn + (b.y - 0.5) * ALIGNED_SPREAD).sin_cos();
        let u = Vec2::new(centred.x * c - centred.y * s, centred.x * s + centred.y * c) / scale;
        let slot = set.first + ((b.z * set.count as f32) as u32).min(set.count - 1);
        best = best.max(atlas.sample(slot, u, h) - (1.0 - strength));
    }
    best.max(0.0)
}

/// [`form_envelope`] of sheets: the tile at `cells` and at `cells + 1` to the field's, whole where `coverage` fills everything,
/// else open in patches as wide as a tile.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss, clippy::many_single_char_names)]
fn sheet_envelope(atlas: &FormAtlas, place: FormPlacement, set: FormSet, q: Vec2, h: f32, coverage: f32) -> f32 {
    let mut best = 0.0_f32;
    for layer in 0..FORM_LAYERS {
        let n = i64::from(place.cells.max(1) + layer);
        let x = q * n as f32 + Vec2::splat(layer as f32 * 0.5);
        let id = x.floor();
        let f = x - id;
        let rank = |dx: i64, dz: i64| hash33([(id.x as i64 + dx).rem_euclid(n), (id.y as i64 + dz).rem_euclid(n), i64::from(layer) * 2]).x;
        let t = f * f * (Vec2::splat(3.0) - 2.0 * f);
        let near = rank(0, 0) + (rank(1, 0) - rank(0, 0)) * t.x;
        let far = rank(0, 1) + (rank(1, 1) - rank(0, 1)) * t.x;
        let strength = form_strength(coverage, place.fill, near + (far - near) * t.y);
        if strength > 0.0 {
            best = best.max(atlas.sample_sheet(set.first + layer % set.count, f, h) - (1.0 - strength));
        }
    }
    best
}

/// The base density of a form: the shape texel `n` carved by the envelope as `cloud_base` carves it by coverage, `carve` of
/// it (0: the smooth body, 1: as any cloud).
#[must_use]
pub fn form_base(n: [f32; 4], envelope: f32, carve: f32) -> f32 {
    if envelope <= 0.001 {
        return 0.0;
    }
    let fbm = n[1] * 0.625 + n[2] * 0.25 + n[3] * 0.125;
    let base = 1.0 + (remap(n[0], fbm - 1.0, 1.0, 0.0, 1.0) - 1.0) * carve;
    (remap(base, 1.0 - envelope, 1.0, 0.0, 1.0) * envelope).clamp(0.0, 1.0)
}

/// The sun on a form against the sun on its weather's deck: a closed storm deck is given a share `deck_sun` of it so it
/// stays dark from below, which would turn the sunlit sides of a free-standing cloud black; `back` (0..1) returns what was
/// held back. Its underside is dark by its own shade.
#[must_use]
pub fn form_sun(deck_sun: f32, back: f32) -> f32 {
    1.0 + (1.0 / deck_sun.clamp(0.01, 1.0) - 1.0) * back.clamp(0.0, 1.0)
}
