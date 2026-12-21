//! The sand surface, its moisture and the water inside the ground (`shore-sim.md` S4a): the Bevy-free CPU half of
//! Swash `src/sim/sand/SandNext.ts` at `3ff9796` (MIT). The GPU passes live in `sf_shore_bevy`'s `sand.rs`.
//!
//! What Swash evaluates from its scene's analytic functions (`world/scenes/beach.ts:11-12`), our level supplies as
//! data: [`signed_shore_distance`] gives the signed distance to the undisturbed waterline (positive inland), and the
//! fixed bodies' top-down maps are rasterised from the level's static objects ([`body_maps`]). The sand grid size per
//! water grid quality is Swash's (`app/quality.ts:58-62`).

use glam::{Vec2, Vec3};
use sf_level::Level;

use crate::frame::ShoreFrame;
use crate::solids::f16_bits;

/// Side of the ground grid (`SandNext.ts:29`).
pub const GROUND: u32 = 512;
/// Side of the seepage grid (`SandNext.ts:30`).
pub const SEEP: u32 = 1024;
/// Side of the baked origin grid (`SandNext.ts:90`).
pub const ORIGIN: u32 = 1024;
/// Cells per tile of the sand grid (`SandNext.ts:28`).
pub const TILE: u32 = 16;
/// Clear value of the body maps: no body (`BodyMaps.ts:92`).
pub const EMPTY_BODY: f32 = 1000.0;
/// `SandParams` size, bytes (`SandNext.ts:81-85`: 22 scalar fields, then our 6 of [`SandParams::world`]).
pub const SAND_PARAMS_SIZE: usize = 112; // tunables: const (layout: uniform size in bytes)
/// [`SandParams::world`] of a grid whose cell coordinates are the world's (Swash's fixed square at the origin).
pub const SAND_WORLD_LOCAL: [f32; 6] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0];

/// Sand cells per side for a water grid of `water_cells`: Swash's quality table, low 1024, medium, high and ultra 2048
/// (`app/quality.ts:58-62`), rounded up to a multiple of `TILE` and at least 256 (`SandNext.ts:80`).
#[must_use]
pub fn sand_cells_for(water_cells: u32) -> u32 {
    let n: u32 = if water_cells <= 768 { 1024 } else { 2048 };
    n.max(256).next_multiple_of(TILE)
}

/// Side of the toroidal grid of sand in transit: a quarter of the domain, a power of two (`SandNext.ts:32`).
#[must_use]
pub fn transit_side(size: u32) -> u32 {
    let q = (size / 4).max(1);
    1 << q.ilog2()
}

/// The sand's settings (`shore.sand.*`), rebuilt from the tunables store by `ShoreSettings::read`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SandSettings {
    /// Run the sand solver (`shore.sand`): off leaves the water on the static bed with no seepage.
    pub enabled: bool,
    /// Scales the sand moved by running water (`SandNext.ts:48`).
    pub transport: f32,
    /// How strongly moving grains level the bed, relative to the bed load (`SandNext.ts:52`).
    pub levelling: f32,
    /// Strength of the vortex that digs around solids (`SandNext.ts:50`).
    pub scour: f32,
    /// Seconds of running water after which single marks have returned to the original profile (`SandNext.ts:54`).
    pub recovery: f32,
    /// How long the wet film lasts on dry sand, s (`SandNext.ts:46`).
    pub film_time: f32,
}

impl Default for SandSettings {
    fn default() -> Self {
        Self {
            enabled: crate::tunables::SAND.default_value(),
            transport: crate::tunables::SAND_TRANSPORT.default_value(),
            levelling: crate::tunables::SAND_LEVELLING.default_value(),
            scour: crate::tunables::SAND_SCOUR.default_value(),
            recovery: crate::tunables::SAND_RECOVERY.default_value(),
            film_time: crate::tunables::SAND_FILM_TIME.default_value(),
        }
    }
}

/// One frame's `SandParams` (`SandNext.ts:81-85,171-180`): Swash's uniform, with the body window stubbed (S4a has
/// fixed stones only: `bodies` 1, `moverCount` 0, the map window empty).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SandParams {
    pub domain: f32,
    pub size: f32,
    pub dx: f32,
    pub dt: f32,
    pub sea_level: f32,
    pub film_time: f32,
    pub transport: f32,
    pub levelling: f32,
    pub scour: f32,
    pub recovery: f32,
    pub pace: f32,
    pub reach: f32,
    pub wake: f32,
    pub frame: u32,
    pub wake_all: u32,
    pub map_x: f32,
    pub map_z: f32,
    pub map_half: f32,
    pub bodies: u32,
    pub mover_count: u32,
    pub excess_wide: i32,
    pub settle: u32,
    /// Where the grid lies in the world, for the patterns that belong to the ground (where's not Swash's: its
    /// square never moves): world XZ of the grid's centre, then its local X and Z axes in world XZ. The damp band's
    /// uneven edge and drying patches, and the start state's damp edge, are drawn at these world coordinates, so a
    /// spot keeps its pattern when the moving window steps and matches the terrain's far state beyond the square
    /// (`sf_terrain_bevy` `terrain_sand_far.wesl`). [`SAND_WORLD_LOCAL`] keeps Swash's grid coordinates.
    pub world: [f32; 6],
}

fn put_f32(out: &mut [u8], at: usize, x: f32) {
    out[at..at + 4].copy_from_slice(&x.to_le_bytes());
}

impl SandParams {
    /// The reset's params (`SandNext.ts:150`: `setParams(0, false)`): the bake, init and fill kernels read only the
    /// domain, the size and the sea level.
    #[must_use]
    pub fn reset(domain: f32, size: u32, sea_level: f32) -> Self {
        Self {
            domain,
            size: size as f32,
            dx: domain / size as f32,
            dt: 0.0,
            sea_level,
            film_time: 0.0,
            transport: 0.0,
            levelling: 0.0,
            scour: 0.0,
            recovery: 0.0,
            pace: 0.0,
            reach: 0.0,
            wake: 0.0,
            frame: 0,
            wake_all: 1,
            map_x: 0.0,
            map_z: 0.0,
            map_half: 0.0,
            bodies: 0,
            mover_count: 0,
            excess_wide: 0,
            settle: 0,
            world: SAND_WORLD_LOCAL,
        }
    }

    /// These params with the grid placed in the world at `world` ([`SandParams::world`]).
    #[must_use]
    pub fn with_world(mut self, world: [f32; 6]) -> Self {
        self.world = world;
        self
    }

    /// Bytes in `SandParams` WGSL order (`SandNext.ts:81-85`: plain sequential 4-byte fields).
    #[must_use]
    pub fn to_bytes(&self) -> [u8; SAND_PARAMS_SIZE] {
        let mut out = [0u8; SAND_PARAMS_SIZE];
        put_f32(&mut out, 0, self.domain);
        put_f32(&mut out, 4, self.size);
        put_f32(&mut out, 8, self.dx);
        put_f32(&mut out, 12, self.dt);
        put_f32(&mut out, 16, self.sea_level);
        put_f32(&mut out, 20, self.film_time);
        put_f32(&mut out, 24, self.transport);
        put_f32(&mut out, 28, self.levelling);
        put_f32(&mut out, 32, self.scour);
        put_f32(&mut out, 36, self.recovery);
        put_f32(&mut out, 40, self.pace);
        put_f32(&mut out, 44, self.reach);
        put_f32(&mut out, 48, self.wake);
        out[52..56].copy_from_slice(&self.frame.to_le_bytes());
        out[56..60].copy_from_slice(&self.wake_all.to_le_bytes());
        put_f32(&mut out, 60, self.map_x);
        put_f32(&mut out, 64, self.map_z);
        put_f32(&mut out, 68, self.map_half);
        out[72..76].copy_from_slice(&self.bodies.to_le_bytes());
        out[76..80].copy_from_slice(&self.mover_count.to_le_bytes());
        out[80..84].copy_from_slice(&self.excess_wide.to_le_bytes());
        out[84..88].copy_from_slice(&self.settle.to_le_bytes());
        for (k, v) in self.world.iter().enumerate() {
            put_f32(&mut out, 88 + 4 * k, *v);
        }
        out
    }
}

/// Signed distance to the waterline from a height grid (`cells` x `cells` over `size` m), metres positive inland
/// (height >= 0): a two-pass chamfer distance to the nearest cell on the other side of the waterline, as the surf
/// audio's `ShoreMap` (`bridge.ts:16-84`). When the square is all land or all water the waterline lies outside it and
/// every distance is `+size` or `-size`.
#[must_use]
pub fn signed_shore_distance(height: &[f32], cells: u32, size: f32) -> Vec<f32> {
    let n = cells as usize;
    let mut dist = vec![f32::INFINITY; n * n];
    let mut any_boundary = false;
    for j in 0..n {
        for i in 0..n {
            let land = height[j * n + i] >= 0.0;
            let mut boundary = false;
            for (di, dj) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                let ni = i as i32 + di;
                let nj = j as i32 + dj;
                if ni < 0 || nj < 0 || ni >= n as i32 || nj >= n as i32 {
                    continue;
                }
                if (height[nj as usize * n + ni as usize] >= 0.0) != land {
                    boundary = true;
                }
            }
            if boundary {
                dist[j * n + i] = 0.0;
                any_boundary = true;
            }
        }
    }
    if any_boundary {
        let d1 = 1.0f32;
        let d2 = std::f32::consts::SQRT_2;
        for j in 0..n {
            for i in 0..n {
                let mut d = dist[j * n + i];
                if i > 0 {
                    d = d.min(dist[j * n + i - 1] + d1);
                }
                if j > 0 {
                    d = d.min(dist[(j - 1) * n + i] + d1);
                    if i > 0 {
                        d = d.min(dist[(j - 1) * n + i - 1] + d2);
                    }
                    if i + 1 < n {
                        d = d.min(dist[(j - 1) * n + i + 1] + d2);
                    }
                }
                dist[j * n + i] = d;
            }
        }
        for j in (0..n).rev() {
            for i in (0..n).rev() {
                let mut d = dist[j * n + i];
                if i + 1 < n {
                    d = d.min(dist[j * n + i + 1] + d1);
                }
                if j + 1 < n {
                    d = d.min(dist[(j + 1) * n + i] + d1);
                    if i + 1 < n {
                        d = d.min(dist[(j + 1) * n + i + 1] + d2);
                    }
                    if i > 0 {
                        d = d.min(dist[(j + 1) * n + i - 1] + d2);
                    }
                }
                dist[j * n + i] = d;
            }
        }
    }
    let spacing = size / cells as f32;
    (0..n * n)
        .map(|k| {
            if any_boundary {
                let m = dist[k] * spacing;
                if height[k] >= 0.0 { m } else { -m }
            } else if height[k] >= 0.0 {
                size
            } else {
                -size
            }
        })
        .collect()
}

/// Bilinear sample of `height` (`cells` x `cells`, cell centres over `size`) at local `(x, z)`.
#[must_use]
pub fn sample_heights(height: &[f32], cells: u32, size: f32, x: f32, z: f32) -> f32 {
    let n = cells as f32;
    let u = ((x / size + 0.5) * n - 0.5).clamp(0.0, n - 1.0);
    let v = ((z / size + 0.5) * n - 0.5).clamp(0.0, n - 1.0);
    let (i0, j0) = (u.floor() as usize, v.floor() as usize);
    let (i1, j1) = ((i0 + 1).min(cells as usize - 1), (j0 + 1).min(cells as usize - 1));
    let (fx, fz) = (u - i0 as f32, v - j0 as f32);
    let cells = cells as usize;
    let a = height[j0 * cells + i0] * (1.0 - fx) + height[j0 * cells + i1] * fx;
    let b = height[j1 * cells + i0] * (1.0 - fx) + height[j1 * cells + i1] * fx;
    a * (1.0 - fz) + b * fz
}

/// The scene map sampled from a water bed grid for synthetic setups: the bed resampled bilinearly to `sand_cells`
/// and its signed distance to the waterline, interleaved as `(height, shore)` per cell.
#[must_use]
pub fn scene_from_bed(bed: &[f32], water_cells: u32, size: f32, sand_cells: u32) -> (Vec<f32>, Vec<f32>) {
    let n = sand_cells as usize;
    let dx = size / sand_cells as f32;
    let mut heights = vec![0.0f32; n * n];
    for j in 0..n {
        let z = (j as f32 + 0.5 - 0.5 * sand_cells as f32) * dx;
        for i in 0..n {
            let x = (i as f32 + 0.5 - 0.5 * sand_cells as f32) * dx;
            heights[j * n + i] = sample_heights(bed, water_cells, size, x, z);
        }
    }
    let shore = signed_shore_distance(&heights, sand_cells, size);
    let mut scene = Vec::with_capacity(2 * n * n);
    for k in 0..n * n {
        scene.push(heights[k]);
        scene.push(shore[k]);
    }
    (scene, heights)
}

/// Top-down body maps of the level's static objects at the sand grid (`BodyMaps.ts` fragment pass on the CPU):
/// `under` is the lowest surface of any object above each cell relative to the undisturbed height
/// (`fs`: `world.y - origin`), and `fixed` the negated top of fixed objects (`fsTop`: `origin - world.y`), both as
/// IEEE halves with `EMPTY_BODY` where no object covers the cell. Every static object of a level never moves, so all
/// are fixed (`BodyMaps.ts:233`). `origin` is the undisturbed height per sand cell (`heights`).
#[must_use]
pub fn body_maps(level: &Level, frame: &ShoreFrame, cells: u32, dx: f32, sea_level: f32, origin: &[f32]) -> (Vec<u16>, Vec<u16>) {
    let n = cells as usize;
    let mut under = vec![EMPTY_BODY; n * n];
    let mut fixed = vec![EMPTY_BODY; n * n];
    for object in &level.objects {
        let mesh = object.mesh();
        let rotation = object.rotation();
        let at = object.at;
        for tri in mesh.indices.as_chunks::<3>().0 {
            let mut v = [[0.0f32; 3]; 3];
            for (k, &index) in tri.iter().enumerate() {
                let p = rotation * Vec3::from_array(mesh.positions[index as usize]) + at;
                let local = frame.to_local(Vec2::new(p.x, p.z));
                v[k] = [local.x, local.y, p.y - sea_level];
            }
            raster_surface(&mut under, &mut fixed, origin, cells, dx, v);
        }
    }
    let encode = |m: &[f32]| -> Vec<u16> { m.iter().map(|v| f16_bits(*v)).collect() };
    (encode(&under), encode(&fixed))
}

/// One triangle of a body in the square's local frame (`[x, z, y over the still sea]`), top-down at cell centres:
/// `under` takes the minimum `y - origin`, `fixed` the minimum `origin - y` (the highest surface).
pub(crate) fn raster_surface(under: &mut [f32], fixed: &mut [f32], origin: &[f32], cells: u32, dx: f32, v: [[f32; 3]; 3]) {
    let area = (v[1][0] - v[0][0]) * (v[2][1] - v[0][1]) - (v[2][0] - v[0][0]) * (v[1][1] - v[0][1]);
    if area.abs() < 1e-9 {
        return;
    }
    let min_x = v[0][0].min(v[1][0]).min(v[2][0]);
    let max_x = v[0][0].max(v[1][0]).max(v[2][0]);
    let min_z = v[0][1].min(v[1][1]).min(v[2][1]);
    let max_z = v[0][1].max(v[1][1]).max(v[2][1]);
    let n = cells as f32;
    let lo = |v: f32| ((v / dx + 0.5 * n - 0.5).floor() as i32 - 1).max(0) as u32;
    let hi = |v: f32| ((v / dx + 0.5 * n - 0.5).ceil() as i32 + 1).clamp(0, i32::try_from(cells).unwrap_or(0) - 1) as u32;
    let (i0, i1, j0, j1) = (lo(min_x), hi(max_x), lo(min_z), hi(max_z));
    for j in j0..=j1 {
        for i in i0..=i1 {
            let (px, pz) = crate::solids::cell_position(i, j, dx, cells);
            let e0 = (v[1][0] - v[0][0]) * (pz - v[0][1]) - (v[1][1] - v[0][1]) * (px - v[0][0]);
            let e1 = (v[2][0] - v[1][0]) * (pz - v[1][1]) - (v[2][1] - v[1][1]) * (px - v[1][0]);
            let e2 = (v[0][0] - v[2][0]) * (pz - v[2][1]) - (v[0][1] - v[2][1]) * (px - v[2][0]);
            let inside = (e0 >= 0.0 && e1 >= 0.0 && e2 >= 0.0) || (e0 <= 0.0 && e1 <= 0.0 && e2 <= 0.0);
            if !inside {
                continue;
            }
            let y = (e0 * v[2][2] + e1 * v[0][2] + e2 * v[1][2]) / area;
            let k = (j * cells + i) as usize;
            let rel = y - origin[k];
            under[k] = under[k].min(rel);
            fixed[k] = fixed[k].min(-rel);
        }
    }
}

/// Empty body maps (no static objects): the clear value everywhere.
#[must_use]
pub fn empty_body_map(cells: u32) -> Vec<u16> {
    vec![f16_bits(EMPTY_BODY); (cells * cells) as usize]
}

/// The `under` and `fixed` body maps of `level`'s static objects on one strip rectangle `rect` of the sand grid
/// (`shore-sim.md` D3): rect-local row-major `u16` half-float bits. The undisturbed origin height of each cell is the
/// land there relative to the still sea (the CPU twin of the origin map).
#[must_use]
pub fn body_maps_rect(level: &Level, frame: &ShoreFrame, cells: u32, dx: f32, sea_level: f32, rect: [u32; 4]) -> (Vec<u16>, Vec<u16>) {
    let (x0, y0, x1, y1) = (rect[0], rect[1], rect[2], rect[3]);
    let w = x1.saturating_sub(x0);
    let h = y1.saturating_sub(y0);
    if w == 0 || h == 0 {
        return (Vec::new(), Vec::new());
    }
    let mut under = vec![EMPTY_BODY; (w * h) as usize];
    let mut fixed = vec![EMPTY_BODY; (w * h) as usize];
    let land = level.land.as_ref();
    for object in &level.objects {
        let mesh = object.mesh();
        let rotation = object.rotation();
        let at = object.at;
        for tri in mesh.indices.as_chunks::<3>().0 {
            let mut v = [[0.0f32; 3]; 3];
            for (k, &index) in tri.iter().enumerate() {
                let p = rotation * Vec3::from_array(mesh.positions[index as usize]) + at;
                let local = frame.to_local(Vec2::new(p.x, p.z));
                v[k] = [local.x, local.y, p.y - sea_level];
            }
            raster_surface_rect(&mut under, &mut fixed, land, frame, cells, dx, sea_level, v, rect);
        }
    }
    let encode = |m: &[f32]| -> Vec<u16> { m.iter().map(|v| f16_bits(*v)).collect() };
    (encode(&under), encode(&fixed))
}

/// One triangle into strip rectangles' local body maps: the same rule as [`raster_surface`], only cells inside
/// `rect` are visited, and the origin height is `land` at the cell relative to the still sea.
#[allow(clippy::too_many_arguments, clippy::cast_possible_truncation)]
fn raster_surface_rect(
    under: &mut [f32],
    fixed: &mut [f32],
    land: Option<&sf_level::Land>,
    frame: &ShoreFrame,
    cells: u32,
    dx: f32,
    sea_level: f32,
    v: [[f32; 3]; 3],
    rect: [u32; 4],
) {
    let area = (v[1][0] - v[0][0]) * (v[2][1] - v[0][1]) - (v[2][0] - v[0][0]) * (v[1][1] - v[0][1]);
    if area.abs() < 1e-9 {
        return;
    }
    let min_x = v[0][0].min(v[1][0]).min(v[2][0]);
    let max_x = v[0][0].max(v[1][0]).max(v[2][0]);
    let min_z = v[0][1].min(v[1][1]).min(v[2][1]);
    let max_z = v[0][1].max(v[1][1]).max(v[2][1]);
    let n = cells as f32;
    let lo = |v: f32| ((v / dx + 0.5 * n - 0.5).floor() as i32 - 1).max(0) as u32;
    let hi = |v: f32| ((v / dx + 0.5 * n - 0.5).ceil() as i32 + 1).clamp(0, i32::try_from(cells).unwrap_or(0) - 1) as u32;
    let (x0, y0, x1, y1) = (rect[0], rect[1], rect[2], rect[3]);
    let i0 = lo(min_x).max(x0);
    let i1 = hi(max_x).min(x1.saturating_sub(1));
    let j0 = lo(min_z).max(y0);
    let j1 = hi(max_z).min(y1.saturating_sub(1));
    if i0 > i1 || j0 > j1 {
        return;
    }
    let w = x1 - x0;
    for j in j0..=j1 {
        for i in i0..=i1 {
            let (px, pz) = crate::solids::cell_position(i, j, dx, cells);
            let e0 = (v[1][0] - v[0][0]) * (pz - v[0][1]) - (v[1][1] - v[0][1]) * (px - v[0][0]);
            let e1 = (v[2][0] - v[1][0]) * (pz - v[1][1]) - (v[2][1] - v[1][1]) * (px - v[1][0]);
            let e2 = (v[0][0] - v[2][0]) * (pz - v[2][1]) - (v[0][1] - v[2][1]) * (px - v[2][0]);
            let inside = (e0 >= 0.0 && e1 >= 0.0 && e2 >= 0.0) || (e0 <= 0.0 && e1 <= 0.0 && e2 <= 0.0);
            if !inside {
                continue;
            }
            let y = (e0 * v[2][2] + e1 * v[0][2] + e2 * v[1][2]) / area;
            let world = frame.to_world(Vec2::new(px, pz));
            let origin = crate::solids::bed_world(land, glam::DVec2::new(f64::from(world.x), f64::from(world.y))) - sea_level;
            let rel = y - origin;
            let k = ((j - y0) * w + (i - x0)) as usize;
            under[k] = under[k].min(rel);
            fixed[k] = fixed[k].min(-rel);
        }
    }
}
