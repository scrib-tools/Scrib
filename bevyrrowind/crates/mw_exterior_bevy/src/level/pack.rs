//! What the player carries at a level's start: its `player_items` (`levels/<name>.ron`), put in the pack once, when the
//! player's body and the RPG host exist. Any level with `player_items` has it.

use bevy::prelude::*;
use mw_game_core::player::PlayerBody;
use mw_rpg_bevy::dialogue::Rpg;
use sf_level::Level;
use sf_records::RecordId;

/// The items still to go into the pack; gone once they are in it.
#[derive(Resource, Clone, Debug, Default)]
pub struct LevelPack(pub Vec<(String, u32)>);

/// Stocks the player of a level run with `level`'s items, if it names some.
pub fn add(app: &mut App, level: &Level) {
    if !level.player_items.is_empty() {
        app.insert_resource(LevelPack(level.player_items.clone())).add_systems(Update, stock.run_if(resource_exists::<LevelPack>));
    }
}

/// Once there is an RPG host and a player body: the level's items into the pack.
#[allow(clippy::needless_pass_by_value)] // system parameters
#[allow(clippy::default_trait_access, reason = "the stack attributes' type is sf_rpg's, not a dependency here")]
fn stock(mut commands: Commands, pack: Res<LevelPack>, rpg: Option<ResMut<Rpg>>, players: Query<(), With<PlayerBody>>) {
    let Some(mut rpg) = rpg else { return };
    if players.is_empty() {
        return;
    }
    for (item, count) in &pack.0 {
        if let Err(e) = rpg.state.pc.loadout.add(RecordId::new(item), *count, Default::default()) {
            warn!("level pack: {count} x {item} not added ({e:?})");
        }
    }
    info!("level pack: {} kinds of items", pack.0.len());
    commands.remove_resource::<LevelPack>();
}

#[cfg(test)]
#[path = "alchemy_lab_tests.rs"]
mod alchemy_lab_tests;
