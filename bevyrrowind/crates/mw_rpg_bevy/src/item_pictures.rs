//! The inventory's pictures of items, drawn from their models (`sf_item_pictures_bevy`): which picture is the
//! `inv.icon_rule` rows of `base/records/inventory.ron`; this module names the models, reads the rows and fingerprints
//! the textures, so a mod that replaces only a texture gives new pictures.

use std::path::PathBuf;
use std::sync::Arc;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::warn;
use bevy_tasks::{AsyncComputeTaskPool, Task, block_on};
use mw_boot_bevy::hot_reload::{DataChanged, LiveRecords};
use sf_item_pictures_bevy::{ItemPictureRules, ItemPicturesPlugin, ModelStamp};
use sf_picture_bevy::PicturePlugin;
use sf_records::{RecordDb, RecordId};
use sf_ui_inventory::PictureRules;
use sf_vfs::Vfs;

use crate::inventory::ItemRecords;

/// Every texture a model can name lies under it.
const TEXTURES: &str = "textures/";
/// The picture folder in the game's cache folder.
const FOLDER: &str = "pictures";

/// The fingerprint being taken.
#[derive(Resource)]
struct Fingerprint(Option<Task<u64>>);

/// The studio, the rules and the stamp. `cache`: the folder of the game's caches; `None` keeps pictures in memory only.
pub fn add(app: &mut App, vfs: &Arc<Vfs>, cache: Option<PathBuf>) {
    app.add_plugins((PicturePlugin { folder: cache.map(|c| c.join(FOLDER)) }, ItemPicturesPlugin, sf_stage_bevy::StagePlugin))
        .insert_resource(Fingerprint(Some(fingerprint(vfs.clone()))))
        .add_message::<DataChanged>()
        .add_systems(Update, (read_rules, stamp));
}

/// The textures of `vfs`: which source gives each, its size and its date. Off the main thread: there can be 100,000.
fn fingerprint(vfs: Arc<Vfs>) -> Task<u64> {
    AsyncComputeTaskPool::get().spawn(async move { vfs.fingerprint(|path| path.as_str().starts_with(TEXTURES)) })
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn stamp(mut changes: MessageReader<DataChanged>, mut task: ResMut<Fingerprint>, mut stamp: ResMut<ModelStamp>) {
    if let Some(change) = changes.read().filter(|c| c.files.iter().any(|f| f.starts_with(TEXTURES))).last() {
        task.0 = Some(fingerprint(change.vfs.clone()));
    }
    if task.0.as_ref().is_some_and(Task::is_finished)
        && let Some(done) = task.0.take()
    {
        stamp.0 = Some(block_on(done));
    }
}

/// The rows at the start, and after every saved record file.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn read_rules(records: Option<Res<ItemRecords>>, live: Option<Res<LiveRecords>>, mut rules: ResMut<ItemPictureRules>) {
    let changed = live.as_ref().is_some_and(DetectChanges::is_changed) || records.as_ref().is_some_and(DetectChanges::is_changed);
    let Some(db) = live.as_ref().map(|l| &*l.0).or(records.as_ref().map(|r| &*r.0)).filter(|_| changed) else { return };
    let next = PictureRules::from_db(db);
    for id in next.missing_lights() {
        warn!("inv.icon_rule: no inv.light_set \"{}\"", id.as_str());
    }
    if next != rules.0 {
        rules.0 = next;
    }
}

/// Draws every picture again (the test scene's button); what it says on the panel.
pub fn redraw(world: &mut World) -> String {
    let Some(mut pictures) = world.get_resource_mut::<sf_picture_bevy::Pictures>() else { return "no pictures here".to_owned() };
    pictures.redraw();
    "every picture is drawn again".to_owned()
}

#[cfg(test)]
mod gpu_tests;

/// The asset path of `item`'s model, the one that lies in the world.
pub(crate) fn model(db: &RecordDb, item: &RecordId) -> Option<String> {
    let path = mw_world::source::resolve_base(db, item.as_str())?.model?;
    let path: &str = path.as_ref();
    Some(if std::path::Path::new(path).extension().is_some() { path.to_owned() } else { format!("{path}.nif") })
}
