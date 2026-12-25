//! Skin, eyes and hair in the game (superfargoth `docs/specs/skin-eyes-hair.md`): [`SkinPlugin`] with its looks
//! and styles read through the VFS
//! ([`Looks::PATH`], [`Styles::PATH`], a mod's file wins), again when a dev build sees one saved. Off until `character.looks.enabled` is on.

use std::sync::Arc;

use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::prelude::*;
use bevy_log::warn;
use mw_boot_bevy::hot_reload::DataChanged;
use sf_skin_bevy::look::LooksError;
use sf_skin_bevy::{BodyLooks, BodyStyles, Looks, SkinPlugin, Styles};
use sf_vfs::{Vfs, VfsPath};

#[cfg(test)]
#[path = "looks_tests.rs"]
mod tests;

/// Draws skin, eyes and hair as this VFS says. After the renderer's plugins.
pub struct GameLooksPlugin(pub Arc<Vfs>);

impl Plugin for GameLooksPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(SkinPlugin).add_message::<DataChanged>().add_systems(PreUpdate, reload.run_if(on_message::<DataChanged>));
        // A file that is not there: the framework's own, which the plugin has read.
        if let (Some(looks), _) = read(&self.0, Looks::PATH, Looks::parse) {
            app.insert_resource(BodyLooks(looks));
        }
        if let (Some(styles), _) = read(&self.0, Styles::PATH, Styles::parse) {
            app.insert_resource(BodyStyles(styles));
        }
    }
}

/// The first file that reads, a mod's before the framework's; and whether one before it did not, which is told.
fn read<T>(vfs: &Vfs, path: &str, parse: fn(&str) -> Result<T, LooksError>) -> (Option<T>, bool) {
    let Ok(at) = VfsPath::new(path) else { return (None, false) };
    let (read, wrong) = vfs.read_parsed(&at, |text| parse(text).map_err(|e| e.to_string()));
    for e in &wrong {
        warn!("skin, eyes and hair: {e}");
    }
    (read, !wrong.is_empty())
}

/// A file was saved, or a mod's took its place; one that does not parse keeps what there was.
fn reload(mut changes: MessageReader<DataChanged>, mut looks: ResMut<BodyLooks>, mut styles: ResMut<BodyStyles>) {
    for changed in changes.read() {
        let is = |path: &str| changed.files.iter().any(|f| f.eq_ignore_ascii_case(path));
        if is(Looks::PATH)
            && let (Some(new), false) = read(&changed.vfs, Looks::PATH, Looks::parse)
        {
            looks.0 = new;
        }
        if is(Styles::PATH)
            && let (Some(new), false) = read(&changed.vfs, Styles::PATH, Styles::parse)
        {
            styles.0 = new;
        }
    }
}
