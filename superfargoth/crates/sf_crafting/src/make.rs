//! Carrying a make or a taste out, the same for every game whose items are plain records (crafting.md "What a made thing is").

use sf_effects::Tag;
use sf_rpg::{AttrValue, Attrs, Loadout, StackId};
use sf_records::RecordId;

use crate::mix::{Made, Maker, Making};
use crate::notebook::Notebook;
use crate::session::{Refusal, Staged};

/// What came of a make.
#[derive(Clone, Debug, PartialEq)]
pub struct Done {
    /// What each time gave.
    pub made: Made,
    /// Pieces, all times together.
    pub pieces: u32,
    /// The notebook has a page it did not have, or one that was only found.
    pub new: bool,
}

impl Made {
    /// The powers as a stack carries them: the power's id to its strength. Like results are alike, so they stack.
    #[must_use]
    pub fn attrs(&self) -> Attrs {
        self.powers.iter().fold(Attrs::new(), |attrs, (power, strength)| attrs.with(power.clone(), AttrValue::Float(*strength)))
    }
}

impl Staged {
    /// Makes what is in the places [`Staged::count`] times: the pieces leave `bag`, the result comes in, `book` writes its
    /// page. The places then follow what is left ([`Staged::settle`]).
    ///
    /// # Errors
    /// Why not; then nothing has changed.
    pub fn make(&mut self, making: &Making, way: &RecordId, maker: Maker, bag: &mut Loadout, book: &mut Notebook) -> Result<Done, Refusal> {
        self.ready(making.way(way).ok_or(Refusal::NoWay)?, bag.inventory())?;
        if self.count == 0 || self.count > self.most(bag.inventory()) {
            return Err(Refusal::Gone);
        }
        let items = self.items(bag.inventory());
        let made = making.mix(way, &items, maker).ok_or(Refusal::NoWay)?;
        let pieces = made.amount.checked_mul(self.count).ok_or(Refusal::NoRoom)?;
        // On a copy: a refusal half way leaves the bag whole.
        let mut after = bag.clone();
        for (stack, count) in self.costs(self.count) {
            after.take(stack, count).map_err(|_| Refusal::Gone)?;
        }
        after.add(made.item.clone(), pieces, made.attrs()).map_err(|_| Refusal::NoRoom)?;
        *bag = after;
        let new = book.write(making, way, &items, &made);
        self.settle(bag.inventory());
        Ok(Done { made, pieces, new })
    }

    /// Tries one piece of `stack` where [`Way::taste`](crate::Way::taste) lets one: the piece leaves `bag`, `book` learns one
    /// trait of the item, and the places follow what is left.
    ///
    /// # Errors
    /// Why not; then nothing has changed. [`Refusal::Known`]: no piece is used up to learn nothing.
    pub fn taste(&mut self, making: &Making, way: &RecordId, stack: StackId, bag: &mut Loadout, book: &mut Notebook) -> Result<(RecordId, Tag), Refusal> {
        let way = making.way(way).filter(|w| w.taste.is_some()).ok_or(Refusal::NoWay)?;
        let item = bag.inventory().get(stack).ok_or(Refusal::Gone)?.item.clone();
        if !making.fits(way, &item) {
            return Err(Refusal::Unfit);
        }
        // On a copy: a refusal leaves the bag whole.
        let mut after = bag.clone();
        after.take(stack, 1).map_err(|_| Refusal::Gone)?;
        let tag = book.taste(making, &item).ok_or(Refusal::Known)?;
        *bag = after;
        self.settle(bag.inventory());
        Ok((item, tag))
    }
}
