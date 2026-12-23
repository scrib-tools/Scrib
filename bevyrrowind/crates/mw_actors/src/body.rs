//! What an actor carries, a merchant's stock and a dead body's things alike (interaction-adapter.md "Activation per record class": Search; interaction.md
//! "Crosshair loot"): the inventory store a search opens, seeded from the actor's record with the same
//! levelled rolls ([`LevelledSeed::BY_RECORD`]) and the same automatic choices the look dresses from
//! (`MwActors::default_equipment`, `npc_loadout`, `creature_loadout`), so the body wears and holds exactly
//! what the store marks equipped. `OpenMW` fills an actor's `ContainerStore` from its record and auto-equips
//! it at spawn (apps/openmw/mwworld/containerstore.cpp `fill`, inventorystore.cpp `autoEquip`, commit
//! 4e718b50); a corpse's search shows that store (apps/openmw/mwclass/npc.cpp 798-845, creature.cpp 441-458).

use sf_records::{RecordDb, RecordId};
use tes3::esp::{Creature, CreatureFlags, Npc, Race, RaceFlags};

use crate::equip::{EquipRules, auto_equip, npc_skills};
use crate::held::{HeldContext, LevelledSeed, Loadout, auto_held, inventory_stacks};
use crate::{CREATURE_KIND, LEVELED_CREATURE_KIND, NPC_KIND, leveled_pick};

/// A body's inventory: every stack, and which of them it wears and holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BodyInventory {
    /// Item and count, in record order (levelled lists rolled); a count below 0 is a pile that restocks.
    pub stacks: Vec<(RecordId, i32)>,
    /// The armour and clothing it wears (`default_equipment`).
    pub worn: Vec<RecordId>,
    /// What it holds: the weapon, then a shield or light (`npc_loadout` / `creature_loadout`, default context).
    pub held: Vec<RecordId>,
}

/// The inventory of a body of `kind` record `id`: an `NPC_`, a `CREA`, or a `LEVC` list, which is the one its pick shows
/// ([`leveled_pick`]); `None` for another kind or an unknown record.
#[must_use]
pub fn body_inventory(db: &RecordDb, kind: &str, id: &RecordId) -> Option<BodyInventory> {
    if kind.eq_ignore_ascii_case(LEVELED_CREATURE_KIND) {
        let (kind, id) = leveled_pick(db, id)?;
        return body_inventory(db, kind, &id);
    }
    let seed = LevelledSeed::BY_RECORD;
    if kind.eq_ignore_ascii_case(NPC_KIND) {
        let npc = db.get::<Npc>(id)?;
        let stacks = inventory_stacks(db, id, npc.inventory.iter().map(|(count, item)| (*count, item.as_str())), seed);
        let items: Vec<&str> = stacks.iter().map(|(item, _)| item.as_str()).collect();
        let beast = db.get::<Race>(&RecordId::new(&npc.race)).is_some_and(|r| r.data.flags.contains(RaceFlags::BEAST_RACE));
        let skills = npc_skills(db, npc);
        let worn = auto_equip(db, &EquipRules::from_db(db), items.iter().copied(), &skills, beast)
            .into_iter()
            .map(|(_, item)| RecordId::new(item.id()))
            .collect();
        let held = held_ids(&auto_held(db, &items, &skills, HeldContext::default()));
        Some(BodyInventory { stacks, worn, held })
    } else if kind.eq_ignore_ascii_case(CREATURE_KIND) {
        let crea = db.get::<Creature>(id)?;
        let stacks = inventory_stacks(db, id, crea.inventory.iter().map(|(count, item)| (*count, item.as_str())), seed);
        let held = if crea.creature_flags.contains(CreatureFlags::WEAPON_AND_SHIELD) {
            let items: Vec<&str> = stacks.iter().map(|(item, _)| item.as_str()).collect();
            #[allow(clippy::cast_precision_loss)]
            let skills = [crea.data.combat as f32; 27];
            held_ids(&auto_held(db, &items, &skills, HeldContext::default()))
        } else {
            Vec::new()
        };
        Some(BodyInventory { stacks, worn: Vec::new(), held })
    } else {
        None
    }
}

/// The record ids a held loadout shows: the weapon, then the shield or light.
#[must_use]
pub fn held_ids(loadout: &Loadout<'_>) -> Vec<RecordId> {
    let left = loadout.shield().map(|s| s.id.as_str()).or_else(|| loadout.light().map(|l| l.id.as_str()));
    loadout.weapon.map(|w| w.id.as_str()).into_iter().chain(left).map(RecordId::new).collect()
}
