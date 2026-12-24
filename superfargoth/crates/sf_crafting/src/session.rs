//! What a player has picked so far (crafting.md "The session"). A place names a stack; nothing moves until the game makes
//! it, and closing forgets it. Every question looks at the stacks as they are now. For any rules: a game with rules of its
//! own stages by the same [`Way`].

use std::cmp::Reverse;

use serde::{Deserialize, Serialize};
use sf_records::RecordId;
use sf_rpg::{Inventory, Loadout, StackId};

use crate::data::Way;

/// What the player carries.
pub trait Stock {
    /// The item of a stack and how many pieces there are.
    fn stack(&self, id: StackId) -> Option<(&RecordId, u32)>;
}

impl Stock for Inventory {
    fn stack(&self, id: StackId) -> Option<(&RecordId, u32)> {
        self.get(id).map(|s| (&s.item, s.count))
    }
}

/// Why a thing does not go in, or nothing can be made; nothing is used up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Every place is filled.
    Full,
    /// The same thing is in already ([`Way::twins`]).
    Twin,
    /// It does not belong there ([`Way::accepts`]).
    Unfit,
    /// No piece of it is left.
    Gone,
    /// Too little is in ([`Way::least`]).
    TooFew,
    /// The result does not fit in with what is carried.
    NoRoom,
    /// The way is not there, is worked out by the game's own rules ([`Way::otherwise`]), or tries nothing ([`Way::taste`]).
    NoWay,
    /// The player knows all there is to know of it.
    Known,
}

/// The filled places and how many times to make it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Staged {
    /// In the order they were filled; a stack may stand twice, one piece each.
    pub slots: Vec<StackId>,
    pub count: u32,
}

impl Default for Staged {
    fn default() -> Self {
        Self { slots: Vec::new(), count: 1 }
    }
}

impl Staged {
    fn uses(&self, stack: StackId) -> u32 {
        self.slots.iter().map(|p| u32::from(*p == stack)).sum()
    }

    /// One piece of stack `id` in the next free place; `fits` says whether the item belongs there.
    ///
    /// # Errors
    /// Why not.
    pub fn add(&mut self, way: &Way, stock: &impl Stock, id: StackId, fits: impl Fn(&RecordId) -> bool) -> Result<(), Refusal> {
        let (item, pieces) = stock.stack(id).ok_or(Refusal::Gone)?;
        if !fits(item) {
            return Err(Refusal::Unfit);
        }
        if self.slots.len() >= usize::from(way.places) {
            return Err(Refusal::Full);
        }
        if !way.twins && self.items(stock).contains(item) {
            return Err(Refusal::Twin);
        }
        if self.uses(id) >= pieces {
            return Err(Refusal::Gone);
        }
        self.slots.push(id);
        Ok(())
    }

    /// What a page says instead of what is in the places. Of several stacks of a thing plain ones go first and what is worn
    /// or held last, as [`Loadout::remove`] has it; among like ones those that allow the most times.
    ///
    /// # Errors
    /// Why not; then the places are as they were.
    pub fn fill(&mut self, way: &Way, bag: &Loadout, items: &[RecordId], fits: impl Fn(&RecordId) -> bool) -> Result<(), Refusal> {
        let (mut staged, stock) = (Self::default(), bag.inventory());
        for item in items {
            let free = stock.stacks().iter().filter(|s| s.item == *item && staged.uses(s.id) < s.count);
            let best = free.min_by_key(|s| (bag.is_equipped(s.id), !s.attrs.is_empty(), Reverse(s.count / (staged.uses(s.id) + 1))));
            staged.add(way, stock, best.ok_or(Refusal::Gone)?.id, &fits)?;
        }
        staged.ready(way, stock)?;
        *self = staged;
        Ok(())
    }

    /// Place `n` empty again.
    pub fn remove(&mut self, n: usize) {
        if n < self.slots.len() {
            self.slots.remove(n);
        }
    }

    /// What is in the places, in their order.
    #[must_use]
    pub fn items(&self, stock: &impl Stock) -> Vec<RecordId> {
        self.slots.iter().filter_map(|p| stock.stack(*p)).map(|(item, _)| item.clone()).collect()
    }

    /// How many times the stacks are enough for.
    #[must_use]
    pub fn most(&self, stock: &impl Stock) -> u32 {
        let times = |p: &StackId| stock.stack(*p).map_or(0, |(_, pieces)| pieces / self.uses(*p).max(1));
        self.slots.iter().map(times).min().unwrap_or(0)
    }

    /// After the stock changed: a place without a piece is empty, and the count is one the stacks are enough for.
    pub fn settle(&mut self, stock: &impl Stock) {
        let mut kept: Vec<StackId> = Vec::new();
        for &place in &self.slots {
            let before = kept.iter().filter(|k| **k == place).count();
            if stock.stack(place).is_some_and(|(_, pieces)| before < pieces as usize) {
                kept.push(place);
            }
        }
        self.slots = kept;
        self.count = self.count.clamp(1, self.most(stock).max(1));
    }

    /// Whether enough is in.
    ///
    /// # Errors
    /// [`Refusal::TooFew`], or [`Refusal::Gone`] for a place whose stack is used up.
    pub fn ready(&self, way: &Way, stock: &impl Stock) -> Result<(), Refusal> {
        if self.slots.len() < usize::from(way.least) {
            Err(Refusal::TooFew)
        } else if self.most(stock) == 0 {
            Err(Refusal::Gone)
        } else {
            Ok(())
        }
    }

    /// What to take out of each stack to make it `times` times.
    #[must_use]
    pub fn costs(&self, times: u32) -> Vec<(StackId, u32)> {
        let mut costs: Vec<(StackId, u32)> = Vec::new();
        for &place in &self.slots {
            if costs.iter().all(|(s, _)| *s != place) {
                costs.push((place, self.uses(place) * times));
            }
        }
        costs
    }
}
