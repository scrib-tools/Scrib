//! Where a new game begins ([`StartPlace`], kind [`KIND`]): records, so a mod moves the start or adds one more. The game puts
//! the player at [`Starts::new_game`]; the bake may prepare the ground around each before the rest (nav.md "Bake").

use glam::{DVec3, Quat, Vec3};
use serde::{Deserialize, Serialize};
use sf_coords::{WorldPos, WorldTransform};
use sf_records::{RecordDb, RecordError, RecordId};
use sf_world::WorldspaceId;

use crate::worldspaces::door_ends;
use crate::{find_cell, ids};

/// Record kind of a [`StartPlace`].
// content: code (the id of a record format, not of a record)
pub const KIND: &str = "mw.start_place";

/// A place a game can begin at.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartPlace {
    pub at: StartAt,
    /// New Game begins here. Of several, the one that came last (the last mod's).
    #[serde(default)]
    pub new_game: bool,
}

/// How a [`StartPlace`] says where.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum StartAt {
    /// Outside, where the interior `cell`'s door with the base id `door` leads; any of its doors out when it has none such.
    DoorOut { cell: String, door: String },
    /// An exact place: the interior `name`, or outdoors when that is empty.
    Cell {
        #[serde(default)]
        name: String,
        /// The feet: metres east, north, up.
        pos: (f64, f64, f64),
        /// Degrees clockwise from north.
        #[serde(default)]
        yaw: f32,
    },
}

/// Registers [`KIND`] with `db`.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<StartPlace>(KIND)
}

/// A [`StartPlace`] found in the content.
#[derive(Clone, Debug, PartialEq)]
pub struct Start {
    pub id: RecordId,
    pub worldspace: WorldspaceId,
    /// The feet, turned as an arrival marker is.
    pub pose: WorldTransform,
    pub new_game: bool,
}

/// What [`places`] found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Starts {
    /// In the order the records came.
    pub list: Vec<Start>,
    /// Records whose place is not in the content, and why.
    pub refused: Vec<(RecordId, String)>,
    /// The record New Game takes, found or not.
    chosen: Option<RecordId>,
}

impl Starts {
    /// Where New Game begins.
    ///
    /// # Errors
    /// No record says so, or the one that does names a place that is not there.
    pub fn new_game(&self) -> Result<&Start, String> {
        let id = self.chosen.as_ref().ok_or_else(|| format!("no start for a new game: the records need a {KIND} with new_game: true"))?;
        if let Some((_, why)) = self.refused.iter().find(|(r, _)| r == id) {
            return Err(format!("the start of a new game ({KIND} {id}): {why}"));
        }
        self.list.iter().find(|s| s.id == *id).ok_or_else(|| format!("no {KIND} {id}"))
    }
}

/// Every start place of the records, looked up in the cells of `db`.
#[must_use]
pub fn places(db: &RecordDb) -> Starts {
    let mut out = Starts::default();
    for (id, place) in db.iter::<StartPlace>() {
        if place.new_game {
            out.chosen = Some(id.clone());
        }
        match find(db, &place.at) {
            Ok((worldspace, pose)) => out.list.push(Start { id: id.clone(), worldspace, pose, new_game: place.new_game }),
            Err(why) => out.refused.push((id.clone(), why)),
        }
    }
    out
}

fn interior(db: &RecordDb, name: &str) -> Result<WorldspaceId, String> {
    find_cell(db, name).filter(|c| c.is_interior()).map(ids::worldspace_of).ok_or_else(|| format!("no interior {name:?}"))
}

fn find(db: &RecordDb, at: &StartAt) -> Result<(WorldspaceId, WorldTransform), String> {
    match at {
        StartAt::DoorOut { cell, door } => {
            let (inside, outside) = (interior(db, cell)?, ids::exterior());
            let (ends, _) = door_ends(db);
            let outs: Vec<_> = ends.iter().filter(|e| e.worldspace == inside && e.destination == outside).collect();
            // Any door out if a mod renames it.
            let end = outs.iter().find(|e| e.base.eq_ignore_ascii_case(door)).or(outs.first());
            end.map(|e| (outside, e.arrival)).ok_or_else(|| format!("no door from {cell:?} into the exterior"))
        }
        StartAt::Cell { name, pos: (east, north, up), yaw } => {
            let worldspace = if name.trim().is_empty() { ids::exterior() } else { interior(db, name)? };
            let (pos, rotation) = (WorldPos::from_f64(DVec3::new(*east, *up, -north)), Quat::from_rotation_y(-yaw.to_radians()));
            Ok((worldspace, WorldTransform { pos, rotation, scale: Vec3::ONE }))
        }
    }
}

#[cfg(test)]
#[path = "start_tests.rs"]
mod tests;
