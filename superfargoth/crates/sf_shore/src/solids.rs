//! Top-down map of the level's static solids: a port of Swash `src/sim/SolidMap.ts` at `339d120` (MIT) and the
//! resting-body rule of `src/physics/Physics.ts:365` on the CPU (`shore-sim.md` "Local frame and placement" and
//! "S1b design" decision 6).
//!
//! Swash draws every static body top-down into an `rgba16float` texture: colour by maximum, alpha by minimum,
//! clear `(-1000, -1000, -1000, 1000)` (`SolidMap.ts:15-30,52,63`). A body that rests on the ground writes
//! `(y, y, -1000, y)`: its top is bed and its underside stays in the alpha (a grounded foot can still have open
//! space under its projecting sides); one held above the ground writes `(y, -1000, -y, y)`: its top presses the
//! water where the water reaches it and water flows under its bottom (`water.wgsl:73-110`). Here the level's
//! `Object`s are rasterised at cell centres with the same per-cell rule; Swash's render pass for moving bodies
//! comes with S7.

use glam::{DVec2, Vec2, Vec3};
use sf_level::{Land, Level};

use crate::frame::ShoreFrame;

/// A body rests when its bottom is within this distance of the bed under its footprint centre, m (`Physics.ts:365`
/// "settled"; fixed bodies rest). // tunables: const (the settling rule of the raster, not a trade-off)
pub const REST_GAP: f32 = 0.03;
/// Colour what no solid covers (`SolidMap.ts:52`). // tunables: const (format: the stand-in of `prepare` in water.wgsl)
pub const CLEAR: [f32; 4] = [-1000.0, -1000.0, -1000.0, 1000.0];

/// The level's static solids rasterised to `cells` x `cells` cells (`rgba16float`: top, resting top, negated moving
/// bottom, bottom).
#[derive(Clone, Debug, PartialEq)]
pub struct SolidMap {
    pub cells: u32,
    /// Four `u16` half-floats per cell, row-major (j then i), as uploaded to the `solids` texture.
    pub pixels: Vec<u16>,
}

/// Cell centre in the square's local frame, m (`cell_position`, `water.wgsl:47-49`).
#[must_use]
pub fn cell_position(i: u32, j: u32, dx: f32, cells: u32) -> (f32, f32) {
    let n = cells as f32;
    ((i as f32 + 0.5 - 0.5 * n) * dx, (j as f32 + 0.5 - 0.5 * n) * dx)
}

/// IEEE half from f32 (normal range, rounded to nearest even; no `half` dependency).
#[must_use]
pub fn f16_bits(x: f32) -> u16 {
    let b = x.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let exp = (b >> 23) as i32 & 0xFF;
    if x == 0.0 || exp <= 127 - 15 {
        return sign;
    }
    let mut e = exp - 127 + 15;
    if e >= 31 {
        return sign | 0x7C00;
    }
    let mut mant = ((b >> 13) & 0x3FF) as u16;
    let round = b & 0x1FFF;
    if round > 0x1000 || (round == 0x1000 && (mant & 1) == 1) {
        mant += 1;
        if mant == 0x400 {
            mant = 0;
            e += 1;
            if e >= 31 {
                return sign | 0x7C00;
            }
        }
    }
    sign | ((e as u16) << 10) | mant
}

/// Bed height of the level's land (rocks included; `height` beyond the plain; 0 without land), world Y.
#[must_use]
pub fn bed_world(land: Option<&Land>, p: DVec2) -> f32 {
    land.map_or(0.0, |l| l.ground(p).unwrap_or_else(|| l.height(p)) as f32)
}

impl SolidMap {
    /// Rasterises `level`'s objects top-down into the square's `cells` grid (`SolidMap.ts:15-30,52,63`; decision 6).
    #[must_use]
    pub fn raster(level: &Level, frame: &ShoreFrame, cells: u32, dx: f32, sea_level: f32) -> Self {
        let n = cells as usize;
        let mut map = vec![CLEAR; n * n];
        let land = level.land.as_ref();
        for object in &level.objects {
            let centre = DVec2::new(f64::from(object.at.x), f64::from(object.at.z));
            let bed = bed_world(land, centre);
            let rests = (object.at.y - bed).abs() <= REST_GAP;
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
                raster_triangle(&mut map, cells, dx, rests, v);
            }
        }
        let pixels: Vec<u16> = map.iter().flat_map(|c| c.map(f16_bits)).collect();
        Self { cells, pixels }
    }

    /// Rasterises `level`'s objects into one strip rectangle `rect` `[x0, y0, x1, y1]` (exclusive end) of the
    /// `cells` grid (`shore-sim.md` D3): the pixels of the rect, row-major, four `u16` half-floats per cell.
    #[must_use]
    pub fn raster_rect(level: &Level, frame: &ShoreFrame, cells: u32, dx: f32, sea_level: f32, rect: [u32; 4]) -> Vec<u16> {
        let (x0, y0, x1, y1) = (rect[0], rect[1], rect[2], rect[3]);
        let w = x1.saturating_sub(x0);
        let h = y1.saturating_sub(y0);
        if w == 0 || h == 0 {
            return Vec::new();
        }
        let mut map = vec![CLEAR; (w * h) as usize];
        let land = level.land.as_ref();
        for object in &level.objects {
            let centre = DVec2::new(f64::from(object.at.x), f64::from(object.at.z));
            let bed = bed_world(land, centre);
            let rests = (object.at.y - bed).abs() <= REST_GAP;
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
                raster_triangle_rect(&mut map, cells, dx, rests, v, rect);
            }
        }
        map.iter().flat_map(|c| c.map(f16_bits)).collect()
    }

    /// The map as rgba16float bytes, row-major.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        self.pixels.iter().flat_map(|b| b.to_le_bytes()).collect()
    }
}

/// One triangle into a strip rectangle's local map (row-major over the rect): the same top-down fill as
/// [`raster_triangle`], only cells inside `rect` are visited.
#[allow(clippy::too_many_arguments, clippy::cast_possible_truncation)]
fn raster_triangle_rect(map: &mut [[f32; 4]], cells: u32, dx: f32, rests: bool, v: [[f32; 3]; 3], rect: [u32; 4]) {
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
            let (px, pz) = cell_position(i, j, dx, cells);
            let e0 = (v[1][0] - v[0][0]) * (pz - v[0][1]) - (v[1][1] - v[0][1]) * (px - v[0][0]);
            let e1 = (v[2][0] - v[1][0]) * (pz - v[1][1]) - (v[2][1] - v[1][1]) * (px - v[1][0]);
            let e2 = (v[0][0] - v[2][0]) * (pz - v[2][1]) - (v[0][1] - v[2][1]) * (px - v[2][0]);
            let inside = (e0 >= 0.0 && e1 >= 0.0 && e2 >= 0.0) || (e0 <= 0.0 && e1 <= 0.0 && e2 <= 0.0);
            if !inside {
                continue;
            }
            let y = (e0 * v[2][2] + e1 * v[0][2] + e2 * v[1][2]) / area;
            let (colour, alpha) = if rests { ([y, y, -1000.0, y], y) } else { ([y, -1000.0, -y, y], y) };
            let cell = &mut map[((j - y0) * w + (i - x0)) as usize];
            for k in 0..3 {
                cell[k] = cell[k].max(colour[k]);
            }
            cell[3] = cell[3].min(alpha);
        }
    }
}

/// One triangle in the square's local frame: `[x, z, y over the still sea]` per vertex; top-down fill at cell
/// centres (`SolidMap.ts` rasteriser, colour max / alpha min).
pub(crate) fn raster_triangle(map: &mut [[f32; 4]], cells: u32, dx: f32, rests: bool, v: [[f32; 3]; 3]) {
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
            let (px, pz) = cell_position(i, j, dx, cells);
            let e0 = (v[1][0] - v[0][0]) * (pz - v[0][1]) - (v[1][1] - v[0][1]) * (px - v[0][0]);
            let e1 = (v[2][0] - v[1][0]) * (pz - v[1][1]) - (v[2][1] - v[1][1]) * (px - v[1][0]);
            let e2 = (v[0][0] - v[2][0]) * (pz - v[2][1]) - (v[0][1] - v[2][1]) * (px - v[2][0]);
            let inside = (e0 >= 0.0 && e1 >= 0.0 && e2 >= 0.0) || (e0 <= 0.0 && e1 <= 0.0 && e2 <= 0.0);
            if !inside {
                continue;
            }
            let y = (e0 * v[2][2] + e1 * v[0][2] + e2 * v[1][2]) / area;
            let (colour, alpha) = if rests {
                ([y, y, -1000.0, y], y)
            } else {
                ([y, -1000.0, -y, y], y)
            };
            let cell = &mut map[(j * cells + i) as usize];
            for k in 0..3 {
                cell[k] = cell[k].max(colour[k]);
            }
            cell[3] = cell[3].min(alpha);
        }
    }
}
