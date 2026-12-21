//! The water that lies over a place, at rest and from above, and a square map of it for GPU grids round the camera
//! (water-river-flow.md RF-4 "the window"): level, depth, current, agitation, sea or not. Whatever water it is: the sea, a lake, a
//! river ribbon, a simulated network. Where waters lie over each other the one a swimmer would be in wins (`WaterQuery`'s order).

use std::sync::Arc;

use glam::{DVec2, Vec2};

use crate::window::Window;
use crate::WorldspaceWater;

/// Depth given where no ground is known (an interior, terrain not loaded): deep.
pub(crate) const UNKNOWN_DEPTH_M: f32 = 100.0; // tunables: const (format: a stand-in for "unknown", not a setting)
/// Depth of a texel with no water near.
const DRY_M: f32 = -100.0; // tunables: const (format: a stand-in for "no water")
/// Texels the level is carried out over dry ground, so that a bank lies where level and ground meet, not on a texel's edge.
const CARRIED: usize = 2; // tunables: const (maths: the reach of a linear read)

/// The water over one place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CoverSample {
    /// World Y at rest.
    pub level: f64,
    /// Level over ground, metres; below 0 = dry ground.
    pub depth: f32,
    /// World XZ, m/s.
    pub current: Vec2,
    /// Speed of the turbulence, m/s (`NetworkSample::agitation`).
    pub agitation: f32,
    /// Open sea: its waves lie on it.
    pub sea: bool,
}

/// One worldspace's water at rest, to read on any thread ([`WorldspaceWater::cover`]).
#[derive(Clone, Default)]
pub struct Cover(pub(crate) Arc<WorldspaceWater>);

impl Cover {
    /// [`WorldspaceWater::network_sample`] on this snapshot: the held water of its networks at `p` (a moving shore
    /// window's rim, `water-seams.md` J2).
    #[must_use]
    pub fn network_sample(&self, p: DVec2) -> Option<crate::NetworkSample> {
        self.0.network_sample(p)
    }
}

impl Cover {
    #[must_use]
    pub fn at(&self, p: DVec2) -> Option<CoverSample> {
        self.0.cover_at(p)
    }

    /// The map of the water over `window`; ground that goes through the waterline steeper than `steep` (metres up per metre) is a
    /// thing the water touches, as solids are ([`WorldspaceWater::set_solids`]): a rock, not a beach.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn map(&self, window: Window, steep: f32) -> CoverMap {
        let n = window.size as usize;
        let mut cells: Vec<Option<CoverSample>> = (0..window.size).flat_map(|z| (0..window.size).map(move |x| (x, z))).map(|(x, z)| self.at(window.centre(x, z))).collect();
        // Levels are kept from the first water found: a half float has centimetres over hundreds of metres.
        let base = cells.iter().flatten().find(|c| c.depth > 0.0).map_or(0.0, |c| c.level.round());
        // Over dry ground the level of the water beside it goes on, its depth then is below 0.
        let wet = |c: &Option<CoverSample>| c.is_some_and(|c| c.depth > 0.0);
        for _ in 0..CARRIED {
            let before = cells.clone();
            let held: Vec<bool> = before.iter().map(|c| wet(c) || c.is_some_and(|c| !c.sea)).collect();
            for (i, cell) in cells.iter_mut().enumerate().filter(|(i, _)| !held[*i]) {
                let (x, z) = (i % n, i / n);
                let beside = [(x > 0).then(|| i - 1), (x + 1 < n).then(|| i + 1), (z > 0).then(|| i - n), (z + 1 < n).then(|| i + n)];
                let mut sum = (0.0, Vec2::ZERO, 0.0f32, 0.0f64, false);
                for c in beside.into_iter().flatten().filter(|j| held[*j]).filter_map(|j| before[j]) {
                    sum = (sum.0 + c.level, sum.1 + c.current, sum.2 + c.agitation, sum.3 + 1.0, sum.4 || c.sea);
                }
                if sum.3 > 0.0 {
                    let level = sum.0 / sum.3;
                    let p = window.centre(x as u32, z as u32);
                    let depth = self.0.bed_at(p).map_or(-0.1, |bed| (level - bed) as f32).min(-1e-3);
                    *cell = Some(CoverSample { level, depth, current: sum.1 / sum.3 as f32, agitation: sum.2 / sum.3 as f32, sea: sum.4 });
                }
            }
        }
        let contact = self.contact(&window, &cells, f64::from(steep));
        let layers = [
            cells.iter().flat_map(|c| c.map_or([0.0, DRY_M, 0.0, 0.0], |c| [(c.level - base) as f32, c.depth, c.current.x, c.current.y])).collect(),
            cells.iter().zip(contact).flat_map(|(c, contact)| c.map_or([0.0; 4], |c| [c.agitation, f32::from(u8::from(c.sea)), contact, 0.0])).collect(),
        ];
        CoverMap { window, base, layers }
    }

    /// Per texel, how much of something solid goes through the waterline there, 0 to 1.
    #[allow(clippy::cast_possible_truncation)]
    fn contact(&self, window: &Window, cells: &[Option<CoverSample>], steep: f64) -> Vec<f32> {
        let n = window.size as usize;
        let water = |i: usize| cells[i].map(|c| (c.level, c.depth > 0.0));
        let mut contact = self.0.solids().map_or_else(|| vec![0.0; n * n], |s| s.edges(window, &water));
        let place = |i: usize| window.centre((i % n) as u32, (i / n) as u32);
        let wet = |i: usize| water(i).is_some_and(|w| w.1);
        for (i, j) in (0..n * n).flat_map(|i| [(i % n + 1 < n).then(|| (i, i + 1)), (i / n + 1 < n).then(|| (i, i + n))]).flatten().filter(|&(i, j)| wet(i) != wet(j)) {
            // The ground's fall from one to the other, and across.
            let (p, q) = (place(i), place(j));
            let fall = |a: DVec2, b: DVec2| Some((self.0.bed_at(b)? - self.0.bed_at(a)?) / a.distance(b));
            let (Some(along), Some(across)) = (fall(p, q), fall(p - (q - p).perp(), p + (q - p).perp())) else { continue };
            // All of it from half as steep again.
            let share = ((along.hypot(across) / steep.max(1e-3) - 1.0) * 2.0).clamp(0.0, 1.0) as f32;
            for k in [i, j] {
                contact[k] = contact[k].max(share);
            }
        }
        contact
    }
}

/// [`Cover::map`]: two layers of four values per texel, rows along X: (level over `base`, depth m, current x, z m/s) and
/// (agitation m/s, sea 0/1, solid edge at the waterline 0 to 1, 0).
#[derive(Clone, Debug, PartialEq)]
pub struct CoverMap {
    pub window: Window,
    /// World Y.
    pub base: f64,
    pub layers: [Vec<f32>; 2],
}

#[cfg(test)]
mod tests {
    use sf_coords::WorldPos;
    use sf_records::RecordId;
    use sf_world::WorldspaceId;

    use super::*;
    use crate::{BedHeights, RiverPoint, WaterBody, WaterKind, WaterShape, WaveTerms};

    /// Ground rising along X: 0 at x = 0, 0.1 m per metre.
    struct Beach;
    impl BedHeights for Beach {
        #[allow(clippy::cast_possible_truncation)]
        fn bed_height(&self, at: WorldPos) -> Option<f32> {
            Some((at.to_f64().x * 0.1) as f32)
        }
    }

    fn body(id: &str, kind: WaterKind, shape: WaterShape, priority: i32) -> WaterBody {
        WaterBody { id: RecordId::new(id), worldspace: WorldspaceId::new("w"), kind, shape, level: 0.0, priority, optics: None, waves: WaveTerms::for_kind(kind), flow: None }
    }

    #[test]
    fn the_map_holds_whatever_water_lies_there() {
        // A river 4 m wide running along Z at 1 m/s, 1 m down over 100 m, over the sea's beach.
        let point = |z: f64, height: f64| RiverPoint { center: DVec2::new(10.0, z), height, width: 4.0, flow_speed: 1.0, river_ness: 1.0 };
        let river = body("river", WaterKind::River, WaterShape::Ribbon { spline: vec![point(-50.0, 2.5), point(50.0, 1.5)] }, 5);
        let mut water = WorldspaceWater::new(vec![body("sea", WaterKind::Ocean, WaterShape::Infinite, 0), river]);
        let before = water.revision();
        water.set_bed(Some(Arc::new(Beach)));
        assert!(water.revision() > before);
        let cover = water.cover();
        let sea = cover.at(DVec2::new(-20.0, 0.0)).expect("sea");
        assert!(sea.sea && (sea.depth - 2.0).abs() < 1e-5 && sea.current == Vec2::ZERO && sea.agitation == 0.0);
        let river = cover.at(DVec2::new(10.0, 0.0)).expect("river");
        assert!(!river.sea && (river.level - 2.0).abs() < 1e-9 && (river.depth - 1.0).abs() < 1e-5 && (river.current.y - 1.0).abs() < 1e-5);
        assert!((river.agitation - (9.81f32 * 0.01).cbrt()).abs() < 1e-3, "{}", river.agitation);

        let window = Window::around(DVec2::ZERO, 0.5, 64);
        let map = cover.map(window, 1.0);
        let at = |x: f64| {
            let i = (32 * 64 + (0..64u32).find(|k| (window.centre(*k, 32).x - x).abs() < 0.26).unwrap() as usize) * 4;
            ([map.layers[0][i], map.layers[0][i + 1]], map.layers[1][i + 1])
        };
        assert!(map.layers.iter().flatten().all(|v| v.is_finite()));
        // The shore of the sea: depth goes through 0 where the ground does, on both sides of it.
        assert!(at(-0.4).0[1] > 0.0 && at(0.4).0[1] < 0.0 && at(-0.4).1 > 0.5);
        // Beside the river its level goes on, dry.
        let bank = at(12.2);
        assert!((f64::from(bank.0[0]) + map.base - 2.0).abs() < 0.1 && bank.0[1] < 0.0, "{bank:?}");
    }

    /// RF-4, foam against things: still sea over a beach (west-east), with a steep rock of the ground itself, a post of 0.3 m, a
    /// block, a wall in two tiles, a sill under water and a deck overhead.
    #[test]
    fn the_map_says_where_something_solid_goes_through_the_waterline() {
        use crate::solids::{Solid, SolidTile, SolidTiles};
        struct Coast;
        fn coast(p: DVec2) -> f64 {
            // A cone, 1.5 m up per metre, out of water 2 m deep; the beach 0.2 m per metre from x = 20 on.
            let rock = 1.0 - 1.5 * p.distance(DVec2::new(-20.0, -20.0));
            rock.max((p.x - 20.0).max(-10.0) * 0.2)
        }
        impl BedHeights for Coast {
            #[allow(clippy::cast_possible_truncation)]
            fn bed_height(&self, at: WorldPos) -> Option<f32> {
                let p = at.to_f64();
                Some(coast(DVec2::new(p.x, p.z)) as f32)
            }
        }
        let cuboid = |x: [f64; 2], y: [f64; 2], z: [f64; 2]| Solid {
            vertices: (0..8).map(|i| glam::DVec3::new(x[i & 1], y[i >> 1 & 1], z[i >> 2])).collect(),
            triangles: vec![[0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]],
        };
        let solids = Arc::new(vec![
            cuboid([5.1, 5.4], [-3.0, 1.0], [5.1, 5.4]),
            cuboid([-10.0, -6.0], [-3.0, 0.5], [10.0, 14.0]),
            cuboid([-2.0, 2.0], [-3.0, 0.5], [-12.0, -11.0]),
            cuboid([12.0, 14.0], [-3.0, -0.3], [-14.0, -12.0]),
            cuboid([12.0, 14.0], [0.6, 0.8], [5.0, 9.0]),
        ]);
        let mut water = WorldspaceWater::new(vec![body("sea", WaterKind::Ocean, WaterShape::Infinite, 0)]);
        water.set_bed(Some(Arc::new(Coast)));
        let before = water.revision();
        water.set_solids(Some(Arc::new(SolidTiles::new(Arc::new(move |at| Some(SolidTile::new(at, &solids, &|p| Some(coast(p)), 0.3)))))));
        assert!(water.revision() > before);
        let window = Window::around(DVec2::ZERO, 0.5, 160);
        let most = |map: &CoverMap, p: DVec2, r: f64| (0..160 * 160u32).filter(|i| window.centre(i % 160, i / 160).distance(p) < r).map(|i| map.layers[1][i as usize * 4 + 2]).fold(0.0, f32::max);
        let map = water.cover().map(window, 1.0);
        let at = |x: f64, z: f64, r: f64| most(&map, DVec2::new(x, z), r);
        let (post, block, wall, rock) = (at(5.25, 5.25, 0.8), at(-8.0, 10.0, 0.8), at(0.0, -11.5, 1.0), at(-20.0, -20.0, 1.5));
        println!("contact: post {post:.2}, block {block:.2}, wall {wall:.2}, rock {rock:.2}");
        assert!((0.3..=0.8).contains(&post), "a 0.3 m post in 0.5 m texels: {post}");
        assert!(block > 0.9 && wall > 0.9 && rock > 0.9);
        let none = [at(20.0, 0.0, 6.0), at(13.0, -13.0, 2.0), at(13.0, 7.0, 3.0), at(-8.0, 12.0, 0.8), at(5.25, 8.5, 1.5)];
        assert!(none.iter().all(|c| *c == 0.0), "the beach, the sill, under the deck, inside the block, open water: {none:?}");
        // The slope that makes a thing of the ground is the caller's.
        assert!(most(&water.cover().map(window, 2.0), DVec2::new(-20.0, -20.0), 1.5) < 1e-9);
        assert!(most(&water.cover().map(window, 0.1), DVec2::new(20.0, 0.0), 1.0) > 0.9);
    }
}
