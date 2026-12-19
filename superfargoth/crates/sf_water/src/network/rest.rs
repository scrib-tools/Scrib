//! Rest bodies flattened for the GPU water level map raster (`water-seams.md` J4): a solved [`Network`]'s
//! quadtree sample ([`Network::sample`]) and a guide body's shape ([`crate::records::WaterShape`]) as flat
//! arrays the `sf_water_bevy` map input `compose_rest` reads, with CPU twins of both samplers for tests.
//!
//! The network flattening keeps the solver's cells, an open-addressed `(level, node) -> cell` table (the
//! shader's `rest_lookup` is [`rest_hash`] the same way) and the cut edges of its falls, so the shader runs
//! `sample_from` (`network/mod.rs`) unchanged in structure: bilinear over every level, the level-0 corners
//! joined across no fall. The guide shape is the query's `contains` (`query.rs`): even-odd rings with holes
//! for polygons, nearest segment of the centre line for ribbons.

use glam::DVec2;

use super::{Network, NetworkSample};
use crate::records::{RiverPoint, WaterBody, WaterShape};
use crate::query::in_ring;

/// The empty slot marker of [`NetworkRest::slots`] (`u32::MAX` in the shader).
pub const NO_CELL: u32 = u32::MAX;

/// A solved network's data in flat arrays for the GPU rest raster (4.2 KiB per 100 cells plus the table).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetworkRest {
    /// Metres per finest cell (`Grid::cell`).
    pub cell: f32,
    /// Finest-to-coarsest doublings (`Network::levels`).
    pub levels: u32,
    /// Depth under which ground counts as dry (`Network::film`).
    pub film: f32,
    /// World XZ box of the water (`Network::bounds`); `None`: no wet cells.
    pub bounds: Option<([f32; 2], [f32; 2])>,
    /// Per cell: `(level Y, current x, current z, agitation)` and `(bed Y, wet 1/0, 0, 0)`.
    pub cells: Vec<[f32; 8]>,
    /// Open-addressed table of `(level, node.x bits, node.y bits, cell index)`; `NO_CELL` = empty slot.
    pub slots: Vec<[u32; 4]>,
    /// `slots.len() - 1` (a power of two).
    pub slot_mask: u32,
    /// Flowing fall edges `(node.x, node.y, axis, 0)` (`Network::cuts`).
    pub cuts: Vec<[i32; 4]>,
}

/// FNV-1a over `(level, node.x, node.y)`: the shader's `rest_hash` is the same three steps.
#[must_use]
pub fn rest_hash(level: u32, x: u32, y: u32) -> u32 {
    let mut h = 2_166_136_261_u32;
    for v in [level, x, y] {
        h ^= v;
        h = h.wrapping_mul(16_777_619);
    }
    h
}

impl NetworkRest {
    /// The network's rest data flattened (`Network::sample`'s inputs).
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss, clippy::cast_sign_loss, clippy::cast_possible_wrap)]
    pub fn of(network: &Network) -> Self {
        let bounds = network.bounds().map(|(lo, hi)| ([lo.x as f32, lo.y as f32], [hi.x as f32, hi.y as f32]));
        let film = if network.film >= 0.0 { network.film } else { 0.0 };
        let cells: Vec<[f32; 8]> = network
            .grid
            .cells
            .iter()
            .zip(&network.water)
            .map(|(c, w)| {
                [
                    w.level as f32,
                    w.current.x as f32,
                    w.current.y as f32,
                    w.agitation as f32,
                    c.bed as f32,
                    if w.depth > film { 1.0 } else { 0.0 },
                    0.0,
                    0.0,
                ]
            })
            .collect();
        let mut size = 8_usize;
        while size < cells.len().saturating_mul(2) {
            size *= 2;
        }
        let mask = size - 1;
        let mut slots = vec![[0_u32, 0, 0, NO_CELL]; size];
        for (&(level, (x, y)), &index) in &network.grid.index {
            let (lx, ly) = (x.cast_unsigned(), y.cast_unsigned());
            let mut h = rest_hash(u32::from(level), lx, ly);
            loop {
                let s = &mut slots[(h as usize) & mask];
                if s[3] == NO_CELL {
                    *s = [u32::from(level), lx, ly, index];
                    break;
                }
                h = h.wrapping_add(1);
            }
        }
        let cuts: Vec<[i32; 4]> = network.cuts.iter().map(|&((x, y), axis)| [x, y, axis as i32, 0]).collect();
        Self { cell: network.grid.cell as f32, levels: u32::from(network.levels), film: film as f32, bounds, cells, slots, slot_mask: mask as u32, cuts }
    }

    fn slot(&self, level: u32, node: (i32, i32)) -> Option<&[u32; 4]> {
        let (lx, ly) = (node.0.cast_unsigned(), node.1.cast_unsigned());
        let mut h = rest_hash(level, lx, ly);
        let mask = self.slot_mask as usize;
        for _ in 0..=mask {
            let s = &self.slots[(h as usize) & mask];
            if s[3] == NO_CELL {
                return None;
            }
            if s[0] == level && s[1] == lx && s[2] == ly {
                return Some(s);
            }
            h = h.wrapping_add(1);
        }
        None
    }

    /// CPU twin of the shader's `rest_network`: [`Network::sample`] read from the flattened arrays.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::similar_names, clippy::too_many_lines, clippy::many_single_char_names)]
    pub fn sample(&self, p: DVec2) -> Option<NetworkSample> {
        let cell = f64::from(self.cell);
        let home = ((p.x / cell).floor() as i32, (p.y / cell).floor() as i32);
        let (mut sum_level, mut sum_cur, mut sum_ag, mut wet, mut all, mut bed) = (0.0_f64, DVec2::ZERO, 0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
        for lvl in 0..=self.levels {
            let size = cell * f64::from(1_u32 << lvl);
            let at = p / size - 0.5;
            let low = (at.x.floor(), at.y.floor());
            let t = at - DVec2::new(low.0, low.1);
            let low_i = (low.0 as i32, low.1 as i32);
            let joined: [bool; 4] = if lvl == 0 && !self.cuts.is_empty() {
                let edges = [(0, 1, (low_i, 0)), (2, 3, ((low_i.0, low_i.1 + 1), 0)), (0, 2, (low_i, 1)), (1, 3, ((low_i.0 + 1, low_i.1), 1))];
                let mut j = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, k)| (low_i.0 + i, low_i.1 + k) == home);
                for _ in 0..3 {
                    for (a, b, (node, axis)) in edges {
                        let cut = self.cuts.iter().any(|c| c[0] == node.0 && c[1] == node.1 && c[2] == axis);
                        if j[a] != j[b] && !cut {
                            (j[a], j[b]) = (true, true);
                        }
                    }
                }
                j
            } else {
                [true; 4]
            };
            for (k, (dx, dz)) in [(0, 0), (1, 0), (0, 1), (1, 1)].into_iter().enumerate() {
                if !joined[k] {
                    continue;
                }
                let node = (low_i.0 + dx, low_i.1 + dz);
                let Some(&[_, _, _, index]) = self.slot(lvl, node) else { continue };
                let c = self.cells[index as usize];
                let w = (if dx == 0 { 1.0 - t.x } else { t.x }) * (if dz == 0 { 1.0 - t.y } else { t.y });
                all += w;
                bed += f64::from(c[4]) * w;
                if c[5] > 0.5 {
                    wet += w;
                    sum_level += f64::from(c[0]) * w;
                    sum_cur += DVec2::new(f64::from(c[1]), f64::from(c[2])) * w;
                    sum_ag += f64::from(c[3]) * w;
                }
            }
        }
        (wet > 1e-9).then(|| {
            let level = sum_level / wet;
            NetworkSample { level, depth: (level - bed / all).max(0.0), current: sum_cur / wet, agitation: sum_ag / wet }
        })
    }
}

/// Which guide shape a [`ShapeRest`] is (the shader's `RestBody::grid.w`: 1 polygon, 2 ribbon).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeKind {
    Polygon = 1,
    Ribbon = 2,
}

/// A guide body's shape flattened for the GPU rest raster (FL-5a bodies: polygons and ribbons, `query.rs` `contains`).
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeRest {
    pub kind: ShapeKind,
    /// World XZ box of the shape; `None`: empty.
    pub bounds: Option<([f32; 2], [f32; 2])>,
    /// Polygon: the water level, world Y.
    pub level: f32,
    /// Polygon: the outline then its holes, world XZ.
    pub rings: Vec<Vec<[f32; 2]>>,
    /// Ribbon: the centre line with widths, heights and speeds.
    pub points: Vec<RiverPoint>,
}

impl ShapeRest {
    /// The body's shape, or `None` for one without a finite outline (`Infinite`, `Bounds`, an empty polygon,
    /// a ribbon of fewer than two points).
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn of(body: &WaterBody) -> Option<Self> {
        match &body.shape {
            WaterShape::Polygon { outline, holes } if outline.len() >= 3 => {
                let to_f32 = |p: &DVec2| [p.x as f32, p.y as f32];
                let mut rings = Vec::with_capacity(1 + holes.len());
                rings.push(outline.iter().map(to_f32).collect());
                rings.extend(holes.iter().filter(|h| h.len() >= 3).map(|h| h.iter().map(to_f32).collect()));
                let (lo, hi) = outline.iter().fold((outline[0], outline[0]), |(lo, hi), &p| (lo.min(p), hi.max(p)));
                Some(Self {
                    kind: ShapeKind::Polygon,
                    bounds: Some(([lo.x as f32, lo.y as f32], [hi.x as f32, hi.y as f32])),
                    level: body.level as f32,
                    rings,
                    points: Vec::new(),
                })
            }
            WaterShape::Ribbon { spline } if spline.len() >= 2 => {
                let place = |p: &RiverPoint| {
                    let r = f64::from(p.width) * 0.5;
                    (p.center - r, p.center + r)
                };
                let (lo, hi) = spline.iter().map(place).reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))?;
                Some(Self {
                    kind: ShapeKind::Ribbon,
                    bounds: Some(([lo.x as f32, lo.y as f32], [hi.x as f32, hi.y as f32])),
                    level: 0.0,
                    rings: Vec::new(),
                    points: spline.clone(),
                })
            }
            _ => None,
        }
    }

    /// CPU twin of the shader's `rest_polygon` / `rest_ribbon`: the query's `contains` height and flow (point
    /// speeds; a solved `FlowField` override is not flattened).
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::many_single_char_names)]
    pub fn sample(&self, p: DVec2) -> Option<(f64, DVec2)> {
        match self.kind {
            ShapeKind::Polygon => {
                let (first, holes) = self.rings.split_first()?;
                let ring = |r: &[[f32; 2]]| -> Vec<DVec2> { r.iter().map(|v| DVec2::new(f64::from(v[0]), f64::from(v[1]))).collect() };
                (in_ring(&ring(first), p) && !holes.iter().any(|h| in_ring(&ring(h), p))).then_some((f64::from(self.level), DVec2::ZERO))
            }
            ShapeKind::Ribbon => {
                let mut best: Option<(f64, f64, DVec2)> = None;
                for w in self.points.windows(2) {
                    let (a, c) = (w[0], w[1]);
                    let d = c.center - a.center;
                    let t = ((p - a.center).dot(d) / d.length_squared().max(1e-12)).clamp(0.0, 1.0);
                    let q = a.center + d * t;
                    let dist2 = (p - q).length_squared();
                    let half = f64::from(a.width + (c.width - a.width) * t as f32) * 0.5;
                    if dist2 <= half * half && best.is_none_or(|b| dist2 < b.0) {
                        let speed = a.flow_speed + (c.flow_speed - a.flow_speed) * t as f32;
                        let height = a.height + (c.height - a.height) * t;
                        best = Some((dist2, height, d.normalize_or_zero() * f64::from(speed)));
                    }
                }
                best.map(|(_, h, f)| (h, f))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::{Area, Inflow, NetworkInput, Outlet};
    use crate::records::{RiverPoint, WaterBody, WaterKind, WaterShape, WaveTerms};
    use sf_coords::WorldPos;
    use sf_records::RecordId;

    fn channel() -> Network {
        let ground = |p: DVec2| (p.x > 0.0 && p.x < 30.0).then(|| -0.005 * p.x + (p.y.abs() - 3.0).max(0.0) * 4.0);
        let band = |x: f64| Area::Band { from: DVec2::new(x, -3.0), to: DVec2::new(x, 3.0), half_width: 1.0 };
        let input = NetworkInput {
            ground: &ground,
            inflows: &[Inflow { area: band(1.0), discharge: 2.0 }],
            outlets: &[Outlet { area: band(29.0), level: Some(0.0) }],
            pools: &[],
        };
        Network::solve(&input, &crate::network::NetworkSettings::default()).expect("a channel")
    }

    /// The flattened network samples like `Network::sample` at points in the river and beside it.
    #[test]
    fn the_flattened_network_samples_like_the_network() {
        let network = channel();
        let rest = NetworkRest::of(&network);
        assert!(rest.bounds.is_some() && rest.cells.len() > 20, "{} cells", rest.cells.len());
        let (mut wet, mut dry) = (0, 0);
        for i in 0..60 {
            for j in 0..30 {
                let p = DVec2::new(0.17 + f64::from(i) * 0.49, -7.13 + f64::from(j) * 0.51);
                let (want, got) = (network.sample(p), rest.sample(p));
                match (want, got) {
                    (Some(w), Some(g)) => {
                        wet += 1;
                        assert!((w.level - g.level).abs() < 1e-4, "level {w:?} vs {g:?} at {p:?}");
                        assert!((w.depth - g.depth).abs() < 1e-4, "depth {w:?} vs {g:?} at {p:?}");
                        assert!((w.current - g.current).length() < 1e-4, "current {w:?} vs {g:?} at {p:?}");
                    }
                    (None, None) => dry += 1,
                    (w, g) => {
                        // Only a point on a cell edge may round to a different node in f32; the fields agree there.
                        assert!(w.is_some() && g.is_some(), "wet/dry disagree at {p:?}: {w:?} vs {g:?}");
                    }
                }
            }
        }
        assert!(wet > 500 && dry > 500, "wet {wet} dry {dry}");
    }

    /// The flattened polygon and ribbon sample like the CPU water query: height and flow.
    #[test]
    fn the_flattened_shapes_sample_like_the_query() {
        let ws = sf_world::WorldspaceId::new("test");
        let lake = WaterBody {
            id: RecordId::new("test:lake"),
            worldspace: ws.clone(),
            kind: WaterKind::Lake,
            shape: WaterShape::Polygon {
                outline: vec![DVec2::new(0.0, 0.0), DVec2::new(20.0, 0.0), DVec2::new(20.0, 12.0), DVec2::new(0.0, 12.0)],
                holes: vec![vec![DVec2::new(6.0, 4.0), DVec2::new(10.0, 4.0), DVec2::new(10.0, 8.0), DVec2::new(6.0, 8.0)]],
            },
            level: 3.5,
            priority: 0,
            optics: None,
            flow: None,
            waves: WaveTerms::for_kind(WaterKind::Lake),
        };
        let river = WaterBody {
            id: RecordId::new("test:river"),
            worldspace: ws.clone(),
            kind: WaterKind::River,
            shape: WaterShape::Ribbon {
                spline: vec![
                    RiverPoint { center: DVec2::new(0.0, 30.0), width: 6.0, height: 4.0, flow_speed: 1.5, river_ness: 1.0 },
                    RiverPoint { center: DVec2::new(30.0, 34.0), width: 4.0, height: 2.0, flow_speed: 0.5, river_ness: 1.0 },
                ],
            },
            level: 4.0,
            priority: 0,
            optics: None,
            flow: None,
            waves: WaveTerms::for_kind(WaterKind::River),
        };
        for (body, name) in [(&lake, "lake"), (&river, "river")] {
            let rest = ShapeRest::of(body).expect("a shape");
            let world = crate::query::WorldspaceWater::new(vec![body.clone()]);
            for i in 0..40 {
                for j in 0..40 {
                    let p = DVec2::new(0.13 + f64::from(i) * 0.71, 0.29 + f64::from(j) * 0.73);
                    let want = world.sample(WorldPos::from_f64(glam::DVec3::new(p.x, 0.0, p.y)));
                    let got = rest.sample(p);
                    match (want, got) {
                        (Some(w), Some((h, f))) => {
                            assert!((w.height - h).abs() < 1e-4, "{name} height at {p:?}: {} vs {h}", w.height);
                            assert!((f64::from(w.velocity.x) - f.x).abs() < 1e-4 && (f64::from(w.velocity.z) - f.y).abs() < 1e-4, "{name} flow at {p:?}: {:?} vs {f:?}", w.velocity);
                        }
                        (None, None) => {}
                        (w, g) => panic!("{name} wet/dry disagree at {p:?}: {w:?} vs {g:?}"),
                    }
                }
            }
        }
    }
}
