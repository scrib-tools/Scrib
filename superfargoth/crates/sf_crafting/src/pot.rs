//! Making without a window (crafting.md "In the world"): what stands in the world and holds what was thrown in until it is
//! made. Unlike [`crate::Staged`], a thing that goes in leaves the bag at once, so the game keeps a pot in its save.

use serde::{Deserialize, Serialize};
use sf_records::RecordId;
use sf_rpg::{Loadout, StackId};

use crate::make::Done;
use crate::mix::{Maker, Making};
use crate::notebook::Notebook;
use crate::session::Refusal;

/// What was thrown in, one piece each, in that order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Pot {
    things: Vec<RecordId>,
}

impl Pot {
    #[must_use]
    pub fn things(&self) -> &[RecordId] {
        &self.things
    }

    /// Whether a piece of `item` could go in now.
    ///
    /// # Errors
    /// Why not.
    pub fn takes(&self, making: &Making, way: &RecordId, item: &RecordId) -> Result<(), Refusal> {
        let way = making.way(way).filter(|w| w.otherwise.is_some()).ok_or(Refusal::NoWay)?;
        if !making.fits(way, item) {
            Err(Refusal::Unfit)
        } else if self.things.len() >= usize::from(way.places) {
            Err(Refusal::Full)
        } else if !way.twins && self.things.contains(item) {
            Err(Refusal::Twin)
        } else {
            Ok(())
        }
    }

    /// One piece of `stack` goes from `bag` into it.
    ///
    /// # Errors
    /// Why not; then nothing has changed.
    pub fn throw_in(&mut self, making: &Making, way: &RecordId, stack: StackId, bag: &mut Loadout) -> Result<(), Refusal> {
        let item = bag.inventory().get(stack).ok_or(Refusal::Gone)?.item.clone();
        self.takes(making, way, &item)?;
        bag.take(stack, 1).map_err(|_| Refusal::Gone)?;
        self.things.push(item);
        Ok(())
    }

    /// Makes one thing of all that is in: it goes into `bag`, `book` writes its page, and the pot is empty.
    ///
    /// # Errors
    /// Why not; then nothing has changed.
    pub fn make(&mut self, making: &Making, way: &RecordId, maker: Maker, bag: &mut Loadout, book: &mut Notebook) -> Result<Done, Refusal> {
        let least = making.way(way).ok_or(Refusal::NoWay)?.least;
        if self.things.is_empty() || self.things.len() < usize::from(least) {
            return Err(Refusal::TooFew);
        }
        let made = making.mix(way, &self.things, maker).ok_or(Refusal::NoWay)?;
        bag.add(made.item.clone(), made.amount, made.attrs()).map_err(|_| Refusal::NoRoom)?;
        let new = book.write(making, way, &self.things, &made);
        self.things.clear();
        Ok(Done { pieces: made.amount, made, new })
    }
}
