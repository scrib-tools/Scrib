//! What a carried item's script hears when the player uses it: `OnPCEquip` and `PCSkipEquip`.
//!
//! They are the script's own locals, named by it (`short OnPCEquip`), not events: the game writes them, the script reads
//! them on its next tick and clears them itself. A script that declares neither hears nothing. Scripts stand while a menu
//! stops the clock, so what a use in the bag set off shows once the bag closes.
//!
//! On a use from the bag ([`Rpg::item_hears_use`]):
//!
//! 1. `PCSkipEquip` is 1: the script keeps the use for itself. `OnPCEquip` becomes 1 and nothing else happens.
//! 2. Else `OnPCEquip` starts at 0, and becomes 1 once the thing is put on, drunk or used. An ingredient and a repair hammer
//!    never set it.
//! 3. A book or note opens and sets **`PCSkipEquip`** to 1, not `OnPCEquip`: a note's script asks for that and clears it.
//!    Until it does, that 1 is the game's own and keeps nothing shut: the note opens again, also while the bag is open.
//!
//! Taken off, by hand or to make room, `OnPCEquip` is 0 again ([`Rpg::items_hear_worn`]).
//!
//! Behaviour from `OpenMW` (GPL-3.0) `5ce1fd46`: `apps/openmw/mwgui/inventorywindow.cpp` (`useItem`),
//! `mwworld/inventorystore.cpp` (`unequipSlot`), `mwworld/class.cpp` (`canBeEquipped`: a plain thing says yes, so its use
//! sets the flag though nothing is worn), `mwscript/locals.cpp` (`setVar`: nothing without the local); its issue 4141 for
//! the books. As there, the last drink of a potion is gone before its script runs. Ours: the bag's Use takes a worn thing
//! off, which is no use to its script.

use mw_script::LocalKey;
use sf_records::RecordId;
use sf_rpg::StackId;
use tes3::esp::{Alchemy, Apparatus, Book, MiscItem};

use super::Rpg;
use super::global_scripts::ScriptLocals;
use super::local_scripts::PLAYER_HOLDER;

pub(super) const ON_PC_EQUIP: &str = "onpcequip";
const PC_SKIP_EQUIP: &str = "pcskipequip";

/// What the script of a used item did with the use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Heard {
    /// No script, or one that does not ask (yet: a thing put on is heard once it is worn).
    Nothing,
    /// It will see the use.
    Used,
    /// It keeps the use: the item is not used.
    Kept,
}

impl ScriptLocals {
    /// `key`'s `PCSkipEquip` is 1.
    fn skips_use(&self, key: LocalKey) -> bool {
        self.object_local(key, &RecordId::new(PC_SKIP_EQUIP)).is_some_and(|(_, v)| (v - 1.0).abs() < 0.5)
    }

    /// After a script tick: a reading's flag its script has cleared is the script's own again. `all`: a new game or a load.
    pub(super) fn settle_read_flags(&mut self, all: bool) {
        let mut flags = std::mem::take(&mut self.read_flags);
        flags.retain(|&key| !all && self.skips_use(key));
        self.read_flags = flags;
    }
}

impl Rpg {
    /// The player uses `stack` from the bag (module docs).
    pub(crate) fn item_hears_use(&mut self, stack: StackId) -> Heard {
        let Some(item) = self.state.pc.loadout.inventory().get(stack).map(|s| s.item.clone()) else { return Heard::Nothing };
        let key = LocalKey::Stack { holder: PLAYER_HOLDER, stack: u64::from(stack.0) };
        let skip = self.script_locals.skips_use(key) && !self.script_locals.read_flags.contains(&key);
        self.flag_item(stack, ON_PC_EQUIP, skip);
        if skip {
            return Heard::Kept;
        }
        let db = &self.content.records;
        let flag = if db.get::<Book>(&item).is_some() {
            PC_SKIP_EQUIP
        } else if db.get::<Alchemy>(&item).is_some() || db.get::<MiscItem>(&item).is_some() || db.get::<Apparatus>(&item).is_some() {
            ON_PC_EQUIP
        } else {
            return Heard::Nothing;
        };
        if !self.flag_item(stack, flag, true) {
            return Heard::Nothing;
        }
        if flag == PC_SKIP_EQUIP {
            self.script_locals.read_flags.insert(key);
        }
        Heard::Used
    }

    /// The stacks the player wears or holds.
    pub(crate) fn worn_stacks(&self) -> Vec<StackId> {
        self.state.pc.loadout.equipped().map(|(_, stack)| stack).collect()
    }

    /// What is worn changed from `before`: what came off and what went on hears it. `on`: the stack just put on, which may
    /// have been worn elsewhere before.
    pub(crate) fn items_hear_worn(&mut self, before: &[StackId], on: Option<StackId>) {
        let after = self.worn_stacks();
        for &stack in before.iter().filter(|s| !after.contains(s)) {
            self.flag_item(stack, ON_PC_EQUIP, false);
        }
        for &stack in after.iter().filter(|s| on == Some(**s) || !before.contains(s)) {
            self.flag_item(stack, ON_PC_EQUIP, true);
        }
    }

    /// Writes the flag of a carried stack; `false`: its script declares no such local.
    fn flag_item(&mut self, stack: StackId, name: &str, on: bool) -> bool {
        let Some(item) = self.state.pc.loadout.inventory().get(stack).map(|s| &s.item) else { return false };
        let key = LocalKey::Stack { holder: PLAYER_HOLDER, stack: u64::from(stack.0) };
        self.script_locals.meet_stack(key, item);
        self.script_locals.set_object_local(key, &RecordId::new(name), f32::from(u8::from(on)))
    }
}
