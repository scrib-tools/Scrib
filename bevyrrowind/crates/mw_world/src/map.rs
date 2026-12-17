//! The Morrowind side of the world map (`superfargoth/docs/specs/map.md` "Adapter contract", `bevyrrowind/docs/specs/ui-adapter.md`
//! "Map (MAP5)"): what the exterior's records say about the map, as the framework's [`sf_map`] types.
//!
//! - **Bounds**: the `LAND` grid's bounding box (world z = -Morrowind y).
//! - **Places**: every named exterior cell, grouped by name (a town is several cells); the kind comes from the
//!   `mw.map.place_rule` records ([`PlaceRule`]), never from code. A group no rule fits is not a place.
//! - **Regions**: the `REGN` records the exterior cells name.
//! - **Water**: each exterior cell's water level (its own, else the worldspace's sea level).
//!
//! Pure functions of the records; the bake adapter (`mw_bake::map`) adds heights and roads.

use std::collections::{BTreeMap, BTreeSet};

use glam::Vec2;
use serde::{Deserialize, Serialize};
use sf_map::{DiscoverRule, LocKey, MapLayerId, MapPlace, MapRegion, Rect2};
use sf_records::{RecordDb, RecordError, RecordId};
use tes3::esp::{Cell, Landscape, Region};

use crate::convert::{CELL_UNITS, UNIT_METERS_F64, meters};
use crate::{ids, worldspaces::WorldRecords};

/// Record kind of a [`PlaceRule`].
// content: code (the id of a record format, not of a record)
pub const PLACE_RULE_KIND: &str = "mw.map.place_rule";

/// Which map kind a named exterior cell is (`mw.map.place_rule`): the rule of lowest `order` whose
/// every given list matches wins; a rule that lists nothing matches any name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlaceRule {
    #[serde(default)]
    pub order: i32,
    /// The `sf.map.place_kind` record of the places this rule makes.
    pub kind: String,
    /// Whole names (ASCII case-insensitive); any one matches.
    #[serde(default)]
    pub names: Vec<String>,
    /// Name prefixes; any one matches.
    #[serde(default)]
    pub prefixes: Vec<String>,
    /// Name fragments; any one matches.
    #[serde(default)]
    pub contains: Vec<String>,
}

type Test = fn(&str, &str) -> bool;

impl PlaceRule {
    /// Whether the rule fits `name` (any case).
    pub fn matches(&self, name: &str) -> bool {
        let n = name.to_ascii_lowercase();
        let lists: [(&Vec<String>, Test); 3] =
            [(&self.names, |n, k| n == k), (&self.prefixes, |n, k| n.starts_with(k)), (&self.contains, |n, k| n.contains(k))];
        lists.iter().filter(|(l, _)| !l.is_empty()).all(|(l, f)| l.iter().any(|k| f(&n, &k.to_ascii_lowercase())))
    }
}

/// Registers [`PlaceRule`] (repeat calls are fine).
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<PlaceRule>(PLACE_RULE_KIND)
}

/// The exterior's map data, derived once from the records.
#[derive(Clone, Debug, Default)]
pub struct MapWorld {
    pub bounds: Option<Rect2>,
    pub places: Vec<MapPlace>,
    pub regions: Vec<MapRegion>,
    /// Region of each exterior cell that names a known one.
    cell_region: BTreeMap<(i32, i32), RecordId>,
    /// Water level in metres of each exterior cell that has its own.
    cell_water: BTreeMap<(i32, i32), f32>,
    /// The worldspace's water level in metres (`None`: none).
    pub sea_level_m: Option<f32>,
    /// Exterior cells with a land record.
    pub land_cells: usize,
}

/// A cell edge in metres.
#[allow(clippy::cast_possible_truncation, reason = "a cell edge in meters")]
// tunables: const (the size of a Morrowind cell)
pub const CELL_M: f32 = (CELL_UNITS * UNIT_METERS_F64) as f32;

impl MapWorld {
    /// Derives the map data of `layer` from the exterior's records. Places need `mw.map.place_rule`
    /// records in `db` (none: no places).
    #[allow(clippy::cast_precision_loss, reason = "grid indices are small")]
    pub fn build(db: &RecordDb, layer: &MapLayerId) -> Self {
        let mut out = Self::default();
        let (lo, hi) = db
            .iter::<Landscape>()
            .map(|(_, l)| l.grid)
            .inspect(|_| out.land_cells += 1)
            .fold(((i32::MAX, i32::MAX), (i32::MIN, i32::MIN)), |(lo, hi), g| ((lo.0.min(g.0), lo.1.min(g.1)), (hi.0.max(g.0), hi.1.max(g.1))));
        if lo.0 <= hi.0 {
            out.bounds = Some(Rect2::new(
                Vec2::new(lo.0 as f32 * CELL_M, -(hi.1 + 1) as f32 * CELL_M),
                Vec2::new((hi.0 + 1) as f32 * CELL_M, -lo.1 as f32 * CELL_M),
            ));
        }
        out.sea_level_m = WorldRecords::build(db).worldspaces.iter().find(|(id, _)| *id == ids::exterior()).and_then(|(_, w)| w.sea_level);

        // Regions the exterior cells name, in record order of the REGN list (sorted by id).
        let mut used: BTreeSet<RecordId> = BTreeSet::new();
        let mut groups: BTreeMap<String, (String, BTreeSet<(i32, i32)>)> = BTreeMap::new();
        for (_, cell) in db.iter::<Cell>().filter(|(_, c)| !c.is_interior()) {
            let grid = cell.data.grid;
            if let Some(r) = cell.region.as_deref().map(RecordId::new)
                && db.get::<Region>(&r).is_some()
            {
                used.insert(r.clone());
                out.cell_region.insert(grid, r);
            }
            if let Some(h) = cell.water_height {
                out.cell_water.insert(grid, meters(h));
            }
            if !cell.name.is_empty() {
                groups.entry(cell.name.to_ascii_lowercase()).or_insert_with(|| (cell.name.clone(), BTreeSet::new())).1.insert(grid);
            }
        }
        out.regions = used
            .into_iter()
            .map(|id| {
                let name = db.get::<Region>(&id).map(|r| r.name.clone()).unwrap_or_default();
                MapRegion { id, layer: layer.clone(), name: LocKey(name) }
            })
            .collect();

        let mut rules: Vec<(&RecordId, &PlaceRule)> = db.iter::<PlaceRule>().collect();
        rules.sort_by(|a, b| (a.1.order, a.0).cmp(&(b.1.order, b.0)));
        for (key, (name, cells)) in groups {
            let Some((_, rule)) = rules.iter().find(|(_, r)| r.matches(&name)) else { continue };
            let rect = |c: &(i32, i32)| {
                (Vec2::new(c.0 as f32 * CELL_M, -(c.1 + 1) as f32 * CELL_M), Vec2::new((c.0 + 1) as f32 * CELL_M, -c.1 as f32 * CELL_M))
            };
            let (mut min, mut max) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
            for c in &cells {
                let (a, b) = rect(c);
                (min, max) = (min.min(a), max.max(b));
            }
            let first = cells.iter().next().copied().unwrap_or_default();
            out.places.push(MapPlace {
                id: RecordId::new(&format!("map.place.{key}")),
                layer: layer.clone(),
                name: LocKey(name.clone()),
                match_name: name,
                kind: RecordId::new(&rule.kind),
                pos: (min + max) * 0.5,
                footprint: Some(vec![min, Vec2::new(max.x, min.y), max, Vec2::new(min.x, max.y)]),
                region: out.cell_region.get(&first).cloned(),
                discover: DiscoverRule::Inside,
            });
        }
        out
    }

    /// The exterior cell containing layer position `at`.
    #[allow(clippy::cast_possible_truncation, reason = "a cell index")]
    pub fn cell_of(at: Vec2) -> (i32, i32) {
        ((at.x / CELL_M).floor() as i32, (-at.y / CELL_M).floor() as i32)
    }

    /// The region at `at` (`None`: no cell there names one).
    pub fn region_at(&self, at: Vec2) -> Option<RecordId> {
        self.cell_region.get(&Self::cell_of(at)).cloned()
    }

    /// The water level in metres at `at`: the cell's own, else the worldspace's.
    pub fn water_level_at(&self, at: Vec2) -> Option<f32> {
        self.cell_water.get(&Self::cell_of(at)).copied().or(self.sea_level_m)
    }

    /// Stable texts of what was derived, for fingerprints: a change to one table re-bakes only what reads it.
    pub fn places_text(&self) -> String {
        format!("{:?}", self.places)
    }

    pub fn regions_text(&self) -> String {
        format!("{:?}|{:?}", self.regions, self.cell_region)
    }

    pub fn water_text(&self) -> String {
        format!("{:?}|{:?}", self.cell_water, self.sea_level_m)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::cast_precision_loss, reason = "small test grid indices")]
    use tes3::esp::{CellFlags, Landscape};

    use super::*;

    fn cell(name: &str, grid: (i32, i32), region: Option<&str>, interior: bool, water: Option<f32>) -> Cell {
        let mut c = Cell { name: name.into(), region: region.map(Into::into), water_height: water, ..Cell::default() };
        c.data.grid = grid;
        if interior {
            c.data.flags |= CellFlags::IS_INTERIOR;
        }
        c
    }

    fn world() -> RecordDb {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        register_kinds(&mut db).unwrap();
        let s = db.add_source("test", &[]);
        for g in [(0, 0), (1, 0), (2, 3)] {
            let l = Landscape { grid: g, ..Landscape::default() };
            db.define(s, RecordId::new(&format!("land{g:?}")), l).unwrap();
        }
        let cells = [
            cell("Zork Hold", (0, 0), Some("Fen Region"), false, None),
            cell("Zork Hold", (1, 0), Some("Fen Region"), false, Some(1.0)),
            cell("Quux", (2, 3), None, false, None),
            cell("", (3, 3), Some("Fen Region"), false, None),
            cell("Zork Hold, Inn", (0, 0), None, true, None),
        ];
        for (i, c) in cells.into_iter().enumerate() {
            db.define(s, RecordId::new(&format!("cell{i}")), c).unwrap();
        }
        db.define(s, RecordId::new("fen region"), Region { id: "Fen Region".into(), name: "The Fen".into(), ..Region::default() }).unwrap();
        let rule = |order, kind: &str, names: &[&str], prefixes: &[&str]| PlaceRule {
            order,
            kind: kind.into(),
            names: names.iter().map(|s| (*s).into()).collect(),
            prefixes: prefixes.iter().map(|s| (*s).into()).collect(),
            contains: vec![],
        };
        db.define(s, RecordId::new("r1"), rule(10, "bigplace", &["quux"], &[])).unwrap();
        db.define(s, RecordId::new("r2"), rule(20, "smallplace", &[], &["zork"])).unwrap();
        db
    }

    #[test]
    fn a_named_cell_becomes_a_place_of_the_rule_that_fits() {
        let map = MapWorld::build(&world(), &MapLayerId::new("l"));
        assert_eq!(map.places.len(), 2, "the unnamed cell and the interior are no places");
        let zork = map.places.iter().find(|p| p.match_name == "Zork Hold").unwrap();
        assert_eq!(zork.kind.as_str(), "smallplace");
        assert_eq!(zork.region.as_ref().map(RecordId::as_str), Some("fen region"));
        let fp = zork.footprint.as_ref().unwrap();
        assert_eq!((fp[0], fp[2]), (Vec2::new(0.0, -CELL_M), Vec2::new(2.0 * CELL_M, 0.0)), "two cells wide, one tall");
        assert_eq!(map.places.iter().find(|p| p.match_name == "Quux").unwrap().kind.as_str(), "bigplace");
    }

    #[test]
    fn no_rules_no_places_and_a_rule_without_lists_fits_any_name() {
        let mut db = world();
        let s = db.add_source("late", &[]);
        let any = PlaceRule { order: 99, kind: "anywhere".into(), ..PlaceRule::default() };
        db.define(s, RecordId::new("r3"), any).unwrap();
        db.delete::<PlaceRule>(s, RecordId::new("r1")).unwrap();
        let map = MapWorld::build(&db, &MapLayerId::new("l"));
        assert_eq!(map.places.iter().find(|p| p.match_name == "Quux").unwrap().kind.as_str(), "anywhere");
        let mut bare = RecordDb::new();
        mw_records::register_kinds(&mut bare).unwrap();
        register_kinds(&mut bare).unwrap();
        assert!(MapWorld::build(&bare, &MapLayerId::new("l")).places.is_empty());
    }

    #[test]
    fn regions_and_water_follow_the_cells() {
        let map = MapWorld::build(&world(), &MapLayerId::new("l"));
        assert_eq!(map.regions.len(), 1);
        assert_eq!(map.regions[0].name.0, "The Fen");
        let in_cell = |x: i32, y: i32| Vec2::new((x as f32 + 0.5) * CELL_M, -(y as f32 + 0.5) * CELL_M);
        assert_eq!(map.region_at(in_cell(1, 0)).map(|r| r.as_str().to_owned()), Some("fen region".into()));
        assert_eq!(map.region_at(in_cell(2, 3)), None, "that cell names none");
        assert_eq!(map.region_at(in_cell(50, 50)), None);
        assert_eq!(map.water_level_at(in_cell(1, 0)), Some(meters(1.0)));
        assert_eq!(map.water_level_at(in_cell(0, 0)), map.sea_level_m);
        let b = map.bounds.unwrap();
        assert_eq!((b.min, b.max), (Vec2::new(0.0, -4.0 * CELL_M), Vec2::new(3.0 * CELL_M, 0.0)), "land cells (0,0) .. (2,3)");
    }
}
