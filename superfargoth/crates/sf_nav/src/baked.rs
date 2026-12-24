//! The navmesh bake's products as the runtime reads them (nav.md "Bake"): one [`BakedTile`] per
//! `nav.tiles` subject and one [`NavLinks`] per worldspace (`nav.links`). Serde (postcard in the
//! store); the steps that make them live in `sf_nav_bake`, so the runtime never links the bake.

use serde::{Deserialize, Serialize};
use sf_world::Location;

use crate::{NavDoorId, OffMeshLink};

/// One doorway's polygons in a tile (nav.md "Doors"): what the door overlay patches.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoorPolys {
    pub door: NavDoorId,
    /// In-tile polygon indices ([`BlobTile::polys`](crate::BlobTile::polys) order), ascending.
    pub polys: Vec<u32>,
}

/// A `nav.tiles` product: the backend's tile blob and its doorways. A tile with no polygons is
/// stored as zero bytes, not as a `BakedTile` ([`BakedTile::decode`] gives `None`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BakedTile {
    pub blob: Vec<u8>,
    /// Sorted by door id; a doorway spanning two tiles is listed in both.
    pub doors: Vec<DoorPolys>,
}

impl BakedTile {
    /// The product bytes: empty for an empty tile.
    pub fn encode(&self) -> Result<Vec<u8>, postcard::Error> {
        if self.blob.is_empty() {
            return Ok(Vec::new());
        }
        postcard::to_stdvec(self)
    }

    /// `None` for an empty tile.
    pub fn decode(bytes: &[u8]) -> Result<Option<Self>, postcard::Error> {
        if bytes.is_empty() {
            return Ok(None);
        }
        postcard::from_bytes(bytes).map(Some)
    }
}

/// A door's approach point in one worldspace (nav.md "Doors"): the walkable point in front of it
/// that the worldspace graph's edge ends at.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DoorApproach {
    pub door: NavDoorId,
    pub at: Location,
}

/// A `nav.links` product: one worldspace's off-mesh links and door approach points, sorted by id.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NavLinks {
    pub links: Vec<OffMeshLink>,
    pub doors: Vec<DoorApproach>,
}
