//! What a level gives the player to carry (superfargoth test-levels.md), once, when the player's body and the RPG host exist:
//! `player_items` into the pack, `player_equipped` into the pack and then used as from the inventory
//! ([`UseItemRequest`]), so the game's own equip rules choose the slot; `player_worn` on the
//! player at once, each at its condition. An item that cannot be added is warned; one that cannot
//! be equipped stays in the pack.

use bevy::prelude::*;
use mw_game_core::player::PlayerBody;
use mw_rpg_bevy::dialogue::Rpg;
use mw_rpg_bevy::item_use::UseItemRequest;
use sf_action::PlayerId;
use sf_level::{Level, WornItem};
use sf_records::RecordId;

/// The level's `player_items`, `player_equipped` and `player_worn`, until the player has them.
#[derive(Resource, Clone, Debug)]
struct ToCarry {
    items: Vec<(String, u32)>,
    equipped: Vec<(String, u32)>,
    worn: Vec<WornItem>,
}

/// Adds the stocking to a run of `level`; nothing for a level that gives nothing.
pub fn add(app: &mut App, level: &Level) {
    if level.player_items.is_empty() && level.player_equipped.is_empty() && level.player_worn.is_empty() {
        return;
    }
    app.insert_resource(ToCarry { items: level.player_items.clone(), equipped: level.player_equipped.clone(), worn: level.player_worn.clone() })
        .add_message::<UseItemRequest>()
        .add_systems(Update, stock.run_if(resource_exists::<ToCarry>));
}

#[allow(clippy::needless_pass_by_value)] // system parameters
#[allow(clippy::default_trait_access, reason = "the stack attributes' type is sf_rpg's, not a dependency here")]
fn stock(
    mut commands: Commands,
    carry: Res<ToCarry>,
    rpg: Option<ResMut<Rpg>>,
    players: Query<(), With<PlayerBody>>,
    mut equip: MessageWriter<UseItemRequest>,
) {
    let Some(mut rpg) = rpg.filter(|_| !players.is_empty()) else { return };
    commands.remove_resource::<ToCarry>();
    let loadout = &mut rpg.state.pc.loadout;
    let mut add = |(item, count): &(String, u32)| {
        let stack = loadout.add(RecordId::new(item), *count, Default::default());
        // Using what is in a slot already would take it off.
        stack.inspect_err(|e| warn!("level: {count} x {item} not added ({e:?})")).ok().filter(|s| !loadout.is_equipped(*s))
    };
    for item in &carry.items {
        add(item);
    }
    for stack in carry.equipped.iter().filter_map(add) {
        equip.write(UseItemRequest { player: PlayerId::HOST, stack, slot: None });
    }
    for WornItem { item, condition } in &carry.worn {
        if let Err(e) = mw_rpg_bevy::wear::put_on(&mut rpg, item, *condition) {
            warn!("level: {item} not put on ({e:?})");
        }
    }
    info!("level: the pack holds {} kinds of items, equipped {:?}", carry.items.len() + carry.equipped.len(), carry.equipped);
}

#[cfg(test)]
#[path = "alchemy_lab_tests.rs"]
mod alchemy_lab_tests;
#[cfg(test)]
#[path = "gear_wear_lab_tests.rs"]
mod gear_wear_lab_tests;
#[cfg(test)]
#[path = "spellmaking_lab_tests.rs"]
mod spellmaking_lab_tests;
