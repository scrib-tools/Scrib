//! The adjustable human in the game (superfargoth `docs/specs/parametric-human.md`): [`HumanPlugin`] with its look, its wardrobe,
//! the joints and the parts of the body read through the VFS (a mod's file wins), again when a dev build sees one saved, and with the folder of the converted models.

use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::prelude::*;
use bevy_log::warn;
use mw_boot_bevy::hot_reload::{DataChanged, LiveRecords, RecordsChanged};
use sf_human_bevy::sf_human::fit::Wardrobe;
use sf_human_bevy::sf_human::races::Races;
use sf_human_bevy::sf_human::{HumanLook, JointMap, Parts};
use sf_human_bevy::{HumanLibrary, HumanPlugin};
use sf_records::RecordDb;
use sf_vfs::{Vfs, VfsPath};

#[cfg(test)]
#[path = "human_tests.rs"]
mod tests;

/// Where the converter leaves its models on the owner's machine, below the checkout.
const MODELS: &str = "target/human";

/// Shows the adjustable humans, drawn and dressed as this VFS says, of the peoples of these records (`None`: the builtin mod's). After the
/// renderer's plugins.
pub struct GameHumanPlugin(pub Arc<Vfs>, pub Option<Arc<RecordDb>>);

impl Plugin for GameHumanPlugin {
    fn build(&self, app: &mut App) {
        // The framework's own files are a layer of the game's VFS: only a test's VFS or a broken package is without them.
        let mut library = HumanLibrary::default();
        library.set_folder(models());
        for file in &FILES {
            (file.read)(&self.0, &mut library, true);
        }
        library.set_races(self.1.as_deref().map_or_else(|| Races::from_records(&mw_mods::base_record_db()), Races::from_records));
        app.insert_resource(library)
            .add_plugins(HumanPlugin)
            .add_message::<DataChanged>()
            .add_message::<RecordsChanged>()
            .add_systems(PreUpdate, (reload.run_if(on_message::<DataChanged>), peoples.run_if(on_message::<RecordsChanged>)));
    }
}

/// A file of the library: its path, and how it gets from the VFS into the library.
struct HumanFile {
    path: &'static str,
    read: fn(&Vfs, &mut HumanLibrary, bool),
}

const FILES: [HumanFile; 4] = [
    HumanFile { path: HumanLook::PATH, read: |vfs, library, first| take(vfs, HumanLook::PATH, HumanLook::parse, first, |l| library.set_look(l)) },
    HumanFile { path: Wardrobe::PATH, read: |vfs, library, first| take(vfs, Wardrobe::PATH, Wardrobe::parse, first, |w| library.set_wardrobe(w)) },
    HumanFile { path: JointMap::PATH, read: |vfs, library, first| take(vfs, JointMap::PATH, JointMap::parse, first, |j| library.set_joints(j)) },
    HumanFile { path: Parts::PATH, read: |vfs, library, first| take(vfs, Parts::PATH, Parts::parse, first, |p| library.set_parts(p)) },
];

/// The first file that reads, a mod's before the framework's. One that does not parse is told; while the game runs it then changes
/// nothing: the one below it is for the start only.
fn take<T, E: Display>(vfs: &Vfs, path: &str, parse: fn(&str) -> Result<T, E>, first: bool, set: impl FnOnce(T)) {
    let Ok(at) = VfsPath::new(path) else { return };
    let (read, wrong) = vfs.read_parsed(&at, |text| parse(text).map_err(|e| e.to_string()));
    for e in &wrong {
        warn!("{path}: {e}");
    }
    if let Some(read) = read.filter(|_| first || wrong.is_empty()) {
        set(read);
    }
}

/// [`MODELS`] in the checkout the base content is read from, else from the working folder, which the launcher sets one below it.
fn models() -> PathBuf {
    let checkout = mw_base::GAME.dir().ok().and_then(|base| base.parent()?.parent()).map(|root| root.join(MODELS));
    let places = [Path::new("..").join(MODELS), PathBuf::from(MODELS)];
    checkout.into_iter().chain(places).find(|folder| folder.is_dir()).unwrap_or_else(|| MODELS.into())
}

/// A file was saved, or a mod's took its place.
fn reload(mut changes: MessageReader<DataChanged>, mut library: ResMut<HumanLibrary>) {
    for changed in changes.read() {
        for file in FILES.iter().filter(|f| changed.files.iter().any(|c| c.eq_ignore_ascii_case(f.path))) {
            (file.read)(&changed.vfs, &mut library, false);
        }
    }
}

/// The records were read again; with an error in them the peoples stay as they were.
fn peoples(mut changes: MessageReader<RecordsChanged>, live: Option<Res<LiveRecords>>, mut library: ResMut<HumanLibrary>) {
    let Some(last) = changes.read().last() else { return };
    let Some(live) = live.filter(|_| last.errors.is_empty()) else { return };
    let races = Races::from_records(&live.0);
    if **library.races() != races {
        library.set_races(races);
    }
}
