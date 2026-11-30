//! The wanted-mip estimate: per draw and texture, the finest level the screen can resolve.
//!
//! Ported from `ByroRedux` `byroredux/src/texture_streamer.rs` `compute_wanted`,
//! `byroredux/src/render/camera.rs` `px_per_unit_at_unit_depth` and
//! `crates/renderer/src/mesh.rs` `uv_texel_density` / `bounding_sphere` (MIT, commit
//! `f7da2b3d6bdee6e9ba92615e474e1bbd3f8fbec2`; design `docs/engine/texture-streaming.md` §5).
//! Per instance:
//!
//! ```text
//! scale     = the largest axis scale of the model matrix
//! distance  = max(|camera − bound centre| − bound radius, near)
//! px_per_uv = (viewport_height / (2 · tan(fov_y / 2))) · world_per_uv · scale / distance
//! wanted    = clamp(floor(log2(texture_width / px_per_uv)), 0, floor_first)
//! ```
//!
//! A texture's wanted mip is the finest over its instances ([`merge_wanted`]); one seen only by
//! secondary rays is wanted one level coarser. The host walks its draws (the Bevy plugin: visible
//! mesh entities) and calls [`wanted_level`]; this module is the maths only.

use std::collections::HashMap;
use std::hash::BuildHasher;

use super::registry::TextureHandle;
use super::residency::{WantedCase, WantedMip};

/// `ByroRedux`'s minimum distance (`.max(0.1)` in `compute_wanted`): a camera inside a bound still
/// gets a finite estimate. A guard against division by zero, not a quality knob.
const NEAR_DISTANCE: f32 = 0.1; // tunables: const (division guard)

/// Pixels one world unit at unit depth covers: `height / (2 · tan(fov_y / 2))`.
#[allow(clippy::cast_precision_loss)] // a pixel height is far below 2^23
pub fn px_per_unit_at_unit_depth(height: u32, fov_y: f32) -> f32 {
    height as f32 * 0.5 / (fov_y * 0.5).tan().max(1.0e-4)
}

/// One draw as the estimate sees it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WantedDraw {
    /// World-space bound centre and radius (the mesh's object-space sphere through the model
    /// matrix: centre transformed, radius times `scale`).
    pub centre: [f32; 3],
    pub radius: f32,
    /// Largest axis scale of the model matrix.
    pub scale: f32,
    /// The mesh's object-space length per UV unit ([`uv_texel_density`]).
    pub world_per_uv: f32,
    pub case: WantedCase,
}

impl WantedDraw {
    /// Distance from `camera` to the bound's surface, at least the near guard.
    pub fn distance(&self, camera: [f32; 3]) -> f32 {
        let d = (0..3).map(|i| (self.centre[i] - camera[i]).powi(2)).sum::<f32>().sqrt();
        (d - self.radius).max(NEAR_DISTANCE)
    }
}

/// The wanted level of a texture of level-0 edge `width` on `draw` seen from `camera`, with the
/// view's `px_per_unit` ([`px_per_unit_at_unit_depth`]); one level coarser for a secondary-ray-only
/// case. Not clamped to the floor (the registry clamps).
pub fn wanted_level(draw: &WantedDraw, camera: [f32; 3], px_per_unit: f32, width: u32) -> WantedMip {
    let distance = draw.distance(camera);
    let px_per_uv = px_per_unit * draw.world_per_uv * draw.scale / distance;
    #[allow(clippy::cast_precision_loss)] // a texel edge is far below 2^23
    let ratio = width as f32 / px_per_uv.max(1.0e-6);
    // `ratio` is finite and > 1 here, so its floored log2 fits a u32.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let mut level = if ratio > 1.0 { ratio.log2().floor() as u32 } else { 0 };
    if draw.case == WantedCase::TlasOnly {
        level += 1;
    }
    WantedMip { level, case: draw.case, distance }
}

/// Fold one instance's wanted mip into `out`: the finest level (and best case) wins, the distance
/// is the nearest (`ByroRedux` `compute_wanted`'s `want` closure).
pub fn merge_wanted<S: BuildHasher>(out: &mut HashMap<TextureHandle, WantedMip, S>, handle: TextureHandle, w: WantedMip) {
    out.entry(handle)
        .and_modify(|cur| {
            if (w.level, w.case) < (cur.level, cur.case) {
                cur.level = w.level;
                cur.case = w.case;
            }
            cur.distance = cur.distance.min(w.distance);
        })
        .or_insert(w);
}

/// The object-space length one UV unit covers over a triangle list: the square root of the
/// summed object-space triangle area over the summed UV-space area (UV channel 0), Unreal's
/// "texel world size" per unit UV. `None` when the UVs span no area. Indices past the vertex
/// count are skipped.
pub fn uv_texel_density(positions: &[[f32; 3]], uvs: &[[f32; 2]], indices: &[u32]) -> Option<f32> {
    let (mut world, mut uv) = (0.0f64, 0.0f64);
    for tri in indices.as_chunks::<3>().0 {
        let get = |i: u32| Some((positions.get(i as usize)?, uvs.get(i as usize)?));
        let (Some((pa, ta)), Some((pb, tb)), Some((pc, tc))) = (get(tri[0]), get(tri[1]), get(tri[2])) else {
            continue;
        };
        let e1 = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]];
        let e2 = [pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]];
        let cross = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
        world += f64::from((cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt()) * 0.5;
        let (u1, v1) = (tb[0] - ta[0], tb[1] - ta[1]);
        let (u2, v2) = (tc[0] - ta[0], tc[1] - ta[1]);
        uv += f64::from((u1 * v2 - u2 * v1).abs()) * 0.5;
    }
    #[allow(clippy::cast_possible_truncation)]
    (uv > 1e-12 && world > 0.0).then(|| (world / uv).sqrt() as f32)
}

/// Object-space bounding sphere `[cx, cy, cz, r]` of `positions`: the AABB centre and the
/// farthest vertex from it. `None` for no vertices.
pub fn bounding_sphere(positions: &[[f32; 3]]) -> Option<[f32; 4]> {
    let first = *positions.first()?;
    let (min, max) = positions.iter().fold((first, first), |(lo, hi), p| {
        ([lo[0].min(p[0]), lo[1].min(p[1]), lo[2].min(p[2])], [hi[0].max(p[0]), hi[1].max(p[1]), hi[2].max(p[2])])
    });
    let c = [f32::midpoint(min[0], max[0]), f32::midpoint(min[1], max[1]), f32::midpoint(min[2], max[2])];
    let radius = positions
        .iter()
        .map(|p| ((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2) + (p[2] - c[2]).powi(2)).sqrt())
        .fold(0.0f32, f32::max);
    Some([c[0], c[1], c[2], radius])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 1 m quad mapped to the whole UV square: one UV unit is 1 m; a 2 m quad on it is 2 m.
    #[test]
    fn texel_density_is_world_length_per_uv_unit() {
        let quad = |s: f32| [[0.0, 0.0, 0.0], [s, 0.0, 0.0], [s, s, 0.0], [0.0, s, 0.0]];
        let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let idx = [0, 1, 2, 0, 2, 3];
        assert!((uv_texel_density(&quad(1.0), &uv, &idx).unwrap() - 1.0).abs() < 1e-6);
        assert!((uv_texel_density(&quad(2.0), &uv, &idx).unwrap() - 2.0).abs() < 1e-6);
        // Degenerate UVs span no area; out-of-range indices are skipped.
        assert_eq!(uv_texel_density(&quad(1.0), &[[0.5, 0.5]; 4], &idx), None);
        assert_eq!(uv_texel_density(&quad(1.0), &uv, &[0, 1, 9]), None);
    }

    #[test]
    fn bounding_sphere_is_aabb_centre_and_farthest_vertex() {
        let s = bounding_sphere(&[[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0]]).unwrap();
        assert_eq!(&s[..3], &[1.0, 1.0, 0.0]);
        assert!((s[3] - 2f32.sqrt()).abs() < 1e-6);
        assert_eq!(bounding_sphere(&[]), None);
    }

    /// The texel-per-pixel rule: a 4096-texel texture on a 1 m-per-UV surface, 1080 px tall at
    /// 90° fov (540 px per m at 1 m), wants `floor(log2(4096·d/540))`: level 0 within 0.26 m, one
    /// level coarser for each doubling of the distance.
    #[test]
    fn wanted_level_halves_with_each_doubling_of_distance() {
        let ppu = px_per_unit_at_unit_depth(1080, std::f32::consts::FRAC_PI_2);
        assert!((ppu - 540.0).abs() < 1e-2);
        let at = |d: f32, case| {
            let draw = WantedDraw { centre: [0.0, 0.0, d], radius: 0.0, scale: 1.0, world_per_uv: 1.0, case };
            wanted_level(&draw, [0.0; 3], ppu, 4096).level
        };
        assert_eq!(at(0.25, WantedCase::Drawn), 0);
        assert_eq!(at(1.0, WantedCase::Drawn), 2);
        assert_eq!(at(2.0, WantedCase::Drawn), 3);
        assert_eq!(at(4.0, WantedCase::Drawn), 4);
        assert_eq!(at(4.0, WantedCase::TlasOnly), 5, "secondary rays: one coarser");
        // A bound's radius brings its surface nearer: 5 m away with a 1 m radius is 4 m.
        let near = WantedDraw { centre: [0.0, 0.0, 5.0], radius: 1.0, scale: 1.0, world_per_uv: 1.0, case: WantedCase::Drawn };
        assert_eq!(wanted_level(&near, [0.0; 3], ppu, 4096).level, 4);
    }

    /// The finest level over instances wins; the nearest distance is kept.
    #[test]
    fn merge_keeps_the_finest_level_and_nearest_distance() {
        let mut out = HashMap::new();
        merge_wanted(&mut out, 1, WantedMip { level: 3, case: WantedCase::Drawn, distance: 2.0 });
        merge_wanted(&mut out, 1, WantedMip { level: 1, case: WantedCase::TlasOnly, distance: 9.0 });
        merge_wanted(&mut out, 1, WantedMip { level: 1, case: WantedCase::Drawn, distance: 5.0 });
        assert_eq!(out[&1], WantedMip { level: 1, case: WantedCase::Drawn, distance: 2.0 });
    }
}
