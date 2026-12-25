//! Skin, eyes and hair in the game (superfargoth `docs/specs/skin-eyes-hair.md`): [`SkinPlugin`] with its looks read through the VFS
//! ([`Looks::PATH`], a mod's file wins), again when a dev build sees the file saved. Off until `character.looks.enabled` is on.

use std::sync::Arc;

use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::prelude::*;
use bevy_log::warn;
use mw_boot_bevy::hot_reload::DataChanged;
use sf_skin_bevy::{BodyLooks, Looks, SkinPlugin};
use sf_vfs::{Vfs, VfsPath};

#[cfg(test)]
#[path = "looks_tests.rs"]
mod tests;

/// Draws skin, eyes and hair as this VFS says. After the renderer's plugins.
pub struct GameLooksPlugin(pub Arc<Vfs>);

impl Plugin for GameLooksPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(SkinPlugin).add_message::<DataChanged>().add_systems(PreUpdate, reload.run_if(on_message::<DataChanged>));
        let (looks, wrong) = read(&self.0);
        tell(&wrong);
        // None: the framework's own, which the plugin has read.
        if let Some(looks) = looks {
            app.insert_resource(BodyLooks(looks));
        }
    }
}

/// The first file that reads, a mod's before the framework's; and what is wrong with those before it.
fn read(vfs: &Vfs) -> (Option<Looks>, Vec<String>) {
    let Ok(path) = VfsPath::new(Looks::PATH) else { return (None, Vec::new()) };
    vfs.read_parsed(&path, |text| Looks::parse(text).map_err(|e| e.to_string()))
}

/// The file was saved, or a mod's took its place; one that does not parse keeps the looks there were.
fn reload(mut changes: MessageReader<DataChanged>, mut looks: ResMut<BodyLooks>) {
    for changed in changes.read().filter(|c| c.files.iter().any(|f| f.eq_ignore_ascii_case(Looks::PATH))) {
        let (new, wrong) = read(&changed.vfs);
        tell(&wrong);
        if let Some(new) = new.filter(|_| wrong.is_empty()) {
            looks.0 = new;
        }
    }
}

fn tell(wrong: &[String]) {
    for e in wrong {
        warn!("skin, eyes and hair: {e}");
    }
}
