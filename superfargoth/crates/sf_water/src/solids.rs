//! Solid things standing in a simulated water (`water-river-flow.md` RF-2, "Solids in the simulation"): rocks, piers, quays.
//! The host gives placed meshes ([`Solid`]); [`SolidTile`] keeps, for fine columns of a square of the world, how high the
//! solid standing there reaches; [`solid_ground`] lays that over the terrain as the ground a network is solved on.
//!
//! *The rule.* A column goes up from the terrain. While the place just over it is inside a solid, or a solid begins less than
//! `gap` above, the bed is that solid's top; at the first open space wider than `gap` it ends. So a rock or a pier is bed up to
//! its top (under water: a sill; out of it: dry ground the water goes round), and a deck overhead is nothing. What hangs into
//! the water without standing on the bed holds nothing up either: the water runs on under it.
//!
//! *Inside* is a winding number over one half (Jacobson, Kavan, Sorkine-Hornung 2013), not a count of crossings: a rock without
//! an underside still holds, a leaf or a cloth does not. Its sign is not read: a mesh may be wound either way.
//!
//! *Cells.* A cell of the solver is raised only where solids cover more than half of it. Less is no wall: [`Stand`] tells how
//! wide it is and how high, for what is drawn at the waterline. Limit: a wall thinner than half a cell lets the water through.
//!
//! *Foam.* [`SolidTiles::edges`] gives a grid the share of each texel that is solid edge at the waterline (RF-4, `Cover::map`).
//!
//! *Bake.* [`SolidsStep`] keeps the tiles a solve asked for, each from what its host says stands there ([`SolidSource`]);
//! a game finds the same ones by the bake's manifest ([`kept`]).

use std::collections::HashMap;
use std::f64::consts::TAU;
use std::sync::{Arc, PoisonError, RwLock};

use glam::{DVec2, DVec3};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sf_bake::{BakeError, Baker, Digest, Manifest, PlanCx, ProductKey, RunCx, Step, Store};
use sf_coords::WorldPos;
use sf_records::RecordDb;
use sf_terrain::bake::{TILE_STEP, tile_subject};
use sf_terrain::{ResidentTile, TerrainHeights, TileCoord, TileProduct};
use sf_tunables::presets::{TunableRecord, apply_mod_values};
use sf_tunables::{Def, Group, Lifetime, Scope, Source, Tunables, Unit, def};
use sf_world::WorldspaceId;

use crate::network::save::GroundFn;
use crate::window::Window;

/// `water.solids.gap_m` (module docs, "The rule").
pub const SOLID_GAP_M: Def<f64> = def!("water.solids.gap_m" = 0.3_f64)
    .range(0.0, 5.0)
    .unit(Unit::Meters)
    .help("Rocks, piers and quays in a running water: one that begins less than this over the ground, or over the one below it, stands on it, and no water runs under it")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Bake)
    .group(Group::Water);

/// Side of a tile, metres, and its columns along a side.
pub const TILE_M: f64 = 64.0; // tunables: const (format: the square one product holds)
const COLUMNS: i32 = 512; // tunables: const (format: 12.5 cm, finer than a post)
const COLUMN_M: f64 = 0.125; // tunables: const (format: TILE_M / COLUMNS)
/// Where in its square a column stands: off the round numbers edges of meshes like to lie on.
const ASIDE: DVec2 = DVec2::new(0.4871, 0.5139); // tunables: const (maths: no column runs down an edge)

/// A thing at its place in the world, metres, Y up.
#[derive(Clone, Debug, Default)]
pub struct Solid {
    pub vertices: Vec<DVec3>,
    pub triangles: Vec<[u32; 3]>,
}

impl Solid {
    fn corners(&self, t: [u32; 3]) -> Option<[DVec3; 3]> {
        let at = |i: u32| self.vertices.get(i as usize).copied().filter(|v| v.is_finite());
        Some([at(t[0])?, at(t[1])?, at(t[2])?])
    }

    /// Whether the mesh goes round `p`: the solid angle it fills (Van Oosterom and Strackee 1983), over half of all.
    #[must_use]
    pub fn holds(&self, p: DVec3) -> bool {
        let angle: f64 = self.triangles.iter().filter_map(|&t| self.corners(t)).map(|c| {
            let [a, b, c] = c.map(|v| v - p);
            let (la, lb, lc) = (a.length(), b.length(), c.length());
            2.0 * a.dot(b.cross(c)).atan2(la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb)
        }).sum();
        angle.abs() > TAU
    }
}

/// What stands in a cell: how wide, at most the cell, and how high its top is (world Y).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    pub width: f64,
    pub top: f64,
}

/// A square of the world: the columns a solid raises, by their place, and how high.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SolidTile {
    raised: Vec<(u32, f32)>,
}

impl SolidTile {
    /// The tile `p` lies in.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn containing(p: DVec2) -> (i32, i32) {
        ((p.x / TILE_M).floor() as i32, (p.y / TILE_M).floor() as i32)
    }

    /// Low and high corner of tile `at`.
    #[must_use]
    pub fn bounds(at: (i32, i32)) -> (DVec2, DVec2) {
        let low = DVec2::new(f64::from(at.0), f64::from(at.1)) * TILE_M;
        (low, low + TILE_M)
    }

    /// The columns of tile `at` that `solids` raise over `terrain` (module docs, "The rule").
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap, clippy::cast_sign_loss, clippy::cast_precision_loss)]
    pub fn new(at: (i32, i32), solids: &[Solid], terrain: &(dyn Fn(DVec2) -> Option<f64> + Sync), gap: f64) -> Self {
        let low = Self::bounds(at).0;
        let place = |x: i32, z: i32| low + (DVec2::new(f64::from(x), f64::from(z)) + ASIDE) * COLUMN_M;
        // Where each column goes through a surface: (column, height, solid).
        let mut through: Vec<(u32, f64, usize)> = solids.par_iter().enumerate().flat_map_iter(|(i, solid)| {
            let mut own = Vec::new();
            for c in solid.triangles.iter().filter_map(|&t| solid.corners(t)) {
                let flat = c.map(|v| DVec2::new(v.x, v.z));
                let whole = (flat[1] - flat[0]).perp_dot(flat[2] - flat[0]);
                if whole.abs() < 1e-12 {
                    continue;
                }
                let first = ((flat[0].min(flat[1]).min(flat[2]) - low) / COLUMN_M - ASIDE).ceil();
                let last = ((flat[0].max(flat[1]).max(flat[2]) - low) / COLUMN_M - ASIDE).floor();
                for z in (first.y as i32).max(0)..=(last.y as i32).min(COLUMNS - 1) {
                    for x in (first.x as i32).max(0)..=(last.x as i32).min(COLUMNS - 1) {
                        let p = place(x, z);
                        let share = [(1, 2), (2, 0), (0, 1)].map(|(j, k)| (flat[j] - p).perp_dot(flat[k] - p) / whole);
                        if share.iter().all(|s| *s >= 0.0) {
                            own.push(((z * COLUMNS + x) as u32, c[0].y * share[0] + c[1].y * share[1] + c[2].y * share[2], i));
                        }
                    }
                }
            }
            own
        }).collect();
        through.par_sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
        let columns: Vec<&[(u32, f64, usize)]> = through.chunk_by(|a, b| a.0 == b.0).collect();
        let raised = columns.into_par_iter().filter_map(|column| {
            let p = place(column[0].0 as i32 % COLUMNS, column[0].0 as i32 / COLUMNS);
            let ground = terrain(p).filter(|g| g.is_finite())?;
            let inside = |from: f64, to: f64| {
                let middle = DVec3::new(p.x, f64::midpoint(from, to), p.y);
                // Only what the column meets above can be round it.
                (0..column.len()).any(|k| column[k].1 >= to && !column[..k].iter().any(|c| c.1 >= to && c.2 == column[k].2) && solids[column[k].2].holds(middle))
            };
            let mut bed = ground;
            // The surface last gone through.
            let mut floor = ground;
            for &(_, height, _) in column.iter().filter(|c| c.1 > ground) {
                if height - floor > 1e-6 && inside(floor, height) {
                    bed = height;
                } else if height - bed > gap {
                    break;
                }
                floor = height;
            }
            (bed > ground).then_some((column[0].0, bed as f32))
        }).collect();
        Self { raised }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.raised.is_empty()
    }

    /// How high the solids on the ground reach at `p`, a place of this tile; `None`: bare ground.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn height(&self, p: DVec2) -> Option<f64> {
        let column = ((p - Self::bounds(Self::containing(p)).0) / COLUMN_M).floor().as_ivec2();
        self.top((column.y * COLUMNS + column.x) as u32)
    }

    fn top(&self, column: u32) -> Option<f64> {
        self.raised.binary_search_by_key(&column, |c| c.0).ok().map(|i| f64::from(self.raised[i].1))
    }
}

/// A kept or fresh tile by its place; `None`: no solid there.
pub type TileFn = Arc<dyn Fn((i32, i32)) -> Option<SolidTile> + Send + Sync>;

/// The tiles asked for so far, each with how high its highest column reaches.
type Read = HashMap<(i32, i32), Option<(Arc<SolidTile>, f32)>>;

/// The tiles of a world, each asked for once.
pub struct SolidTiles {
    tiles: TileFn,
    read: RwLock<Read>,
}

impl SolidTiles {
    #[must_use]
    pub fn new(tiles: TileFn) -> Self {
        Self { tiles, read: RwLock::default() }
    }

    fn tile(&self, at: (i32, i32)) -> Option<Arc<SolidTile>> {
        self.reaching(at).map(|t| t.0)
    }

    fn reaching(&self, at: (i32, i32)) -> Option<(Arc<SolidTile>, f32)> {
        let known = self.read.read().unwrap_or_else(PoisonError::into_inner).get(&at).cloned();
        known.unwrap_or_else(|| {
            let tile = (self.tiles)(at).filter(|t| !t.is_empty()).map(|t| {
                let highest = t.raised.iter().map(|c| c.1).fold(f32::NEG_INFINITY, f32::max);
                (Arc::new(t), highest)
            });
            self.read.write().unwrap_or_else(PoisonError::into_inner).insert(at, tile.clone());
            tile
        })
    }

    /// How much solid edge the water of `window` touches: per texel 0 to 1, its width over the texel's, so a 0.3 m post in a 0.5 m
    /// texel gives about 0.6, a wall through it 1. `water` gives a texel's level (world Y) and whether it is wet. Counted are columns
    /// that reach out of the water beside a wet place without one: not a sill under water, the inside of a pier, a wall on dry ground.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap, clippy::cast_sign_loss)]
    pub fn edges(&self, window: &Window, water: &dyn Fn(usize) -> Option<(f64, bool)>) -> Vec<f32> {
        let n = window.size as usize;
        let low = window.low();
        let texel = |x: i32, z: i32| {
            let t = (((DVec2::new(f64::from(x), f64::from(z)) + 0.5) * COLUMN_M - low) / window.texel).floor();
            (t.cmpge(DVec2::ZERO).all() && t.max_element() < f64::from(window.size)).then(|| t.y as usize * n + t.x as usize)
        };
        // Columns out of the water, and those of the open water right beside them.
        let (mut solid, mut beside) = (vec![0u32; n * n], vec![0u32; n * n]);
        let mut touched = vec![false; n * n];
        let (first, last) = (SolidTile::containing(low), SolidTile::containing(low + window.side()));
        let lowest = (0..n * n).filter_map(water).map(|w| w.0).fold(f64::INFINITY, f64::min);
        for at in (first.1..=last.1).flat_map(|z| (first.0..=last.0).map(move |x| (x, z))) {
            // A square with nothing out of the water, a sea's bed, has no edge.
            let Some((tile, _)) = self.reaching(at).filter(|t| f64::from(t.1) > lowest) else { continue };
            for &(column, top) in &tile.raised {
                let (x, z) = (at.0 * COLUMNS + column as i32 % COLUMNS, at.1 * COLUMNS + column as i32 / COLUMNS);
                let Some((i, (level, _))) = texel(x, z).and_then(|i| Some((i, water(i)?))) else { continue };
                if f64::from(top) <= level {
                    continue;
                }
                solid[i] += 1;
                for (x, z) in [(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)] {
                    let of = (x.div_euclid(COLUMNS), z.div_euclid(COLUMNS));
                    let column = (z.rem_euclid(COLUMNS) * COLUMNS + x.rem_euclid(COLUMNS)) as u32;
                    let next = if of == at { tile.top(column) } else { self.tile(of).and_then(|t| t.top(column)) };
                    if next.is_none_or(|top| top <= level)
                        && let Some(j) = texel(x, z).filter(|j| water(*j).is_some_and(|w| w.1))
                    {
                        beside[j] += 1;
                        (touched[i], touched[j]) = (true, true);
                    }
                }
            }
        }
        // (A post of k x k columns has 4 k beside it: what is open counts half, so that its own width stays the measure.)
        let width = |i: usize| f64::from(solid[i]).sqrt().max((0.5 * f64::from(beside[i])).sqrt()) * COLUMN_M;
        (0..n * n).map(|i| if touched[i] { (width(i) / window.texel).min(1.0) as f32 } else { 0.0 }).collect()
    }
}

/// Solids over a terrain, as cells of a solver see them.
pub struct SolidGround {
    terrain: GroundFn,
    tiles: SolidTiles,
    cell: f64,
}

impl SolidGround {
    /// For cells of `cell` metres. Each tile is asked for once.
    #[must_use]
    pub fn new(terrain: GroundFn, tiles: TileFn, cell: f64) -> Self {
        Self { terrain, tiles: SolidTiles::new(tiles), cell }
    }

    /// The bed of the cell round `p`, and what stands in it.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
    pub fn at(&self, p: DVec2) -> Option<(f64, Option<Stand>)> {
        let ground = (self.terrain)(p)?;
        let first = ((p - 0.5 * self.cell) / COLUMN_M).round();
        let count = ((self.cell / COLUMN_M).round() as i32).max(1);
        let mut tops = Vec::new();
        let mut held = None;
        for (z, x) in (0..count).flat_map(|z| (0..count).map(move |x| (first.y as i32 + z, first.x as i32 + x))) {
            let at = (x.div_euclid(COLUMNS), z.div_euclid(COLUMNS));
            if held.as_ref().is_none_or(|(known, _)| *known != at) {
                held = Some((at, self.tiles.tile(at)));
            }
            let tile = held.as_ref().and_then(|h| h.1.as_ref());
            tops.extend(tile.and_then(|t| t.top((z.rem_euclid(COLUMNS) * COLUMNS + x.rem_euclid(COLUMNS)) as u32)));
        }
        if tops.is_empty() {
            return Some((ground, None));
        }
        tops.sort_unstable_by(f64::total_cmp);
        let all = (count * count) as usize;
        let stand = Stand { width: (tops.len() as f64).sqrt() * COLUMN_M, top: tops[tops.len() / 2] };
        // The middle height of the cell's columns: the terrain's, unless solids cover more than half.
        let open = all - tops.len();
        let bed = if open < tops.len() { tops[(all - 1) / 2 - open].max(ground) } else { ground };
        Some((bed, Some(stand)))
    }
}

/// The ground a network is solved on: `terrain` with the solids of `tiles` standing on it, for cells of `cell` metres.
#[must_use]
pub fn solid_ground(terrain: GroundFn, tiles: TileFn, cell: f64) -> GroundFn {
    let ground = SolidGround::new(terrain, tiles, cell);
    Arc::new(move |p| ground.at(p).map(|g| g.0))
}

/// Bake step of [`SolidTile`]s, subject [`subject`].
pub const STEP: &str = "water.solids";

/// What a host knows of a square of the world.
#[derive(Clone, Debug, Default)]
pub struct Standing {
    pub solids: Vec<Solid>,
    /// Whether the finest baked terrain has this square.
    pub ground: bool,
}

/// What stands where, read through the step's own context so that a moved rock makes its tiles again.
pub trait SolidSource: Send + Sync + 'static {
    /// Everything that reaches into tile `at` ([`SolidTile::bounds`]) and stays where it is.
    fn standing(&self, cx: &mut RunCx<'_>, ws: &WorldspaceId, at: (i32, i32)) -> Result<Standing, BakeError>;

    /// What the answer depends on that `cx` does not see, as bytes.
    fn key(&self, _ws: &WorldspaceId, _at: (i32, i32)) -> Vec<u8> {
        Vec::new()
    }
}

/// The subject of tile `at` of `ws`.
#[must_use]
pub fn subject(ws: &WorldspaceId, at: (i32, i32)) -> String {
    format!("{}|{}|{}", at.0, at.1, ws.as_str())
}

/// The gap of `db`'s records.
#[must_use]
pub fn gap(db: &RecordDb) -> f64 {
    let mut tunables = Tunables::default();
    let gap = tunables.register_def(&SOLID_GAP_M).expect("the gap registers once");
    let rows = db.iter::<TunableRecord>().map(|(k, r)| (k.as_str(), r, "records")).filter(|(k, ..)| k.starts_with("water.solids."));
    // A refused value leaves the default; the game's own settings store reports it.
    drop(apply_mod_values(&mut tunables, rows));
    tunables.read(gap)
}

/// The [`SolidTile`]s of a world: asked for as a solve reaches them, never all ahead.
pub struct SolidsStep<S> {
    pub source: S,
    pub gap: f64,
}

impl<S: SolidSource> Step for SolidsStep<S> {
    fn id(&self) -> &'static str {
        STEP
    }

    fn version(&self) -> u32 {
        1
    }

    fn plan(&self, name: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        let (ws, at) = parse(name).ok_or_else(|| BakeError::step(&ProductKey::new(STEP, name), "bad subject"))?;
        cx.param("source", self.source.key(&ws, at));
        // The rule's own source: an edit there makes the tiles again.
        cx.param("rule", Digest::of(include_bytes!("solids.rs")).0.to_vec()).param("gap", self.gap.to_le_bytes());
        Ok(())
    }

    fn run(&self, name: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let err = |e: String| BakeError::step(&ProductKey::new(STEP, name), e);
        let (ws, at) = parse(name).ok_or_else(|| err("bad subject".into()))?;
        let standing = self.source.standing(cx, &ws, at)?;
        let tile = if standing.ground && !standing.solids.is_empty() {
            let on = |p: DVec2| WorldPos::from_f64(DVec3::new(p.x, 0.0, p.y));
            let coord = TileCoord::containing(on(SolidTile::bounds(at).0), 0);
            let baked = TileProduct::from_bytes(&cx.product(TILE_STEP, &tile_subject(&ws, coord))?).map_err(|e| err(e.to_string()))?;
            let mut heights = TerrainHeights::new();
            heights.insert(Arc::new(ResidentTile::new(baked.height_tile())));
            SolidTile::new(at, &standing.solids, &|p| heights.height(on(p)).map(f64::from), self.gap)
        } else {
            SolidTile::default()
        };
        postcard::to_stdvec(&tile).map_err(|e| err(e.to_string()))
    }
}

fn parse(subject: &str) -> Option<(WorldspaceId, (i32, i32))> {
    let mut parts = subject.splitn(3, '|');
    let at = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
    Some((WorldspaceId::new(parts.next()?), at))
}

fn read(store: &Store, digest: Digest) -> Result<SolidTile, String> {
    store.get(&digest).map_err(|e| e.to_string()).and_then(|b| postcard::from_bytes(&b).map_err(|e| e.to_string()))
}

/// The tiles of `ws`, made by `baker` (with a [`SolidsStep`]) when asked for. `trouble` hears of one that cannot be made: the
/// water then runs as if nothing stood there.
#[must_use]
pub fn baked(baker: Arc<Baker>, ws: WorldspaceId, trouble: impl Fn(String) + Send + Sync + 'static) -> TileFn {
    Arc::new(move |at| {
        let key = ProductKey::new(STEP, subject(&ws, at));
        // Off the asking thread: a solve asks from a pool of one (`save.rs`), and a tile has work for all.
        let made = std::thread::scope(|s| s.spawn(|| baker.product(&key).map_err(|e| e.to_string())).join());
        let tile = made.unwrap_or_else(|_| Err("the step panicked".into())).and_then(|d| read(baker.store(), d));
        tile.map_err(|e| trouble(format!("{}: {e}", key.subject))).ok()
    })
}

/// The tiles of `ws` a bake kept in `store`.
#[must_use]
pub fn kept(store: &Store, manifest: &Manifest, ws: &WorldspaceId, trouble: impl Fn(String) + Send + Sync + 'static) -> TileFn {
    let known: HashMap<(i32, i32), Digest> = manifest.products.iter().filter(|(k, _)| k.step == STEP).filter_map(|(k, d)| parse(&k.subject).filter(|(of, _)| of == ws).map(|(_, at)| (at, *d))).collect();
    let store = store.clone();
    Arc::new(move |at| read(&store, *known.get(&at)?).map_err(|e| trouble(format!("{at:?}: {e}"))).ok())
}

#[cfg(test)]
#[path = "solids_tests.rs"]
mod tests;
