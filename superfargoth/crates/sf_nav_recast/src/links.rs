//! Off-mesh links from ledges (nav.md "Links", NV9b): samples along the mesh's outer edges look
//! outward over a solid heightfield for a rise, a fall or a gap the class's envelope crosses.
//!
//! The method is navmesh-rs's `bake::links` (MIT OR Apache-2.0, vendored 0.2.6) and `DotRecast`'s
//! `DtJumpLinkBuilder`: edge samples, a ground search, a clearance check on the solid field. Own
//! code because theirs measures limits in voxels, knows no vault, lower limits or reasons. Here the
//! field finds the place and the triangles measure it.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "cell counts are small"
)]

use glam::{Vec2, Vec3};
use navmesh_rs::Workspace;
use navmesh_rs::recast::{Heightfield, MESH_NULL_IDX, PolyMesh};
use sf_nav::{
    AreaId, BakedLink, BuildConfig, LinkRefusal as No, LinkReport, NavError, TileInput,
    TraverseKind as Kind,
};

/// Fine steps per cell when a lip is measured on the triangles.
const LIP_STEPS: f32 = 16.0; // tunables: const (measuring precision, not a limit)

/// Heightfield cells along a side of a [`Ground`] bucket.
const BUCKET_CELLS: f32 = 4.0; // tunables: const (lookup layout, changes no result)

/// The walkable triangles over a square, bucketed so a height sample tests only those near it.
struct Ground {
    tris: Vec<[Vec3; 3]>,
    min: Vec2,
    bucket: f32,
    across: usize,
    buckets: Vec<Vec<u32>>,
}

impl Ground {
    fn new(tris: Vec<[Vec3; 3]>, min: Vec2, size: f32, bucket: f32) -> Self {
        let across = (size / bucket).ceil().max(1.0) as usize;
        let mut buckets = vec![Vec::new(); across * across];
        for (i, t) in tris.iter().enumerate() {
            let p = t.map(|v| Vec2::new(v.x, v.z));
            // 1 cm: more than `exact` forgives at a triangle's rim.
            let lo = p[0].min(p[1]).min(p[2]) - min - 0.01;
            let hi = p[0].max(p[1]).max(p[2]) - min + 0.01;
            if hi.min_element() < 0.0 || lo.max_element() >= size {
                continue;
            }
            // A float below zero casts to 0.
            let at = |v: f32| ((v / bucket) as usize).min(across - 1);
            for z in at(lo.y)..=at(hi.y) {
                for x in at(lo.x)..=at(hi.x) {
                    buckets[x + z * across].push(i as u32);
                }
            }
        }
        Self {
            tris,
            min,
            bucket,
            across,
            buckets,
        }
    }

    /// The triangles that can lie over `p`.
    fn near(&self, p: Vec2) -> impl Iterator<Item = &[Vec3; 3]> {
        let q = (p - self.min) / self.bucket;
        let inside = q.min_element() >= 0.0 && q.max_element() < self.across as f32;
        let b = inside.then(|| &self.buckets[q.x as usize + q.y as usize * self.across]);
        b.into_iter().flatten().map(|&i| &self.tris[i as usize])
    }
}

struct Scan<'a> {
    cfg: &'a BuildConfig,
    hf: Heightfield,
    ground: Ground,
}

impl Scan<'_> {
    /// Where a body coming at height `y` stands in this column: over everything it cannot pass
    /// under. `None`: nothing below.
    fn level(&self, p: Vec2, y: f32) -> Option<f32> {
        let h = &self.hf;
        let (x, z) = (
            ((p.x - h.bmin[0]) / h.cs).floor(),
            ((p.y - h.bmin[2]) / h.cs).floor(),
        );
        if x < 0.0 || z < 0.0 || x as i32 >= h.width || z as i32 >= h.height {
            return None;
        }
        let mut top: Option<f32> = None;
        for s in h.column((x as i32 + z as i32 * h.width) as usize) {
            let lo = h.bmin[1] + f32::from(s.smin) * h.ch;
            if lo >= top.unwrap_or(y).max(y) + self.cfg.class.height {
                break;
            }
            top = Some(h.bmin[1] + f32::from(s.smax) * h.ch);
        }
        top
    }

    /// The walkable surface at `p` nearest to `y`, within `tol`, measured on the triangles.
    fn exact(&self, p: Vec2, y: f32, tol: f32) -> Option<f32> {
        let hit = |t: &[Vec3; 3]| {
            let [a, b, c] = t.map(|v| Vec2::new(v.x, v.z));
            let (u, v, w) = (b - a, c - a, p - a);
            let d = u.perp_dot(v);
            let (s, r) = (w.perp_dot(v) / d, u.perp_dot(w) / d);
            (s >= -1e-5 && r >= -1e-5 && s + r <= 1.0 + 1e-5)
                .then(|| t[0].y + s * (t[1].y - t[0].y) + r * (t[2].y - t[0].y))
                .filter(|h| (h - y).abs() <= tol)
        };
        let all = self.ground.near(p).filter_map(hit);
        all.min_by(|a, b| (a - y).abs().total_cmp(&(b - y).abs()).then(a.total_cmp(b)))
    }

    /// The body stands on level ground at `p`, height `y`, with its headroom.
    fn stands(&self, p: Vec2, y: f32) -> bool {
        let r = self.cfg.class.radius - 0.5 * self.cfg.cell_size;
        [(0.0, 0.0), (r, 0.0), (-r, 0.0), (0.0, r), (0.0, -r)]
            .iter()
            .all(|&(x, z)| {
                let l = self.level(p + Vec2::new(x, z), y);
                l.is_some_and(|l| (l - y).abs() <= self.cfg.class.max_climb)
            })
    }

    /// Nothing solid between heights `lo` and `hi` from `a` to `b`.
    fn open(&self, a: Vec2, b: Vec2, lo: f32, hi: f32) -> bool {
        let h = &self.hf;
        let n = (a.distance(b) / h.cs).ceil() as u32 + 1;
        (0..=n).all(|i| {
            let p = a.lerp(b, i as f32 / n as f32);
            let x = ((p.x - h.bmin[0]) / h.cs).floor() as i32;
            let z = ((p.y - h.bmin[2]) / h.cs).floor() as i32;
            let inside = x >= 0 && z >= 0 && x < h.width && z < h.height;
            inside
                && h.column((x + z * h.width) as usize).all(|s| {
                    h.bmin[1] + f32::from(s.smin) * h.ch >= hi
                        || h.bmin[1] + f32::from(s.smax) * h.ch <= lo
                })
        })
    }

    /// The links from `start` outward along `n`, or why there is none. Flat ground says nothing.
    #[allow(
        clippy::too_many_lines,
        reason = "one probe, read from the edge outward"
    )]
    fn look(&self, start: Vec3, n: Vec2) -> Vec<Result<(Kind, Vec3, Vec3), No>> {
        let c = &self.cfg.class;
        let (e, cs, r) = (&c.links.envelope, self.cfg.cell_size, c.radius);
        let tol = 2.0 * self.cfg.cell_height + c.max_climb;
        let o = Vec2::new(start.x, start.z);
        let Some(y0) = self.exact(o, start.y, tol) else {
            return Vec::new();
        };
        let a = Vec3::new(o.x, y0, o.y);
        let at = |d: f32| o + n * d;
        let v3 = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
        let steps = |lo: f32, hi: f32, by: f32| {
            (0..=((hi - lo) / by).ceil().max(0.0) as u32).map(move |i| lo + i as f32 * by)
        };
        // The mesh edge stands a radius (rounded up, plus the contour's error) off the ledge.
        let edge = steps(0.5 * cs, r + 4.0 * cs, 0.5 * cs).find_map(|d| {
            let fine = 2.0 * self.cfg.cell_height;
            let l = self.level(at(d), y0);
            // Near the step limit the voxels round: measure.
            let l = l.map(|l| {
                let near = ((l - y0).abs() - c.max_climb).abs() <= fine;
                if near {
                    self.exact(at(d), l, fine).unwrap_or(l)
                } else {
                    l
                }
            });
            l.is_none_or(|l| (l - y0).abs() > c.max_climb)
                .then_some((d, l))
        });
        let Some((d, level)) = edge else {
            return Vec::new();
        };
        // First distance from `d` where walkable ground near `y` starts (or ends).
        let lip = |d: f32, y: f32, tol: f32, starts: bool| {
            steps(d - 1.5 * cs, d + 1.5 * cs, cs / LIP_STEPS)
                .find(|&d| self.exact(at(d), y, tol).is_some() == starts)
        };
        let fine = 2.0 * self.cfg.cell_height;
        if let Some(top) = level.filter(|&l| l > y0) {
            let Some(l) = lip(d, top, fine, true) else {
                return vec![Err(No::NoLanding)];
            };
            let Some(top) = self.exact(at(l), top, fine) else {
                return vec![Err(No::NoLanding)];
            };
            let rise = top - y0;
            if !self.open(o, o, y0 + c.max_climb + fine, top + c.height) {
                return vec![Err(No::Blocked)];
            }
            // Thin with a lower far floor: a vault, as the player's probe classes it. Seen from the
            // top: from below, a hollow box taller than the body shows the floor inside it.
            let far = steps(l + cs, l + e.vault_depth + cs, 0.5 * cs)
                .find(|&d| self.level(at(d), top).is_none_or(|l| l < top - c.max_climb))
                // The voxels found it, the triangles measure how deep it is.
                .and_then(|_| {
                    steps(l, l + e.vault_depth, cs / LIP_STEPS)
                        .find(|&d| self.exact(at(d), top, c.max_climb).is_none())
                });
            let ((lo, hi), land, y, kind) = match far {
                Some(_) => (e.vault, at(l + e.vault_room), y0, Kind::Vault),
                None => (e.mantle, at(l + r + cs), top, Kind::Mantle),
            };
            return vec![if rise > hi.max(e.mantle.1) {
                Err(No::TooHigh)
            } else if rise < lo || rise > hi {
                Err(if rise < lo { No::TooLow } else { No::TooHigh })
            } else if let Some(y) = self
                .exact(land, y, c.max_climb)
                .filter(|&y| self.stands(land, y))
            {
                let over = top + fine;
                if self.open(o, land, over, over + c.height - fine) {
                    Ok((kind, a, v3(land, y)))
                } else {
                    Err(No::Blocked)
                }
            } else {
                Err(No::NoLanding)
            }];
        }
        let Some(l) = lip(d, y0, c.max_climb, false) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if e.max_drop > 0.0 {
            let land = steps(l + r + cs, l + 2.0 * r + 2.0 * cs, cs).find_map(|d| {
                let y = self.level(at(d), y0).filter(|&y| y < y0 - c.max_climb)?;
                let y = self.exact(at(d), y, fine)?;
                self.stands(at(d), y).then_some((d, y))
            });
            out.push(match land {
                None => Err(No::NoLanding),
                Some((_, y)) if y0 - y > e.max_drop => Err(No::TooDeep),
                Some((d, _)) if !self.open(o, at(d), y0 + c.max_climb, y0 + c.height) => {
                    Err(No::Blocked)
                }
                Some((d, y)) => Ok((Kind::Drop, a, v3(at(d), y))),
            });
        }
        let far = steps(d + cs, l + e.max_jump_gap + cs, 0.5 * cs).find(|&d| {
            self.level(at(d), y0)
                .is_some_and(|l| (l - y0).abs() <= c.max_climb)
        });
        if let Some(f) = far
            .and_then(|f| lip(f, y0, c.max_climb, true))
            .filter(|f| f - l <= e.max_jump_gap)
        {
            let land = at(f + r + cs);
            out.push(
                match self
                    .exact(land, y0, c.max_climb)
                    .filter(|&y| self.stands(land, y))
                {
                    None => Err(No::NoLanding),
                    Some(_)
                        if !self.open(o, land, y0 + c.max_climb, y0 + c.height + e.jump_rise) =>
                    {
                        Err(No::Blocked)
                    }
                    Some(y) => Ok((Kind::Jump, a, v3(land, y))),
                },
            );
        }
        out
    }
}

/// The tile's links, in (polygon, edge, sample) order of its mesh.
pub(crate) fn generate(
    input: &TileInput,
    cfg: &BuildConfig,
    mesh: &PolyMesh,
) -> Result<LinkReport, NavError> {
    let mut report = LinkReport::default();
    let rules = &cfg.class.links;
    if rules.is_none() {
        return Ok(report);
    }
    if rules.spacing_m.is_nan() || rules.spacing_m <= 0.0 {
        return Err(NavError::InvalidConfig(format!(
            "link spacing {} m",
            rules.spacing_m
        )));
    }
    let err = crate::build::stage("links");
    let (cs, ch) = (cfg.cell_size, cfg.cell_height);
    let pad = (cfg.input_margin() / cs).ceil();
    let cells = i32::from(cfg.tile_cells) + 2 * pad as i32;
    let min = |t: i32| t as f32 * cfg.tile_size() - pad * cs;
    let (x0, z0, side) = (min(input.tile_x), min(input.tile_z), cells as f32 * cs);
    let y = input
        .verts
        .iter()
        .fold((f32::MAX, f32::MIN), |b, v| (b.0.min(v.y), b.1.max(v.y)));
    let mut ws = Workspace::new();
    let hi = [x0 + side, y.1, z0 + side];
    let mut hf =
        Heightfield::new(&mut ws, cells, cells, [x0, y.0, z0], hi, cs, ch).map_err(&err)?;
    let verts: Vec<f32> = input.verts.iter().flat_map(Vec3::to_array).collect();
    let tris: Vec<i32> = input
        .tris
        .iter()
        .flatten()
        .map(|&i| i.cast_signed())
        .collect();
    let areas: Vec<u8> = input.tri_areas.iter().map(|a| a.0).collect();
    hf.rasterize_triangles(&mut ws, &verts, &tris, &areas, 0)
        .map_err(&err)?;
    let cos = cfg.class.max_slope_deg.to_radians().cos();
    let tri = input
        .tris
        .iter()
        .zip(&input.tri_areas)
        .filter(|t| *t.1 != AreaId::NULL);
    let ground = tri.map(|(t, _)| t.map(|i| input.verts[i as usize]));
    let ground = ground
        .filter(|[a, b, c]| (*b - *a).cross(*c - *a).normalize_or_zero().y >= cos)
        .collect();
    let bucket = BUCKET_CELLS * cs;
    let ground = Ground::new(ground, Vec2::new(x0, z0), side, bucket);
    let scan = Scan { cfg, hf, ground };
    let vertex = |v: u16| {
        let v = &mesh.verts[usize::from(v) * 3..];
        Vec3::from_array(mesh.bmin)
            + Vec3::new(
                f32::from(v[0]) * cs,
                f32::from(v[1]) * ch,
                f32::from(v[2]) * cs,
            )
    };
    let nvp = mesh.nvp as usize;
    for poly in mesh.polys.chunks(nvp * 2).take(mesh.npolys as usize) {
        let n = poly[..nvp]
            .iter()
            .take_while(|&&v| v != MESH_NULL_IDX)
            .count();
        for i in (0..n).filter(|&i| poly[nvp + i] & 0x8000 != 0) {
            let (a, b) = (vertex(poly[i]), vertex(poly[(i + 1) % n]));
            let along = Vec2::new(b.x - a.x, b.z - a.z);
            let out = Vec2::new(-along.y, along.x).normalize_or_zero();
            let samples = (along.length() / rules.spacing_m).ceil().max(1.0) as u32;
            for s in 0..samples {
                let p = a.lerp(b, (s as f32 + 0.5) / samples as f32);
                for found in scan.look(p, out) {
                    let refused = match found {
                        Err(why) => why,
                        Ok((kind, a, b)) => {
                            let near = |l: &BakedLink| {
                                let d = l.a.distance(a).max(l.b.distance(b));
                                l.kind == kind && d < rules.dedupe_m
                            };
                            if report.links.iter().any(near) {
                                No::Duplicate
                            } else if report.links.len() >= rules.max_per_tile as usize {
                                No::TileFull
                            } else {
                                report.links.push(BakedLink::new(kind, a, b));
                                continue;
                            }
                        }
                    };
                    report.refused.push((p, refused));
                }
            }
        }
    }
    Ok(report)
}
