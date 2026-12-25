//! `Position` and `PositionCell` (`OpenMW` `mwscript/transformationextensions.cpp` `OpPosition`, `OpPositionCell` @
//! 6b464b5f): a script puts the player, a person or a thing somewhere else.
//!
//! - **The player** goes by the door fade, alone (a forced move: followers stay), and only once for one place while that
//!   move is still to come: a script may say it in every tick. `Position` always means the exterior, and so does
//!   `PositionCell` with a cell nobody knows, both as the original.
//! - **Anybody else** stays in the space they are in with `Position`; an unknown cell moves nobody. The body follows in
//!   `mw_walkers_bevy::hidden` ([`Moved`](mw_walkers_bevy::hidden::Moved)), after a talk with them.
//! - **The turn** of anybody but the player goes through degrees-to-radians twice, as in `Morrowind.exe`: scripts are
//!   written for it.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::{debug, warn};
use bevy_math::{Quat, Vec3};
use mw_game_core::doors::{ARRIVAL_EYE_M, DoorUser};
use mw_rpg::Target;
use mw_world::ids::{exterior, interior, placement_id};
use sf_records::{RecordDb, RecordId};
use sf_rpg::ConversationCtx;
use sf_world::{Location, Placement, PlacementId, WorldspaceId};
use sf_world_bevy::{FadeTransition, StartTravel};
use tes3::esp::Cell;

use super::local_scripts::RegionCell;
use super::{PoisonError, Rpg};

/// Where a script puts the player: at the feet, and the way they face.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct PlayerPlaced {
    to: Location,
    rotation: Quat,
}

/// The space the cell `name` is in: an interior, or the exterior by a cell's or a region's name.
fn space_of(db: &RecordDb, name: &str) -> Option<WorldspaceId> {
    if db.get::<Cell>(&RecordId::new(name)).is_some_and(Cell::is_interior) {
        return Some(interior(name));
    }
    let named = |c: &Cell| c.name.eq_ignore_ascii_case(name) || c.region.as_deref().is_some_and(|r| r.eq_ignore_ascii_case(name));
    (!name.is_empty() && db.iter::<Cell>().any(|(_, c)| !c.is_interior() && named(c))).then(exterior)
}

fn space(cell: &RegionCell) -> WorldspaceId {
    match cell {
        RegionCell::Exterior(..) => exterior(),
        RegionCell::Interior(name) => interior(name),
    }
}

impl Rpg {
    /// `Position` (`cell`: `None`) or `PositionCell` (module docs).
    #[allow(clippy::cast_possible_truncation, reason = "the original's coordinates are f32")]
    pub(super) fn place(&mut self, ctx: &ConversationCtx, target: &Target, cell: Option<&str>, at: [f64; 3], turn: f64) {
        let at = at.map(|v| v as f32);
        let named = cell.map(|name| space_of(&self.content.records, name).ok_or(name));
        if let Some(Err(name)) = named {
            warn!("scripts: PositionCell: no cell {name:?}");
        }
        if *target == Target::Player {
            let to = Location::new(named.and_then(Result::ok).unwrap_or_else(exterior), mw_world::convert::world_pos(at));
            self.player_placed = Some(PlayerPlaced { to, rotation: Quat::from_rotation_y(-turn.to_radians() as f32) });
            return;
        }
        if matches!(named, Some(Err(_))) {
            return;
        }
        let Some((now, mut placement)) = self
            .content
            .target(ctx, target, &self.script_locals)
            .and_then(|key| self.placement_of_id(PlacementId(key.0)))
        else {
            debug!("scripts: Position: {target:?} is nowhere");
            return;
        };
        let turned = turn.to_radians().to_radians() as f32;
        let transform = mw_world::convert::world_transform(at, [0.0, 0.0, turned], 1.0);
        (placement.transform.pos, placement.transform.rotation) = (transform.pos, transform.rotation);
        self.placed.push((named.and_then(Result::ok).unwrap_or(now), placement));
    }

    /// The space `id` is in and its placement: as this tick or play left it, else its record's.
    fn placement_of_id(&self, id: PlacementId) -> Option<(WorldspaceId, Placement)> {
        if let Some(moved) = self.placed.iter().rev().find(|(_, p)| p.id == id) {
            return Some(moved.clone());
        }
        let overlay = self.content.overlay.0.read().unwrap_or_else(PoisonError::into_inner);
        if let Some((ws, placement)) = overlay.placed(id) {
            return Some((ws.clone(), placement.clone()));
        }
        let cell = self.script_locals.objects.record_cell(id.0)?;
        let db = &self.content.records;
        let key = match cell {
            RegionCell::Exterior(x, y) => mw_records::keys::exterior((*x, *y)),
            RegionCell::Interior(name) => RecordId::new(name),
        };
        db.get::<Cell>(&key)?.references.iter().find_map(|(&(source, index), reference)| {
            let file = &db.sources().get(source as usize)?.name;
            (placement_id(file, index) == id).then(|| mw_world::source::placement(db, file, index, reference))?
        }).map(|placement| (space(cell), placement))
    }
}

pub(super) fn add(app: &mut App) {
    app.add_message::<StartTravel>().add_systems(Update, send_player.run_if(resource_exists::<Rpg>));
}

/// Sends the player where a script put them, once per place while that travel is still to come.
fn send_player(
    mut rpg: ResMut<Rpg>,
    fade: Option<Res<FadeTransition>>,
    travelers: Query<Entity, With<DoorUser>>,
    mut travel: MessageWriter<StartTravel>,
    mut sent: Local<Option<(PlayerPlaced, bool)>>,
) {
    // The fade reads the message in this frame or the next one: `sent` holds that long by itself.
    if let Some((_, fresh)) = &mut *sent
        && !std::mem::take(fresh)
        && !fade.is_some_and(|f| f.travel_ahead())
    {
        *sent = None;
    }
    if rpg.player_placed.is_none() {
        return;
    }
    let Some(placed) = rpg.bypass_change_detection().player_placed.take() else { return };
    if sent.as_ref().is_some_and(|(last, _)| *last == placed) {
        return;
    }
    let Some(traveler) = travelers.iter().next() else {
        debug!("scripts: Position: nobody to move");
        return;
    };
    let to = Location::new(placed.to.worldspace.clone(), placed.to.pos.offset(Vec3::Y * ARRIVAL_EYE_M));
    travel.write(StartTravel { traveler, to, rotation: placed.rotation, reload: false, party: false });
    *sent = Some((placed, true));
}

#[cfg(test)]
#[path = "script_places_tests.rs"]
mod tests;
