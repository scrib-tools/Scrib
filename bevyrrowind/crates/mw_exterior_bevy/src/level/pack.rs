//! What the player carries and wears at a level's start: its `player_items` go into the pack, its `player_worn` on the
//! player at their condition (`levels/<name>.ron`), once, when the player's body and the RPG host exist. Any level with
//! either has it.

use bevy::prelude::*;
use mw_game_core::player::PlayerBody;
use mw_rpg_bevy::dialogue::Rpg;
use sf_level::{Level, WornItem};
use sf_records::RecordId;

/// The items still to go to the player; gone once they have them.
#[derive(Resource, Clone, Debug, Default)]
pub struct LevelPack {
    pub items: Vec<(String, u32)>,
    pub worn: Vec<WornItem>,
}

/// Stocks and dresses the player of a level run with `level`'s items, if it names some.
pub fn add(app: &mut App, level: &Level) {
    if level.player_items.is_empty() && level.player_worn.is_empty() {
        return;
    }
    app.insert_resource(LevelPack { items: level.player_items.clone(), worn: level.player_worn.clone() })
        .add_systems(Update, stock.run_if(resource_exists::<LevelPack>));
}

/// Once there is an RPG host and a player body: the level's items into the pack, its worn ones on.
#[allow(clippy::needless_pass_by_value)] // system parameters
#[allow(clippy::default_trait_access, reason = "the stack attributes' type is sf_rpg's, not a dependency here")]
fn stock(mut commands: Commands, pack: Res<LevelPack>, rpg: Option<ResMut<Rpg>>, players: Query<(), With<PlayerBody>>) {
    let Some(mut rpg) = rpg else { return };
    if players.is_empty() {
        return;
    }
    for (item, count) in &pack.items {
        if let Err(e) = rpg.state.pc.loadout.add(RecordId::new(item), *count, Default::default()) {
            warn!("level pack: {count} x {item} not added ({e:?})");
        }
    }
    for WornItem { item, condition } in &pack.worn {
        if let Err(e) = mw_rpg_bevy::wear::put_on(&mut rpg, item, *condition) {
            warn!("level pack: {item} not put on ({e:?})");
        }
    }
    info!("level pack: {} kinds of items, {} worn", pack.items.len(), pack.worn.len());
    commands.remove_resource::<LevelPack>();
}

#[cfg(test)]
#[path = "alchemy_lab_tests.rs"]
mod alchemy_lab_tests;
#[cfg(test)]
#[path = "gear_wear_lab_tests.rs"]
mod gear_wear_lab_tests;
