//! Morrowind content as superfargoth mods (`superfargoth/docs/specs/mods.md`,
//! "Mods directory and profiles").
//!
//! [`MwAdapter`] is Bevyrrowind's [`ContentAdapter`] (`morrowind`). It
//! synthesizes:
//!
//! - the **builtin mod** [`BUILTIN`] (`mw`): the base content folders
//!   ([`base_folders`]), then layers the host passes in (the `mw` Luau runtime
//!   under `scripts/mw/`).
//!   [`pin_builtin`] keeps it first in every profile, so it mounts lowest and
//!   any mod overrides its files;
//! - one mod per **content file** (ESM, ESP, `OpenMW`'s add-ons) in `Data Files`, id from
//!   [`mw_records::mod_id_for`] (`morrowind.esm`): masters are dependencies,
//!   [`mw_records::KNOWN_ORDER`] adds `load_after` hints, `content.records`
//!   lists the file, and its archive (the `Morrowind.ini` BSA with the same
//!   stem, e.g. `Tribunal.bsa`) is its VFS layer;
//! - [`DATA`] (`morrowind-data`): the loose `Data Files` folder, after every
//!   plugin, with the ini archives no plugin claims below it;
//! - [`WEATHER`] (`morrowind-weather`): `mw_weather`'s records (presets,
//!   region climates, precipitation) built from every plugin's `REGN` and
//!   `Morrowind.ini` when its generated record file applies, after the content
//!   and before user mods, so record mods patch them; [`ensure_weather`] keeps
//!   it in every profile.
//!
//! A folder in `<user data>/mods` without a `mod.toml` is read as the Morrowind mod it is ([`MwAdapter::folder_mods`], `folder.rs`): one
//! mod per content file, since placement ids name a file by its record source; with several, or none, what they share is a mod too.
//!
//! Content files apply through [`mw_records::apply_plugin`], masters resolved
//! through [`RecordCx::source_of`]. User mods live in `<user data>/mods`,
//! profiles in `<user data>/profiles` ([`UserDirs`]); without a
//! `profiles/default.toml`, [`default_profile`] enables the builtin mod, the
//! ini's content files and `morrowind-data`, which loads exactly what the
//! pre-mods load path did. Synthesized mods have no `mod.toml`, so their
//! `[texture]` settings (textures-adapter.md §8) come from the user-side
//! `<user data>/textures.toml` ([`UserDirs::textures`], [`MwAdapter::with_textures`]).

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Instant, UNIX_EPOCH};

use mw_install::MorrowindInstall;
use mw_records::{ContentFile, LoadWarning, mod_id_for};
use mw_vfs::BsaSource;
use semver::{Version, VersionReq};
use sf_mods::{
    ContentAdapter, IssueKind, LoadedProfile, ModId, ModIssue, ModManifest, ModRepository, NativeRecords, Profile, ProfileError,
    RecordCx, RecordFileError, TextureSection, load_profile,
};
use sf_records::{RecordDb, SourceId};
use sf_vfs::{DirSource, MemSource, SourceIndex, VfsPath, VfsSource};
use tes3::esp::{FileType, TES3Object};

mod folder;

use folder::ModPart;

/// The adapter's name (`ModManifest::adapter` of its synthesized mods).
pub const ADAPTER: &str = "morrowind";
/// The builtin mod's id; its scripts live under `scripts/mw/`.
pub const BUILTIN: &str = "mw";
/// The loose `Data Files` mod's id.
pub const DATA: &str = "morrowind-data";
/// The synthesized weather mod's id: `mw_weather`'s records (`REGN` + `Morrowind.ini`).
pub const WEATHER: &str = "morrowind-weather";
/// Its one generated record file (applied by [`MwAdapter`], not parsed).
pub const WEATHER_RECORDS: &str = "weather/morrowind-weather.mwweather";
/// The profile used when none is named.
pub const DEFAULT_PROFILE: &str = "default";
/// Environment variable overriding the user data folder.
pub const USER_DATA_ENV: &str = "BEVYRROWIND_USER_DATA";
/// VFS path of the `mw` Luau runtime in the builtin mod (`mw_script::emit::RUNTIME`).
pub const RUNTIME_PATH: &str = "scripts/mw/mw.luau";
/// The user-side texture settings file in the user data folder ([`UserDirs::textures`]).
pub const TEXTURES_FILE: &str = "textures.toml";
/// VFS path of the generated function status table (`mw_script::emit::runtime_functions`).
pub const RUNTIME_FUNCTIONS_PATH: &str = "scripts/mw/functions.luau";

/// The builtin mod's record folders (`.ron`, applied by `NativeRecords`, so any later mod patches them): the
/// framework's defaults, then the game's over them. A new file in either is applied without a line here.
pub const RECORD_FOLDERS: [&str; 2] = ["framework/records/", "records/"];

/// The folders on disk the builtin mod mounts, lowest first: the framework's base content and the game's
/// (`bevyrrowind/docs/specs/base-content.md`).
///
/// # Errors
/// One is missing (a broken package); the game can't run without it.
pub fn base_folders() -> Result<[PathBuf; 2], sf_base::MissingBase> {
    Ok([sf_base::FRAMEWORK.dir()?.to_path_buf(), mw_base::GAME.dir()?.to_path_buf()])
}

/// Registers the tunables record kinds (`sf.tunable`, `sf.tunable_preset`) and the console's names (`sf.console.alias`).
pub fn register_tunable_kinds(db: &mut RecordDb) -> Result<(), sf_records::RecordError> {
    use sf_tunables::presets::{PRESET_KIND, PresetRecord, TUNABLE_KIND, TunableRecord};
    // Other names for the dev console's commands (`sf.console.alias`; any mod may add or patch them, console.md).
    db.register_serde::<sf_console::AliasRecord>(sf_console::ALIAS_KIND)?;
    db.register_serde::<TunableRecord>(TUNABLE_KIND)?;
    db.register_serde::<PresetRecord>(PRESET_KIND)
}

/// Registers the world map record kinds (`sf.map.*`, `mw.map.place_rule`).
pub fn register_map_kinds(db: &mut RecordDb) -> Result<(), sf_records::RecordError> {
    sf_map::register_kinds(db)?;
    sf_map_bake::MapStyle::register_kind(db)?;
    mw_world::map::register_kinds(db)
}

/// Registers how projectiles fly (`sf.combat.projectile`).
pub fn register_projectile_kind(db: &mut RecordDb) -> Result<(), sf_records::RecordError> {
    use sf_combat::projectile::{PROJECTILE_KIND, ProjectileSpec};
    db.register_serde::<ProjectileSpec>(PROJECTILE_KIND)
}

/// Registers the hit feel rows (`sf.combat.hit_feel`) and the sounds of the weapons (`sf.combat.weapon_sound`).
pub fn register_hit_feel_kind(db: &mut RecordDb) -> Result<(), sf_records::RecordError> {
    db.register_serde::<sf_combat::HitFeelRowDef>(sf_combat::HIT_FEEL_KIND)?;
    db.register_serde::<sf_combat::sounds::SurfaceSoundDef>(sf_combat::sounds::SURFACE_SOUND_KIND)?;
    db.register_serde::<sf_combat::sounds::WeaponSoundDef>(sf_combat::sounds::WEAPON_SOUND_KIND)
}

/// [`base_record_db`] with what could not be read, a line each, for a host that must say so instead of ending (the first start). The base
/// folders must be there ([`base_folders`]).
pub fn read_base_records() -> (RecordDb, Vec<String>) {
    let mut db = base_kinds();
    let mut faults = Vec::new();
    let source = db.add_source(BUILTIN, &[]);
    for (base, folder) in [&sf_base::FRAMEWORK, &mw_base::GAME].into_iter().zip(RECORD_FOLDERS) {
        for path in base.files(folder, "ron") {
            let read = base.read(&path).map_err(|e| e.to_string());
            match read.and_then(|text| sf_records::apply_record_file(&mut db, source, &text, sf_records::RecordFormat::Ron).map_err(|e| e.to_string())) {
                Ok(outcome) => faults.extend(outcome.errors.iter().map(|e| format!("{path}: {e:?}"))),
                Err(e) => faults.push(format!("{path}: {e}")),
            }
        }
    }
    (db, faults)
}

/// A record store holding only the builtin mod's records ([`RECORD_FOLDERS`], source `mw`): the presets for
/// apps loaded without a profile (viewers, tests), and the shipped levels' reference.
pub fn base_record_db() -> RecordDb {
    let (db, faults) = read_base_records();
    assert!(faults.is_empty(), "{faults:?}");
    db
}

fn base_kinds() -> RecordDb {
    let mut db = RecordDb::new();
    // The game's own kinds: a base file can name a file of the install as a sound (`records/sounds.ron`).
    mw_records::register_kinds(&mut db).expect("TES3 kinds register once");
    register_tunable_kinds(&mut db).expect("tunables kinds register once");
    sf_calendar::register_kinds(&mut db).expect("calendar kind registers once");
    mw_ai::schedules::register_schedule_kinds(&mut db).expect("schedule kinds register once");
    sf_ai::register_concern_kinds(&mut db).expect("concern kinds register once");
    sf_ai::register_move_kinds(&mut db).expect("move kind registers once");
    sf_ai::register_drive_kinds(&mut db).expect("drive kinds register once");
    sf_nav::agents::register_kinds(&mut db).expect("walking agent kind registers once");
    sf_interaction::data::register_kinds(&mut db).expect("interaction kinds register once");
    sf_crime::challenge::register_kinds(&mut db).expect("challenge kinds register once");
    sf_crime::stolen::register_kinds(&mut db).expect("fence kind registers once");
    sf_travel::register_kinds(&mut db).expect("travel network kind registers once");
    sf_travel::register_gate_kinds(&mut db).expect("travel gate kind registers once");
    mw_rpg::travel::register_kinds(&mut db).expect("travel kind kind registers once");
    sf_emitters::register_kinds(&mut db).expect("emitter class kind registers once");
    sf_ui_inventory::register_kinds(&mut db).expect("inventory kinds register once");
    sf_ui::backdrop::register_backdrop_kind(&mut db).expect("menu background kind registers once");
    mw_interaction::break_class::register_kinds(&mut db).expect("breakable kinds register once");
    sf_ui::register_hud_kinds(&mut db).expect("HUD kinds register once");
    sf_ui::talk_layout::register_talk_layout_kind(&mut db).expect("talk layout kind registers once");
    sf_ui::typing::register_type_keys_kind(&mut db).expect("type keys kind registers once");
    sf_ui::register_look_kinds(&mut db).expect("theme and preset kinds register once");
    sf_ui::setup::register_setup_kind(&mut db).expect("setup step kind registers once");
    sf_ui::register_screen_kind(&mut db).expect("screen kind registers once");
    sf_terrain::shading::register_kinds(&mut db).expect("terrain shading kind registers once");
    sf_terrain::ground_shapes::register_kinds(&mut db).expect("ground shape kind registers once");
    sf_water::network::world::register_kinds(&mut db).expect("water network kind registers once");
    mw_world::changes::register_kinds(&mut db).expect("placement change kind registers once");
    mw_world::start::register_kinds(&mut db).expect("start place kind registers once");
    mw_world::item_surfaces::register_kinds(&mut db).expect("item surface kind registers once");
    mw_weather::sf_surface::print::register_kinds(&mut db).expect("print shape kind registers once");
    mw_world::foot_prints::register_kinds(&mut db).expect("print rule kind registers once");
    sf_controller::register_surface_kinds(&mut db).expect("texture surface kind registers once");
    sf_world::terrain_blend::register_kinds(&mut db).expect("terrain blend kind registers once");
    register_map_kinds(&mut db).expect("map kinds register once");
    sf_ui::records::register_option_page_kind(&mut db).expect("option page kind registers once");
    sf_rpg::chargen::register_kinds(&mut db).expect("chargen kind registers once");
    sf_rpg::loot::register_kinds(&mut db).expect("loot list kind registers once");
    sf_rpg::visitors::register_kinds(&mut db).expect("visitor kind registers once");
    sf_rpg::tracked::register_kinds(&mut db).expect("quest steps kind registers once");
    sf_stats::page::register_kinds(&mut db).expect("sheet section kind registers once");
    sf_effects::page::register_kinds(&mut db).expect("book section kind registers once");
    sf_effects::register_kinds(&mut db).expect("magic kinds register once");
    mw_rpg::register_soul_kinds(&mut db).expect("soul gem kind registers once");
    register_projectile_kind(&mut db).expect("projectile kind registers once");
    mw_crafting::brewing::register_kind(&mut db).expect("brewing kind registers once");
    register_hit_feel_kind(&mut db).expect("hit feel kind registers once");
    sf_fx::register_kinds(&mut db).expect("effect kind registers once");
    sf_cloth::register_kinds(&mut db).expect("cloth kind registers once");
    sf_human::measures::register_kinds(&mut db).expect("human kinds register once");
    sf_human::faces::register_face_kinds(&mut db).expect("face kind registers once");
    sf_human::races::register_race_kinds(&mut db).expect("race kinds register once");
    sf_heat::register_kinds(&mut db).expect("hot air kind registers once");
    mw_world::light_heat::register_kinds(&mut db).expect("light heat kind registers once");
    sf_audio::register_kinds(&mut db).expect("audio kinds register once");
    db
}

/// The list behind [`ContentAdapter::modern_alternates`].
pub use mw_vfs::MODERN_ALTERNATES;

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The builtin mod's id.
pub fn builtin_id() -> ModId {
    ModId::new(BUILTIN).expect("valid id")
}

/// The weather mod's id ([`WEATHER`]).
pub fn weather_id() -> ModId {
    ModId::new(WEATHER).expect("valid id")
}

/// The loose `Data Files` mod's id.
pub fn data_id() -> ModId {
    ModId::new(DATA).expect("valid id")
}

/// Where the player's mods and profiles live: `--user-data`, else
/// [`USER_DATA_ENV`], else `<local data dir>/bevyrrowind` (beside the bake cache).
#[derive(Clone, Debug)]
pub struct UserDirs {
    pub root: PathBuf,
}

impl UserDirs {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn detect(explicit: Option<&Path>) -> Option<Self> {
        explicit
            .map(Path::to_path_buf)
            .or_else(|| std::env::var_os(USER_DATA_ENV).map(PathBuf::from))
            .or_else(|| dirs::data_local_dir().map(|d| d.join("bevyrrowind")))
            .map(Self::new)
    }

    /// `<root>/mods`: one folder per mod, with a `mod.toml` or as Morrowind mods are ([`MwAdapter::folder_mods`]).
    pub fn mods(&self) -> PathBuf {
        self.root.join("mods")
    }

    /// `<root>/profiles`: `<name>.toml` per profile.
    pub fn profiles(&self) -> PathBuf {
        self.root.join("profiles")
    }

    /// `<root>/textures.toml`: `[<mod id>]` tables of `[texture]` settings for the synthesized
    /// mods (loose Data Files, the archives' plugin mods), which have no `mod.toml`.
    pub fn textures(&self) -> PathBuf {
        self.root.join(TEXTURES_FILE)
    }
}

/// Reads a `textures.toml` ([`UserDirs::textures`]); a missing file is empty.
///
/// # Errors
/// The file exists but can't be read or doesn't parse.
pub fn load_textures(path: &Path) -> Result<BTreeMap<ModId, TextureSection>, String> {
    match fs::read_to_string(path) {
        Ok(text) => TextureSection::table_from_toml(&text).map_err(|e| format!("{}: {}", path.display(), e.to_string().trim_end())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// The profile the game starts with when `profiles/default.toml` doesn't
/// exist: the builtin mod, the ini's content files (masters first, then
/// plugins, each in ini order), then `morrowind-data`.
pub fn default_profile(install: &MorrowindInstall) -> Profile {
    let mut files = install.game_files();
    files.sort_by_key(|f| !Path::new(f).extension().is_some_and(|e| e.eq_ignore_ascii_case("esm")));
    let plugins = files.iter().filter_map(|f| mod_id_for(f).ok());
    let ids = std::iter::once(builtin_id()).chain(plugins).chain([data_id(), weather_id()]);
    Profile::new(DEFAULT_PROFILE, ids)
}

/// Enables the weather mod in `profile` if it's missing, right after
/// `morrowind-data` (else last): its records are core data that record mods
/// patch, so they must exist before any user mod applies. Returns whether
/// the profile changed.
pub fn ensure_weather(profile: &mut Profile) -> bool {
    let id = weather_id();
    if profile.enabled.contains(&id) {
        return false;
    }
    let at = profile.enabled.iter().position(|m| *m == data_id()).map_or(profile.enabled.len(), |i| i + 1);
    profile.enabled.insert(at, id);
    true
}

/// Loads `<profiles>/<name>.toml`; the default profile falls back to
/// [`default_profile`] when its file doesn't exist or holds nothing (a write that a crash or a full disk cut short: read as a list,
/// it would start the game without its content). The builtin mod is pinned
/// first ([`pin_builtin`]). Returns whether the profile came from a file.
pub fn load_profile_named(user: &UserDirs, name: &str, install: &MorrowindInstall) -> Result<(Profile, bool), ProfileError> {
    let path = Profile::path_in(&user.profiles(), name);
    let (mut profile, from_file) =
        if name == DEFAULT_PROFILE && (!path.exists() || holds_nothing(&path)) { (default_profile(install), false) } else { (Profile::load(&path)?, true) };
    pin_builtin(&mut profile);
    ensure_weather(&mut profile);
    Ok((profile, from_file))
}

/// Whether the file is there and has no text: empty, or the zeros a power cut leaves.
fn holds_nothing(path: &Path) -> bool {
    fs::read(path).is_ok_and(|bytes| bytes.iter().all(|b| *b == 0 || b.is_ascii_whitespace()))
}

/// Puts the builtin mod first in `profile` (enabling it if missing): it has
/// no dependencies, so the load order keeps it first and it mounts lowest.
/// Returns whether the profile changed.
pub fn pin_builtin(profile: &mut Profile) -> bool {
    let id = builtin_id();
    if profile.enabled.first() == Some(&id) {
        return false;
    }
    profile.enabled.retain(|m| *m != id);
    profile.enabled.insert(0, id);
    true
}

/// Bevyrrowind's [`ContentAdapter`] (module docs).
pub struct MwAdapter {
    install: MorrowindInstall,
    builtin: Vec<Arc<dyn VfsSource>>,
    apply: bool,
    /// Content file names found by `discover`.
    plugins: Mutex<Vec<String>>,
    /// Applied content files and their warnings, in load order.
    content: Mutex<(Vec<ContentFile>, Vec<LoadWarning>)>,
    /// What the mods of a folder load after ([`folder_after`]), found by `discover`.
    after: Mutex<Vec<ModId>>,
    /// The folders without a `mod.toml` that were read: the install's content files are never taken from one.
    folders: Mutex<BTreeSet<PathBuf>>,
    /// Archives that failed to open (the mod loads without them).
    mount_warnings: Mutex<Vec<String>>,
    /// Those of them that could not be read this time ([`sf_mods::could_not_read`]).
    unread: Mutex<Vec<String>>,
    /// `[texture]` settings of synthesized mods, by id ([`Self::with_textures`]).
    textures: BTreeMap<ModId, TextureSection>,
    /// [`base_folders`], or why they are missing (the builtin mod then fails to mount).
    base: Result<[PathBuf; 2], String>,
}

impl MwAdapter {
    /// `builtin`: the builtin mod's layers over the base folders, lowest first.
    pub fn new(install: MorrowindInstall, builtin: Vec<Arc<dyn VfsSource>>) -> Self {
        Self {
            install,
            builtin,
            apply: true,
            plugins: Mutex::default(),
            content: Mutex::default(),
            after: Mutex::default(),
            folders: Mutex::default(),
            mount_warnings: Mutex::default(),
            unread: Mutex::default(),
            textures: BTreeMap::new(),
            base: base_folders().map_err(|e| e.to_string()),
        }
    }

    /// The base content folders as layers, framework first. Plain folders: the hot-reload watcher covers them.
    fn base_layers(&self) -> Result<Vec<Arc<dyn VfsSource>>, String> {
        let mut layers: Vec<Arc<dyn VfsSource>> = Vec::new();
        for (label, dir) in ["base:framework", "base:game"].into_iter().zip(self.base.as_ref().map_err(Clone::clone)?) {
            let layer = DirSource::scan(label, dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            for left_out in layer.unreadable() {
                self.warn_mount(format!("{label}: left out {left_out}"));
            }
            layers.push(Arc::new(layer));
        }
        Ok(layers)
    }

    /// The `[texture]` settings its synthesized mods get, by mod id (from the user's
    /// `textures.toml`, [`load_textures`]); ids of other mods are ignored (a folder mod sets its
    /// own in its `mod.toml`).
    #[must_use]
    pub fn with_textures(mut self, textures: BTreeMap<ModId, TextureSection>) -> Self {
        self.textures = textures;
        self
    }

    /// Mount only: content files are not parsed (VFS-only commands).
    #[must_use]
    pub fn without_records(mut self) -> Self {
        self.apply = false;
        self
    }

    pub fn install(&self) -> &MorrowindInstall {
        &self.install
    }

    /// The content files applied by the last load, in load order, and their warnings.
    pub fn take_content(&self) -> (Vec<ContentFile>, Vec<LoadWarning>) {
        std::mem::take(&mut *self.content.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Archives that failed to open during mounting.
    pub fn take_mount_warnings(&self) -> Vec<String> {
        std::mem::take(&mut *self.mount_warnings.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Archives that are there and could not be read during mounting; another load may find them.
    pub fn take_unread(&self) -> Vec<String> {
        std::mem::take(&mut *self.unread.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn warn_mount(&self, message: String) {
        self.mount_warnings.lock().unwrap_or_else(PoisonError::into_inner).push(message);
    }

    /// The ini archives a synthesized mod mounts: a content file's
    /// same-stem archive; for `morrowind-data`, those no content file claims.
    fn archives_of(&self, manifest: &ModManifest) -> Vec<String> {
        let stem = |name: &str| Path::new(name).file_stem().map(|s| s.to_string_lossy().to_ascii_lowercase());
        let archives = self.install.archives();
        if manifest.id.as_str() == DATA {
            let plugins = self.plugins.lock().unwrap_or_else(PoisonError::into_inner);
            let claimed: Vec<_> = plugins.iter().filter_map(|p| stem(p)).collect();
            archives.into_iter().filter(|a| stem(a).is_none_or(|s| !claimed.contains(&s))).collect()
        } else {
            archives.into_iter().filter(|a| stem(a).is_some() && stem(a) == stem(&manifest.name)).collect()
        }
    }

    fn open_archives(&self, manifest: &ModManifest) -> Vec<Arc<dyn VfsSource>> {
        let mut layers: Vec<Arc<dyn VfsSource>> = Vec::new();
        let data = folder_data(manifest);
        let names = data.as_deref().map_or_else(|| self.archives_of(manifest), folder::archives);
        for name in names {
            let path = data.as_ref().map(|d| d.join(&name)).or_else(|| self.install.data_file(&name));
            let Some(path) = path else { continue }; // reported by discover
            // The bake knows the install's archives by their names: one of a folder has its mod's before it.
            let label = if data.is_some() { format!("{}:{name}", manifest.id) } else { name.clone() };
            match BsaSource::open(&path).map(|bsa| bsa.labelled(label)) {
                Ok(bsa) => {
                    if bsa.skipped() > 0 {
                        self.warn_mount(format!("{name}: {} entries with unrepresentable names skipped", bsa.skipped()));
                    }
                    layers.push(Arc::new(bsa));
                }
                Err(e) => {
                    if sf_mods::could_not_read(&e) {
                        self.unread.lock().unwrap_or_else(PoisonError::into_inner).push(format!("{name}: {e}"));
                    }
                    self.warn_mount(format!("{name}: {e}"));
                }
            }
        }
        layers
    }

    /// The bytes of a content file. A folder's is its own, and the install's is never one a folder has under the same name.
    fn read_plugin(&self, cx: &RecordCx<'_>, file: &VfsPath) -> io::Result<Vec<u8>> {
        if cx.manifest.adapter.is_none() {
            return cx.files.read(file);
        }
        let folders = self.folders.lock().unwrap_or_else(PoisonError::into_inner);
        let vfs = cx.files.vfs;
        let fits = |s: &SourceIndex| {
            let real = vfs.source(*s).real_path(file);
            match &cx.manifest.root {
                Some(root) => real.is_some_and(|r| r.starts_with(root)),
                None => !real.is_some_and(|r| folders.iter().any(|f| r.starts_with(f))),
            }
        };
        let source = cx.files.find(file).filter(fits).or_else(|| vfs.providers(file).iter().rev().copied().find(fits));
        let source = source.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("{file} not found")))?;
        vfs.source(source).read(file)
    }

    /// One synthesized mod per content file in `Data Files` (headers only).
    fn discover_plugins(&self, issues: &mut Vec<ModIssue>) -> Vec<ModManifest> {
        let mut names: Vec<String> = fs::read_dir(&self.install.data_files)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
                    .filter_map(|e| e.file_name().into_string().ok())
                    .filter(|n| mw_records::is_content_file(n))
                    .collect()
            })
            .unwrap_or_default();
        names.sort_by_key(|n| n.to_ascii_lowercase());
        let issue = |message: String| ModIssue::new(None, IssueKind::Adapter { adapter: ADAPTER.into(), message });
        let mut manifests = Vec::with_capacity(names.len());
        let mut found = Vec::with_capacity(names.len());
        for name in names {
            let Ok(id) = mod_id_for(&name) else {
                issues.push(issue(format!("{name}: no valid mod id")));
                continue;
            };
            let masters = match read_masters(&self.install.data_files.join(&name)) {
                Ok((_, masters)) => masters,
                Err(e) => {
                    issues.push(issue(format!("{name}: unreadable header: {e}")));
                    continue;
                }
            };
            let mut manifest = ModManifest::synthesized(id, name.clone(), Version::new(0, 0, 0));
            manifest.description = format!("content file {name}");
            declare_order(&mut manifest, &masters, issues);
            manifest.content.records.push(name.clone());
            manifests.push(manifest);
            found.push(name);
        }
        *self.plugins.lock().unwrap_or_else(PoisonError::into_inner) = found;
        manifests
    }
}

impl MwAdapter {
    /// The mods of one `part` of the folder `shown`: one per content file, and one of what they share. `before`: those of the parts before it.
    fn part_mods(&self, part: &ModPart, shown: &str, before: &[ModManifest], issues: &mut Vec<ModIssue>) -> Vec<ModManifest> {
        let after = self.after.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let made = |id: ModId, name: &str, description: String| {
            let mut manifest = ModManifest::synthesized(id, name, Version::new(0, 0, 0));
            manifest.description = description;
            manifest.root = Some(part.root.clone());
            manifest.load_after.clone_from(&after);
            manifest.texture = self.textures.get(&manifest.id).cloned().unwrap_or_default();
            manifest
        };
        let mut mods = Vec::new();
        let whole = part.name.as_ref().map_or_else(|| shown.to_owned(), |name| format!("{shown}: {name}"));
        let shared = if part.plugins.len() == 1 { None } else { mod_id_for(&whole).ok().map(|id| made(id, &whole, format!("files of {whole}"))) };
        for name in &part.plugins {
            let Ok(mut id) = mod_id_for(name) else { continue };
            // The same file in two parts is a choice between them. The first keeps the id: it is the one other files name as their master.
            let rival = part.name.as_ref().filter(|_| before.iter().any(|m| m.id == id));
            let rivals: Vec<ModId> = rival.map(|_| before.iter().filter(|m| m.content.records.contains(name)).map(|m| m.id.clone()).collect()).unwrap_or_default();
            if let Some(Ok(own)) = rival.map(|part| mod_id_for(&format!("{name}-{part}"))) {
                id = own;
            }
            let mut manifest = made(id, name, format!("content file {name}"));
            match read_masters(&part.root.join(&part.data).join(name)) {
                Ok((_, masters)) => declare_order(&mut manifest, &masters, issues),
                Err(e) => {
                    let message = format!("{name}: unreadable header: {e}");
                    issues.push(ModIssue::new(Some(&manifest.id), IssueKind::Adapter { adapter: ADAPTER.into(), message }));
                }
            }
            if let Some(part) = &part.name {
                manifest.name = format!("{name} ({part})");
            }
            manifest.conflicts.extend(rivals.into_iter().map(|id| (id, VersionReq::STAR)));
            manifest.choice = folder::is_addon(name) && part.plugins.iter().any(|p| !folder::is_addon(p));
            manifest.content.records.push(name.clone());
            match &shared {
                Some(shared) => _ = manifest.dependencies.insert(shared.id.clone(), VersionReq::STAR),
                None => manifest.content.assets.push(part.data.clone()),
            }
            mods.push(manifest);
        }
        if let Some(mut shared) = shared {
            shared.content.assets.push(part.data.clone());
            mods.insert(0, shared);
        }
        mods
    }
}

/// Puts the masters and [`mw_records::KNOWN_ORDER`] of the content file `manifest` is named after into it.
fn declare_order(manifest: &mut ModManifest, masters: &[String], issues: &mut Vec<ModIssue>) {
    let name = manifest.name.clone();
    for master in masters {
        if let Ok(dep) = mod_id_for(master) {
            manifest.names.insert(dep.clone(), master.clone());
            manifest.dependencies.insert(dep, VersionReq::STAR);
        } else {
            let message = format!("{name}: master {master:?} has no valid mod id");
            issues.push(ModIssue::new(None, IssueKind::Adapter { adapter: ADAPTER.into(), message }));
        }
    }
    for (file, after) in mw_records::KNOWN_ORDER {
        if name.eq_ignore_ascii_case(file)
            && let Ok(after) = mod_id_for(after)
        {
            manifest.load_after.push(after);
        }
    }
}

/// What a mod of a folder loads after: the install's content files that need nothing beyond the install, and when that is all of them, its
/// loose files and the weather too. One that needs more may need this very mod: then the player's order alone counts, never a cycle.
fn folder_after(plugins: &[ModManifest]) -> Vec<ModId> {
    let mut whole: HashSet<&ModId> = HashSet::new();
    loop {
        let before = whole.len();
        whole.extend(plugins.iter().filter(|m| m.dependencies.keys().all(|d| whole.contains(d))).map(|m| &m.id).collect::<Vec<_>>());
        if whole.len() == before {
            break;
        }
    }
    let own = if whole.len() == plugins.len() { vec![data_id(), weather_id()] } else { Vec::new() };
    plugins.iter().map(|m| &m.id).filter(|id| whole.contains(id)).cloned().chain(own).collect()
}

/// The part of a folder's mod that is laid over `Data Files`; none: not such a mod, or one of several content files in it.
fn folder_data(manifest: &ModManifest) -> Option<PathBuf> {
    Some(manifest.root.as_ref()?.join(manifest.content.assets.first()?))
}

/// A content file's type and masters, reading only its header record.
fn read_masters(path: &Path) -> io::Result<(FileType, Vec<String>)> {
    let mut file = fs::File::open(path)?;
    let mut prefix = [0u8; 16];
    file.read_exact(&mut prefix)?;
    let len = mw_records::header_len(&prefix).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "not a TES3 file"))?;
    if len as u64 > file.metadata()?.len() {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "cut off inside its header"));
    }
    let mut bytes = prefix.to_vec();
    bytes.resize(len, 0);
    file.read_exact(&mut bytes[16..])?;
    mw_records::read_header(&bytes)
}

fn stat_bytes(path: &Path) -> (u64, u128) {
    fs::metadata(path).map_or((u64::MAX, 0), |meta| {
        let mtime = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
        (meta.len(), mtime.map_or(0, |d| d.as_nanos()))
    })
}

impl ContentAdapter for MwAdapter {
    fn name(&self) -> &str {
        ADAPTER
    }

    fn discover(&self, issues: &mut Vec<ModIssue>) -> Vec<ModManifest> {
        let mut builtin = ModManifest::synthesized(builtin_id(), "Bevyrrowind builtin", Version::parse(VERSION).expect("crate version"));
        builtin.description = "the base content and the mw script runtime; mounted lowest".into();
        builtin.content.records = RECORD_FOLDERS.map(str::to_owned).to_vec();
        let plugins = self.discover_plugins(issues);
        *self.after.lock().unwrap_or_else(PoisonError::into_inner) = folder_after(&plugins);
        let mut data = ModManifest::synthesized(data_id(), "Data Files (loose)", Version::new(0, 0, 0));
        data.description = "the install's loose Data Files, over its archives".into();
        data.load_after = plugins.iter().map(|m| m.id.clone()).collect();
        for name in self.install.archives() {
            if self.install.data_file(&name).is_none() {
                let message = format!("archive {name} (Morrowind.ini) not found in Data Files");
                issues.push(ModIssue::new(None, IssueKind::Adapter { adapter: ADAPTER.into(), message }));
            }
        }
        // The weather records derive from every plugin's REGN (and the ini), so
        // they come after the content and before user mods, which patch them.
        let mut weather = ModManifest::synthesized(weather_id(), "Morrowind.ini weather", Version::parse(VERSION).expect("crate version"));
        weather.description = "weather presets, region climates and precipitation from REGN and Morrowind.ini (mw_weather)".into();
        weather.load_after = plugins.iter().map(|m| m.id.clone()).chain(std::iter::once(data_id())).collect();
        weather.content.records = vec![WEATHER_RECORDS.into()];
        if self.apply {
            // The extra presets' patches (`mw_weather::EXTRA_PRESETS`, a base content file) need the generated records.
            weather.content.records.push(mw_weather::EXTRA_PRESET_RECORDS.into());
            weather.content.records.push(mw_weather::CLOUD_RECORDS.into());
            weather.content.records.push(mw_weather::MOVING_RECORDS.into());
            weather.content.records.push(mw_weather::LEVEL_CLIMATES.into());
            weather.content.records.push(mw_weather::SURFACE_LOOKS.into());
            weather.content.records.push(mw_weather::WORLD_CLIMATES.into());
        }
        let mut mods: Vec<ModManifest> = std::iter::once(builtin).chain(plugins).chain([data, weather]).collect();
        for manifest in &mut mods {
            if let Some(texture) = self.textures.get(&manifest.id) {
                manifest.texture = texture.clone();
            }
        }
        mods
    }

    fn folder_mods(&self, folder: &Path, issues: &mut Vec<ModIssue>) -> Vec<ModManifest> {
        let parts = folder::parts(folder);
        let unused = |of: Option<&ModId>, dir: &Path, skip: &[&Path]| -> Vec<ModIssue> {
            let kind = |(what, files, asks): (&str, usize, bool)| IssueKind::NotUsed { what: what.into(), files, asks };
            folder::unused(dir, skip).into_iter().map(|u| ModIssue::new(of, kind(u))).collect()
        };
        if parts.is_empty() {
            issues.extend(unused(None, folder, &[]));
            return Vec::new();
        }
        let shown = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let roots: Vec<&Path> = parts.iter().filter(|p| p.name.is_some()).map(|p| p.root.as_path()).collect();
        let mut mods: Vec<ModManifest> = Vec::new();
        for (i, part) in parts.iter().enumerate() {
            let mut own = self.part_mods(part, &shown, &mods, issues);
            let before = |m: &ModManifest| own.iter().any(|o| m.dependencies.contains_key(&o.id));
            // By number, unless a part before it needs this one.
            let after: Vec<ModId> = if mods.iter().any(before) { Vec::new() } else { mods.iter().map(|m| m.id.clone()).collect() };
            for m in &mut own {
                m.choice |= i > 0;
                m.load_after.extend(after.iter().filter(|id| !m.conflicts.contains_key(id)).cloned());
            }
            if let Some(first) = own.first().filter(|_| part.name.is_some()) {
                issues.extend(unused(Some(&first.id), &part.root, &roots));
            }
            mods.append(&mut own);
        }
        // Beside the parts, or all of a mod without any: on the first.
        issues.extend(unused(mods.first().map(|m| &m.id), folder, &roots));
        self.folders.lock().unwrap_or_else(PoisonError::into_inner).insert(folder.to_path_buf());
        mods
    }

    fn mount(&self, manifest: &ModManifest) -> Result<Vec<Arc<dyn VfsSource>>, String> {
        if manifest.root.is_some() {
            return Ok(if folder_data(manifest).is_some() { self.open_archives(manifest) } else { Vec::new() });
        }
        match manifest.id.as_str() {
            BUILTIN => Ok(self.base_layers()?.into_iter().chain(self.builtin.iter().cloned()).collect()),
            // The generated record file: a marker the pipeline hands back to `apply_records`.
            WEATHER => Ok(vec![Arc::new(MemSource::new("weather").with(WEATHER_RECORDS, ""))]),
            DATA => {
                let mut layers = self.open_archives(manifest);
                let loose = DirSource::scan("Data Files", &self.install.data_files)
                    .map_err(|e| format!("{}: {e}", self.install.data_files.display()))?;
                if loose.skipped() > 0 {
                    self.warn_mount(format!("Data Files: {} files with unrepresentable names skipped", loose.skipped()));
                }
                for left_out in loose.unreadable() {
                    self.warn_mount(format!("Data Files: left out {left_out}"));
                }
                layers.push(Arc::new(loose));
                Ok(layers)
            }
            _ => Ok(self.open_archives(manifest)),
        }
    }

    fn record_extensions(&self) -> &[&str] {
        &["esm", "esp", "omwaddon", "mwweather"]
    }

    fn register_kinds(&self, db: &mut RecordDb) {
        mw_records::register_kinds(db).expect("TES3 kinds register once");
        mw_weather::register_kinds(db).expect("weather kinds register once");
        // The builtin mod's graphics presets and any mod's tunable values (`NativeRecords` applies them).
        register_tunable_kinds(db).expect("tunables kinds register once");
        // The builtin mod's Tamrielic calendar (`sf.calendar` `main`).
        sf_calendar::register_kinds(db).expect("calendar kind registers once");
        // NPC perception profile presets and states (`sf_ai`; any mod may add them).
        sf_ai::register_perception_kinds(db).expect("perception kinds register once");
        // NPC day patterns (`sf.ai.schedule`) and who gets them (`mw.ai.schedule_rule`; any mod may add them).
        mw_ai::schedules::register_schedule_kinds(db).expect("schedule kinds register once");
        // What world changes concern NPCs (`sf.ai.concern_kind`, `sf.ai.concern_feed`; any mod may patch them).
        sf_ai::register_concern_kinds(db).expect("concern kinds register once");
        sf_ai::register_move_kinds(db).expect("move kind registers once");
        // The drives NPCs arbitrate when they notice a concern (`sf.ai.drive`, `sf.ai.consideration`; AI21b).
        sf_ai::register_drive_kinds(db).expect("drive kinds register once");
        // The bodies that walk, a navmesh each (`sf.nav.agent`; any mod may add them, nav.md "Data model").
        sf_nav::agents::register_kinds(db).expect("walking agent kind registers once");
        // Interactions as data (`sf.interact.def` / `.bind` / `.verb`; any mod may add them, IN48).
        sf_interaction::data::register_kinds(db).expect("interaction kinds register once");
        // Minigames as data (`sf.challenge.kind` / `.slot`; any mod may add or patch them, crime-locks.md "The pick seam").
        sf_crime::challenge::register_kinds(db).expect("challenge kinds register once");
        // Who buys stolen goods (`sf.crime.fence`; any mod may add or patch rows, crime.md "Fences and stolen goods in services").
        sf_crime::stolen::register_kinds(db).expect("fence kind registers once");
        // Travel networks (`sf.travel.network`) and Morrowind's kinds of transport (`mw.travel.kind`; any mod may add them, TV5).
        sf_travel::register_kinds(db).expect("travel network kind registers once");
        sf_travel::register_gate_kinds(db).expect("travel gate kind registers once");
        mw_rpg::travel::register_kinds(db).expect("travel kinds register once");
        // How bright light sources read on screen (`sf.render.emitter_class`; any mod may add classes, emitters.md).
        sf_emitters::register_kinds(db).expect("emitter class kind registers once");
        // The character screen's camera shots (`inv.framing`; any mod may add them, inventory.md "Data").
        sf_ui_inventory::register_kinds(db).expect("inventory kinds register once");
        // How each terrain layer hides its repeat (`sf.terrain.layer_shading`; any mod may patch them, terrain.md).
        sf_terrain::shading::register_kinds(db).expect("terrain shading kind registers once");
        // Riverbeds cut into the ground, dykes (`sf.terrain.ground_shape`; any mod may add or patch them, terrain.md).
        sf_terrain::ground_shapes::register_kinds(db).expect("ground shape kind registers once");
        // Springs, brooks and rivers that run through the world (`sf.water.network`, water-adapter.md).
        sf_water::network::world::register_kinds(db).expect("water network kind registers once");
        // Placements of the content files left out or moved (`mw.world.placement`).
        mw_world::changes::register_kinds(db).expect("placement change kind registers once");
        // Where a new game begins (`mw.start_place`; any mod may move it or add one).
        mw_world::start::register_kinds(db).expect("start place kind registers once");
        // What an item is made of, by its class or its id (`mw.item.surface`; any mod may add or patch them, audio.md "Impacts").
        mw_world::item_surfaces::register_kinds(db).expect("item surface kind registers once");
        // Prints in snow and ash: the shapes (`sf.surface.print`) and who leaves which (`mw.foot.print`; any mod may add or patch them, foot-shapes.md).
        mw_weather::sf_surface::print::register_kinds(db).expect("print shape kind registers once");
        mw_world::foot_prints::register_kinds(db).expect("print rule kind registers once");
        // What a model is made of, by a word in its textures' names (`sf.surface.texture`; any mod may add or patch them, audio.md "Impacts").
        sf_controller::register_surface_kinds(db).expect("texture surface kind registers once");
        // What breaks, as what (`mw.break.class` / `.object` / `.whole`; any mod may add or patch them, interaction-adapter.md "Breakables").
        mw_interaction::break_class::register_kinds(db).expect("breakable kinds register once");
        sf_world::terrain_blend::register_kinds(db).expect("terrain blend kind registers once");
        // The world map: layers, places, kinds, `sf.map.style` and `mw.map.place_rule` (any mod may add them).
        register_map_kinds(db).expect("map kinds register once");
        // The order of the option screen's pages (`ui.option_page`; any mod may add or patch them, menus.md section 7).
        sf_ui::records::register_option_page_kind(db).expect("option page kind registers once");
        // Character creation's steps and quick start (`sf.chargen.flow`; character-creation.md).
        sf_rpg::chargen::register_kinds(db).expect("chargen kind registers once");
        // Who may come at night (`records/visitors.ron`), and the lists they are drawn from.
        sf_rpg::loot::register_kinds(db).expect("loot list kind registers once");
        sf_rpg::visitors::register_kinds(db).expect("visitor kind registers once");
        // What a quest asks for, by stage (`sf.quest.steps`; any mod may add or patch them, quests.md "Steps").
        sf_rpg::tracked::register_kinds(db).expect("quest steps kind registers once");
        sf_stats::page::register_kinds(db).expect("sheet section kind registers once");
        // The magic window's groups (`sf.effects.book_section`; any mod may add or patch them, ui-adapter.md U-P6).
        sf_effects::page::register_kinds(db).expect("book section kind registers once");
        // Effects, words and spells made of them (`sf.effects.*`; any mod may add or patch them, magic.md).
        sf_effects::register_kinds(db).expect("magic kinds register once");
        mw_rpg::register_soul_kinds(db).expect("soul gem kind registers once");
        // How projectiles fly (`sf.combat.projectile`; any mod may add one for a magic effect, combat-delivery.md C8a).
        register_projectile_kind(db).expect("projectile kind registers once");
        // How potions made in play look and sound (`mw.brewing`; any mod may patch it, crafting-adapter.md "Alchemy").
        mw_crafting::brewing::register_kind(db).expect("brewing kind registers once");
        // What a landed hit feels and looks like (`sf.combat.hit_feel`; any mod may add or patch rows, combat-hit-feel.md).
        register_hit_feel_kind(db).expect("hit feel kind registers once");
        // What may lie behind the main menu (`ui.backdrop`; any mod may add or patch them, menus.md section 2).
        sf_ui::backdrop::register_backdrop_kind(db).expect("menu background kind registers once");
        // The HUD's parts and arrangements (`ui.hud_part`, `ui.hud_layout`; any mod may add or patch them, ui.md "HUD layout").
        sf_ui::register_hud_kinds(db).expect("HUD kinds register once");
        // How a conversation stands on the screen (`ui.talk_layout`; any mod may add or patch them, talk-layout.md).
        sf_ui::talk_layout::register_talk_layout_kind(db).expect("talk layout kind registers once");
        // The letters of the keyboard on the screen (`ui.type_keys`; any mod may add or patch them, pad-typing.md).
        sf_ui::typing::register_type_keys_kind(db).expect("type keys kind registers once");
        // Themes and layout presets of the UI (`ui.theme`, `ui.preset`; any mod may add or patch them, ui.md "Themes from mods").
        sf_ui::register_look_kinds(db).expect("theme and preset kinds register once");
        sf_ui::setup::register_setup_kind(db).expect("setup step kind registers once");
        // The screens: their layer, and whether the world waits (`ui.screen`; any mod may add or patch them, ui.md).
        sf_ui::register_screen_kind(db).expect("screen kind registers once");
        // Particle effects (`sf.fx.effect`, a file each in `records/fx/`; any mod may add or patch them, particles.md).
        sf_fx::register_kinds(db).expect("effect kind registers once");
        // Kinds of cloth (`sf.cloth.kind`, a file each in `records/cloth/`; any mod may add or patch them, cloth.md).
        sf_cloth::register_kinds(db).expect("cloth kind registers once");
        // The human's sliders and ready people, how old heads and bodies are read, and the peoples' build and skin (`sf.human.*`; any mod may
        // add or patch them, human-measures.md, human-faces.md, human-races.md).
        sf_human::measures::register_kinds(db).expect("human kinds register once");
        sf_human::faces::register_face_kinds(db).expect("face kind registers once");
        sf_human::races::register_race_kinds(db).expect("race kinds register once");
        // Hot air that bends the picture (`sf.heat.source`; any mod may add or patch them, heat-haze.md).
        sf_heat::register_kinds(db).expect("hot air kind registers once");
        // Which placed fires have it (`mw.light.heat`; any mod may add or patch them, heat-haze.md).
        mw_world::light_heat::register_kinds(db).expect("light heat kind registers once");
        // Which music when, how a surface sounds when it is hit, and a projectile as it flies (`sf.audio.music`, `sf.audio.impact`,
        // `sf.audio.flight`; any mod may add or patch them, audio.md "Moods", "Impacts", "Flights").
        sf_audio::register_kinds(db).expect("audio kinds register once");
    }

    fn apply_records(&self, cx: &mut RecordCx<'_>, file: &VfsPath) -> Result<(), RecordFileError> {
        if !self.apply {
            return Ok(());
        }
        if file.extension() == Some("mwweather") {
            // Built from the records so far (every plugin's REGN) and the ini.
            let weather = mw_weather::MwWeather::build(cx.db, self.install.ini.as_ref());
            return weather.define_in(cx.db, cx.source).map_err(|e| RecordFileError::new(e.to_string()));
        }
        let name = file.file_name().to_owned();
        let start = Instant::now();
        let bytes = self.read_plugin(cx, file).map_err(|e| RecordFileError::read(&e))?;
        let read_time = start.elapsed();
        let start = Instant::now();
        let (plugin, damage) = mw_records::read_plugin(&bytes);
        let parse_time = start.elapsed();
        for damage in damage {
            // Content is lost: an error, which the start prints with the mod's name.
            cx.error(file, RecordFileError::new(damage));
        }
        let header = plugin.header().ok_or_else(|| RecordFileError::new("no TES3 header"))?;
        let (file_type, masters): (FileType, Vec<String>) =
            (header.file_type, header.masters.iter().map(|(m, _)| m.clone()).collect());
        let master_sources: Vec<Option<SourceId>> =
            masters.iter().map(|m| mod_id_for(m).ok().and_then(|id| cx.source_of(&id))).collect();
        let objects = plugin.objects.len();
        // Slot keys and placement ids name the file by its record source (the mod id).
        let source_name = cx.db.source(cx.source).name.clone();
        let mut warnings = Vec::new();
        let regions: HashSet<_> = plugin.objects.iter().filter_map(|o| if let TES3Object::Region(r) = o { Some(mw_weather::climate_id(&r.id)) } else { None }).collect();
        let start = Instant::now();
        mw_records::apply_plugin(cx.db, cx.source, &source_name, plugin, &master_sources, &mut warnings)
            .map_err(|e| RecordFileError::new(e.to_string()))?;
        let apply_time = start.elapsed();
        // The weather was made before this one: the climates of its regions are made now, in its own place in the order.
        if !regions.is_empty() && cx.manifest.adapter.is_some() && cx.source_of(&weather_id()).is_some() {
            let climates = mw_weather::MwWeather::build(cx.db, self.install.ini.as_ref()).climates;
            for (id, climate) in climates.into_iter().filter(|(id, _)| regions.contains(id)) {
                cx.db.define(cx.source, id, climate).map_err(|e| RecordFileError::new(e.to_string()))?;
            }
        }

        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for warning in &warnings {
            let text = format!("{warning:?}");
            *counts.entry(text.split([' ', '{', '(']).next().unwrap_or_default().to_owned()).or_default() += 1;
        }
        for (variant, count) in counts {
            cx.warn(file, format!("{count} x {variant}"));
        }
        let content = ContentFile { name, source: cx.source, file_type, masters, objects, read_time, parse_time, apply_time };
        let mut state = self.content.lock().unwrap_or_else(PoisonError::into_inner);
        state.0.push(content);
        state.1.append(&mut warnings);
        Ok(())
    }

    fn stamp(&self, manifest: &ModManifest) -> Vec<u8> {
        let mut out = format!("{ADAPTER} {VERSION}\n").into_bytes();
        if manifest.id.as_str() == BUILTIN {
            // Generated layers: their bytes (small: the Luau runtime, the UI theme). The base folders are stat-ed.
            for layer in &self.builtin {
                let mut paths = Vec::new();
                layer.visit_files(&mut |p| paths.push(p));
                paths.sort_unstable();
                for path in paths {
                    out.extend_from_slice(path.as_str().as_bytes());
                    out.extend(layer.read(&path).unwrap_or_default());
                }
            }
            return out;
        }
        if manifest.id.as_str() == WEATHER {
            // Its records also read Morrowind.ini (the REGN side is in the plugins' stamps).
            let (size, mtime) = stat_bytes(&self.install.root.join("Morrowind.ini"));
            out.extend(format!("Morrowind.ini {size} {mtime}\n").into_bytes());
            return out;
        }
        if manifest.root.is_some() {
            // Its content files are among its loose files, which are stat-ed.
            if let Some(dir) = folder_data(manifest) {
                for name in folder::archives(&dir) {
                    let (size, mtime) = stat_bytes(&dir.join(&name));
                    out.extend(format!("{name} {size} {mtime}\n").into_bytes());
                }
            }
            return out;
        }
        for name in self.archives_of(manifest) {
            let (size, mtime) = self.install.data_file(&name).map_or((u64::MAX, 0), |p| stat_bytes(&p));
            out.extend(format!("{name} {size} {mtime}\n").into_bytes());
        }
        out
    }

    fn modern_alternates(&self) -> &[(&str, &[&str])] {
        MODERN_ALTERNATES
    }
}

/// The host side of the pipeline: the adapters, the scanned repository and
/// the selected profile (mods.md "Pipeline (startup)" steps 1-4).
pub struct Mods {
    pub adapter: MwAdapter,
    pub native: NativeRecords,
    pub repo: ModRepository,
    pub profile: Profile,
    /// Whether the profile came from its file (else it's the generated default).
    pub profile_from_file: bool,
    pub user: UserDirs,
}

impl Mods {
    /// Scans `user`'s mods folder and the install, and selects `profile`. The user's
    /// `textures.toml` sets the synthesized mods' `[texture]` (an unreadable one is a mount
    /// warning, and they keep the default).
    pub fn open(adapter: MwAdapter, user: UserDirs, profile: &str) -> Result<Self, ProfileError> {
        let (profile, profile_from_file) = load_profile_named(&user, profile, adapter.install())?;
        let adapter = match load_textures(&user.textures()) {
            Ok(textures) if textures.is_empty() => adapter,
            Ok(textures) => adapter.with_textures(textures),
            Err(message) => {
                adapter.warn_mount(message);
                adapter
            }
        };
        let native = NativeRecords;
        let repo = ModRepository::scan(&[user.mods()], &[&adapter, &native]);
        Ok(Self { adapter, native, repo, profile, profile_from_file, user })
    }

    pub fn adapters(&self) -> [&dyn ContentAdapter; 2] {
        [&self.adapter, &self.native]
    }

    /// Steps 2-4 for the selected profile; `api` is the script API version
    /// (`sf_script::API_VERSION`).
    pub fn load(&self, api: &Version) -> LoadedProfile {
        load_profile(&self.repo, &self.profile, &self.adapters(), api)
    }

    /// The profile fingerprint of a load (bake manifests store it).
    pub fn fingerprint(&self, loaded: &LoadedProfile) -> [u8; 32] {
        loaded.fingerprint(&self.adapters())
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_folder;
