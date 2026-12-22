//! Scaffold for the quick drink (owner check CB-17, combat.md "Consumables mid-fight (C32)"): the quick
//! item of a level whose `player_items` hold restore-health potions ([`POTION`]). It keeps the player's
//! `mw_player_bevy::combat::QuickItem` ready while one is left, and answers the drink's
//! [`PlayerItemUse`] with the inventory's own `UseItemRequest` (one piece off, the potion's effects on the
//! player, `ItemUsed`). No key drinks yet: the kit action `drink` presses for the player.
//!
//! Isolated to those levels. Removal path: the inventory host's quick item (Morrowind's quick keys, the
//! inventory's own row in `mw_rpg_bevy::item_use`, combat-adapter.md "Consumables (C32)") does the same for any
//! item the player binds; then this module and its `add` line in `level.rs` go. `spend_on_start` (spend on the
//! press, apply at the sip) needs the host to take and apply separately, which `item_use` doesn't do yet: here a
//! split use is logged and only its apply half drinks.

use bevy::prelude::*;
use mw_player_bevy::combat::{PlayerItemUse, QuickItem};
use mw_rpg_bevy::dialogue::Rpg;
use mw_rpg_bevy::item_use::UseItemRequest;
use sf_action::{ActionClass, PlayerId};
use sf_action_bevy::PlayerInput;
use sf_level::Level;
use sf_records::RecordId;
use sf_scenekit_bevy::KitAppExt;

/// Morrowind's standard restore-health potion (`ALCH`; the real-record test proves it is there).
pub const POTION: &str = "p_restore_health_s";
/// Adds the scaffold to a run of `level` when its pack (`player_items`) holds the potion.
pub fn add(app: &mut App, level: &Level) {
    if level.player_items.iter().any(|(item, _)| item == POTION) {
        app.add_systems(Update, (quick_item, answer).chain()).kit_action("drink", |w, _| drink(w));
    }
}

/// Presses the item class once; the row's toast. The world runs on behind the open panel.
fn drink(world: &mut World) -> String {
    let mut players = world.query_filtered::<(&mut PlayerInput, Option<&QuickItem>), With<mw_game_core::player::PlayerBody>>();
    let Ok((mut input, quick)) = players.single_mut(world) else { return "no player".to_owned() };
    if !quick.is_some_and(|q| q.ready) {
        return "no potion left".to_owned();
    }
    input.sampler.press(ActionClass::Item);
    "drinks".to_owned()
}

/// The player's quick item is ready while a potion is left.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn quick_item(mut commands: Commands, rpg: Option<Res<Rpg>>, players: Query<(Entity, Option<&QuickItem>), With<mw_game_core::player::PlayerBody>>) {
    let ready = rpg.is_some_and(|r| r.state.pc.loadout.count(&RecordId::new(POTION)) > 0);
    for (body, quick) in &players {
        if quick.is_none_or(|q| q.ready != ready) {
            commands.entity(body).insert(QuickItem { ready });
        }
    }
}

/// The drink's sip asks the inventory host to drink one potion.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn answer(mut uses: MessageReader<PlayerItemUse>, rpg: Option<Res<Rpg>>, mut out: MessageWriter<UseItemRequest>) {
    for u in uses.read() {
        let PlayerItemUse::Used { spend, apply } = *u else { continue };
        if !apply {
            warn_once!("level drinks: spend_on_start is on; the inventory host takes and applies together, so the potion goes at the sip");
            continue;
        }
        if !spend {
            debug!("level drinks: a split use's apply half drinks the potion");
        }
        let id = RecordId::new(POTION);
        let stack = rpg.as_deref().and_then(|r| r.state.pc.loadout.inventory().stacks().iter().find(|s| s.item == id).map(|s| s.id));
        if let Some(stack) = stack {
            out.write(UseItemRequest { player: PlayerId::HOST, stack, slot: None });
        } else {
            warn!("level drinks: the drink found no {POTION} left");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CB-17 is reachable over the real install: the sparring level runs this scaffold (`level.rs`), and the
    /// potion it stocks is an `ALCH` record with a restore-health effect, the inventory host's drink path
    /// (`mw_rpg_bevy::item_use`: an `Alchemy` record is drunk, anything else equips). What the drink does in the
    /// fight (sip tick, interruption): `sf_combat` combat.rs "Consumables mid-fight (C32)"; the press, the quick
    /// item and `PlayerItemUse`: `mw_player_bevy` `a_ready_quick_item_drinks_and_sends_one_item_use`.
    #[test]
    fn real_install_the_sparring_potion_is_a_restore_health_drink() {
        let (_, level) = crate::level::find(super::super::sparring_lab::LEVEL).expect("the sparring level loads");
        assert!(level.player_items.iter().any(|(item, n)| item == POTION && *n > 0), "the level gives it");
        let Some(content) = mw_testkit::vanilla() else { return };
        let db = &content.db;
        let potion = db.get::<tes3::esp::Alchemy>(&RecordId::new(POTION)).expect("the potion is an ALCH record");
        let effects: Vec<_> = potion.effects.iter().map(|e| e.magic_effect).collect();
        eprintln!("{POTION}: {effects:?}");
        assert!(effects.iter().any(|e| format!("{e:?}") == "RestoreHealth"), "{POTION} restores health: {effects:?}");
    }
}
