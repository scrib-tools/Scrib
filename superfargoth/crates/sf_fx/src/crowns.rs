//! The tree crowns near the eye (feature `bevy`): who knows where trees stand lists them, who sheds their leaves reads them, and
//! neither links the other (`docs/specs/fall-leaves.md`).

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use glam::Vec3;
use sf_coords::WorldPos;
use sf_records::RecordId;

/// A crown under the open sky. One under a roof is not listed.
#[derive(Clone, Debug, PartialEq)]
pub struct Crown {
    /// The tree's own number among all of its lister, the same each time.
    pub key: u64,
    pub middle: WorldPos,
    /// Half its size, metres.
    pub half: Vec3,
    /// The ground below it: a place on it and its way up.
    pub ground: (WorldPos, Vec3),
    /// A `sf.fx.shed` record.
    pub sheds: RecordId,
}

/// The crowns round the eye, by who lists them.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct SheddingCrowns {
    /// Around where, and how far, crowns are wanted; none: nobody reads them, so nobody needs to look. Changes only when the eye has
    /// gone some way: a lister runs when it changes.
    pub wanted: Option<(WorldPos, f32)>,
    lists: HashMap<&'static str, Vec<Crown>>,
}

impl SheddingCrowns {
    /// What `lister` knows of now, in place of what it said before.
    pub fn list(&mut self, lister: &'static str, crowns: Vec<Crown>) {
        self.lists.insert(lister, crowns);
    }

    pub fn iter(&self) -> impl Iterator<Item = (&'static str, &Crown)> {
        self.lists.iter().flat_map(|(lister, crowns)| crowns.iter().map(|c| (*lister, c)))
    }
}
