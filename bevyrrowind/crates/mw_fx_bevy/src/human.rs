//! The adjustable human in the game (superfargoth `docs/specs/parametric-human.md`): [`HumanPlugin`] with its look read through the VFS
//! ([`HumanLook::PATH`], a mod's file wins), again when a dev build sees the file saved, and with the folder of the converted models.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::prelude::*;
use bevy_log::warn;
use mw_boot_bevy::hot_reload::DataChanged;
use sf_human_bevy::sf_human::HumanLook;
use sf_human_bevy::{HumanLibrary, HumanPlugin};
use sf_vfs::{Vfs, VfsPath};

#[cfg(test)]
#[path = "human_tests.rs"]
mod tests;

/// Where the converter leaves its models on the owner's machine, below the checkout.
const MODELS: &str = "target/human";

/// Shows the adjustable humans, drawn as this VFS says. After the renderer's plugins.
pub struct GameHumanPlugin(pub Arc<Vfs>);

impl Plugin for GameHumanPlugin {
    fn build(&self, app: &mut App) {
        let (look, wrong) = look(&self.0);
        tell(&wrong);
        // The framework's own file is a layer of the game's VFS: only a test's VFS or a broken package is without one.
        let mut library = look.map_or_else(HumanLibrary::default, HumanLibrary::new);
        library.set_folder(models());
        app.insert_resource(library).add_plugins(HumanPlugin).add_message::<DataChanged>().add_systems(PreUpdate, reload.run_if(on_message::<DataChanged>));
    }
}

/// The first file that reads, a mod's before the framework's; and what is wrong with those before it.
fn look(vfs: &Vfs) -> (Option<HumanLook>, Vec<String>) {
    let Ok(path) = VfsPath::new(HumanLook::PATH) else { return (None, Vec::new()) };
    vfs.read_parsed(&path, |text| HumanLook::parse(text).map_err(|e| e.to_string()))
}

/// [`MODELS`] in the checkout the base content is read from, else from the working folder, which the launcher sets one below it.
fn models() -> PathBuf {
    let checkout = mw_base::GAME.dir().ok().and_then(|base| base.parent()?.parent()).map(|root| root.join(MODELS));
    let places = [Path::new("..").join(MODELS), PathBuf::from(MODELS)];
    checkout.into_iter().chain(places).find(|folder| folder.is_dir()).unwrap_or_else(|| MODELS.into())
}

/// The file was saved, or a mod's took its place; one that does not parse keeps the look there was.
fn reload(mut changes: MessageReader<DataChanged>, mut library: ResMut<HumanLibrary>) {
    for changed in changes.read().filter(|c| c.files.iter().any(|f| f.eq_ignore_ascii_case(HumanLook::PATH))) {
        let (look, wrong) = look(&changed.vfs);
        tell(&wrong);
        // A file that does not parse changes nothing: the one below it is for the start only.
        if let Some(look) = look.filter(|_| wrong.is_empty()) {
            library.set_look(look);
        }
    }
}

fn tell(wrong: &[String]) {
    for e in wrong {
        warn!("the look of humans: {e}");
    }
}
