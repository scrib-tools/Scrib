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
    #[must_use]
    pub fn at(&self, p: DVec2) -> Option<CoverSample> {
        self.0.cover_at(p)
    }

    /// The map of the water over `window`.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn map(&self, window: Window) -> CoverMap {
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
        let layers = [
            cells.iter().flat_map(|c| c.map_or([0.0, DRY_M, 0.0, 0.0], |c| [(c.level - base) as f32, c.depth, c.current.x, c.current.y])).collect(),
            cells.iter().flat_map(|c| c.map_or([0.0; 4], |c| [c.agitation, f32::from(u8::from(c.sea)), 0.0, 0.0])).collect(),
        ];
        CoverMap { window, base, layers }
    }
}

/// [`Cover::map`]: two layers of four values per texel, rows along X: (level over `base`, depth m, current x, z m/s) and
/// (agitation m/s, sea 0/1, 0, 0).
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
        let map = cover.map(window);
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
}
