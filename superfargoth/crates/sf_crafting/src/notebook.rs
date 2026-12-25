//! What one player has learned (crafting.md "The notebook"). A save keeps it as it is.
//!
//! - **Tasting** a thing tells its strongest trait not yet known. It costs the piece ([`crate::Staged::taste`]).
//! - **A mix** writes its page and tells, of each thing in it, the traits that had a part.
//! - **A page found** stands in the notebook like one written, but teaches no traits until it is tried.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sf_effects::Tag;
use sf_records::RecordId;

use crate::mix::{Made, Maker, Making};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Notebook {
    known: BTreeMap<RecordId, BTreeSet<Tag>>,
    /// By the way and the things, sorted: the order they went in does not count.
    pages: BTreeMap<(RecordId, Vec<RecordId>), Written>,
}

/// A page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Written {
    pub outcome: RecordId,
    /// The player has made it; else it was found.
    pub tried: bool,
}

/// What a player can tell of a mix beforehand.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Expected {
    /// What comes out; `None`: not made yet and on no page.
    pub outcome: Option<RecordId>,
    /// The powers, in the result's order; `None` for one the player cannot tell.
    pub powers: Vec<Option<(RecordId, f32)>>,
}

fn key(way: &RecordId, items: &[RecordId]) -> (RecordId, Vec<RecordId>) {
    let mut items = items.to_vec();
    items.sort();
    (way.clone(), items)
}

impl Notebook {
    /// What the player knows `item` to be.
    pub fn known(&self, item: &RecordId) -> impl Iterator<Item = &Tag> {
        self.known.get(item).into_iter().flatten()
    }

    /// The pages: way, things, what came out.
    pub fn pages(&self) -> impl Iterator<Item = (&RecordId, &[RecordId], &Written)> {
        self.pages.iter().map(|((way, items), page)| (way, items.as_slice(), page))
    }

    #[must_use]
    pub fn page(&self, way: &RecordId, items: &[RecordId]) -> Option<&Written> {
        self.pages.get(&key(way, items))
    }

    /// The trait the next taste of `item` tells; `None`: there is nothing more to learn.
    #[must_use]
    pub fn untold<'a>(&self, making: &'a Making, item: &RecordId) -> Option<&'a Tag> {
        let known = self.known.get(item);
        let hidden = making.traits(item)?.0.iter().filter(|(t, _)| known.is_none_or(|k| !k.contains(*t)));
        // The first of the strongest.
        hidden.reduce(|best, next| if next.1 > best.1 { next } else { best }).map(|(tag, _)| tag)
    }

    /// Learns what a taste of `item` tells ([`Self::untold`]). The piece is taken by [`crate::Staged::taste`].
    pub fn taste(&mut self, making: &Making, item: &RecordId) -> Option<Tag> {
        let tag = self.untold(making, item)?;
        self.known.entry(item.clone()).or_default().insert(tag.clone());
        Some(tag.clone())
    }

    /// Writes down a mix that was made. True: a new page, or one found and now tried.
    pub fn write(&mut self, making: &Making, way: &RecordId, items: &[RecordId], made: &Made) -> bool {
        for item in items {
            let part = making.part_in(item, &made.powers);
            if !part.is_empty() {
                self.known.entry(item.clone()).or_default().extend(part);
            }
        }
        let page = Written { outcome: made.outcome.clone(), tried: true };
        self.pages.insert(key(way, items), page).is_none_or(|before| !before.tried)
    }

    /// Takes the page `id` in. True: it told something new.
    pub fn find(&mut self, making: &Making, id: &RecordId) -> bool {
        let Some(page) = making.page(id) else { return false };
        let (way, items) = (RecordId::new(&page.way), page.items.iter().map(|i| RecordId::new(i)).collect::<Vec<_>>());
        let Some(made) = making.mix(&way, &items, Maker::default()) else { return false };
        let mut new = false;
        self.pages.entry(key(&way, &items)).or_insert_with(|| {
            new = true;
            Written { outcome: made.outcome, tried: false }
        });
        new
    }

    /// What the player can tell of `made` beforehand: all of it once there is a page, else the powers that something in the
    /// mix is known to feed.
    #[must_use]
    pub fn expect(&self, making: &Making, way: &RecordId, items: &[RecordId], made: &Made) -> Expected {
        let page = self.page(way, items);
        let feeds = |power: &RecordId| {
            let from = making.power(power).map(|p| p.from.as_slice()).unwrap_or_default();
            items.iter().flat_map(|i| self.known(i)).any(|known| from.iter().any(|s| s.tag.covers(known)))
        };
        Expected {
            outcome: page.map(|p| p.outcome.clone()),
            powers: made.powers.iter().map(|p| (page.is_some() || feeds(&p.0)).then(|| p.clone())).collect(),
        }
    }
}
