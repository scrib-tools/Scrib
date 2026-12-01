//! Scaffold `SparringDrinks` (owner check CB-17, combat.md "Consumables mid-fight (C32)"): the sparring level's
//! quick item. It stocks the player with [`STOCK`] restore-health potions ([`POTION`]) once, keeps the player's
//! `mw_player_bevy::combat::QuickItem` ready while one is left, and answers the drink's
//! [`PlayerItemUse`] with the inventory's own `UseItemRequest` (one piece off, the potion's effects on the
//! player, `ItemUsed`).
//!
//! Isolated to this level. Removal path: the inventory host's quick item (Morrowind's quick keys, the
//! inventory's own row in `mw_rpg_bevy::item_use`, combat-adapter.md "Consumables (C32)") does the same for any
//! item the player binds; then this module and its `add` line in `level.rs` go. `spend_on_start` (spend on the
//! press, apply at the sip) needs the host to take and apply separately, which `item_use` doesn't do yet: here a
//! split use is logged and only its apply half drinks.

use bevy::prelude::*;
use mw_player_bevy::combat::{PlayerItemUse, QuickItem};
use mw_rpg_bevy::dialogue::Rpg;
use mw_rpg_bevy::item_use::UseItemRequest;
use sf_action::PlayerId;
use sf_records::RecordId;

/// Morrowind's standard restore-health potion (`ALCH`; the real-record test proves it is there).
pub const POTION: &str = "p_restore_health_s";
/// Potions in the player's pack at the level's start (test-scene data).
pub const STOCK: u32 = 5;

/// Whether the level stocked the player yet.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SparringDrinks {
    pub stocked: bool,
}

/// Adds the scaffold to a level run (`level.rs`, the sparring level only).
pub fn add(app: &mut App) {
    app.init_resource::<SparringDrinks>().add_systems(Update, (stock, quick_item, answer).chain());
}

/// Once there is an RPG host and a player body: [`STOCK`] potions into the player's pack.
#[allow(clippy::needless_pass_by_value)] // system parameters
#[allow(clippy::default_trait_access, reason = "the stack attributes' type is sf_rpg's, not a dependency here")]
fn stock(mut drinks: ResMut<SparringDrinks>, rpg: Option<ResMut<Rpg>>, players: Query<(), With<mw_game_core::player::PlayerBody>>) {
    let Some(mut rpg) = rpg else { return };
    if drinks.stocked || players.is_empty() {
        return;
    }
    drinks.stocked = true;
    match rpg.state.pc.loadout.add(RecordId::new(POTION), STOCK, Default::default()) {
        Ok(_) => info!("sparring: {STOCK} x {POTION} in the pack (quick item)"),
        Err(e) => warn!("sparring: no potions ({e:?})"),
    }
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
            warn_once!("sparring: spend_on_start is on; the inventory host takes and applies together, so the potion goes at the sip");
            continue;
        }
        if !spend {
            debug!("sparring: a split use's apply half drinks the potion");
        }
        let id = RecordId::new(POTION);
        let stack = rpg.as_deref().and_then(|r| r.state.pc.loadout.inventory().stacks().iter().find(|s| s.item == id).map(|s| s.id));
        if let Some(stack) = stack {
            out.write(UseItemRequest { player: PlayerId::HOST, stack });
        } else {
            warn!("sparring: the drink found no {POTION} left");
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
        use sf_vfs::Vfs;
        let (_, level) = crate::level::find(super::super::sparring_lab::LEVEL).expect("the sparring level loads");
        assert_eq!(level.name, super::super::sparring_lab::LEVEL);
        let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
            eprintln!("no Morrowind install detected; skipping");
            return;
        };
        let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
        let db = mw_records::load(&vfs, &install.game_files()).unwrap().db;
        let potion = db.get::<tes3::esp::Alchemy>(&RecordId::new(POTION)).expect("the potion is an ALCH record");
        let effects: Vec<_> = potion.effects.iter().map(|e| e.magic_effect).collect();
        eprintln!("{POTION}: {effects:?}");
        assert!(effects.iter().any(|e| format!("{e:?}") == "RestoreHealth"), "{POTION} restores health: {effects:?}");
    }
}
