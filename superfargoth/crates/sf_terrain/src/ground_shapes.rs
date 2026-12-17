//! Ground shapes (terrain.md "Ground shapes"): authored changes to a worldspace's base ground, as records (kind
//! [`KIND`], one per shape), applied to the level-0 tiles by the bake step `terrain.tile` after `constrain`. Everything
//! that reads tiles (drawing, physics, navmesh, scene cells, the pyramid) then sees the same ground.
//!
//! A shape is a **course**: a polyline whose points carry a level and a width, with banks of one slope. `lower` cuts it
//! into the ground (a riverbed; one point is a round pit), `raise` builds it up (a dyke).
//!
//! **Levels are absolute, the change is bounded.** Water needs a bed that only falls, so a bed relative to the ground
//! would pond wherever a mod bumps the land under it. A level above the ground does nothing. Where another mod raised
//! the land, the bed goes at most `max_change_m` under what it finds: a shallow channel over the new ground, never a canyon.
//!
//! `lower`: `h − max(0, min(h − level − bowl, max_change) − side_slope · d)`, `d` = metres outside the bed's edge; `raise`
//! mirrored. So a shape ends `max_change / side_slope` from its bed. Every `raise` applies first, then every `lower` on
//! that ground, the largest change winning: the order of records never matters, and a bed cuts a dyke across it.
//!
//! Not height stamps (`sf_worldgen::stamps`): a stamp holds final heights, so it would put the old ground back where a
//! mod moved it, and nobody can edit one by hand. The frame is theirs (x east, y north, metres). The type lives here
//! because `sf_worldgen` depends on this crate: a generated world can use it without this crate knowing the generator.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError};
use sf_tunables::presets::{TunableRecord, apply_mod_values};
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Tunables, def};
use sf_world::WorldspaceId;

use crate::tile::{HeightTile, TILE_QUADS, TILE_SAMPLES, TileCoord, sample_meters};

/// Record kind of a ground shape.
pub const KIND: &str = "sf.terrain.ground_shape";

/// Version of the formula, part of a touched tile's key.
const FORMULA: u8 = 1; // tunables: const (format)

/// Whether the ground shapes are in the bake; off gives the source's own ground bit for bit.
pub const GROUND_SHAPES: Def<bool> = def!(bool "terrain.ground_shapes" = true)
    .help("Cut the files' riverbeds and other ground shapes into the terrain (off: the original ground)")
    .source(Source::Owner("2026-12-17: added water is on by default, with its own switch"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Bake);

/// This crate's tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[&GROUND_SHAPES];

/// Registers [`KIND`] with `db`.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<GroundShape>(KIND)
}

/// What a shape does to the ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShapeOp {
    /// Cuts: the ground only goes down.
    Lower,
    /// Builds up: the ground only goes up.
    Raise,
}

/// One point of a course.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoursePoint {
    /// Metres east.
    pub x: f64,
    /// Metres north (engine z = −y).
    pub y: f64,
    /// Height of the bed's (or crest's) middle, metres.
    pub level: f32,
    /// Width of the bed (or crest), metres.
    pub width: f32,
}

/// One ground shape (record [`KIND`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroundShape {
    /// The worldspace it belongs to.
    pub worldspace: String,
    pub op: ShapeOp,
    /// Rise of the banks, metres per metre.
    pub side_slope: f32,
    /// How much higher (`raise`: lower) the bed's edge is than its middle, metres.
    #[serde(default)]
    pub bowl_m: f32,
    /// The most it may change the ground it finds, metres.
    pub max_change_m: f32,
    pub points: Vec<CoursePoint>,
}

impl GroundShape {
    /// What is wrong with it, if anything.
    pub fn problem(&self) -> Option<&'static str> {
        let positive = |v: f32| v.is_finite() && v > 0.0;
        if self.points.is_empty() {
            Some("no points")
        } else if !positive(self.side_slope) || !positive(self.max_change_m) {
            Some("side_slope and max_change_m must be above 0")
        } else if !(self.bowl_m.is_finite() && self.bowl_m >= 0.0) {
            Some("bowl_m must be 0 or more")
        } else if self.points.iter().any(|p| !(p.x.is_finite() && p.y.is_finite() && p.level.is_finite() && p.width.is_finite() && p.width >= 0.0)) {
            Some("a point has a bad number")
        } else {
            None
        }
    }

    /// Width of the banks: nothing changes farther than this from the bed's edge.
    fn bank(&self) -> f64 {
        f64::from(self.max_change_m / self.side_slope)
    }

    /// The segments, as point pairs (a lone point is a segment of no length).
    fn segments(&self) -> impl Iterator<Item = (&CoursePoint, &CoursePoint)> {
        let n = self.points.len();
        (0..n.saturating_sub(1).max(1)).map(move |i| (&self.points[i], &self.points[(i + 1).min(n - 1)]))
    }

    /// The segments that can change ground inside `rect` (`[x0, y0, x1, y1]`).
    fn near(&self, rect: [f64; 4]) -> Vec<(&CoursePoint, &CoursePoint)> {
        self.segments()
            .filter(|(a, b)| {
                let r = f64::from(a.width.max(b.width)) * 0.5 + self.bank();
                a.x.min(b.x) - r <= rect[2] && a.x.max(b.x) + r >= rect[0] && a.y.min(b.y) - r <= rect[3] && a.y.max(b.y) + r >= rect[1]
            })
            .collect()
    }

    /// How much the shape changes ground of height `h` at (x, y), 0 or more: from the segment whose bed edge is
    /// nearest. (By edge, not by middle line: a segment left out by [`Self::near`] could then never have been the one.)
    #[allow(clippy::cast_possible_truncation)]
    fn change(&self, segments: &[(&CoursePoint, &CoursePoint)], x: f64, y: f64, h: f32) -> f32 {
        let mut best: Option<(f64, f64, f64, f64)> = None;
        for (a, b) in segments {
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let len2 = dx * dx + dy * dy;
            let t = if len2 > 0.0 { (((x - a.x) * dx + (y - a.y) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
            let off = (x - a.x - t * dx).hypot(y - a.y - t * dy);
            let half = f64::from(a.width) * 0.5 + t * f64::from(b.width - a.width) * 0.5;
            if best.is_none_or(|(edge, ..)| off - half < edge) {
                best = Some((off - half, off, half, f64::from(a.level) + t * f64::from(b.level - a.level)));
            }
        }
        let Some((edge, off, half, level)) = best.filter(|b| b.0 < self.bank()) else { return 0.0 };
        let bowl = f64::from(self.bowl_m) * if half > 0.0 { (off / half).min(1.0).powi(2) } else { 1.0 };
        let wanted = match self.op {
            ShapeOp::Lower => f64::from(h) - level - bowl,
            ShapeOp::Raise => level - bowl - f64::from(h),
        };
        (wanted.min(f64::from(self.max_change_m)) - f64::from(self.side_slope) * edge.max(0.0)).max(0.0) as f32
    }
}

/// Every ground shape, by worldspace.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GroundShapes {
    by_worldspace: BTreeMap<WorldspaceId, Vec<GroundShape>>,
    /// Shapes left out, with why.
    pub problems: Vec<String>,
}

impl GroundShapes {
    /// The [`KIND`] records of `db`; none when its `sf.tunable` records switch [`GROUND_SHAPES`] off. The bake has no
    /// other settings store, and whoever reads the source's heights beside the bake must get the same answer.
    pub fn from_db(db: &RecordDb) -> Self {
        if !switched_on(db) {
            return Self::default();
        }
        Self::new(db.iter::<GroundShape>().map(|(id, s)| (id.as_str().to_owned(), s.clone())))
    }

    /// From a list of named shapes (tests, apps without records).
    pub fn new(list: impl IntoIterator<Item = (String, GroundShape)>) -> Self {
        let mut list: Vec<_> = list.into_iter().collect();
        list.sort_by(|a, b| a.0.cmp(&b.0));
        let mut out = Self::default();
        for (id, shape) in list {
            match shape.problem() {
                Some(why) => out.problems.push(format!("{KIND} {id}: {why}; left out")),
                None => out.by_worldspace.entry(WorldspaceId::new(&shape.worldspace)).or_default().push(shape),
            }
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.by_worldspace.is_empty()
    }

    fn of(&self, ws: &WorldspaceId) -> &[GroundShape] {
        self.by_worldspace.get(ws).map_or(&[], Vec::as_slice)
    }

    /// What the shapes near level-0 tile `coord` are, as bytes: the tile's bake key. `None` when none reaches it, so
    /// its key is the same as without any shape.
    pub fn key(&self, ws: &WorldspaceId, coord: TileCoord) -> Option<Vec<u8>> {
        let rect = tile_rect(coord);
        let near: Vec<_> = self
            .of(ws)
            .iter()
            .map(|s| (s.op, s.side_slope, s.bowl_m, s.max_change_m, s.near(rect)))
            .filter(|s| !s.4.is_empty())
            .collect();
        (!near.is_empty()).then(|| postcard::to_stdvec(&(FORMULA, near)).expect("serializable"))
    }

    /// Shapes `tile`; samples no shape reaches keep their bits.
    pub fn apply(&self, ws: &WorldspaceId, tile: &mut HeightTile) {
        let near = near_shapes(self.of(ws), tile_rect(tile.coord));
        if near.is_empty() {
            return;
        }
        for j in 0..TILE_SAMPLES {
            for i in 0..TILE_SAMPLES {
                let (gx, gz) = tile.coord.global_sample(i, j);
                let h = &mut tile.heights[j * TILE_SAMPLES + i];
                *h = shaped(&near, sample_meters(gx), -sample_meters(gz), *h);
            }
        }
    }

    /// The shaped height at (x east, y north) of ground that is `h` high there: for readers of the source's own heights.
    pub fn height(&self, ws: &WorldspaceId, x: f64, y: f64, h: f32) -> f32 {
        shaped(&near_shapes(self.of(ws), [x, y, x, y]), x, y, h)
    }
}

type Near<'a> = (&'a GroundShape, Vec<(&'a CoursePoint, &'a CoursePoint)>);

fn near_shapes(shapes: &[GroundShape], rect: [f64; 4]) -> Vec<Near<'_>> {
    shapes.iter().map(|s| (s, s.near(rect))).filter(|(_, n)| !n.is_empty()).collect()
}

fn shaped(near: &[Near<'_>], x: f64, y: f64, h: f32) -> f32 {
    let most = |op: ShapeOp, h: f32| near.iter().filter(|(s, _)| s.op == op).map(|(s, n)| s.change(n, x, y, h)).fold(0.0, f32::max);
    let up = most(ShapeOp::Raise, h);
    let h = if up > 0.0 { h + up } else { h };
    let down = most(ShapeOp::Lower, h);
    if down > 0.0 { h - down } else { h }
}

/// `[x0, y0, x1, y1]` of a tile, x east, y north, metres.
fn tile_rect(coord: TileCoord) -> [f64; 4] {
    let (a, b) = (coord.global_sample(0, 0), coord.global_sample(TILE_QUADS, TILE_QUADS));
    [sample_meters(a.0), -sample_meters(b.1), sample_meters(b.0), -sample_meters(a.1)]
}

fn switched_on(db: &RecordDb) -> bool {
    let mut store = Tunables::default();
    let id = store.register_def(&GROUND_SHAPES).expect("one tunable registers once");
    let name = GROUND_SHAPES.name();
    let rows = db.iter::<TunableRecord>().filter(|(k, _)| k.as_str().eq_ignore_ascii_case(name)).map(|(_, r)| (name, r, "records"));
    // A value the switch refuses leaves it at its default; the game's own settings store reports it.
    let _refused = apply_mod_values(&mut store, rows);
    store.read(id)
}
