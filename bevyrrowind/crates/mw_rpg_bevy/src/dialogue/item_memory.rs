//! What a scripted item's script remembers, across a drop and a take (BG-310): its locals lie in the world with it and
//! come back with it, so a script that did its one thing has done it.
//!
//! A carried stack's locals live in its instance, a thing lying in the world has none (spawned references do not run
//! scripts yet). So the locals travel as an overlay blob of the placement ([`STATE_OWNER`]), written and read in the same
//! step as the move and saved with the placement. No blob: nothing to remember, every local is 0. A thing the world was
//! built with hands over the locals of its own instance ([`Rpg::placed_memory`]).
//!
//! - **By name**, with the script's id: another script behind the item (changed mods) starts afresh, a local it no longer
//!   declares is left out.
//! - **Part of a stack** takes a copy along, what stays keeps its own.
//! - **Taken beside a like stack** it stays a stack of its own: two memories do not fit in one.
//! - `OnPCEquip` stays behind: what lies in the world is not worn (`OpenMW` clears it as the thing comes off).
//!
//! `OpenMW` (GPL-3.0) `5ce1fd46` `apps/openmw/mwworld`: an item is copied with its `RefData`, locals included
//! (`containerstore.cpp` `add`, `worldimp.cpp` `copyObjectToCell`), and items with scripts never stack (`stacks`).

use mw_script::LocalKey;
use serde::{Deserialize, Serialize};
use sf_records::RecordId;
use sf_rpg::StackId;
use sf_world::PlacementId;

use super::Rpg;
use super::item_flags::ON_PC_EQUIP;
use super::local_scripts::PLAYER_HOLDER;

/// The overlay owner of a lying item's [`ItemMemory`].
pub const STATE_OWNER: &str = "mw.script_locals";
const VERSION: u8 = 1;

/// A script's locals that are not 0, by name (lower case).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ItemMemory {
    pub script: String,
    pub locals: Vec<(String, f64)>,
}

impl ItemMemory {
    /// `[version, postcard]`; `None`: it cannot be written.
    #[must_use]
    pub fn encode(&self) -> Option<Vec<u8>> {
        postcard::to_extend(self, vec![VERSION]).ok()
    }

    /// `None`: another version, or not one of these.
    #[must_use]
    pub fn decode(blob: &[u8]) -> Option<Self> {
        let (&version, rest) = blob.split_first()?;
        (version == VERSION).then(|| postcard::from_bytes(rest).ok())?
    }
}

fn stack_key(stack: StackId) -> LocalKey {
    LocalKey::Stack { holder: PLAYER_HOLDER, stack: u64::from(stack.0) }
}

impl Rpg {
    /// What the player's `stack` remembers; `None`: nothing.
    pub(crate) fn stack_memory(&self, stack: StackId) -> Option<ItemMemory> {
        self.memory(stack_key(stack))
    }

    /// What the script of a thing the world was built with remembers; `None`: nothing.
    pub(crate) fn placed_memory(&self, placement: PlacementId) -> Option<ItemMemory> {
        self.memory(LocalKey::Placement(placement.0))
    }

    fn memory(&self, key: LocalKey) -> Option<ItemMemory> {
        let (script, mut locals) = self.script_locals.object_locals(key)?;
        locals.retain(|(name, value)| *value != 0.0 && name != ON_PC_EQUIP);
        (!locals.is_empty()).then_some(ItemMemory { script, locals })
    }

    /// Gives the player's new `stack` its memory back.
    pub(crate) fn remember_stack(&mut self, stack: StackId, memory: &ItemMemory) {
        let Some(item) = self.state.pc.loadout.inventory().get(stack).map(|s| &s.item) else { return };
        let key = stack_key(stack);
        self.script_locals.meet_stack(key, item);
        if self.script_locals.object_locals(key).is_none_or(|(script, _)| script != memory.script) {
            return;
        }
        for (name, value) in &memory.locals {
            self.script_locals.store_object_local(key, &RecordId::new(name), *value);
        }
    }
}
