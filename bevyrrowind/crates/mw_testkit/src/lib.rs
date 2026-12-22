//! The shared test fixture (crate-splits.md section 3): what a test over the real Morrowind install needs, loaded **once per
//! test process** and handed out by reference. Dev-dependency only; no game crate depends on it in its normal build.
//!
//! Every accessor is `None` (and prints why) without an install or a bake: the test returns, as it always did.
//!
//! Shared and immutable: the install, the bake (`Store` clones share their index), the VFS and the records behind `Arc`.
//! Not shared: an `App` and its `World`, streaming results, spawned NPCs. [`RecordDb`] is not `Clone`, so a test that
//! patches the records takes a private load with [`fresh_records`]; one that patches the bake's inputs keeps its own bake.

use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

use mw_install::MorrowindInstall;
use sf_anim_bevy::AnimAsset;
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

/// The stock third-person skeleton the humanoid graph is baked on.
pub const HUMANOID_SKELETON: &str = "meshes/base_anim.nif";

static LAST_HUMANOID: LazyLock<Option<Arc<AnimAsset>>> = LazyLock::new(|| {
    let baked = bake()?;
    let library = mw_bake::anim::AnimLibrary::new(baked.store.clone(), baked.manifest.clone());
    let a = library.load(HUMANOID_SKELETON, mw_graphs::Template::Humanoid.path()).expect("the humanoid graph is baked");
    Some(Arc::new(AnimAsset::new(a.skeleton, a.graph, a.clips).expect("an animation asset")))
});

/// The last bake's humanoid graph on the stock skeleton with every clip (`None`, printed: no install or no bake).
pub fn last_humanoid() -> Option<Arc<AnimAsset>> {
    bake()?;
    LAST_HUMANOID.clone()
}

static LAST_FIRST_PERSON: LazyLock<Option<Arc<AnimAsset>>> = LazyLock::new(|| {
    let baked = bake()?;
    let library = mw_bake::anim::AnimLibrary::new(baked.store.clone(), baked.manifest.clone());
    match library.load(FIRST_PERSON_SKELETON, mw_graphs::Template::FirstPerson.path()) {
        Ok(a) => Some(Arc::new(AnimAsset::new(a.skeleton, a.graph, a.clips).expect("an animation asset"))),
        Err(e) => {
            println!("SKIPPED: no first-person set in the last bake: {e}");
            None
        }
    }
});

/// The stock first-person skeleton.
pub const FIRST_PERSON_SKELETON: &str = "meshes/base_anim.1st.nif";

/// The last bake's first-person graph on its skeleton with every clip (`None`, printed: not in the bake, or no bake).
pub fn last_first_person() -> Option<Arc<AnimAsset>> {
    bake()?;
    LAST_FIRST_PERSON.clone()
}

/// The beast races' first-person skeleton.
pub const FIRST_PERSON_BEAST: &str = "meshes/base_animkna.1st.nif";

/// The last bake's first-person graph on the beast races' skeleton, loaded per call (`None`, printed: not in the bake).
pub fn last_first_person_beast() -> Option<Arc<AnimAsset>> {
    let baked = bake()?;
    let library = mw_bake::anim::AnimLibrary::new(baked.store.clone(), baked.manifest.clone());
    match library.load(FIRST_PERSON_BEAST, mw_graphs::Template::FirstPerson.path()) {
        Ok(a) => Some(Arc::new(AnimAsset::new(a.skeleton, a.graph, a.clips).expect("an animation asset"))),
        Err(e) => {
            println!("SKIPPED: no first-person set for beasts in the last bake: {e}");
            None
        }
    }
}

/// Every creature model in the last bake with its graph and clips, loaded per call (empty, printed: no install or no bake).
pub fn last_creatures() -> Vec<(String, AnimAsset)> {
    let Some(baked) = bake() else { return Vec::new() };
    let library = mw_bake::anim::AnimLibrary::new(baked.store.clone(), baked.manifest.clone());
    let models: std::collections::BTreeSet<String> = baked
        .manifest
        .products
        .keys()
        .filter_map(|k| {
            let k = k.to_string();
            let (a, b) = (k.find("meshes/r/")?, k.find(".nif")?);
            k.get(a..b + ".nif".len()).map(str::to_owned)
        })
        .collect();
    models
        .into_iter()
        .filter_map(|m| {
            let a = library.load(&m, mw_graphs::Template::Creature.path()).ok()?;
            Some((m, AnimAsset::new(a.skeleton, a.graph, a.clips).expect("an animation asset")))
        })
        .collect()
}

type BodySlot = Arc<OnceLock<Option<Arc<AnimAsset>>>>;
static BODIES: LazyLock<Mutex<BTreeMap<String, BodySlot>>> = LazyLock::new(|| Mutex::new(BTreeMap::new()));

/// This build's humanoid graph on `skeleton` (one of `HUMANOID_SETS`, or a biped creature's model) with every clip, baked
/// warm (`mw_bake::anim::bake_animation`) into the shared bake store once per test process: products are content-addressed,
/// so only what this build changed cooks, and no profile manifest is saved. `None` (printed) without an install, the bake
/// store or the clip library.
pub fn body(skeleton: &str) -> Option<Arc<AnimAsset>> {
    let slot = BODIES.lock().unwrap_or_else(std::sync::PoisonError::into_inner).entry(skeleton.to_owned()).or_default().clone();
    slot.get_or_init(|| bake_body(skeleton)).clone()
}

fn bake_body(skeleton: &str) -> Option<Arc<AnimAsset>> {
    use mw_bake::anim::{ActorAnimSet, ActorSets, AnimLibrary, bake_animation};
    use mw_bake::sources::AnimSources;
    use mw_graphs::{HUMANOID_SETS, Template};
    let install = install()?;
    let Some(store) = mw_bake::default_cache_root().and_then(|root| Store::open(root).ok()) else {
        println!("SKIPPED: no bake store (mw_bake::default_cache_root)");
        return None;
    };
    let sources = Arc::new(AnimSources::local());
    // No library folder (a worktree without its `animation packs`; point `BEVYRROWIND_ANIM_SOURCES` at one): the use
    // clips would bake as missing and every use run untimed, so skip rather than prove nothing.
    if !sources.dir.is_dir() {
        println!("SKIPPED: no animation library at {} (set {})", sources.dir.display(), mw_bake::sources::LIBRARY_ENV);
        return None;
    }
    let vfs = with_graphs()?.vfs.clone();
    let files = match HUMANOID_SETS.iter().find(|s| s.skeleton == skeleton) {
        Some(set) => set.animations.iter().map(|f| (*f).to_owned()).collect(),
        None => mw_graphs::creature_animations(skeleton.trim_start_matches("meshes/"), true, |p| sf_vfs::VfsPath::new(p).is_ok_and(|p| vfs.contains(&p))).1,
    };
    let mut sets = ActorSets::default();
    let s = ActorAnimSet {
        skeleton: skeleton.to_owned(),
        files,
        humanoid: true,
        graphs: std::collections::BTreeSet::from([Template::Humanoid.path().to_owned()]),
        actors: 1,
        ..ActorAnimSet::default()
    };
    sets.sets.insert(s.skeleton.clone(), s);
    let memo = std::env::temp_dir().join("scrib-held-real-filehash.memo");
    let inputs = Arc::new(mw_bake::VfsInputs::new(vfs, install, memo).with_anim_sources(sources.clone()));
    let mut baker = sf_bake::Baker::new(store.clone(), inputs);
    let report = bake_animation(&mut baker, &sets, &sources);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let a = AnimLibrary::new(store, baker.manifest()).load(skeleton, Template::Humanoid.path()).expect("the humanoid graph is baked");
    Some(Arc::new(AnimAsset::new(a.skeleton, a.graph, a.clips).expect("an animation asset")))
}
