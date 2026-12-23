//! What a merchant has for sale (services-adapter.md "Stock and what a merchant buys"): the store of an actor on first
//! need, an NPC's or a creature's (which nobody can talk to yet), from its record's inventory. The barter window
//! opens it, a script's `AddItem` on the actor too, and a search of its body finds the same one (`body_loot.rs`).
//!
//! `OpenMW` (4e718b50, `apps/openmw/mwworld/containerstore.cpp` `fill`, `addInitialItemImp`) rolls the levelled lists once,
//! at the player's level, and keeps the restocking sign on what they give; `inventorystore.cpp` `autoEquip` then
//! puts on the best of it. Here the look is dressed before anyone asks for the store, from rolls that know only the record
//! ([`LevelledSeed::BY_RECORD`]). So a list the look took something from gives that here as well, and every other list
//! rolls by the actor and the player's level, as a chest does.

use mw_actors::body::body_inventory;
use mw_actors::held::{LevelledSeed, entry_stacks};
use mw_actors::{CREATURE_KIND, NPC_KIND};
use mw_rpg::{MwEquipKind, MwEquipRules, record_entry_stack};
use sf_records::{RecordDb, RecordId};
use sf_rpg::{ActorKey, CharacterRpg};
use tes3::esp::{Creature, Npc};

use crate::body_loot::wear_look;
use crate::inventory::gold_as_001;

/// The store of actor `key`, a placement of `base`, filled for the first time at the player's `level` (module docs):
/// negative counts as restocking stacks, gold as `Gold_001`, what the look wears and holds equipped. Empty for a record that
/// is no actor.
pub(super) fn seed_store(records: &RecordDb, base: &RecordId, key: ActorKey, level: u16) -> CharacterRpg {
    let mut store = CharacterRpg::default();
    let (kind, inventory) = if let Some(npc) = records.get::<Npc>(base) {
        (NPC_KIND, &npc.inventory)
    } else if let Some(creature) = records.get::<Creature>(base) {
        (CREATURE_KIND, &creature.inventory)
    } else {
        return store;
    };
    let look = body_inventory(records, kind, base).unwrap_or_default();
    let rules = MwEquipRules::from_records(records);
    // A light comes out after dark only (`mw_actors::held::HeldContext`).
    let shows = |item: &RecordId| look.worn.contains(item) || look.held.contains(item) || rules.kind(item) == Some(MwEquipKind::Light);
    for (index, (count, item)) in inventory.iter().enumerate() {
        let roll = |seed| entry_stacks(records, base, index, *count, item.as_str(), seed);
        let looked = roll(LevelledSeed::BY_RECORD);
        let given = if looked.iter().any(|(item, _)| shows(item)) { looked } else { roll(LevelledSeed::new(key, level)) };
        let (_, attrs) = record_entry_stack(*count);
        for (item, n) in given {
            let _ = store.loadout.add(gold_as_001(&item), n, attrs.clone());
        }
    }
    wear_look(&rules, &mut store.loadout, &look, base);
    store
}

#[cfg(test)]
#[path = "shop_stock_tests.rs"]
mod tests;
