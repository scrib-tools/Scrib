//! The mod pipeline's library half (`superfargoth/docs/specs/mods.md`): every
//! command loads content through a profile (`--profile`, default `default`)
//! over `<user data>/mods` (`--user-data`). The `bevyrrowind mods ...` CLI
//! (inspect and edit profiles) stays in the binary (`apps/bevyrrowind/src/mods.rs`).

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Instant;

use mw_install::MorrowindInstall;
use mw_mods::{Mods, MwAdapter, UserDirs};
use mw_records::LoadedContent;
use sf_mods::{LoadedProfile, ModId, PersonalMod, Severity, TunablesFolder};
use sf_records::RecordDb;
use sf_tunables::Tunables;
use sf_vfs::{MemSource, Vfs, VfsSource};

use crate::Result;

/// The profile and user data folder every command loads with (set once from
/// the global CLI flags in `run`).
#[derive(Clone, Debug)]
pub struct Selection {
    pub user_data: Option<PathBuf>,
    pub profile: String,
}

static SELECTION: OnceLock<Selection> = OnceLock::new();

/// The profiles folder and the loaded profile, for the keymap (`controls.rs`), set by [`load`].
static BINDINGS_PROFILE: OnceLock<(PathBuf, sf_mods::Profile)> = OnceLock::new();

/// The profiles folder and the profile the last [`load`] resolved (`None` before one): the
/// player's bindings load from it and save back into its file.
pub fn bindings_profile() -> Option<(PathBuf, sf_mods::Profile)> {
    BINDINGS_PROFILE.get().cloned()
}

/// The user data folder (`--user-data`, `BEVYRROWIND_USER_DATA`, else the platform's local data
/// folder): `profiles/` and `saves/` (`saves.rs`) live in it.
pub fn user_data() -> Option<PathBuf> {
    UserDirs::detect(selection().user_data.as_deref()).map(|u| u.root)
}

/// The loaded profile's script contexts (`LoadedProfile::script_contexts`), set by [`load`].
static SCRIPT_PLANS: OnceLock<Vec<sf_mods::ScriptPlan>> = OnceLock::new();

/// Script contexts of the profile the last [`load`] resolved (empty before one).
pub fn script_plans() -> Vec<sf_mods::ScriptPlan> {
    SCRIPT_PLANS.get().cloned().unwrap_or_default()
}

/// The style sheets the loaded profile's mods put over every theme (`[ui] styles`, `(mod, path)` in load order), set by [`load`].
static UI_SHEETS: OnceLock<Vec<(String, String)>> = OnceLock::new();

/// The mods' own style sheets of the profile the last [`load`] resolved (empty before one).
pub fn ui_sheets() -> Vec<(String, String)> {
    UI_SHEETS.get().cloned().unwrap_or_default()
}

/// The content pack every profile loads (`sf/meta` `content_id`): the Morrowind adapter's name.
pub const CONTENT_ID: &str = mw_mods::ADAPTER;

/// One mod of a resolved load order: id, version and the blake3 of its manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModIdentity {
    pub id: String,
    pub version: String,
    pub manifest_hash: [u8; 32],
}

/// The identity of the content the last [`load_content`] resolved: what a save records in
/// `sf/meta` (save.md "What is saved"; mods.md "Profile fingerprint").
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileIdentity {
    pub profile: String,
    /// Loaded mods in load order, without the person's own tunables ([`MyTunables`]).
    pub load_order: Vec<ModIdentity>,
    /// The profile fingerprint (`LoadedProfile::fingerprint`).
    pub fingerprint: [u8; 32],
}

impl ProfileIdentity {
    /// The identity of a resolved profile and its fingerprint.
    pub fn of(loaded: &LoadedProfile, fingerprint: [u8; 32]) -> Self {
        let load_order = loaded
            .shared_mods()
            .map(|m| ModIdentity {
                id: m.manifest.id.as_str().to_owned(),
                version: m.manifest.version.to_string(),
                // The manifest as the fingerprint hashes it (`sf_mods` `LoadedProfile::fingerprint`).
                manifest_hash: sf_bake::Digest::of(format!("{:?}", m.manifest).as_bytes()).0,
            })
            .collect();
        Self { profile: loaded.profile.name.clone(), load_order, fingerprint }
    }
}

/// The last resolved identity (replaced by every [`load_content`]).
static IDENTITY: Mutex<Option<ProfileIdentity>> = Mutex::new(None);

/// The identity of the content the last [`load_content`] resolved (`None` before one).
pub fn profile_identity() -> Option<ProfileIdentity> {
    IDENTITY.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

pub fn select(selection: Selection) {
    let _ = SELECTION.set(selection);
}

pub(crate) fn selection() -> Selection {
    SELECTION.get().cloned().unwrap_or_else(|| Selection { user_data: None, profile: mw_mods::DEFAULT_PROFILE.into() })
}

/// The mod with the person's own tunables, a folder in the user's mods folder (spec tunables.md "The
/// generated folder").
pub const MY_TUNABLES: &str = "my-tunables";

/// First parts of tunable names that are no system by themselves: `mw.ai.*` is the system `mw.ai`.
pub const TUNABLE_NAMESPACES: &[&str] = &["mw"];

/// How a run a person plays, or a bake for it, uses [`MY_TUNABLES`]. Without it ([`use_my_tunables`]) the mod stays out,
/// even if the profile lists it.
#[derive(Clone, Copy, Debug)]
pub struct MyTunables {
    /// [`TUNABLE_NAMESPACES`].
    pub namespaces: &'static [&'static str],
    /// Every tunable at the value a start with these records gives it.
    pub in_effect: fn(&RecordDb) -> std::result::Result<Tunables, String>,
    /// The tunables that go into baked data: a line for one of them is not applied, by a bake neither.
    pub baked: fn() -> BTreeSet<String>,
    /// Write the folder and bring it up to date; else it only loads, if it is there.
    pub write: bool,
}

static MY_TUNABLES_RUN: OnceLock<MyTunables> = OnceLock::new();

/// Loads [`MY_TUNABLES`] last in this run; the app calls it once, for interactive commands and `bake`.
pub fn use_my_tunables(run: MyTunables) {
    let _ = MY_TUNABLES_RUN.set(run);
}

/// The folder of [`MY_TUNABLES`] (`None` without a user data folder).
pub fn my_tunables_folder() -> Option<TunablesFolder> {
    Some(folder_in(&UserDirs::detect(selection().user_data.as_deref())?, TUNABLE_NAMESPACES))
}

fn folder_in(user: &UserDirs, namespaces: &'static [&'static str]) -> TunablesFolder {
    let id = ModId::new(MY_TUNABLES).expect("a valid id");
    TunablesFolder { root: user.mods().join(MY_TUNABLES), id, namespaces }
}

/// Brings the folder up to date with what was loaded, after the load: its commented values are what the
/// other mods set. Files it could not read or write are one warning.
fn refresh_my_tunables(run: &MyTunables, folder: &TunablesFolder, records: &RecordDb) {
    // Not there: [`open_as`] said why.
    if !run.write || !folder.files().is_dir() {
        return;
    }
    let store = match (run.in_effect)(records) {
        Ok(store) => store,
        Err(e) => return eprintln!("warning: {MY_TUNABLES}: not brought up to date: {e}"),
    };
    let done = folder.refresh(&store);
    if let Some((path, e)) = done.failed.first() {
        eprintln!("warning: {MY_TUNABLES}: {} file(s) left as they are, the first {}: {e}", done.failed.len(), path.display());
    }
    println!("your tunables: {} ({} file(s) written)", folder.files().display(), done.written.len());
}

/// The builtin mod's generated layers, over the base content folders: the `mw` Luau
/// runtime (scripting-adapter.md "The `mw` runtime library"), and the Morrowind UI theme
/// (`ui_theme.rs`, palette from the install's Morrowind.ini).
fn builtin_layers(install: &MorrowindInstall) -> Vec<Arc<dyn VfsSource>> {
    let table = mw_script::functions::FunctionTable::vanilla();
    let runtime = MemSource::new("builtin:mw_script")
        .with(mw_mods::RUNTIME_PATH, mw_script::emit::RUNTIME)
        .with(mw_mods::RUNTIME_FUNCTIONS_PATH, mw_script::emit::runtime_functions(table));
    vec![Arc::new(runtime), Arc::new(crate::ui_theme::source(install.ini.as_ref()))]
}

/// Scans mods and the install and selects the profile. `records: false`
/// mounts only (content files aren't parsed).
pub fn open(install: &MorrowindInstall, records: bool) -> Result<Mods> {
    open_as(install, records, &selection(), MY_TUNABLES_RUN.get())
}

/// [`open`] with another selection than this process has, and with `mine` only if the player's own tunables are to load.
pub(crate) fn open_as(install: &MorrowindInstall, records: bool, selection: &Selection, mine: Option<&MyTunables>) -> Result<Mods> {
    let user = UserDirs::detect(selection.user_data.as_deref()).ok_or("no user data folder; pass --user-data")?;
    // Without the base content there is no game: stop here, before a window opens.
    mw_mods::base_folders()?;
    let mut adapter = MwAdapter::new(install.clone(), builtin_layers(install));
    if !records {
        adapter = adapter.without_records();
    }
    let folder = folder_in(&user, mine.map_or(&[], |m| m.namespaces));
    if mine.is_some_and(|m| m.write)
        && let Err(e) = folder.create()
    {
        eprintln!("warning: {MY_TUNABLES}: no folder to edit tunables in, {}: {e}", folder.root.display());
    }
    let mut mods = Mods::open(adapter, user, &selection.profile)?;
    // The run decides, not the player's list.
    mods.profile.enabled.retain(|m| *m != folder.id);
    if let Some(mine) = mine
        && folder.root.join(sf_mods::MANIFEST_FILE).is_file()
    {
        mods.profile.personal = Some(PersonalMod { id: folder.id, baked: (mine.baked)() });
    }
    Ok(mods)
}

/// Loads the profile: prints errors (always) and the issue count, plus
/// mount warnings.
pub fn load(mods: &Mods) -> LoadedProfile {
    let loaded = mods.load(&sf_script::API_VERSION);
    // Script contexts of this profile, for the streamed view's runtime (`scripts.rs`, M5 L2).
    let _ = SCRIPT_PLANS.set(loaded.script_contexts());
    let _ = UI_SHEETS.set(sf_ui_css::mods_from_profile(&loaded));
    if let Some(user) = UserDirs::detect(selection().user_data.as_deref()) {
        let _ = BINDINGS_PROFILE.set((user.profiles(), loaded.profile.clone()));
    }
    for warning in mods.adapter.take_mount_warnings() {
        eprintln!("warning: {warning}");
    }
    let errors: Vec<_> = loaded.report.issues.iter().filter(|i| i.severity() == Severity::Error).collect();
    for issue in &errors {
        eprintln!("error: {}{}", issue.mod_id.as_ref().map(|m| format!("{m}: ")).unwrap_or_default(), issue.kind);
    }
    for line in skipped_lines(&loaded.report) {
        eprintln!("warning: line skipped, {line}");
    }
    let warnings = loaded.report.issues.iter().filter(|i| i.severity() == Severity::Warning).count();
    if !errors.is_empty() || warnings > 0 {
        eprintln!("mods: {} errors, {warnings} warnings (`bevyrrowind mods report`)", errors.len());
    }
    loaded
}

/// The lines of tunables files that could not be read, each with its mod, file and line.
pub(crate) fn skipped_lines(report: &sf_mods::ModReport) -> Vec<String> {
    let skipped = report.issues.iter().filter(|i| matches!(i.kind, sf_mods::IssueKind::SkippedLine { .. }));
    skipped.map(|i| format!("{}: {}", i.mod_id.as_ref().map(ToString::to_string).unwrap_or_default(), i.kind)).collect()
}

/// The VFS of the selected profile (no records).
pub fn mount(install: &MorrowindInstall, verbose: bool) -> Result<Vfs> {
    let start = Instant::now();
    let mods = open(install, false)?;
    let loaded = load(&mods);
    let vfs = Arc::try_unwrap(loaded.vfs).map_err(|_| "VFS still shared")?;
    if verbose {
        print_vfs(&vfs, start.elapsed());
    }
    Ok(vfs)
}

fn print_vfs(vfs: &Vfs, elapsed: std::time::Duration) {
    println!("VFS: {} files in {elapsed:.0?}", vfs.len());
    for s in vfs.stats() {
        println!("  {:<20} {:>7} files, {:>7} winning", s.label, s.files, s.winning);
    }
}

/// What [`load_content`] resolved.
pub struct ProfileContent {
    pub vfs: Vfs,
    pub content: LoadedContent,
    pub fingerprint: [u8; 32],
    /// The VFS sources' texture profiles (each mod's `[texture]`, textures-adapter.md §8).
    pub textures: mw_bake::texture_profiles::TextureSources,
    /// Content files and archives that are there and could not be read this time. The fingerprint does not show them.
    pub unread: Vec<String>,
}

/// VFS and records of the selected profile, and what a bake needs to know of them.
pub fn load_content(install: &MorrowindInstall, verbose: bool) -> Result<ProfileContent> {
    let start = Instant::now();
    let mods = open(install, true)?;
    let mut loaded = load(&mods);
    if let Some(mine) = MY_TUNABLES_RUN.get() {
        refresh_my_tunables(mine, &folder_in(&mods.user, mine.namespaces), &loaded.records);
    }
    let unread = loaded.report.unread().map(ToString::to_string).chain(mods.adapter.take_unread()).collect();
    let fingerprint_start = Instant::now();
    let fingerprint = mods.fingerprint(&loaded);
    let fingerprint_time = fingerprint_start.elapsed();
    *IDENTITY.lock().unwrap_or_else(PoisonError::into_inner) = Some(ProfileIdentity::of(&loaded, fingerprint));
    let (files, warnings) = mods.adapter.take_content();
    if verbose {
        println!(
            "profile {} ({}): {} mods; scan {:.0?}, resolve {:.0?}, mount {:.0?}, records {:.0?}, fingerprint {fingerprint_time:.0?}; total {:.0?}",
            mods.profile.name,
            if mods.profile_from_file { "file" } else { "generated default" },
            loaded.mods.len(),
            mods.repo.scan_time,
            loaded.timings.resolve,
            loaded.timings.mount,
            loaded.timings.records,
            start.elapsed(),
        );
        print_vfs(&loaded.vfs, mods.repo.scan_time + loaded.timings.mount);
        println!("\ncontent: {} files in {:.0?}", files.len(), loaded.timings.records);
        for f in &files {
            println!(
                "  {:<24} {:?} {:>7} objects  read {:>6.0?}  parse {:>6.0?}  apply {:>6.0?}  masters: {}",
                f.name,
                f.file_type,
                f.objects,
                f.read_time,
                f.parse_time,
                f.apply_time,
                if f.masters.is_empty() { "-".to_owned() } else { f.masters.join(", ") }
            );
        }
    }
    let textures = mw_bake::texture_profiles::TextureSources::from_mods(&loaded.mods);
    let vfs = std::mem::replace(&mut loaded.vfs, Arc::new(Vfs::builder().build()));
    let vfs = Arc::try_unwrap(vfs).map_err(|_| "VFS still shared")?;
    let db = std::mem::replace(&mut loaded.records, RecordDb::new());
    // Dev builds keep the profile (records and VFS moved out) for record hot reload (M5 A4).
    #[cfg(feature = "dev")]
    crate::hot_reload::keep_profile(mods, loaded);
    Ok(ProfileContent { vfs, content: LoadedContent { db, files, warnings }, fingerprint, textures, unread })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use sf_mods::MANIFEST_FILE;
    use sf_records::RecordId;
    use sf_tunables::presets::{RecordValue, TunableRecord};
    use sf_tunables::{Lifetime, SetBy, Spec};

    use super::*;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// A registry of made-up tunables with what `db` sets.
    fn in_effect(db: &RecordDb) -> std::result::Result<Tunables, String> {
        let mut store = Tunables::default();
        for spec in [Spec::float("kite.pull_n", 3.0), Spec::int("kite.knots", 1), Spec::bool("host.kite.tail", true), Spec::float("kite.sail_m", 1.5).lifetime(Lifetime::Bake)] {
            let id = store.register(spec).map_err(|e| e.to_string())?;
            let name = store.var(id).name().to_owned();
            if let Some(record) = db.get::<TunableRecord>(&RecordId::new(&name)) {
                store.set_text_by(id, &record.value.text(), SetBy::Mod)?;
            }
        }
        Ok(store)
    }

    const PLAYED: MyTunables = MyTunables { namespaces: &["host"], in_effect, baked: || ["kite.sail_m".to_owned()].into(), write: true };

    /// An empty install and a mod `other` that sets one of the tunables; the profile lists `extra` too.
    fn setup(root: &Path, extra: &str) -> (MorrowindInstall, Selection) {
        let (game, user) = (root.join("game"), root.join("user"));
        write(&game.join("Data Files/Morrowind.esm"), "");
        let manifest = "id = \"other\"\nname = \"Other\"\nversion = \"1.0.0\"\ndescription = \"test\"\n[content]\nassets = [\".\"]\n";
        write(&user.join("mods/other").join(MANIFEST_FILE), manifest);
        write(&user.join("mods/other/tunables/other.toml"), "kite.pull_n = 5.0\nkite.knots = 2\n");
        write(&user.join("profiles/test.toml"), &format!("enabled = [{extra}\"other\"]\n"));
        (MorrowindInstall::open(&game).unwrap(), Selection { user_data: Some(user), profile: "test".into() })
    }

    /// As [`load_content`] does, for `mine`.
    fn run(install: &MorrowindInstall, selection: &Selection, mine: Option<&MyTunables>) -> (LoadedProfile, ProfileIdentity) {
        let mods = open_as(install, false, selection, mine).unwrap();
        let loaded = mods.load(&sf_script::API_VERSION);
        if let Some(mine) = mine {
            refresh_my_tunables(mine, &folder_in(&mods.user, mine.namespaces), &loaded.records);
        }
        let identity = ProfileIdentity::of(&loaded, mods.fingerprint(&loaded));
        (loaded, identity)
    }

    fn value(loaded: &LoadedProfile, name: &str) -> Option<RecordValue> {
        loaded.records.get::<TunableRecord>(&RecordId::new(name)).map(|r| r.value.clone())
    }

    /// The first start writes the folder, an uncommented line wins from the next one on, and what a bake or
    /// a save records about the profile is the same without the folder.
    #[test]
    fn a_played_run_writes_the_folder_and_loads_it_last() {
        let tmp = tempfile::tempdir().unwrap();
        let (install, selection) = setup(tmp.path(), "");
        let (_, before) = run(&install, &selection, None);
        let files = tmp.path().join("user/mods/my-tunables/tunables/my");
        assert!(!files.exists(), "only a played run writes");

        let (first, identity) = run(&install, &selection, Some(&PLAYED));
        assert_eq!((value(&first, "kite.pull_n"), &identity), (Some(RecordValue::Float(5.0)), &before));
        assert!(files.join("host.kite.toml").is_file());
        let kite = files.join("kite.toml");
        let text = std::fs::read_to_string(&kite).unwrap();
        assert!(text.contains("#kite.pull_n = 5.0\n"), "the other mod's value, not the default: {text}");
        std::fs::write(&kite, text.replace("#kite.pull_n = 5.0", "kite.pull_n = 6.5 # mine")).unwrap();

        let (played, identity) = run(&install, &selection, Some(&PLAYED));
        assert_eq!(value(&played, "kite.pull_n"), Some(RecordValue::Float(6.5)));
        assert_eq!(value(&played, "kite.knots"), Some(RecordValue::Int(2)));
        assert_eq!(played.mods.last().unwrap().id().as_str(), MY_TUNABLES);
        assert_eq!(identity, before);
        assert!(!identity.load_order.is_empty());
        let conflicts = played.report.issues.iter().filter(|i| i.kind.to_string().contains("kite")).count();
        assert_eq!(conflicts, 0, "{:?}", played.report.issues);
    }

    /// A benchmark, a screenshot or a test: the folder is there and the player even listed it.
    #[test]
    fn any_other_run_ignores_the_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let (install, selection) = setup(tmp.path(), "\"my-tunables\", ");
        run(&install, &selection, Some(&PLAYED));
        let kite = tmp.path().join("user/mods/my-tunables/tunables/my/kite.toml");
        write(&kite, "kite.pull_n = 6.5\n");
        let (other, _) = run(&install, &selection, None);
        assert_eq!(value(&other, "kite.pull_n"), Some(RecordValue::Float(5.0)));
        assert!(other.get(&ModId::new(MY_TUNABLES).unwrap()).is_none());
        assert_eq!(std::fs::read_to_string(&kite).unwrap(), "kite.pull_n = 6.5\n", "and leaves it as it is");
    }

    /// A bake: the person's lines count, as in the game it prepares for, and no file is made or changed.
    #[test]
    fn a_bake_reads_the_folder_and_writes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let (install, selection) = setup(tmp.path(), "");
        let baking = MyTunables { write: false, ..PLAYED };
        let (_, before) = run(&install, &selection, Some(&baking));
        assert!(!tmp.path().join("user/mods/my-tunables").exists());
        let kite = tmp.path().join("user/mods/my-tunables/tunables/my/kite.toml");
        run(&install, &selection, Some(&PLAYED));
        write(&kite, "kite.pull_n = 6.5\nkite.sail_m = 4\n");
        let (baked, identity) = run(&install, &selection, Some(&baking));
        assert_eq!((value(&baked, "kite.pull_n"), value(&baked, "kite.sail_m")), (Some(RecordValue::Float(6.5)), None));
        assert_eq!(identity, before, "the baked data is not marked as another content");
        assert_eq!(std::fs::read_to_string(&kite).unwrap(), "kite.pull_n = 6.5\nkite.sail_m = 4\n");
    }

    /// A line for a baked value: one warning with its file and line, no value, and the line stays.
    #[test]
    fn a_line_for_a_baked_value_is_told_and_not_applied() {
        let tmp = tempfile::tempdir().unwrap();
        let (install, selection) = setup(tmp.path(), "");
        let kite = tmp.path().join("user/mods/my-tunables/tunables/my/kite.toml");
        write(&kite, "kite.sail_m = 4 # wider\nkite.knots = 3\n");
        let (loaded, _) = run(&install, &selection, Some(&PLAYED));
        assert_eq!((value(&loaded, "kite.sail_m"), value(&loaded, "kite.knots")), (None, Some(RecordValue::Int(3))));
        let told = skipped_lines(&loaded.report);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].starts_with("my-tunables: ") && told[0].contains("tunables/my/kite.toml:1: kite.sail_m is baked"), "{told:?}");
        assert!(std::fs::read_to_string(&kite).unwrap().contains("\nkite.sail_m = 4 # wider\n"));
    }

    #[test]
    fn a_folder_that_cannot_be_made_does_not_stop_the_run() {
        let tmp = tempfile::tempdir().unwrap();
        let (install, selection) = setup(tmp.path(), "");
        write(&tmp.path().join("user/mods/my-tunables"), "a file in its place");
        let (loaded, _) = run(&install, &selection, Some(&PLAYED));
        assert_eq!(value(&loaded, "kite.pull_n"), Some(RecordValue::Float(5.0)));
    }
}
