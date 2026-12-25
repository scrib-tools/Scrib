//! What the first start needs (`bevyrrowind/docs/specs/setup.md`), without a window: the steps' records, the verb over the bake, the
//! folder the player chose, and the start again. The screen's app: [`crate::setup_app`].

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use mw_install::{Candidate, MorrowindInstall, Origin};
use mw_records::LoadedContent;
use sf_bake::{Digest, Store};
use sf_records::RecordDb;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Tunables, def};
use sf_tunables_bevy::overrides::{OverrideSet, apply_overrides};
use sf_tunables_bevy::SetBy;
use sf_ui::progress::Progress;
use sf_ui::setup::{Folders, SETUP_STEP_KIND, SetupCheck, SetupChoices, SetupError, SetupLook, SetupPlace, SetupPlan, SetupReason, SetupVerbs, setup_steps};
use sf_ui::setup_parts::Stocks;
use sf_vfs::Vfs;

use crate::prepare::Stopped;
use crate::{Result, mods};

/// The record (`records/setup_steps.ron`) whose folder is the player's own copy of the game.
pub const FOLDER_STEP: &str = "morrowind";
/// The verb of that file that makes the products: [`crate::bake::run`].
pub const BAKE_VERB: &str = "bake";
/// The player's choices, in the user data folder.
pub const CHOICES_FILE: &str = "setup.ron";

/// Whether a start without a command opens the start page.
pub const START_PAGE: Def<bool> = def!(bool "ui.setup.start_page" = false)
    .help("A start without a command opens the start page (Play, the parts of the prepared world, the mods) before the game")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Restart);

/// Every tunable of the start.
pub const TUNABLES: &[&dyn AnyDef] = &[&START_PAGE];

/// The hidden flag a start gives the next one.
pub const FLAG: &str = "--setup";
const INSTALL_FLAG: &str = "--morrowind";

/// What a start without a command does before the game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Setup {
    /// Looks, and shows the screen when there is something to do.
    #[default]
    Look,
    /// Shows it and does finished work over ("Prepare again").
    Again,
    /// Opens the start page, with or without [`START_PAGE`].
    Page,
    /// The screen was just left: the game, whatever a look would say. So a start can never go round in a circle.
    Skip,
}

impl Setup {
    fn word(self) -> &'static str {
        match self {
            Self::Look => "look",
            Self::Again => "again",
            Self::Page => "page",
            Self::Skip => "skip",
        }
    }

    /// [`FLAG`]'s value.
    ///
    /// # Errors
    /// Another word.
    pub fn parse(text: &str) -> std::result::Result<Self, String> {
        let all = [Self::Look, Self::Again, Self::Page, Self::Skip];
        all.into_iter().find(|s| s.word() == text).ok_or_else(|| format!("`{text}`: expected look, again, page or skip"))
    }

    /// Whether this start opens the start page. `switch`: what [`start_page_on`] says, asked only where it counts.
    pub fn opens_page(self, switch: impl FnOnce() -> bool) -> bool {
        match self {
            Self::Skip => false,
            Self::Page => true,
            Self::Look | Self::Again => switch(),
        }
    }
}

/// [`START_PAGE`] as this start has it, before there is an app: the game's own value, then the player's `own`. What else is in `own`, and
/// a value the switch does not take, is told by the game.
#[must_use]
pub fn start_page_on(own: &[OverrideSet]) -> bool {
    switched(&mw_mods::read_base_records().0, own)
}

fn switched(db: &RecordDb, own: &[OverrideSet]) -> bool {
    let mut store = Tunables::default();
    let id = store.register_any(&START_PAGE).expect("a store of its own");
    values_over(&mut store, db, own);
    store.flag(id)
}

/// The values of the game's records, then the player's, over those tunables that `store` has.
pub(crate) fn values_over(store: &mut Tunables, db: &RecordDb, own: &[OverrideSet]) {
    let values = sf_tunables_bevy::presets::mod_values(db);
    let values = values.iter().map(|(name, value, owner)| (name.as_str(), value, owner));
    // Most are the game's systems', which are not here.
    let _ = sf_tunables::presets::apply_mod_values(store, values);
    for set in own {
        let _ = apply_overrides(store, &set.overrides, SetBy::CommandLine, Some(&set.origin));
    }
}

/// Tells `mw_install` the folder the player chose on another day, for every command of this process; before the first detection.
pub fn remember_folder(user_data: Option<&Path>) {
    let Some(user) = mw_mods::UserDirs::detect(user_data) else { return };
    match SetupChoices::read(&user.root.join(CHOICES_FILE)) {
        Ok(Some(choices)) => choices.folders.get(FOLDER_STEP).cloned().into_iter().for_each(mw_install::remember),
        Ok(None) => {}
        Err(e) => eprintln!("warning: {e}"),
    }
}

/// The places of the plan. What the player chose is not among them: the choices' file says it ([`SetupPlan::choices`]).
fn places(candidates: Vec<Candidate>) -> Vec<SetupPlace> {
    let place = |candidate: Candidate| {
        let (origin, given) = match candidate.origin {
            Origin::Explicit | Origin::Environment => ("setup-origin-given", true),
            Origin::Remembered => return None,
            Origin::Registry(_) => ("setup-origin-registry", false),
            Origin::Steam => ("setup-origin-steam", false),
        };
        Some(SetupPlace { step: FOLDER_STEP.into(), path: candidate.path, origin: origin.into(), given })
    };
    candidates.into_iter().filter_map(place).collect()
}

/// What a check found, and the content it read for that, which the game takes over ([`Prepared::take`]).
#[derive(Default)]
pub(crate) struct Found {
    folder: PathBuf,
    fingerprint: Option<[u8; 32]>,
    content: Option<(Vfs, LoadedContent)>,
    /// The work just read this folder's content: the check after it need not.
    fresh: bool,
}

/// What the looks at the player's data found, shared with the verb.
#[derive(Clone, Default)]
pub struct Prepared(Arc<Mutex<Found>>);

impl Prepared {
    pub(crate) fn found(&self) -> MutexGuard<'_, Found> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The content of `folder` as the last check read it, once; none when it read none, or another's.
    #[must_use]
    pub fn take(&self, folder: &Path) -> Option<(Vfs, LoadedContent)> {
        let mut found = self.found();
        if found.folder == folder { found.content.take() } else { None }
    }
}

/// The content the products in `store` were made from; none when there are none the game can start with, also when another version of the
/// game made them in a format this one does not read.
fn stored(store: &Store, install: &MorrowindInstall) -> Option<Digest> {
    let profile = mw_bake::profile_name(install);
    let made_for = store.profile_fingerprint(&profile)?;
    let manifest = store.load_manifest(&profile).ok()?;
    if let Some(why) = mw_bake::formats::unreadable(store, &manifest) {
        println!("setup: another version of the game prepared the data, this one cannot read it ({why})");
        return None;
    }
    mw_bake::early::opens(store, &manifest).then_some(made_for)
}

/// Whether `store` was made for another list of archives and content files: a line more in `Morrowind.ini` is another profile. Its products
/// serve this one too, but the game opens a profile by its name.
fn made_before(store: &Store) -> bool {
    let entries = std::fs::read_dir(store.root().join("profiles")).into_iter().flatten().flatten();
    entries.into_iter().any(|entry| entry.path().extension().is_some_and(|e| e == "fingerprint"))
}

/// How the bake stands for the folder; the content is read only where there are products to compare it with. A folder or a store that
/// cannot be read is work to do: the work says why it fails. Content that does not read (a mod list with a typing mistake) is told here: the
/// data is there, and the work would trip over the same.
fn check(folders: &Folders, prepared: &Prepared, cache: Option<PathBuf>) -> SetupLook {
    let before = {
        let mut found = prepared.found();
        found.content = None;
        // The start page asks for the fingerprint on the frame: it is not held up while the content is read.
        Found { folder: found.folder.clone(), fingerprint: found.fingerprint, content: None, fresh: std::mem::take(&mut found.fresh) }
    };
    let mut found = Found::default();
    let check = compare(folders, before, &mut found, cache);
    *prepared.found() = found;
    check
}

fn compare(folders: &Folders, before: Found, found: &mut Found, cache: Option<PathBuf>) -> SetupLook {
    let Some(folder) = folders.get(FOLDER_STEP) else { return Ok(SetupCheck::Missing) };
    folder.clone_into(&mut found.folder);
    let Some(store) = crate::bake::cache_root(cache).ok().and_then(|root| Store::open(&root).ok()) else { return Ok(SetupCheck::Missing) };
    let Some((install, made_for)) = MorrowindInstall::open(folder).ok().and_then(|i| stored(&store, &i).map(|f| (i, f))) else {
        return Ok(if made_before(&store) { SetupCheck::Changed { usable: false } } else { SetupCheck::Missing });
    };
    if before.fresh && before.folder == folder {
        found.fingerprint = before.fingerprint;
    } else {
        match mods::load_content(&install, false) {
            Ok(read) => (found.fingerprint, found.content) = (Some(read.fingerprint), Some((read.vfs, read.content))),
            Err(e) => {
                eprintln!("setup: {e}");
                return Err(SetupReason::Said(e.to_string()));
            }
        }
    }
    Ok(match found.fingerprint {
        Some(now) if now == made_for.0 => SetupCheck::Done,
        Some(now) if store.ended_without(&mw_bake::profile_name(&install), &Digest(now)) => SetupCheck::DoneButLeft,
        _ => SetupCheck::Changed { usable: true },
    })
}

/// What there is of each step's products for the folder. The content is not read: only the profile's name and its manifest.
fn stocks(folders: &Folders, cache: Option<PathBuf>) -> Stocks {
    let found = || {
        let install = MorrowindInstall::open(folders.get(FOLDER_STEP)?).ok()?;
        let store = Store::open(crate::bake::cache_root(cache).ok()?).ok()?;
        let manifest = store.load_manifest(&mw_bake::profile_name(&install)).ok()?;
        Some(crate::parts::stocks(&store, &manifest))
    };
    found().unwrap_or_default()
}

type Bake = dyn Fn(&MorrowindInstall, &Progress) -> Result + Send + Sync;

fn work(folders: &Folders, progress: &Progress, prepared: &Prepared, bake: &Bake) -> std::result::Result<(), SetupError> {
    // Its own copy goes before the bake reads another.
    *prepared.found() = Found::default();
    let folder = folders.get(FOLDER_STEP).ok_or_else(|| SetupError::Failed("no folder".into()))?;
    let done = MorrowindInstall::open(folder).map_err(Into::into).and_then(|install| bake(&install, progress));
    let done = done.map_err(|e| if e.is::<Stopped>() { SetupError::Stopped } else { SetupError::Failed(e.to_string()) });
    // The content was read: it ended well, or was stopped (asked for the first time after that), or came past the phase that reads.
    let read = !matches!(done, Err(SetupError::Failed(_))) || progress.snapshot().finished.iter().any(|s| s.id == "content");
    if let Some(identity) = mods::profile_identity().filter(|_| read) {
        *prepared.found() = Found { folder: folder.to_path_buf(), fingerprint: Some(identity.fingerprint), content: None, fresh: true };
    }
    done
}

/// The steps' records from the game's own folder, and what is wrong with them.
fn steps() -> (Vec<sf_ui::setup::SetupStep>, Vec<String>) {
    if let Err(e) = mw_mods::base_folders() {
        return (Vec::new(), vec![e.to_string()]);
    }
    let (db, faults) = mw_mods::read_base_records();
    // Another file's fault is not the first start's: the game tells it.
    let ours = |fault: &String| {
        let file = fault.split(':').next().unwrap_or_default();
        mw_base::GAME.read(file).map_or(true, |text| text.contains(SETUP_STEP_KIND))
    };
    (setup_steps(&db), faults.into_iter().filter(ours).collect())
}

/// What [`plan`] takes from this machine.
struct Host {
    user: Option<PathBuf>,
    cache: Option<PathBuf>,
    candidates: Vec<Candidate>,
    bake: Box<Bake>,
}

/// Everything [`sf_ui::setup::SetupRun::start`] asks for. `morrowind`: the folder of the command line. `bake`: [`crate::bake::run`] with
/// what the app knows of the next start. The profile must be selected ([`mods::select`]).
#[must_use]
pub fn plan(morrowind: Option<&Path>, again: bool, bake: impl Fn(&MorrowindInstall, &Progress) -> Result + Send + Sync + 'static) -> (SetupPlan, Prepared) {
    plan_on(Host { user: mods::user_data(), cache: None, candidates: mw_install::candidates(morrowind), bake: Box::new(bake) }, again)
}

fn plan_on(host: Host, again: bool) -> (SetupPlan, Prepared) {
    let Host { user, cache, candidates, bake } = host;
    let prepared = Prepared::default();
    let (steps, faults) = steps();
    let (look, make, seen) = (prepared.clone(), prepared.clone(), prepared.clone());
    let kept = cache.clone();
    let verbs = SetupVerbs::default()
        .with(BAKE_VERB, move |folders| check(folders, &look, cache.clone()), move |folders, progress| work(folders, progress, &make, &*bake))
        .looks_over(BAKE_VERB)
        .made_from(BAKE_VERB, move |folders| {
            let found = seen.found();
            let same = folders.get(FOLDER_STEP) == Some(found.folder.as_path());
            Some(Digest(found.fingerprint.filter(|_| same)?).hex())
        })
        .stocks(BAKE_VERB, move |folders| stocks(folders, kept.clone()));
    let choices = user.map(|dir| dir.join(CHOICES_FILE));
    (SetupPlan { steps, places: places(candidates), verbs, choices, faults, again, ..SetupPlan::default() }, prepared)
}

fn is_flag(arg: &OsStr, flag: &str) -> Option<bool> {
    let rest = arg.as_encoded_bytes().strip_prefix(flag.as_bytes())?;
    match rest {
        [] => Some(true),
        [b'=', ..] => Some(false),
        _ => None,
    }
}

/// `args` for the next start: the same ones, but its [`Setup`], and `folder` in place of the one that was given.
#[must_use]
pub fn restart_args(args: impl IntoIterator<Item = OsString>, setup: Setup, folder: Option<&Path>) -> Vec<OsString> {
    let mut out = Vec::new();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let dropped = is_flag(&arg, FLAG).or_else(|| folder.and_then(|_| is_flag(&arg, INSTALL_FLAG)));
        match dropped {
            Some(true) => _ = args.next(),
            Some(false) => {}
            None => out.push(arg),
        }
    }
    if let Some(folder) = folder {
        out.extend([INSTALL_FLAG.into(), folder.into()]);
    }
    out.extend([FLAG.into(), setup.word().into()]);
    out
}

static NEXT: Mutex<Option<Vec<OsString>>> = Mutex::new(None);

/// This program is to start again with [`restart_args`] of its own arguments, once it has ended ([`restart`]).
pub fn ask_restart(setup: Setup, folder: Option<&Path>) {
    let args = restart_args(std::env::args_os().skip(1), setup, folder);
    *NEXT.lock().unwrap_or_else(PoisonError::into_inner) = Some(args);
}

/// What [`restart`] will start this program with.
#[must_use]
pub fn next_start() -> Option<Vec<OsString>> {
    NEXT.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// The last thing `main` does: starts the program again if that was asked for, and does not wait for it.
///
/// # Errors
/// The system did not start it.
pub fn restart() -> Result {
    let Some(args) = NEXT.lock().unwrap_or_else(PoisonError::into_inner).take() else { return Ok(()) };
    let start = || Command::new(std::env::current_exe()?).args(&args).spawn();
    start().map(drop).map_err(|e| format!("the game could not start itself again: {e}. Start it once more.").into())
}

#[cfg(test)]
#[path = "first_start_tests.rs"]
pub(crate) mod tests;
