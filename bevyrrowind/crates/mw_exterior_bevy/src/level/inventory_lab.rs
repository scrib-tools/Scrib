//! The inventory's test scene (scene `level-inventory`; inventory.md "Build plan", now slice C1, the Carry view; kit
//! `levels/inventory.kit.ron`, test-scene-kit.md TK-8). Opened with the game's own inventory key.
//!
//! - **The pack**: the level's `player_items` (`levels/inventory.ron`, data) go into the player's pack once, when
//!   the player body and the RPG host exist.
//! - **Add 1,000 items** (`add_bulk`): one of each of the first 1,000 item records, taken round-robin across the item
//!   classes (the records' own order, never a list of ids here), so the grid, the tabs and the scrolling see a big
//!   inventory. Pressing again adds one more of each.
//! - **Fill past capacity** (`fill`): twenty of each of the ten heaviest item records. The pack has no capacity yet
//!   (INV7); until then the footer's carried weight grows far past any limit, and the capacity slice makes this the
//!   over-capacity case.
//! - **Move to a tight corner** (`corner`) / **Back to the middle** (`centre`): the player's body moves to the
//!   level's spawn `corner` (0.7 m from two walls, facing into them: the camera's wide shots are blocked) or `start`,
//!   so the framing's sphere cast is seen choosing a closer shot (for the Wear view, W1: Carry has no camera).
//!
//! Isolated to this level: the kit's actions live here, the screen and the framing are the game's.

use bevy::prelude::*;
use mw_game_core::player::PlayerBody;
use mw_rpg_bevy::dialogue::Rpg;
use mw_rpg_bevy::inventory::ItemRecords;
use mw_rpg_bevy::inventory_ui::item_info;
use sf_action_bevy::ActionBody;
use sf_coords::WorldPos;
use sf_level::{Level, Spawn};
use sf_records::{RecordDb, RecordId};
use sf_scenekit_bevy::KitAppExt;
use sf_scenekit_bevy::sf_scenekit::KitValue;
use sf_world_bevy::{from_grid, to_grid};
use tes3::esp::{Alchemy, Apparatus, Armor, Book, Clothing, Ingredient, Light, Lockpick, MiscItem, Probe, RepairItem, Weapon};

/// The level's name: the lab's rows run in it.
pub const LEVEL: &str = "inventory";

/// How many stacks "Add 1,000 items" adds (the row's own name).
// tunables: const (the kit row's label says the number)
pub const BULK_STACKS: usize = 1000;
/// "Fill past capacity": how many of the heaviest records, and how many of each.
// tunables: const (test-scene data: the row's action, not a feel value)
pub const FILL_RECORDS: usize = 10;
// tunables: const (test-scene data, as above)
pub const FILL_COUNT: u32 = 20;

/// The lab's state: the level's spawns it moves the player between and whether the level's pack was stocked.
#[derive(Resource, Clone, Debug, Default)]
pub struct InventoryLab {
    pub stocked: bool,
    pub start: Option<Spawn>,
    pub corner: Option<Spawn>,
}

/// Adds the lab to a level run (`level.rs`, the inventory level only).
pub fn add(app: &mut App, level: &Level) {
    app.insert_resource(InventoryLab { stocked: false, start: level.spawn("start").cloned(), corner: level.spawn("corner").cloned() })
        .insert_resource(LevelPack(level.player_items.clone()))
        .add_systems(Update, stock);
    app.kit_action("add_bulk", |w, _| add_items(w, |db| bulk_items(db, BULK_STACKS), 1, "added"))
        .kit_action("fill", |w, _| add_items(w, |db| heaviest(db, FILL_RECORDS), FILL_COUNT, "filled"))
        .kit_action("redraw_pictures", |w, _| mw_rpg_bevy::item_pictures::redraw(w))
        .kit_action("corner", |w, _| move_to(w, true))
        .kit_action("centre", |w, _| move_to(w, false))
        .kit_options("inv-backdrops", |w| mw_rpg_bevy::wear_camera::backdrop_list(w).into_iter().map(|(_, name)| name).collect())
        .kit_value("inv-backdrop", |w| {
            let rows = mw_rpg_bevy::wear_camera::backdrop_list(w);
            let chosen = w.get_resource::<mw_rpg_bevy::wear_camera::BackdropChoice>()?.0.clone();
            Some(KitValue::Index(chosen.and_then(|c| rows.iter().position(|(id, _)| *id == c)).unwrap_or(0)))
        })
        .kit_action("inv-backdrop", |w, value| {
            let Some(KitValue::Index(i)) = value else { return "pick a background".to_owned() };
            let Some((id, name)) = mw_rpg_bevy::wear_camera::backdrop_list(w).into_iter().nth(i) else { return "no such background".to_owned() };
            w.resource_mut::<mw_rpg_bevy::wear_camera::BackdropChoice>().0 = Some(id);
            name
        })
        .kit_value("pack", |w| Some(KitValue::Text(pack_label(w))));
}

/// The level's `player_items`.
#[derive(Resource, Clone, Debug, Default)]
pub struct LevelPack(pub Vec<(String, u32)>);

/// Once there is an RPG host and a player body: the level's items into the pack.
#[allow(clippy::needless_pass_by_value)] // system parameters
#[allow(clippy::default_trait_access, reason = "the stack attributes' type is sf_rpg's, not a dependency here")]
fn stock(mut lab: ResMut<InventoryLab>, pack: Res<LevelPack>, rpg: Option<ResMut<Rpg>>, players: Query<(), With<PlayerBody>>) {
    let Some(mut rpg) = rpg else { return };
    if lab.stocked || players.is_empty() {
        return;
    }
    lab.stocked = true;
    for (item, count) in &pack.0 {
        if let Err(e) = rpg.state.pc.loadout.add(RecordId::new(item), *count, Default::default()) {
            warn!("inventory lab: {count} x {item} not added ({e:?})");
        }
    }
    info!("inventory lab: {} kinds of items in the pack", pack.0.len());
}

/// Every item record id of `db`, by class in the order of the classes below (each class in the records' own order).
fn classes(db: &RecordDb) -> Vec<Vec<RecordId>> {
    macro_rules! ids {
        ($($ty:ty),*) => { vec![$(db.iter::<$ty>().map(|(id, _)| id.clone()).collect::<Vec<_>>()),*] };
    }
    ids!(Weapon, Armor, Clothing, Alchemy, Ingredient, Book, MiscItem, Apparatus, Lockpick, Probe, RepairItem, Light)
}

/// `n` item records with a name, taken one class after another round-robin.
#[must_use]
pub fn bulk_items(db: &RecordDb, n: usize) -> Vec<RecordId> {
    let named = |id: &RecordId| !item_info(db, id).name.is_empty() && item_info(db, id).name != id.as_str();
    let mut classes: Vec<_> = classes(db).into_iter().map(|c| c.into_iter().filter(named).collect::<Vec<_>>().into_iter()).collect();
    let mut out = Vec::with_capacity(n);
    while out.len() < n {
        let before = out.len();
        for class in &mut classes {
            if out.len() < n
                && let Some(id) = class.next()
            {
                out.push(id);
            }
        }
        if out.len() == before {
            break;
        }
    }
    out
}

/// The `n` heaviest item records (ties in id order).
#[must_use]
pub fn heaviest(db: &RecordDb, n: usize) -> Vec<RecordId> {
    let mut all: Vec<(f32, RecordId)> = classes(db).into_iter().flatten().map(|id| (item_info(db, &id).weight, id)).collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.as_str().cmp(b.1.as_str())));
    all.into_iter().take(n).map(|(_, id)| id).collect()
}

/// Adds `count` of each record `pick` chooses to the player's pack; the row's toast.
#[allow(clippy::default_trait_access, reason = "the stack attributes' type is sf_rpg's, not a dependency here")]
fn add_items(world: &mut World, pick: impl Fn(&RecordDb) -> Vec<RecordId>, count: u32, verb: &str) -> String {
    let Some(records) = world.get_resource::<ItemRecords>().map(|r| r.0.clone()) else { return "no item records".to_owned() };
    let ids = pick(&records);
    let Some(mut rpg) = world.get_resource_mut::<Rpg>() else { return "no RPG host".to_owned() };
    let added = ids.iter().filter(|id| rpg.state.pc.loadout.add((*id).clone(), count, Default::default()).is_ok()).count();
    format!("{verb} {added} kinds x {count}")
}

/// The pack's stacks and carried weight for the readout.
fn pack_label(world: &World) -> String {
    let (Some(records), Some(rpg)) = (world.get_resource::<ItemRecords>(), world.get_resource::<Rpg>()) else { return "-".to_owned() };
    let stacks = rpg.state.pc.loadout.inventory().stacks();
    let weight: f32 = stacks.iter().map(|s| item_info(&records.0, &s.item).weight * f32::from(u16::try_from(s.count).unwrap_or(u16::MAX))).sum();
    format!("{} stacks, {weight:.0} wt", stacks.len())
}

/// The body's yaw a character spawned at `spawn` has (the spawner's half turn, `steps::Anchor`).
fn spawn_yaw(spawn: &Spawn) -> f32 {
    super::steps::Anchor::of_spawn(spawn, Quat::from_rotation_y(std::f32::consts::PI)).yaw
}

/// Moves the player's body to the level's `corner` or `start` spawn.
fn move_to(world: &mut World, corner: bool) -> String {
    let lab = world.resource::<InventoryLab>().clone();
    let Some(spawn) = (if corner { lab.corner } else { lab.start }) else { return "the level has no such spawn".to_owned() };
    let mut bodies = world.query_filtered::<&mut ActionBody, With<PlayerBody>>();
    let Some(mut body) = bodies.iter_mut(world).next() else { return "no player body".to_owned() };
    let feet = WorldPos::from_f64(spawn.at.as_dvec3());
    body.teleport(feet, spawn_yaw(&spawn));
    body.frame_origin = from_grid(&to_grid(feet).0, &Transform::IDENTITY);
    (if corner { "in the corner, facing it" } else { "back in the middle" }).to_owned()
}

#[cfg(test)]
#[path = "inventory_lab_tests.rs"]
mod tests;
