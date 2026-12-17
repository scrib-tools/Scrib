//! Placements of the content files left out or moved by a record ([`PlacementChange`], kind [`KIND`]): the original files stay
//! as they are, and any mod adds one more, patches or deletes these by id. Applied where every placement is made
//! ([`crate::MwWorldSource::build`]), so the index, the far field, the navmesh and the waters all see the same world.

use std::collections::HashMap;

use glam::DVec3;
use serde::{Deserialize, Serialize};
use sf_coords::WorldPos;
use sf_records::{RecordDb, RecordError, RecordId};
use sf_world::{Placement, PlacementId};

use crate::ids::placement_id;

/// Record kind of a [`PlacementChange`].
// content: code (the id of a record format, not of a record)
pub const KIND: &str = "mw.world.placement";

/// One reference of a content file, and what becomes of it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlacementChange {
    /// The content file that first placed it (`Morrowind.esm`).
    pub file: String,
    /// Its number in that file (`FRMR`).
    pub reference: u32,
    /// It is not in the world.
    #[serde(default)]
    pub remove: bool,
    /// Moved by this much: metres east, north, up.
    #[serde(default)]
    pub shift: (f64, f64, f64),
}

/// Registers [`KIND`] with `db`.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<PlacementChange>(KIND)
}

/// Every change of the records, by the placement it names. Two for the same one: the later id has the say.
pub(crate) struct Changes<'a>(HashMap<PlacementId, (&'a RecordId, &'a PlacementChange, bool)>);

impl<'a> Changes<'a> {
    pub fn new(db: &'a RecordDb) -> Self {
        Self(db.iter::<PlacementChange>().map(|(id, c)| (placement_id(&c.file, c.reference), (id, c, false))).collect())
    }

    /// `placement` as the records want it, `None` when they leave it out.
    pub fn apply(&mut self, mut placement: Placement) -> Option<Placement> {
        let Some((_, change, met)) = self.0.get_mut(&placement.id) else { return Some(placement) };
        *met = true;
        let (east, north, up) = change.shift;
        let at = &mut placement.transform.pos;
        *at = WorldPos::from_f64(at.to_f64() + DVec3::new(east, up, -north));
        (!change.remove).then_some(placement)
    }

    /// The changes whose reference is nowhere: a wrong number, or a content file that is not loaded.
    pub fn unmet(&self) -> Vec<RecordId> {
        let mut unmet: Vec<RecordId> = self.0.values().filter(|c| !c.2).map(|c| c.0.clone()).collect();
        unmet.sort();
        unmet
    }
}
