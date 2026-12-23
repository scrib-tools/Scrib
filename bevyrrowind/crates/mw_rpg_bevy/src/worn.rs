//! Worn enchantments (effects-adapter.md "As built (A6, worn items)"): a constant effect enchantment acts while its item
//! is worn. [`feed_worn`] keeps the player's `WornSources` equal to the equipped slots every fixed tick, and
//! `sf_effects_bevy` starts and ends the difference: whatever takes the item away (inventory, drop, sale, script, load)
//! ends its effect. Off (`magic.worn.enabled`, the default until the owner has tried it) nothing counts as worn.
//!
//! Ported from `OpenMW` `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f` `apps/openmw/mwmechanics/activespells.cpp`
//! `ActiveSpells::update` 308-346 (every slot, one instance per item) and `updateActiveSpell` 437-468 (ended once in no
//! slot). Not built: breaking Invisibility on equip (A7), and NPCs, whose worn items are no `Loadout` while they live.

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use mw_effects::{EnchantGmst, EnchantTrigger, MwEffectGmst, MwEffects, MwEnchantment};
use mw_game_core::player::{HOST_KEY, PlayerCharacter};
use sf_effects_bevy::sf_effects::{ItemKey, WornSource};
use sf_effects_bevy::{EffectSystems, WornSources};
use sf_records::{RecordDb, RecordId};
use sf_rpg::Loadout;
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, def};

use crate::dialogue::Rpg;
use crate::effects::{MwEffectGmstRes, MwEffectsRes};
use crate::inventory::ItemRecords;

pub const ENABLED: Def<bool> = def!(bool "magic.worn.enabled" = false)
    .help("Constant effect enchantments act while their item is worn; off: none does, and running ones end")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The worn enchantments' tunables (the game catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED];

/// The live values of [`TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WornSettings {
    pub enabled: bool,
}

impl Default for WornSettings {
    fn default() -> Self {
        Self { enabled: ENABLED.default_value() }
    }
}

/// Every ENCH record, mapped, those made in play too (`follow_records`).
#[derive(Resource, Clone, Debug)]
pub struct Enchantments(pub Arc<BTreeMap<RecordId, MwEnchantment>>);

/// On the effects layer ([`crate::effects::add`] calls it).
pub(crate) fn add(app: &mut App, db: &RecordDb, fx: &MwEffects, gmst: MwEffectGmst) {
    let (table, _) = mw_effects::enchantments(fx, &gmst, &EnchantGmst::from_db(db).0, db);
    app.insert_resource(Enchantments(Arc::new(table)))
        .init_resource::<WornSettings>()
        .register_tunables(TUNABLES)
        .add_systems(FixedUpdate, feed_worn.before(EffectSystems::Commands));
    let _ = app.add_tunable(&ENABLED).bind_resource(|s: &mut WornSettings, v| s.enabled = v);
}

/// [`Enchantments`] of `db`: records were made in play, loaded, or saved in a file (`crate::created` calls it). Written
/// only on a difference, so a brewed potion changes nothing here.
pub(crate) fn follow_records(world: &mut World, db: &RecordDb) {
    let (Some(fx), Some(gmst)) = (world.get_resource::<MwEffectsRes>(), world.get_resource::<MwEffectGmstRes>()) else { return };
    let (table, _) = mw_effects::enchantments(&fx.0, &gmst.0, &EnchantGmst::from_db(db).0, db);
    if world.get_resource::<Enchantments>().is_some_and(|now| *now.0 != table) {
        world.insert_resource(Enchantments(Arc::new(table)));
    }
}

/// The constant sources of what `loadout` wears, one per worn stack.
#[must_use]
pub fn worn_sources(db: &RecordDb, table: &BTreeMap<RecordId, MwEnchantment>, loadout: &Loadout) -> Vec<WornSource> {
    let mut out: Vec<WornSource> = Vec::new();
    for (_, stack) in loadout.equipped() {
        let item = ItemKey(u64::from(stack.0));
        let Some(held) = loadout.inventory().get(stack) else { continue };
        let Some(ench) = mw_effects::item_enchantment(db, &held.item).and_then(|id| table.get(&id)) else { continue };
        if ench.trigger == EnchantTrigger::Constant && !out.iter().any(|w| w.item == item) {
            out.push(WornSource { item, source: ench.source.id.clone(), entries: ench.source.effects.clone() });
        }
    }
    out
}

/// The host player's [`WornSources`] (module docs); written only when they differ.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn feed_worn(
    mut commands: Commands,
    settings: Res<WornSettings>,
    table: Res<Enchantments>,
    rpg: Option<Res<Rpg>>,
    records: Option<Res<ItemRecords>>,
    mut players: Query<(Entity, &PlayerCharacter, Option<&mut WornSources>)>,
) {
    let (Some(rpg), Some(records)) = (rpg, records) else { return };
    for (entity, player, worn) in &mut players {
        if player.key != HOST_KEY || !(rpg.is_changed() || settings.is_changed() || table.is_changed() || worn.is_none()) {
            continue;
        }
        let now = if settings.enabled { worn_sources(&records.0, &table.0, &rpg.state.pc.loadout) } else { Vec::new() };
        match worn {
            Some(mut worn) => {
                worn.set_if_neq(WornSources(now));
            }
            None => {
                commands.entity(entity).insert(WornSources(now));
            }
        }
    }
}

#[cfg(test)]
#[path = "worn_tests.rs"]
mod tests;
