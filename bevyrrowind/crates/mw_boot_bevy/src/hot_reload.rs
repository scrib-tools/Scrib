//! Hot reload in dev builds (ROADMAP M5 A4; superfargoth `docs/specs/mods.md` "Hot reload").
//!
//! With the `dev` feature the default asset source serves a swappable VFS snapshot
//! (`sf_vfs::SharedVfs`), and one `sf_vfs` watcher covers every directory layer (loose
//! `Data Files` and folder mods). On a change it rescans the touched layers, swaps the
//! snapshot and sends the *winning* changes to Bevy's asset server (loaded textures, sounds
//! and other by-path assets reload) and to [`apply`], which routes the rest
//! (`LoadedProfile::route`): script files reload their contexts with state kept
//! (`Scripts::reload_changed`), record files re-run the record step into [`LiveRecords`]
//! (with a [`RecordsChanged`] message; placed objects keep their data until their cell
//! reloads), and bake inputs are reported (dev re-bake during play: not wired yet, ROADMAP
//! A4 handoff). Release builds use a fixed snapshot and none of this exists.
//!
//! A second watcher covers the animation library folder (`mw_bake::sources`, outside the VFS):
//! a changed clip file arrives as [`DataChanged`] with the path `animsrc/<path in the folder>`,
//! and the animation hot re-bake (MQ21, `mw_exterior_bevy::anim_hot`) takes it with the manifest's
//! own changes (`animation/sources.ron`, a VFS file).

use std::sync::Arc;

use bevy_app::App;
use bevy_asset::io::AssetSourceBuilder;
use bevy_ecs::prelude::*;
use sf_vfs::Vfs;

/// Whether this build hot-reloads (the `dev` feature): [`DataChanged`] and [`RecordsChanged`] are
/// only ever sent when it does.
pub const ENABLED: bool = cfg!(feature = "dev");

/// The default asset source over `vfs`: watched and swappable with the `dev` feature.
pub fn asset_source(app: &mut App, vfs: Arc<Vfs>) -> AssetSourceBuilder {
    #[cfg(feature = "dev")]
    {
        dev::install(app, vfs)
    }
    #[cfg(not(feature = "dev"))]
    {
        let _ = app;
        sf_vfs::bevy::asset_source(vfs)
    }
}

/// The record DB after the last record hot reload (dev builds); consumers that opt in read it
/// on [`RecordsChanged`].
#[derive(Resource, Clone)]
pub struct LiveRecords(pub Arc<sf_records::RecordDb>);

/// Record files changed and [`LiveRecords`] holds the rebuilt DB.
#[derive(Message, Clone, Debug)]
pub struct RecordsChanged {
    /// The changed record files (VFS paths).
    pub files: Vec<String>,
    /// The reload's record errors, each `<mod>: <what>` (a file that failed to parse applies nothing): consumers that
    /// can keep what they built before do so when this isn't empty (AIX-3, the AI's schedules).
    pub errors: Vec<String>,
}

impl RecordsChanged {
    /// The mods with an error among [`Self::errors`]: a record of theirs may be missing for it alone.
    pub fn broken_mods(&self) -> Vec<&str> {
        self.errors.iter().filter_map(|e| e.split_once(": ").map(|(owner, _)| owner)).collect()
    }
}

/// Data files that are neither records, scripts nor styles changed (a system's own `.ron`, AIX-3b): the
/// winning paths and the new snapshot to read them from. Bevy assets among them reload on their own.
#[derive(Message, Clone)]
pub struct DataChanged {
    /// The changed files (VFS paths).
    pub files: Vec<String>,
    /// The VFS after the change.
    pub vfs: Arc<Vfs>,
}

/// Keeps the loaded profile (records moved out) for record hot reload (dev builds).
#[cfg(feature = "dev")]
pub fn keep_profile(mods: mw_mods::Mods, loaded: sf_mods::LoadedProfile) {
    let _ = dev::PROFILE.set(std::sync::Mutex::new((mods, loaded)));
}

#[cfg(feature = "dev")]
mod dev {
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::sync::{Mutex, OnceLock, PoisonError};

    use bevy_app::Update;
    use bevy_asset::{AssetEvent, AssetServer, UntypedAssetId};
    use bevy_ecs::prelude::*;
    use bevy_image::Image;
    use bevy_log::{info, warn};
    use sf_script::ScriptSource;
    use sf_script_bevy::Scripts;
    use sf_vfs::SharedVfs;
    use sf_vfs::bevy::{AssetEvents, shared_asset_source};
    use sf_vfs::watch::{DEFAULT_DEBOUNCE, VfsUpdate, VfsWatcher, WatchEvent};

    use super::{App, Arc, AssetSourceBuilder, DataChanged, LiveRecords, RecordsChanged, Vfs};

    /// The loaded profile kept by `mods::load_content` for record reloads.
    pub static PROFILE: OnceLock<Mutex<(mw_mods::Mods, sf_mods::LoadedProfile)>> = OnceLock::new();

    /// Bake inputs: a change re-bakes products (cooked models), which isn't wired during play yet.
    const BAKE_INPUTS: [&str; 4] = ["nif", "kf", "glb", "gltf"];

    #[derive(Resource)]
    struct HotReload {
        updates: Mutex<Receiver<VfsUpdate>>,
        _watcher: Mutex<VfsWatcher>,
        /// The animation library folder's changes (`animsrc/<path>`), and its watcher.
        library: Mutex<Receiver<Vec<String>>>,
        _library_watcher: Option<Mutex<VfsWatcher>>,
        shared: SharedVfs,
    }

    /// A watcher on the animation library folder (module docs); `None` without the folder.
    fn watch_library(tx: Sender<Vec<String>>) -> Option<VfsWatcher> {
        let (dir, _) = mw_bake::sources::local_dir();
        if !dir.is_dir() {
            return None;
        }
        let layer = match sf_vfs::DirSource::scan("animation library", &dir) {
            Ok(layer) => layer,
            Err(e) => {
                eprintln!("warning: animation library hot reload off: {}: {e}", dir.display());
                return None;
            }
        };
        let shared = SharedVfs::new(Arc::new(Vfs::builder().mount(layer).build()));
        let watcher = VfsWatcher::start(shared, DEFAULT_DEBOUNCE, move |event| match event {
            WatchEvent::Updated(update) => {
                let files = update.changes.iter().map(|c| format!("{}{}", mw_bake::sources::VIRTUAL_ROOT, c.path)).collect();
                let _ = tx.send(files);
            }
            WatchEvent::Failed(e) => warn!("hot reload (animation library): {e}"),
        });
        watcher.inspect_err(|e| eprintln!("warning: animation library hot reload off: {e}")).ok()
    }

    pub fn install(app: &mut App, vfs: Arc<Vfs>) -> AssetSourceBuilder {
        let shared = SharedVfs::new(vfs);
        let events = AssetEvents::default();
        let (tx, rx) = channel();
        let (library_tx, library_rx) = channel();
        let library_watcher = watch_library(library_tx);
        let to_bevy = events.clone();
        let watcher = VfsWatcher::start(shared.clone(), DEFAULT_DEBOUNCE, move |event| match event {
            WatchEvent::Updated(update) => {
                to_bevy.send(&update.changes);
                let _ = tx.send(update);
            }
            WatchEvent::Failed(e) => warn!("hot reload: {e}"),
        });
        match watcher {
            Ok(watcher) => {
                // Before the log plugin exists (the source is registered ahead of DefaultPlugins).
                println!("hot reload: watching {} directories", watcher.roots().len());
                app.insert_resource(HotReload {
                    updates: Mutex::new(rx),
                    _watcher: Mutex::new(watcher),
                    library: Mutex::new(library_rx),
                    _library_watcher: library_watcher.map(Mutex::new),
                    shared: shared.clone(),
                })
                    .add_message::<RecordsChanged>()
                    .add_message::<DataChanged>()
                    .add_systems(Update, (apply, log_reloaded_images));
            }
            Err(e) => eprintln!("warning: hot reload off: {e}"),
        }
        shared_asset_source(shared, events)
    }

    /// Routes each published snapshot's changes (see the module docs).
    fn apply(world: &mut World) {
        let (updates, library, vfs): (Vec<VfsUpdate>, Vec<String>, Arc<Vfs>) = {
            let hot = world.resource::<HotReload>();
            let library = hot.library.lock().unwrap_or_else(PoisonError::into_inner).try_iter().flatten().collect();
            (hot.updates.lock().unwrap_or_else(PoisonError::into_inner).try_iter().collect(), library, hot.shared.load())
        };
        if !library.is_empty() {
            info!("hot reload: animation library: {}", library.join(", "));
            world.write_message(DataChanged { files: library, vfs });
        }
        for update in updates {
            let list: Vec<String> = update.changes.iter().map(|c| format!("{} ({:?})", c.path, c.kind)).collect();
            info!("hot reload: {} winning changes, rebuilt in {:.1?}: {}", list.len(), update.rebuild, list.join(", "));
            let profile = PROFILE.get().map(|p| p.lock().unwrap_or_else(PoisonError::into_inner));
            let plan = match &profile {
                Some(guard) => guard.1.route(&update.changes),
                None => sf_mods::HotReloadPlan { assets: update.changes.clone(), ..Default::default() },
            };
            drop(profile);

            if !plan.scripts.is_empty()
                && let Some(mut scripts) = world.get_resource_mut::<Scripts>()
            {
                let source: Arc<dyn ScriptSource> = update.vfs.clone();
                let reloaded = scripts.reload_changed(plan.scripts.iter().map(sf_vfs::VfsPath::as_str), &source);
                for (id, result) in reloaded {
                    match result {
                        Ok(()) => info!("hot reload: script context {id} reloaded (state kept)"),
                        Err(e) => warn!("hot reload: script context {id} kept its old code: {e}"),
                    }
                }
            }
            if !plan.records.is_empty() {
                reload_records(world, &update, &plan.records);
            }
            for (owner, path) in &plan.styles {
                info!("hot reload: stylesheet {path} of {owner} changed (UI composer: M5 U2)");
            }
            for change in &plan.assets {
                if change.path.extension().is_some_and(|e| BAKE_INPUTS.contains(&e)) {
                    warn!("hot reload: bake input {} changed: run `bevyrrowind bake` (dev re-bake during play not wired)", change.path);
                }
            }
            if !plan.assets.is_empty() {
                let files = plan.assets.iter().map(|c| c.path.as_str().to_owned()).collect();
                world.write_message(DataChanged { files, vfs: update.vfs.clone() });
            }
        }
    }

    fn reload_records(world: &mut World, update: &VfsUpdate, files: &[(sf_mods::ModId, sf_vfs::VfsPath)]) {
        let Some(profile) = PROFILE.get() else { return };
        let mut guard = profile.lock().unwrap_or_else(PoisonError::into_inner);
        let (mods, loaded) = &mut *guard;
        let time = loaded.reload_records(update.vfs.clone(), &mods.adapters());
        let _ = mods.adapter.take_content();
        let errors: Vec<String> = loaded
            .report
            .issues
            .iter()
            .filter(|i| i.kind.area() == sf_mods::Area::Records && i.severity() == sf_mods::Severity::Error)
            .map(|i| format!("{}: {}", i.mod_id.as_ref().map(ToString::to_string).unwrap_or_default(), i.kind))
            .collect();
        // Not in `errors`: the rest of the file applied, so nobody has to keep what they had.
        let skipped = crate::mods::skipped_lines(&loaded.report);
        let db = Arc::new(std::mem::replace(&mut loaded.records, sf_records::RecordDb::new()));
        drop(guard);
        let names: Vec<String> = files.iter().map(|(owner, path)| format!("{path} ({owner})")).collect();
        info!(
            "hot reload: records rebuilt in {time:.0?} for {}; {} live; placed objects keep their data until their cell reloads",
            names.join(", "),
            db.conflict_report().total_live()
        );
        for e in &errors {
            warn!("hot reload: record error {e}");
        }
        for line in &skipped {
            warn!("hot reload: line skipped, {line}");
        }
        world.insert_resource(LiveRecords(db));
        world.write_message(RecordsChanged { files: files.iter().map(|(_, p)| p.as_str().to_owned()).collect(), errors });
    }

    /// Logs images the asset server reloaded (the visible half of a texture hot reload).
    fn log_reloaded_images(mut events: MessageReader<AssetEvent<Image>>, assets: Res<AssetServer>) {
        for event in events.read() {
            if let AssetEvent::Modified { id } = event {
                let id: UntypedAssetId = (*id).into();
                if let Some(path) = assets.get_path(id) {
                    info!("hot reload: texture reloaded: {path}");
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use std::path::Path;
        use std::time::{Duration, Instant};

        use bevy::prelude::{AssetPlugin, AssetApp, MinimalPlugins};
        use sf_tunables::presets::{RecordValue, TunableRecord};

        use super::install as install_source;
        use super::*;

        fn write(path: &Path, text: &str) {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        /// The watcher sees a mod's `tunables/` folder: a file saved, added and removed on disk comes out as
        /// `RecordsChanged` with the value in `LiveRecords`; a bad line is not one of its errors. So does a line
        /// uncommented in the person's own folder, and it wins.
        #[test]
        fn a_saved_tunables_file_reaches_the_live_records() {
            let tmp = tempfile::tempdir().unwrap();
            let (game, user) = (tmp.path().join("game"), tmp.path().join("user"));
            write(&game.join("Data Files/Morrowind.esm"), "");
            let mine = user.join("mods/mine");
            write(&mine.join("mod.toml"), "id = \"mine\"\nname = \"Mine\"\nversion = \"1.0.0\"\ndescription = \"test\"\n[content]\nassets = [\"assets\"]\n");
            let file = mine.join("assets/tunables/kite.toml");
            write(&file, "kite.pull_n = 4.5\n");
            write(&user.join("profiles/test.toml"), "enabled = [\"mine\"]\n");
            let install = mw_install::MorrowindInstall::open(&game).unwrap();
            let adapter = mw_mods::MwAdapter::new(install, Vec::new());
            let personal = sf_mods::TunablesFolder {
                root: user.join("mods/my-tunables"),
                id: sf_mods::ModId::new("my-tunables").unwrap(),
                namespaces: &[],
            };
            personal.create().unwrap();
            let mut mods = mw_mods::Mods::open(adapter, mw_mods::UserDirs::new(&user), "test").unwrap();
            mods.profile.personal = Some(sf_mods::PersonalMod { id: personal.id.clone(), baked: std::collections::BTreeSet::new() });
            let loaded = mods.load(&sf_script::API_VERSION);
            // As a first start: the files come after the scan.
            let mut store = sf_tunables::Tunables::default();
            store.register(sf_tunables::Spec::float("kite.pull_n", 4.5)).unwrap();
            personal.refresh(&store);
            let vfs = loaded.vfs.clone();
            assert!(loaded.mods.iter().any(|m| m.id().as_str() == "mine"), "{:?}", loaded.report.issues);
            super::super::keep_profile(mods, loaded);

            let mut app = App::new();
            let source = install_source(&mut app, vfs);
            app.register_asset_source(bevy_asset::io::AssetSourceId::Default, source);
            app.add_plugins((MinimalPlugins, AssetPlugin::default())).init_asset::<Image>();
            let mut saved = |change: &dyn Fn()| {
                change();
                let start = Instant::now();
                loop {
                    app.update();
                    let sent: Vec<RecordsChanged> = app.world_mut().resource_mut::<Messages<RecordsChanged>>().drain().collect();
                    if let Some(last) = sent.into_iter().next_back() {
                        let live = app.world().resource::<LiveRecords>().0.clone();
                        let get = |name: &str| live.get::<TunableRecord>(&sf_records::RecordId::new(name)).map(|r| r.value.clone());
                        return (last, get("kite.pull_n"), get("kite.new"));
                    }
                    assert!(start.elapsed() < Duration::from_secs(20), "the watcher never told of the change");
                    std::thread::sleep(Duration::from_millis(20));
                }
            };
            let pull = Some(RecordValue::Float(6.25));
            let (sent, got, _) = saved(&|| write(&file, "kite.pull_n = 6.25 # stronger\nkite.oops\n"));
            assert_eq!(got, pull);
            // The own folder's file, written after the scan, comes along with the first change.
            assert!(sent.files.contains(&"tunables/kite.toml".to_owned()), "{:?}", sent.files);
            assert!(!sent.errors.iter().any(|e| e.contains("kite.toml")), "{:?}", sent.errors);
            let new = mine.join("assets/tunables/new.toml");
            let (_, got, added) = saved(&|| write(&new, "kite.new = true\n"));
            assert_eq!((got, added), (pull.clone(), Some(RecordValue::Bool(true))));
            let (_, got, added) = saved(&|| std::fs::remove_file(&new).unwrap());
            assert_eq!((got, added), (pull, None));
            let own = personal.files().join("kite.toml");
            let text = std::fs::read_to_string(&own).unwrap();
            let (sent, got, _) = saved(&|| write(&own, &text.replace("#kite.pull_n = 4.5", "kite.pull_n = 7.25")));
            assert_eq!(got, Some(RecordValue::Float(7.25)));
            assert!(sent.files.contains(&"tunables/my/kite.toml".to_owned()), "{:?}", sent.files);
        }
    }
}
