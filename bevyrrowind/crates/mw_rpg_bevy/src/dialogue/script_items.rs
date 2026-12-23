//! What a script's or a result's `AddItem` really gives.
//!
//! - A **levelled list** is rolled at once at the player's level ([`initial_items`]) and what it rolls goes in, never the
//!   list. The draw comes from who receives it, the game minute and a count of the lists rolled so far, so a reward asked
//!   for twice in one minute rolls twice.
//! - A **gold pile** is coins, one a piece ([`gold_as_001`]).
//!
//! Behaviour from `OpenMW` (GPL-3.0) `5ce1fd46`: `apps/openmw/mwscript/containerextensions.cpp` (`OpAddItem`,
//! `addRandomToStore`), `mwworld/containerstore.cpp` (`addImp`). Different: the player is told the rolled items' names, where
//! `OpenMW`'s message names the list (which has none). A script that asks for the count of what a list gave, in the same run
//! as the `AddItem`, does not see it yet: the effects land when the run ends.

use mw_rpg::{LevelledRoll, MwSheets, Target, gold_as_001, initial_items};
use sf_records::RecordId;
use sf_rpg::{ActorKey, Attrs, ConversationCtx, Holder, RpgCommand, RpgEvent};
use tes3::esp::LeveledItem;

use super::Rpg;

impl Rpg {
    /// `AddItem`: a levelled list gives what it rolls.
    pub(super) fn add_items(&mut self, ctx: &ConversationCtx, target: &Target, item: &RecordId, count: u32, sheets: &dyn MwSheets) -> Vec<RpgEvent> {
        let holder = self.content.target(ctx, target, &self.script_locals);
        let given = self.script_gives(holder, item, count, crate::inventory::player_level(sheets));
        let mut events = Vec::new();
        if let Some((holder, inv)) = self.character(ctx, target, sheets) {
            for (item, count) in given {
                events.extend(inv.apply(RpgCommand::AddItem { holder, item, count, attrs: Attrs::new() }).unwrap_or_default());
            }
        } else if let Some(key) = holder {
            // Nobody the talk knows (a creature): what it is given is kept, without what its record carries.
            let store = self.state.inventories.entry(key).or_default();
            for (item, count) in given {
                let add = RpgCommand::AddItem { holder: Holder::Actor(key), item, count, attrs: Attrs::new() };
                events.extend(store.apply(add).unwrap_or_default());
            }
        }
        events
    }

    /// `RemoveItem` removes what there is (no error past zero).
    pub(super) fn remove_items(&mut self, ctx: &ConversationCtx, target: &Target, item: &RecordId, count: u32, sheets: &dyn MwSheets) -> Vec<RpgEvent> {
        let item = gold_as_001(item);
        let Some((holder, inv)) = self.character(ctx, target, sheets) else { return Vec::new() };
        let count = count.min(u32::try_from(inv.loadout.count(&item)).unwrap_or(u32::MAX));
        if count == 0 {
            return Vec::new();
        }
        inv.apply(RpgCommand::RemoveItem { holder, item, count }).unwrap_or_default()
    }

    /// The items an `AddItem` of `count` `item` puts in `holder`'s bag (`None`: the player's), one entry per item.
    #[allow(clippy::cast_possible_truncation, reason = "splits the u128 key into its two u64 halves")]
    pub(super) fn script_gives(&mut self, holder: Option<ActorKey>, item: &RecordId, count: u32, level: u16) -> Vec<(RecordId, u32)> {
        let db = &self.content.records;
        if db.get::<LeveledItem>(item).is_none() {
            return vec![(gold_as_001(item), count)];
        }
        let key = holder.map_or(0, |k| k.0);
        let now = self.game_time();
        let words = [key as u64, (key >> 64) as u64, u64::from(level), now.total_minutes(), self.lists_rolled];
        let pieces = i32::try_from(count).unwrap_or(i32::MAX);
        let mut given: Vec<(RecordId, u32)> = Vec::new();
        for (item, count) in initial_items(db, item, pieces, level, &mut LevelledRoll::new(&words)) {
            let item = gold_as_001(&item);
            match given.iter_mut().find(|(i, _)| *i == item) {
                Some((_, n)) => *n += count,
                None => given.push((item, count)),
            }
        }
        self.lists_rolled += 1;
        given
    }
}
