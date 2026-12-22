//! The player's Morrowind cell ([`PlayerCell`]), the game's one answer to "which cell is the player in": the
//! framework's place (`sf_world_bevy::PlayerPlace`: the active worldspace, the player body's position) mapped to
//! its `CELL` record by `mw_world::place::cell_here` (an interior's own record; outside, the grid square's).
//!
//! It feeds, the frame the cell changes:
//! - [`RestPlace`]: sleeping is not allowed in a `RESTING_IS_ILLEGAL` cell (Wait only; a bed still offers sleep,
//!   `sf_rpg::rest`), as `OpenMW` `World::canRest` (`apps/openmw/mwworld/worldimp.cpp:2305`, commit `4e718b5`).
//! - [`Rpg::set_player_cell`]: the name the dialogue's cell condition tests (`OpenMW` `World::getCellName`).
//! - The title of a save (`mw_saves_bevy::menu`), after [`PlayerCellSystems`].
//!
//! A worldspace that is no Morrowind cell (a test level) gives `None` and the defaults (sleep allowed, no name).

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::info;
use mw_world::place::{CellHere, cell_here};
use sf_world_bevy::{PlayerPlace, WorldspaceId};

use crate::dialogue::Rpg;
use crate::inventory::ItemRecords;
use crate::rest::RestPlace;

/// The cell the player is in (module docs); `None` before a place is known or outside Morrowind's cells.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayerCell(pub Option<CellHere>);

/// [`PlayerCell`] and its followers are up to date (in `Update`).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PlayerCellSystems;

/// After `rest::add` (it owns [`RestPlace`]).
pub fn add(app: &mut App) {
    app.init_resource::<PlayerCell>()
        .init_resource::<PlayerPlace>()
        .init_resource::<RestPlace>()
        .add_systems(Update, track_player_cell.run_if(resource_changed::<PlayerPlace>).in_set(PlayerCellSystems).after(sf_world_bevy::place::track_player_place));
}

/// The worldspace and, outside, the grid square: what the record depends on.
type CellKey = (WorldspaceId, Option<(i32, i32)>);

/// [`PlayerPlace`] → [`PlayerCell`], and its followers (module docs). Looks the record up only when the
/// worldspace or the exterior grid square changed.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn track_player_cell(
    place: Res<PlayerPlace>,
    records: Option<Res<ItemRecords>>,
    mut cell: ResMut<PlayerCell>,
    mut rest: ResMut<RestPlace>,
    rpg: Option<ResMut<Rpg>>,
    mut last: Local<Option<CellKey>>,
) {
    let Some(records) = records else { return };
    let key = place.location.as_ref().map(|l| {
        let grid = (l.worldspace == mw_world::ids::exterior()).then(|| mw_world::convert::grid_at(l.pos));
        (l.worldspace.clone(), grid)
    });
    if *last == key {
        return;
    }
    let here = place.location.as_ref().and_then(|l| cell_here(&records.0, &l.worldspace, l.pos));
    *last = key;
    if let Some(h) = &here {
        info!("player cell: {:?} {:?} (sleep illegal: {})", h.name, h.grid, h.sleep_illegal);
    }
    rest.set_if_neq(RestPlace { sleep_allowed: !here.as_ref().is_some_and(|h| h.sleep_illegal) });
    if let Some(mut rpg) = rpg {
        let name = here.as_ref().map_or("", |h| h.name.as_str());
        if rpg.player_cell() != name {
            rpg.set_player_cell(name);
        }
    }
    cell.set_if_neq(PlayerCell(here));
}
