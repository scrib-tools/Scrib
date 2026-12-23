//! What a level gives the player to carry (superfargoth test-levels.md), once, when the player's body and the RPG host exist:
//! `player_items` into the pack, `player_equipped` into the pack and then used as from the inventory
//! ([`UseItemRequest`]), so the game's own equip rules choose the slot; `player_worn` on the
//! player at once, each at its condition. An item that cannot be added is warned; one that cannot
//! be equipped stays in the pack.
//!
//! The panel's choice [`WEAPON`] (`action` and `options_from`) takes a weapon of the pack in hand, and the first ammunition there that
//! its class shoots with it.

use bevy::prelude::*;
use mw_game_core::player::PlayerBody;
use mw_player_bevy::combat::PlayerCombat;
use mw_player_bevy::defense::type_word;
use mw_rpg::MwSlot;
use mw_rpg_bevy::dialogue::Rpg;
use mw_rpg_bevy::inventory::ItemRecords;
use mw_rpg_bevy::item_use::UseItemRequest;
use sf_action::PlayerId;
use sf_level::{Level, WornItem};
use sf_records::RecordId;
use sf_rpg::StackId;
use sf_scenekit_bevy::KitAppExt;
use sf_scenekit_bevy::sf_scenekit::KitValue;
use tes3::esp::Weapon;

/// The panel action, and the option list, of the pack's weapons.
pub const WEAPON: &str = "pack-weapon";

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
        .add_systems(Update, stock.run_if(resource_exists::<ToCarry>))
        .kit_options(WEAPON, |w| weapons(w).into_iter().map(|(_, name, _)| name).collect())
        .kit_value(WEAPON, in_hand)
        .kit_action(WEAPON, take);
}

/// Which of [`weapons`] is in the main hand.
pub(super) fn in_hand(world: &World) -> Option<KitValue> {
    let held = world.get_resource::<Rpg>()?.state.pc.loadout.slot(MwSlot::CarriedRight.id())?;
    weapons(world).iter().position(|(stack, ..)| *stack == held).map(KitValue::Index)
}

/// The pack's weapons that go in the hand, each with its name and its type's word.
pub(super) fn weapons(world: &World) -> Vec<(StackId, String, &'static str)> {
    kinds(world, |t| world.get_resource::<PlayerCombat>().is_none_or(|c| c.classes.iter().all(|c| c.row.ammo.iter().all(|a| a != t))))
}

/// The pack's weapon records of the types that pass `of`.
fn kinds(world: &World, of: impl Fn(&str) -> bool) -> Vec<(StackId, String, &'static str)> {
    let (Some(rpg), Some(records)) = (world.get_resource::<Rpg>(), world.get_resource::<ItemRecords>()) else { return Vec::new() };
    let stacks = rpg.state.pc.loadout.inventory().stacks().iter();
    let weapon = |s: &sf_rpg::ItemStack| {
        let w = records.0.get::<Weapon>(&s.item)?;
        let name = if w.name.is_empty() { s.item.as_str() } else { &w.name };
        Some((s.id, name.to_owned(), type_word(w.data.weapon_type)))
    };
    stacks.filter_map(weapon).filter(|(.., t)| of(t)).collect()
}

/// Equips the choice's weapon and the first ammunition its class shoots; the row's toast.
#[allow(clippy::needless_pass_by_value)] // a kit action's signature
pub(super) fn take(world: &mut World, value: Option<KitValue>) -> String {
    let Some(KitValue::Index(i)) = value else { return "no weapon".to_owned() };
    let Some((weapon, name, kind)) = weapons(world).into_iter().nth(i) else { return "no such weapon".to_owned() };
    let shoots = world.get_resource::<PlayerCombat>().and_then(|c| c.classes.iter().find(|c| c.row.types.iter().any(|t| t == kind))).map(|c| c.row.ammo.clone());
    let ammo = kinds(world, |t| shoots.iter().flatten().any(|a| a == t)).into_iter().next();
    let use_now: Vec<StackId> = std::iter::once(weapon).chain(ammo.map(|(stack, ..)| stack)).filter(|s| world.get_resource::<Rpg>().is_some_and(|r| !r.state.pc.loadout.is_equipped(*s))).collect();
    for stack in use_now {
        world.write_message(UseItemRequest { player: PlayerId::HOST, stack, slot: None });
    }
    format!("in hand: {name}")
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
#[path = "self_repair_lab_tests.rs"]
mod self_repair_lab_tests;
#[cfg(test)]
#[path = "spellmaking_lab_tests.rs"]
mod spellmaking_lab_tests;
