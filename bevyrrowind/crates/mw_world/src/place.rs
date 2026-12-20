//! The Morrowind cell at a place: which `CELL` record a worldspace and position fall in, and the facts the game's
//! rules read from it ([`CellHere`]). The running game's place comes from the framework (`sf_world_bevy`
//! `PlayerPlace`); this maps it to the cell, Bevy-free.
//!
//! Ported from `OpenMW` (commit `4e718b5`):
//! - [`cell_display_name`]: `apps/openmw/mwworld/worldimp.cpp` `World::getCellName(const MWWorld::Cell&)` (an
//!   interior or a named exterior cell: its name; else the region's name, its id when that is empty; else the
//!   `sDefaultCellname` GMST). The dialogue's cell condition (`mwdialogue/filter.cpp`, `info.mCell`) and
//!   `GetPCCell` test a prefix of it.
//! - [`CellHere::sleep_illegal`]: `components/esm3/loadcell.hpp` `Cell::NoSleep` (0x04), read by
//!   `World::canRest` (`worldimp.cpp:2305`) for any cell, interior or exterior.

use sf_coords::WorldPos;
use sf_records::{RecordDb, RecordId};
use sf_world::WorldspaceId;
use tes3::esp::{Cell, CellFlags, GameSetting, GameSettingValue, Region};

use crate::{convert, find_cell, ids};

/// The vanilla `sDefaultCellname` (nameless exterior cells without a region), when the GMST is missing.
pub const DEFAULT_CELL_NAME: &str = "Wilderness";

/// The cell a place is in, as the game's rules read it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CellHere {
    /// An interior (its worldspace is the cell).
    pub interior: bool,
    /// The exterior grid square; `None` inside.
    pub grid: Option<(i32, i32)>,
    /// The name the game shows and dialogue tests ([`cell_display_name`]).
    pub name: String,
    /// The cell's region id (exteriors; `None` without one).
    pub region: Option<String>,
    /// Sleeping is illegal here without a bed (`RESTING_IS_ILLEGAL`, `OpenMW`'s `NoSleep`): Wait only.
    pub sleep_illegal: bool,
}

/// `OpenMW`'s `World::getCellName` (module docs).
pub fn cell_display_name(db: &RecordDb, cell: &Cell) -> String {
    if cell.is_interior() || !cell.name.is_empty() {
        return cell.name.clone();
    }
    match cell.region.as_deref().and_then(|id| db.get::<Region>(&RecordId::new(id)).map(|r| (id, r))) {
        Some((id, region)) if region.name.is_empty() => id.to_owned(),
        Some((_, region)) => region.name.clone(),
        None => default_cell_name(db).to_owned(),
    }
}

/// `sDefaultCellname`, else [`DEFAULT_CELL_NAME`].
pub fn default_cell_name(db: &RecordDb) -> &str {
    match db.get::<GameSetting>(&RecordId::new("sDefaultCellname")).map(|g| &g.value) {
        Some(GameSettingValue::String(s)) => s.as_str(),
        _ => DEFAULT_CELL_NAME,
    }
}

/// The cell at `pos` in `worldspace`: an interior's own record, or the exterior square's. `None`: a worldspace
/// that is no Morrowind cell (a test level). An exterior square with no `CELL` record is the default-named
/// wilderness with no flags.
pub fn cell_here(db: &RecordDb, worldspace: &WorldspaceId, pos: WorldPos) -> Option<CellHere> {
    if *worldspace != ids::exterior() {
        let cell = find_cell(db, worldspace.as_str()).filter(|c| c.is_interior())?;
        return Some(of(db, cell, None));
    }
    let grid = convert::grid_at(pos);
    Some(db.get::<Cell>(&mw_records::keys::exterior(grid)).map_or_else(
        || CellHere { grid: Some(grid), name: default_cell_name(db).to_owned(), ..CellHere::default() },
        |cell| of(db, cell, Some(grid)),
    ))
}

fn of(db: &RecordDb, cell: &Cell, grid: Option<(i32, i32)>) -> CellHere {
    CellHere {
        interior: grid.is_none(),
        grid,
        name: cell_display_name(db, cell),
        region: cell.region.clone().filter(|r| !r.is_empty()),
        sleep_illegal: cell.data.flags.contains(CellFlags::RESTING_IS_ILLEGAL),
    }
}

#[cfg(test)]
mod tests {
    use tes3::esp::{CellData, GameSetting, GameSettingValue, Region};

    use super::*;

    fn db() -> RecordDb {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).expect("kinds");
        let src = db.add_source("test", &[]);
        let interior = |name: &str, flags: CellFlags| Cell {
            name: name.into(),
            data: CellData { flags: flags | CellFlags::IS_INTERIOR, grid: (0, 0) },
            ..Cell::default()
        };
        let exterior = |name: &str, region: Option<&str>, grid: (i32, i32)| Cell {
            name: name.into(),
            region: region.map(Into::into),
            data: CellData { flags: CellFlags::empty(), grid },
            ..Cell::default()
        };
        db.define(src, RecordId::new("Zz Hall"), interior("Zz Hall", CellFlags::RESTING_IS_ILLEGAL)).expect("hall");
        db.define(src, RecordId::new("Zz Cave"), interior("Zz Cave", CellFlags::empty())).expect("cave");
        db.define(src, mw_records::keys::exterior((2, -3)), exterior("Zz Town", Some("zz region"), (2, -3))).expect("town");
        db.define(src, mw_records::keys::exterior((5, 5)), exterior("", Some("zz region"), (5, 5))).expect("wild");
        db.define(src, mw_records::keys::exterior((6, 5)), exterior("", None, (6, 5))).expect("no region");
        db.define(src, RecordId::new("zz region"), Region { id: "zz region".into(), name: "Zz Coast".into(), ..Region::default() }).expect("region");
        let gmst = GameSetting { id: "sDefaultCellname".into(), value: GameSettingValue::String("Zz Wilds".into()), ..GameSetting::default() };
        db.define(src, RecordId::new("sDefaultCellname"), gmst).expect("gmst");
        db
    }

    /// A point inside exterior square `grid`.
    fn inside(grid: (i32, i32)) -> WorldPos {
        WorldPos::from_f64(convert::grid_corner(grid.0, grid.1) + glam::DVec3::new(5.0, 0.0, -5.0))
    }

    #[test]
    fn an_interior_is_its_own_cell_with_its_sleep_flag() {
        let db = db();
        let hall = cell_here(&db, &ids::interior("zz hall"), WorldPos::ORIGIN).expect("a cell");
        assert_eq!(hall, CellHere { interior: true, grid: None, name: "Zz Hall".into(), region: None, sleep_illegal: true });
        let cave = cell_here(&db, &ids::interior("Zz Cave"), WorldPos::ORIGIN).expect("a cell");
        assert!(cave.interior && !cave.sleep_illegal);
        assert_eq!(cell_here(&db, &WorldspaceId::new("level:zz"), WorldPos::ORIGIN), None, "no Morrowind cell");
    }

    #[test]
    fn outside_the_grid_square_names_the_cell_as_openmw_does() {
        let db = db();
        let ext = ids::exterior();
        let town = cell_here(&db, &ext, inside((2, -3))).expect("town");
        assert_eq!((town.grid, town.name.as_str(), town.region.as_deref(), town.sleep_illegal), (Some((2, -3)), "Zz Town", Some("zz region"), false));
        assert_eq!(cell_here(&db, &ext, inside((5, 5))).expect("wild").name, "Zz Coast", "nameless: the region's name");
        assert_eq!(cell_here(&db, &ext, inside((6, 5))).expect("no region").name, "Zz Wilds", "no region: sDefaultCellname");
        let none = cell_here(&db, &ext, inside((40, 40))).expect("no record");
        assert_eq!((none.grid, none.name.as_str(), none.sleep_illegal), (Some((40, 40)), "Zz Wilds", false));
    }
}
