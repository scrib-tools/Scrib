//! The shared test fixture (crate-splits.md section 3): what a test over the real Morrowind install needs, loaded **once per
//! test process** and handed out by reference. Dev-dependency only; no game crate depends on it in its normal build.
//!
//! Every accessor is `None` (and prints why) without an install or a bake: the test returns, as it always did.
//!
//! Shared and immutable: the install, the bake (`Store` clones share their index), the VFS and the records behind `Arc`.
//! Not shared: an `App` and its `World`, streaming results, spawned NPCs. [`RecordDb`] is not `Clone`, so a test that
//! patches the records takes a private load with [`fresh_records`]; one that patches the bake's inputs keeps its own bake.

use std::sync::{Arc, LazyLock};

use mw_install::MorrowindInstall;
use sf_bake::{Manifest, Store};
use sf_records::RecordDb;
use sf_vfs::Vfs;

/// The install's files and records (no mods).
pub struct Vanilla {
    pub vfs: Arc<Vfs>,
    pub db: Arc<RecordDb>,
}

/// The last bake of the install.
pub struct Baked {
    pub store: Store,
    pub manifest: Manifest,
}

static INSTALL: LazyLock<Option<MorrowindInstall>> = LazyLock::new(|| MorrowindInstall::detect(None).ok().map(|(install, _)| install));
static BAKE: LazyLock<Option<Baked>> = LazyLock::new(|| {
    let install = INSTALL.as_ref()?;
    let store = mw_bake::default_cache_root().and_then(|root| Store::open(root).ok())?;
    let manifest = store.load_manifest(&mw_bake::profile_name(install)).ok()?;
    Some(Baked { store, manifest })
});
static VANILLA: LazyLock<Option<Vanilla>> = LazyLock::new(|| {
    let install = INSTALL.as_ref()?;
    let vfs = mw_vfs::mount_install(install, Vfs::builder()).expect("the install mounts").vfs;
    let db = mw_records::load(&vfs, &install.game_files()).expect("the records load").db;
    Some(Vanilla { vfs: Arc::new(vfs), db: Arc::new(db) })
});
static WITH_GRAPHS: LazyLock<Option<Vanilla>> = LazyLock::new(|| {
    let install = INSTALL.as_ref()?;
    let vfs = mw_vfs::mount_install(install, Vfs::builder().mount(mw_graphs::builtin_source())).expect("the install mounts").vfs;
    let db = mw_records::load(&vfs, &install.game_files()).expect("the records load").db;
    Some(Vanilla { vfs: Arc::new(vfs), db: Arc::new(db) })
});
static GAME: LazyLock<Option<Vanilla>> = LazyLock::new(|| {
    let install = INSTALL.as_ref()?;
    // Not `mw_boot_bevy::load`: that keeps this machine's profile for the whole process, and the menu tests beside the
    // levels would run on its key bindings.
    let loaded = mw_boot_bevy::mods::open(install, true).expect("the game's mods").load(&sf_script_bevy::sf_script::API_VERSION);
    Some(Vanilla { vfs: loaded.vfs, db: Arc::new(loaded.records) })
});

fn skipping<T>(what: Option<&'static T>, why: &str) -> Option<&'static T> {
    if what.is_none() {
        eprintln!("{why}; skipping");
    }
    what
}

/// The detected install, or `None` (printed).
pub fn install() -> Option<&'static MorrowindInstall> {
    skipping(INSTALL.as_ref(), "no Morrowind install detected")
}

/// The last bake of the install: `None` (printed) without an install or a bake (run `bevyrrowind bake`).
pub fn bake() -> Option<&'static Baked> {
    install()?;
    skipping(BAKE.as_ref(), "no bake for this install (run `bevyrrowind bake`)")
}

/// The install's VFS and records.
pub fn vanilla() -> Option<&'static Vanilla> {
    install()?;
    skipping(VANILLA.as_ref(), "no Morrowind install detected")
}

/// [`vanilla`] with the framework's built-in graph templates mounted (`mw_graphs::builtin_source`).
pub fn with_graphs() -> Option<&'static Vanilla> {
    install()?;
    skipping(WITH_GRAPHS.as_ref(), "no Morrowind install detected")
}

/// The game's own content: the install and its mods, as `exterior::run` loads them.
pub fn game() -> Option<&'static Vanilla> {
    install()?;
    skipping(GAME.as_ref(), "no Morrowind install detected")
}

/// A private record load over the shared [`vanilla`] VFS, for a test that registers kinds or applies record files.
pub fn fresh_records() -> Option<RecordDb> {
    let v = vanilla()?;
    Some(mw_records::load(&v.vfs, &install()?.game_files()).expect("the records load").db)
}
