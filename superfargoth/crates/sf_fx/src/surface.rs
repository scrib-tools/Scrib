//! Which effect a blow on the world plays: record kind [`SURFACE_KIND`], one record per surface by its name, and [`DEFAULT`] for
//! every surface without one and every field left out.

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordId};

use crate::{DEFAULT, NOTHING};

/// Record kind of a surface's looks; the record id is the surface's name.
pub const SURFACE_KIND: &str = "sf.fx.surface";

/// The effects of one surface (record [`SURFACE_KIND`]): ids of `sf.fx.effect` records. A field left out: the [`DEFAULT`] record's.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfaceFx {
    /// Where a weapon's swing meets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hit: Option<RecordId>,
}

impl SurfaceFx {
    /// The effect a blow on the surface `name` plays: its own record's, else the default's. `None`: nothing plays.
    #[must_use]
    pub fn hit<'a>(db: &'a RecordDb, name: &str) -> Option<&'a RecordId> {
        let of = |id: &str| db.get::<Self>(&RecordId::new(id)).and_then(|r| r.hit.as_ref());
        of(name).or_else(|| of(DEFAULT)).filter(|id| id.as_str() != NOTHING)
    }
}
