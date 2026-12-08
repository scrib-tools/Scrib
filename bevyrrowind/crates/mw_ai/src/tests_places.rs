//! Which places get which kind, by made-up rules (`places.rs`).

use sf_ai::place::PlaceKindData;
use sf_records::{RecordDb, RecordId, SourceId};
use tes3::esp::{AiPackage, AiWanderPackage, Cell, CellData, CellFlags, Npc, Reference, Static};

use crate::places::{PlaceAt, PlaceRule, areas};
use crate::schedules::{Who, register_schedule_kinds};

/// Morrowind units per metre, near enough for distances in a test.
const UNITS: f32 = 70.0;

struct Land {
    db: RecordDb,
    src: SourceId,
    placed: u32,
    grid: i32,
}

impl Land {
    fn new() -> Self {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        register_schedule_kinds(&mut db).unwrap();
        let src = db.add_source("Land.esm", &[]);
        let mut land = Self { db, src, placed: 0, grid: 0 };
        for kind in ["loft", "den", "quay"] {
            land.define(kind, PlaceKindData::default());
        }
        for (id, class) in [("netta", "Netmaker"), ("nobby", "Nobody")] {
            let walks = AiPackage::Wander(AiWanderPackage { distance: 512, ..AiWanderPackage::default() });
            land.define(id, Npc { id: id.into(), class: class.into(), ai_packages: vec![walks], ..Npc::default() });
        }
        land.define("furn_de_bed_01", Static { id: "furn_de_bed_01".into(), mesh: "f\\furn_de_bed_01.nif".into(), ..Static::default() });
        land
    }

    fn define<T: Send + Sync + 'static>(&mut self, id: &str, value: T) {
        self.db.define(self.src, RecordId::new(id), value).unwrap();
    }

    fn rule(&mut self, id: &str, place: &str, order: i32, at: PlaceAt) {
        self.define(id, PlaceRule { place: RecordId::new(place), at, order });
    }

    /// A cell with these things at metres along x.
    fn cell(&mut self, name: &str, interior: bool, things: &[(&str, f32)]) {
        let flags = if interior { CellFlags::IS_INTERIOR } else { CellFlags::empty() };
        let mut references = Cell::default().references;
        for (id, x) in things {
            self.placed += 1;
            let r = Reference { refr_index: self.placed, id: (*id).into(), translation: [x * UNITS, 0.0, 0.0], ..Reference::default() };
            references.insert((self.src.0, self.placed), r);
        }
        self.grid += 1;
        let cell = Cell { name: name.into(), data: CellData { flags, grid: (self.grid, 0) }, references, ..Cell::default() };
        self.define(&format!("cell:{name}:{}", self.grid), cell);
    }

    fn kinds(&self) -> Vec<(String, String)> {
        let (areas, bad) = areas(&self.db);
        assert!(bad.is_empty(), "{bad:?}");
        areas.iter().map(|a| (a.id.to_string(), a.kind.to_string())).collect()
    }
}

fn interior(who: Option<Who>, holds: &[&str], town: bool) -> PlaceAt {
    PlaceAt::Interior { who, holds: holds.iter().map(|h| (*h).to_owned()).collect(), town }
}

#[test]
fn an_interior_takes_the_first_rule_that_fits_who_is_in_it_and_what_it_holds() {
    let mut land = Land::new();
    land.rule("b", "den", 2, interior(None, &["bed"], true));
    land.rule("a", "loft", 1, interior(Some(Who::Class("Netmaker".into())), &[], false));
    land.cell("Port", false, &[]);
    land.cell("Port, Loft", true, &[("netta", 0.0), ("furn_de_bed_01", 10.0)]);
    land.cell("Port, House", true, &[("nobby", 0.0), ("furn_de_bed_01", 4.0)]);
    land.cell("Port, Cellar", true, &[("nobby", 0.0)]);
    land.cell("Some Cave", true, &[("nobby", 0.0), ("furn_de_bed_01", 4.0)]);
    let mut kinds = land.kinds();
    kinds.sort();
    let want = [("mw.place/port, house", "den"), ("mw.place/port, loft", "loft")].map(|(a, b)| (a.to_owned(), b.to_owned()));
    assert_eq!(kinds, want, "a bed in a cave is no home, a cellar without one neither");
    // The whole cell: from its middle to its ends.
    let (areas, _) = areas(&land.db);
    let loft = areas.iter().find(|a| a.kind == RecordId::new("loft")).unwrap();
    assert!((loft.reach_m - 5.0).abs() < 0.1, "{}", loft.reach_m);
}

#[test]
fn neighbours_on_a_street_share_an_area_and_the_wilderness_has_none() {
    let mut land = Land::new();
    land.rule("q", "quay", 1, PlaceAt::Around { who: Who::Wanderer, reach_m: 20.0 });
    land.cell("Port", false, &[("netta", 0.0), ("nobby", 10.0), ("nobby", 60.0)]);
    land.cell("", false, &[("nobby", 500.0)]);
    let (areas, bad) = areas(&land.db);
    assert!(bad.is_empty());
    assert_eq!(areas.len(), 2, "two posts 10 m apart, one far off: {areas:?}");
    assert!(areas.iter().all(|a| a.kind == RecordId::new("quay") && (a.reach_m - 20.0).abs() < f32::EPSILON));
}

#[test]
fn a_rule_that_cannot_hold_is_left_out_with_its_reason() {
    let mut land = Land::new();
    land.rule("a", "nowhere", 1, interior(None, &[], false));
    land.rule("b", "den", 2, interior(None, &["throne"], false));
    land.rule("c", "quay", 3, PlaceAt::Around { who: Who::Wanderer, reach_m: 0.0 });
    let (found, bad) = areas(&land.db);
    assert!(found.is_empty());
    assert_eq!(bad.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
}
