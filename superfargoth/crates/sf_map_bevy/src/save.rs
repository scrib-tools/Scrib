//! The `sf/map` section provider (map.md "Co-op and saves"): [`map_section`] pairs the core's
//! [`MapSave`] codec with the world's [`MapRevealRes`]. Wire it with `add_save_section(map_section())` and
//! `on_load_reset(forget_map)`: what the section does not carry (where players stand, the marks) must not outlive a load.
//!
//! - **Check** (before anything of the load applies): a newer or zero version, or a corrupt fog
//!   grid, refuses the whole load with the state untouched.
//! - **Apply** (full replace): the saved state is rebuilt against the loaded [`MapBookRes`]; what the
//!   data no longer has is dropped and logged, one line per kind; an `Always` place a mod added since
//!   is discovered now and sent as [`PlaceDiscoveredMsg`]. A save without the section loads empty.

use bevy_ecs::prelude::*;
use sf_map::{LoadReport, MapSave, SECTION, SAVE_VERSION};
use sf_save_bevy::SaveSection;
use sf_save_bevy::sections::key;

use crate::{MapBookRes, MapExplorers, MapMarks, MapRevealRes, PlaceDiscoveredMsg};

/// Apply order on load: after the framework sections that precede the adapter (nothing here refers
/// to them, the map keys on record ids only).
pub const MAP_SECTION_ORDER: i32 = 360; // tunables: const (an ordering slot among the section orders)

/// The section name below the framework owner (`sf/map`).
const NAME: &str = "map";

/// `sf/map` v1: `get` is `None` while no player has a map (such a world writes no section).
#[must_use]
pub fn map_section() -> SaveSection {
    debug_assert_eq!(SECTION, "sf/map");
    SaveSection::value::<MapSave, _, _>(
        key(NAME),
        SAVE_VERSION,
        |w: &World| {
            let state = w.get_resource::<MapRevealRes>()?;
            state.0.players().next().is_some().then(|| MapSave::capture(&state.0))
        },
        |w: &mut World, save: MapSave| load(w, save),
    )
    .check(|w: &World, save: &MapSave| {
        save.check_version().map_err(|e| e.to_string())?;
        match w.get_resource::<MapBookRes>() {
            // A dry run against the data: a corrupt fog is found here, before anything applies.
            Some(book) => save.clone().apply(&book.0).map(drop).map_err(|e| e.to_string()),
            None => Ok(()),
        }
    })
    .order(MAP_SECTION_ORDER)
}

/// Before a load or a new game applies: nobody explored anything, nobody stands anywhere, nothing is marked. The section then
/// brings back what was saved; the game says again where its players are. A world without the plugin stays without.
pub fn forget_map(w: &mut World) {
    if w.contains_resource::<MapRevealRes>() {
        w.insert_resource(MapRevealRes::default());
        w.insert_resource(MapExplorers::default());
        w.insert_resource(MapMarks::default());
    }
}

fn load(w: &mut World, save: MapSave) {
    let Some(book) = w.get_resource::<MapBookRes>() else {
        // A world without a map (a test level) loads the empty section of every save.
        if !save.players.is_empty() {
            log::warn!("map: a save has an sf/map section but no map data is loaded; the map starts empty");
        }
        w.insert_resource(MapRevealRes::default());
        return;
    };
    match save.apply(&book.0) {
        Ok((reveal, report)) => {
            log_report(&report);
            w.insert_resource(MapRevealRes(reveal));
            w.write_message_batch(report.discovered.into_iter().map(PlaceDiscoveredMsg));
        }
        // The check refused this before; kept so a direct call cannot leave half a state.
        Err(e) => log::warn!("map: sf/map refused: {e}"),
    }
}

fn log_report(r: &LoadReport) {
    if !r.dropped_layers.is_empty() {
        log::info!("map: load dropped the fog of {} removed layer(s): {:?}", r.dropped_layers.len(), r.dropped_layers);
    }
    if !r.dropped_places.is_empty() {
        log::info!("map: load dropped {} removed place(s): {:?}", r.dropped_places.len(), r.dropped_places);
    }
    if !r.dropped_records.is_empty() {
        log::info!("map: load dropped {} removed reveal record(s): {:?}", r.dropped_records.len(), r.dropped_records);
    }
    if r.dropped_pins > 0 {
        log::info!("map: load dropped {} pin(s) on removed layers", r.dropped_pins);
    }
    if !r.resampled.is_empty() {
        log::info!("map: load resampled the fog of {} layer(s) with new geometry: {:?}", r.resampled.len(), r.resampled);
    }
}
