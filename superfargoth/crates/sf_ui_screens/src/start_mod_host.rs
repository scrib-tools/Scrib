//! The mods of the start page over `sf_mods`: what a host gives ([`StartModHost`]), and the list that answers the page's switches, order,
//! Save and Undo. The folder is read on a thread of its own, at the start, when it is asked for and when something in it changed.
//!
//! The profile is the player's: only Save writes it, whole or not at all, and only what it says of the mods. One that does not read is told and
//! left alone; until it reads, nothing in the list can be changed.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::thread::{Builder, JoinHandle};
use std::time::{Duration, Instant};

use bevy_log::warn;
use notify_debouncer_full::notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher, recommended_watcher};
use sf_mods::{AddedMods, ModId, ModList, ModRepository, ModRow, Profile};
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_ui::setup::Folders;

use crate::start_labels::StartLabels;
use crate::start_mods::{StartMod, StartMods};

/// How long the mods folder has to be quiet before it is read again.
pub const MODS_SETTLE_S: Def<f32> = def!(float "ui.setup.mods_settle_s" = 0.6)
    .range(0.05, 30.0)
    .unit(Unit::Seconds)
    .help("Start page: how long the mods folder has to be quiet after a change before its mods are read again")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Every tunable of the start page.
pub const START_TUNABLES: &[&dyn sf_tunables::AnyDef] = &[&MODS_SETTLE_S];

/// What [`StartModHost::read`] found.
pub struct InstalledMods {
    pub repo: ModRepository,
    pub profile: Profile,
    /// What lies in the folder and could not be made a mod of ([`sf_mods::add_archives`]), a line each in words for the player.
    pub refused: Vec<String>,
}

type Read = dyn Fn(&Folders) -> Result<InstalledMods, String> + Send + Sync;
type Add = dyn Fn(&Folders, &Path) -> Result<AddedMods, String> + Send + Sync;
type Show = dyn Fn(&Path) -> Result<(), String> + Send + Sync;

/// What the page's mods need of the host.
pub struct StartModHost {
    /// The folder of the player's mods.
    pub folder: PathBuf,
    /// The folder of the profiles.
    pub profiles: PathBuf,
    /// The host's own mods, which no page shows ([`ModList::new`]).
    pub fixed: Vec<ModId>,
    /// The mods that are there and the profile this start has, for the folders the player chose. An error is in words for the player.
    pub read: Arc<Read>,
    /// Copies the mods of a folder, or the one in an archive, into [`Self::folder`] ([`sf_mods::add_mods`], with the adapters [`Self::read`] has).
    pub add: Arc<Add>,
    /// Opens a folder in the system's file window; none: this system has none.
    pub show: Option<Arc<Show>>,
}

struct Shown {
    repo: ModRepository,
    profile: Profile,
    list: ModList,
}

/// The mods as the page has them.
pub(crate) struct StartModRun {
    pub host: StartModHost,
    shown: Option<Shown>,
    /// The list with what the player had not saved when the game's folders became others: the next one takes that over.
    unsaved: Option<ModList>,
    /// Why there is no list.
    pub unread: Option<String>,
    /// [`InstalledMods::refused`].
    pub refused: Vec<String>,
    folders: Folders,
    reading: Option<JoinHandle<Result<InstalledMods, String>>>,
    adding: Option<JoinHandle<Result<AddedMods, String>>>,
    /// The watcher, and whether it heard something since the last look.
    ears: Option<(RecommendedWatcher, Arc<AtomicBool>)>,
    /// When something in the folder last changed; none once it was read after that.
    heard: Option<Instant>,
    /// The player's mods that were on when all was ready.
    prepared: Option<Vec<ModId>>,
}

impl StartModRun {
    pub fn new(host: StartModHost, folders: &Folders) -> Self {
        let mut run = Self { host, shown: None, unsaved: None, unread: None, refused: Vec::new(), folders: folders.clone(), reading: None, adding: None, ears: None, heard: None, prepared: None };
        run.read();
        run
    }

    /// The game's folders are others: so may be its own mods. What is changed on the page and not saved goes over to the new list.
    pub fn follow(&mut self, folders: &Folders) {
        if self.folders != *folders {
            self.folders = folders.clone();
            self.unsaved = self.shown.take().map(|shown| shown.list).filter(ModList::changed).or(self.unsaved.take());
            (self.reading, self.prepared) = (None, None);
            self.read();
        }
    }

    /// Reads the folder; one read under way is forgotten, what is changed on the page stays.
    pub fn read(&mut self) {
        self.heard = None;
        // Before the read, so nothing falls between the two.
        self.listen();
        let (read, folders) = (self.host.read.clone(), self.folders.clone());
        match Builder::new().name("mods".into()).spawn(move || read(&folders)) {
            Ok(reading) => self.reading = Some(reading),
            Err(e) => self.unread = Some(e.to_string()),
        }
    }

    fn listen(&mut self) {
        let folder = &self.host.folder;
        if !folder.is_dir() {
            self.ears = None;
        } else if self.ears.is_none() {
            let ear = Arc::new(AtomicBool::new(false));
            let told = ear.clone();
            let hear = move |event: Result<Event, _>| {
                // To read a file is no change, and the read itself does it.
                if event.is_ok_and(|e: Event| !matches!(e.kind, EventKind::Access(_))) {
                    told.store(true, Relaxed);
                }
            };
            let ears = recommended_watcher(hear).and_then(|mut ears| ears.watch(folder, RecursiveMode::Recursive).map(|()| ears));
            match ears {
                Ok(ears) => self.ears = Some((ears, ear)),
                Err(e) => warn!("mods folder: not watched: {e}"),
            }
        }
    }

    /// Takes what was read and hears the folder; whether the list is another now.
    pub fn look(&mut self, now: Instant, settle: Duration) -> bool {
        if self.ears.as_ref().is_some_and(|(_, ear)| ear.swap(false, Relaxed)) {
            self.heard = Some(now);
        }
        if self.heard.is_some_and(|heard| now.duration_since(heard) >= settle) {
            self.read();
        }
        let Some(read) = self.reading.take_if(|r| r.is_finished()) else { return false };
        match read.join().unwrap_or_else(|_| Err("?".into())) {
            Ok(InstalledMods { repo, profile, refused }) => {
                self.refused = refused;
                let list = if let Some(Shown { mut list, .. }) = self.shown.take() {
                    list.refresh(&repo);
                    list
                } else {
                    let mut list = ModList::new(&repo, &profile, self.host.fixed.iter().cloned());
                    if let Some(unsaved) = self.unsaved.take() {
                        list.carry_over(&unsaved, &repo);
                    }
                    list
                };
                (self.shown, self.unread) = (Some(Shown { repo, profile, list }), None);
            }
            Err(words) => (self.shown, self.unread) = (None, Some(words)),
        }
        true
    }

    pub fn switch(&mut self, id: &str, on: bool) {
        self.on_row(id, |list, id, repo| list.set(id, on, repo), |list, id, repo| list.set_download(id, on, repo));
    }

    pub fn shift(&mut self, id: &str, down: bool) {
        self.on_row(id, |list, id, repo| list.shift(id, down, repo), |list, id, repo| list.shift_download(id, down, repo));
    }

    /// Does `one` for a mod's row, `all` for a download's ([`download_id`]).
    fn on_row(&mut self, id: &str, one: impl Fn(&mut ModList, &ModId, &ModRepository) -> bool, all: impl Fn(&mut ModList, &ModId, &ModRepository) -> bool) {
        let Some(Shown { list, repo, .. }) = &mut self.shown else { return };
        if let Ok(id) = ModId::new(id) {
            one(list, &id, repo);
            return;
        }
        let blocks = list.downloads();
        let named = |n: &usize| blocks[*n].len() > 1 && download_id(blocks[*n][0], &blocks[..*n]) == id;
        let first = (0..blocks.len()).find(named).map(|n| blocks[n][0].id.clone());
        if let Some(first) = first {
            all(list, &first, repo);
        }
    }

    pub fn undo(&mut self) {
        if let Some(Shown { list, repo, profile }) = &mut self.shown {
            *list = ModList::new(repo, profile, self.host.fixed.iter().cloned());
        }
    }

    /// Writes the switches and the order into the profile, when they are others than there.
    pub fn save(&mut self) -> Result<(), String> {
        let Some(shown) = self.shown.as_mut().filter(|s| s.list.changed()) else { return Ok(()) };
        let words = |e: sf_mods::ProfileError| e.to_string();
        let path = Profile::path_in(&self.host.profiles, &shown.profile.name);
        // What the file says beside its mods stays, as it is there now.
        let mut profile = if path.try_exists().map_err(|e| e.to_string())? { Profile::load(&path).map_err(words)? } else { shown.profile.clone() };
        profile.name.clone_from(&shown.profile.name);
        let mut list = shown.list.clone();
        list.apply(&mut profile);
        profile.save(&self.host.profiles).map_err(words)?;
        (shown.list, shown.profile) = (list, profile);
        Ok(())
    }

    /// Opens the mods folder in the system's window. Err: why not; an empty one: there is no window to open.
    pub fn show(&mut self) -> Result<(), String> {
        let show = self.host.show.clone().ok_or_else(String::new)?;
        std::fs::create_dir_all(&self.host.folder).map_err(|e| e.to_string())?;
        self.listen();
        show(&self.host.folder)
    }

    /// Copies the mods of `folder` in, off the frame ([`Self::added`]).
    pub fn add(&mut self, folder: PathBuf) -> Result<(), String> {
        let (add, folders) = (self.host.add.clone(), self.folders.clone());
        let copy = move || {
            if !folder.exists() {
                return Err(folder.display().to_string());
            }
            add(&folders, &folder)
        };
        self.adding = Some(Builder::new().name("add mods".into()).spawn(copy).map_err(|e| e.to_string())?);
        Ok(())
    }

    /// What became of [`Self::add`], once.
    pub fn added(&mut self) -> Option<Result<AddedMods, String>> {
        let adding = self.adding.take_if(|a| a.is_finished())?;
        // What was copied before a failure is there too.
        self.read();
        Some(adding.join().unwrap_or_else(|_| Err("?".into())))
    }

    pub fn adding(&self) -> bool {
        self.adding.is_some()
    }

    /// `ready`: nothing is to be prepared for the profile as it is saved. `made`: there is something the game runs with. `changed`: that
    /// was made from something else.
    pub fn rows(&mut self, ready: bool, made: bool, changed: bool, labels: &StartLabels) -> StartMods {
        let Some(Shown { repo, profile, list }) = &self.shown else { return StartMods { locked: true, ..StartMods::default() } };
        let saved = || profile.enabled.iter().filter(|id| !self.host.fixed.contains(id)).cloned().collect::<Vec<_>>();
        if ready {
            self.prepared = Some(saved());
        }
        let on: Vec<ModId> = list.rows().filter(|r| r.on).map(|r| r.id.clone()).collect();
        let prepare = made && self.prepared.as_ref().map_or_else(|| changed || on != saved(), |p| *p != on);
        let named = |ids: &[ModId]| ids.iter().map(|id| repo.get(id).map_or_else(|| id.to_string(), |m| m.name.clone())).collect();
        let row = |r: &ModRow| StartMod {
            id: r.id.to_string(),
            name: r.name.clone(),
            version: r.version.clone(),
            about: r.description.clone(),
            files: r.files,
            on: r.on,
            new: r.new,
            missing: r.missing,
            needs: named(&r.needs.iter().filter(|id| repo.get(id).is_some()).cloned().collect::<Vec<_>>()),
            absent: r.absent.clone(),
            refuses: named(&r.refuses),
            loses_to: named(&r.loses_to),
            errors: r.errors.clone(),
            unused: r.unused.clone(),
            asks: r.asks,
            parts: Vec::new(),
        };
        let blocks = list.downloads();
        let block = |(n, rows): (usize, &Vec<&ModRow>)| match rows[..] {
            [one] => row(one),
            _ => download(rows, download_id(rows[0], &blocks[..n]), rows.iter().map(|r| row(r)).collect(), labels),
        };
        StartMods { rows: blocks.iter().enumerate().map(block).collect(), changed: list.changed(), prepare, locked: false }
    }
}

/// The name of the download `row` came in: its folder's.
fn download_name(row: &ModRow) -> String {
    row.download.as_deref().and_then(Path::file_name).unwrap_or_default().to_string_lossy().into_owned()
}

/// The id of the row of a download, no mod's: a `/` is in it. `before`: the blocks over it. Mods the player moved apart in an older list
/// stand in more than one, which are told apart by their number.
fn download_id(first: &ModRow, before: &[Vec<&ModRow>]) -> String {
    let same = before.iter().filter(|b| b.len() > 1 && b[0].download == first.download).count();
    format!("{same}/{}", download_name(first))
}

/// The row that stands for all `rows` of a download.
fn download(rows: &[&ModRow], id: String, mut parts: Vec<StartMod>, labels: &StartLabels) -> StartMod {
    let name = download_name(rows[0]);
    for part in &mut parts {
        // What it is called alone has the download's name before it.
        if part.name == name {
            part.name.clone_from(&labels.mod_shared);
        } else if let Some(own) = part.name.strip_prefix(&format!("{name}: ")) {
            part.name = own.to_owned();
        }
    }
    let on = parts.iter().any(|p| p.on);
    // Asked is about what the switch would bring.
    let asks = !on && parts.first().is_some_and(|p| p.asks);
    StartMod { id, name, on, asks, new: parts.iter().all(|p| p.new), missing: false, parts, ..StartMod::default() }
}
