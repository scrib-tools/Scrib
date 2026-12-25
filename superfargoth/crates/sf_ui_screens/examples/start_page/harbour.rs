//! The made-up host of the start page's test scene: it answers every [`StartIntent`] as a game would, over parts that only take time and
//! mods that are only rows. Without Bevy's systems, so a test can walk through it. What it holds is `harbour.ron`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use sf_ui::progress::{WorkFailure, minutes_shown};
use sf_ui::setup_parts::{PartNow, PartState, Stock};
use sf_ui_screens::{PartId, SetupFolder, StartIntent, StartMod, StartMods, StartPageModel, StartRun};

/// The step all parts are of.
const STEP: &str = "harbour";

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    title: String,
    version: String,
    at_once: usize,
    stop_seconds: f64,
    parts: Vec<PartDef>,
    folder_label: String,
    folders: Vec<FolderDef>,
    mods: Vec<ModDef>,
    pub states: Vec<StateDef>,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
struct PartDef {
    id: String,
    label: String,
    seconds: f64,
    megabytes: u64,
    #[serde(default)]
    can_wait: bool,
    #[serde(default)]
    without: String,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
struct FolderDef {
    path: PathBuf,
    #[serde(default)]
    lacks: Vec<String>,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
struct ModDef {
    id: String,
    name: String,
    version: String,
    about: String,
    files: usize,
    #[serde(default = "yes")]
    on: bool,
    /// It is not in the folder until the player adds it.
    #[serde(default)]
    comes_later: bool,
    /// Two mods with a word in common have a file in common.
    #[serde(default)]
    touches: Vec<String>,
    #[serde(default)]
    needs: Vec<String>,
    #[serde(default)]
    refuses: Vec<String>,
}

fn yes() -> bool {
    true
}

/// A state of the page. A part it does not name was never prepared.
#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct StateDef {
    pub name: String,
    #[serde(default)]
    ready: Vec<String>,
    #[serde(default)]
    left: Vec<String>,
    /// With the lines that say why.
    #[serde(default)]
    failed: HashMap<String, Vec<String>>,
    /// All else is being prepared, for so long already (s).
    #[serde(default)]
    run_for: Option<f64>,
    /// So many of the mods that come later were added.
    #[serde(default)]
    add_mods: usize,
    /// The game's folder, by its place in the file.
    #[serde(default)]
    folder: usize,
    #[serde(default)]
    on_mods_page: bool,
}

/// The folder of the scene's files.
#[must_use]
pub fn files() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/start_page")
}

impl Scene {
    /// # Errors
    /// The file cannot be read, or something in it is wrong.
    pub fn read() -> Result<Self, String> {
        let path = files().join("harbour.ron");
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let scene: Self = ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME).from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        scene.check()?;
        Ok(scene)
    }

    /// Every id a line names is there.
    fn check(&self) -> Result<(), String> {
        let states = self.states.iter().flat_map(|s| s.ready.iter().chain(&s.left).chain(s.failed.keys()));
        if let Some(id) = states.into_iter().find(|id| !self.parts.iter().any(|p| p.id == **id)) {
            return Err(format!("no part {id:?}"));
        }
        let mods = self.mods.iter().flat_map(|m| m.needs.iter().chain(&m.refuses));
        if let Some(id) = mods.into_iter().find(|id| self.def(id).is_none()) {
            return Err(format!("no mod {id:?}"));
        }
        if self.states.iter().any(|s| s.folder >= self.folders.len()) {
            return Err("a state's folder is not in the file".into());
        }
        if self.states.is_empty() || self.at_once == 0 { Err("no states, or at_once is 0".into()) } else { Ok(()) }
    }

    fn def(&self, id: &str) -> Option<&ModDef> {
        self.mods.iter().find(|m| m.id == id)
    }
}

#[derive(Clone, Debug)]
struct Part {
    state: PartState,
    /// What it was before the run under way or before it was left.
    before: PartState,
    /// It is of the run under way, or of the last one.
    in_run: bool,
    /// Seconds of work done in it.
    done: f64,
    /// How long the last whole one took.
    last: Option<f64>,
    failures: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Mod {
    id: String,
    on: bool,
    new: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct Run {
    minutes: Option<u32>,
    /// Cancelled: it ends in so many seconds.
    stopping: Option<f64>,
}

/// What an answer leaves to the scene.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// The page itself shows it.
    Seen,
    /// One line on the screen.
    Say(String),
    Quit,
}

pub struct Harbour {
    scene: Scene,
    /// The page opens on its mods.
    on_mods_page: bool,
    parts: Vec<Part>,
    run: Option<Run>,
    /// The game starts once the run is through.
    then_play: bool,
    mods: Vec<Mod>,
    saved: Vec<Mod>,
    folder: usize,
    /// The mods and the folder the parts were prepared for.
    prepared: (Vec<String>, usize),
}

fn on(mods: &[Mod]) -> Vec<String> {
    mods.iter().filter(|m| m.on).map(|m| m.id.clone()).collect()
}

fn needs_work(part: &Part, _: &PartDef) -> bool {
    matches!(part.state, PartState::Missing | PartState::ToCheck | PartState::Failed)
}

fn say(line: &str) -> Reply {
    Reply::Say(line.into())
}

impl Harbour {
    /// `scene` in its state `n`.
    ///
    /// # Panics
    /// There is no such state.
    #[must_use]
    pub fn new(scene: Scene, n: usize) -> Self {
        let state = scene.states[n].clone();
        let part = |def: &PartDef| {
            let failures = state.failed.get(&def.id).cloned().unwrap_or_default();
            let now = if state.ready.contains(&def.id) {
                PartState::Ready
            } else if state.left.contains(&def.id) {
                PartState::Left
            } else if failures.is_empty() {
                PartState::Missing
            } else {
                PartState::Failed
            };
            let last = (now == PartState::Ready).then_some(def.seconds);
            Part { state: now, before: PartState::Missing, in_run: false, done: 0.0, last, failures }
        };
        let parts = scene.parts.iter().map(part).collect();
        let mods: Vec<Mod> = scene.mods.iter().filter(|m| !m.comes_later).map(|m| Mod { id: m.id.clone(), on: m.on, new: false }).collect();
        let (saved, prepared) = (mods.clone(), (on(&mods), state.folder));
        let mut harbour = Self { scene, on_mods_page: state.on_mods_page, parts, run: None, then_play: false, mods, saved, folder: state.folder, prepared };
        for _ in 0..state.add_mods {
            harbour.add_mod();
        }
        if let Some(seconds) = state.run_for {
            harbour.prepare(|p, _| p.state == PartState::Missing);
            harbour.tick(seconds);
        }
        harbour
    }

    #[must_use]
    pub fn on_mods_page(&self) -> bool {
        self.on_mods_page
    }

    /// Starts a run over the parts that `which` takes.
    fn prepare(&mut self, which: impl Fn(&Part, &PartDef) -> bool) {
        for (part, def) in self.parts.iter_mut().zip(&self.scene.parts) {
            part.in_run = which(part, def);
            if part.in_run {
                (part.before, part.state, part.done) = (part.state, PartState::Waiting, 0.0);
            }
        }
        if self.parts.iter().any(|p| p.in_run) {
            self.run = Some(Run::default());
            self.tick(0.0);
        }
    }

    /// `seconds` go by. The line to say, when there is one.
    pub fn tick(&mut self, mut seconds: f64) -> Option<String> {
        while let Some(run) = &mut self.run {
            if let Some(left) = &mut run.stopping {
                *left -= seconds;
                if *left > 0.0 {
                    return None;
                }
                self.end();
                return Some("Cancelled. What was finished stays.".into());
            }
            let running = self.parts.iter().filter(|p| p.state == PartState::Running).count();
            let free = self.scene.at_once.saturating_sub(running);
            for part in self.parts.iter_mut().filter(|p| p.state == PartState::Waiting).take(free) {
                part.state = PartState::Running;
            }
            let under_way = || self.parts.iter().zip(&self.scene.parts).filter(|(p, _)| p.state == PartState::Running).map(|(p, def)| def.seconds - p.done);
            let Some(next) = under_way().reduce(f64::min) else {
                self.end();
                if !self.parts.iter().any(|p| p.state == PartState::ToCheck) {
                    self.prepared = (on(&self.saved), self.folder);
                }
                let line = if std::mem::take(&mut self.then_play) { "Prepared. The game would start here." } else { "Prepared." };
                return Some(line.into());
            };
            let step = next.min(seconds);
            for (part, def) in self.parts.iter_mut().zip(&self.scene.parts).filter(|(p, _)| p.state == PartState::Running) {
                part.done += step;
                if part.done >= def.seconds {
                    (part.state, part.last) = (PartState::Ready, Some(def.seconds));
                    part.failures.clear();
                }
            }
            seconds -= step;
            if seconds <= 0.0 && self.parts.iter().any(|p| p.state == PartState::Running) {
                break;
            }
        }
        #[allow(clippy::cast_precision_loss, reason = "a few parts side by side")]
        let left = Duration::from_secs_f64(self.work(|p, def| def.seconds - p.done).max(0.0) / self.scene.at_once as f64);
        if let Some(run) = &mut self.run {
            run.minutes = Some(minutes_shown(left, false, run.minutes));
        }
        None
    }

    /// The sum of `of` over the parts of the run.
    fn work(&self, of: impl Fn(&Part, &PartDef) -> f64) -> f64 {
        self.parts.iter().zip(&self.scene.parts).filter(|(p, _)| p.in_run).map(|(p, def)| of(p, def)).sum()
    }

    /// The run is over: what it did not finish is as it was.
    fn end(&mut self) {
        self.run = None;
        for part in &mut self.parts {
            if matches!(part.state, PartState::Waiting | PartState::Running) {
                part.state = part.before;
            }
            part.in_run = false;
        }
    }

    fn part(&mut self, id: &PartId) -> Option<&mut Part> {
        let n = self.scene.parts.iter().position(|p| p.id == id.id)?;
        self.parts.get_mut(n)
    }

    /// The next of the mods that come later.
    fn add_mod(&mut self) -> bool {
        let next = self.scene.mods.iter().find(|m| m.comes_later && !self.mods.iter().any(|row| row.id == m.id));
        let Some(id) = next.map(|m| m.id.clone()) else { return false };
        self.mods.push(Mod { id, on: true, new: true });
        true
    }

    /// The mods are saved.
    fn save(&mut self) {
        for row in &mut self.mods {
            row.new = false;
        }
        self.saved = self.mods.clone();
        self.check();
    }

    /// The parts are checked against the mods and the folder.
    fn check(&mut self) {
        let (from, to) = if (on(&self.saved), self.folder) == self.prepared { (PartState::ToCheck, PartState::Ready) } else { (PartState::Ready, PartState::ToCheck) };
        for part in self.parts.iter_mut().filter(|p| p.state == from) {
            part.state = to;
        }
    }

    /// Nothing the game cannot do without is missing.
    fn can_play(&self) -> bool {
        self.parts.iter().zip(&self.scene.parts).all(|(p, def)| match p.state {
            PartState::Ready | PartState::ToCheck | PartState::Left => true,
            PartState::Missing | PartState::Failed => def.can_wait && self.parts.iter().any(|p| p.state == PartState::Ready),
            PartState::Waiting | PartState::Running => false,
        })
    }

    pub fn answer(&mut self, intent: StartIntent) -> Reply {
        match intent {
            StartIntent::Play => return say("The game would start here."),
            StartIntent::Quit => return Reply::Quit,
            StartIntent::Prepare => self.prepare(needs_work),
            StartIntent::Cancel => {
                let seconds = self.scene.stop_seconds;
                if let Some(run) = &mut self.run {
                    run.stopping.get_or_insert(seconds);
                }
                self.then_play = false;
            }
            StartIntent::PrepareAgain(id) => {
                if let Some(part) = self.part(&id).filter(|p| p.state == PartState::Left) {
                    part.state = part.before;
                }
                // Cancelled, it is not known how it stands.
                self.prepare(|_, def| def.id == id.id);
                if let Some(part) = self.part(&id).filter(|p| p.before == PartState::Ready) {
                    part.before = PartState::ToCheck;
                }
            }
            StartIntent::LeaveForLater(id) => {
                if let Some(part) = self.part(&id) {
                    let was = if part.state == PartState::Waiting { part.before } else { part.state };
                    (part.before, part.state, part.in_run) = (was, PartState::Left, false);
                }
            }
            StartIntent::TakeBack(id) => {
                let running = self.run.is_some();
                if let Some(part) = self.part(&id) {
                    (part.state, part.in_run) = (if running { PartState::Waiting } else { part.before }, running);
                }
            }
            StartIntent::ChangeFolder(_) => {
                self.folder = (self.folder + 1) % self.scene.folders.len();
                self.check();
                return say("The folder page would open here. The next folder of the file is taken.");
            }
            StartIntent::AddMods => {
                if !self.add_mod() {
                    return say("This scene has no more mods to add.");
                }
            }
            StartIntent::OpenModsFolder => return say("The mods folder would open here."),
            StartIntent::ReloadMods => return Reply::Say(format!("{} mods in the folder.", self.mods.len())),
            StartIntent::UndoMods => {
                // Those that were added are still in the folder, and what is new there is on.
                let added = self.mods.iter().filter(|m| m.new).map(|m| Mod { on: true, ..m.clone() });
                self.mods = self.saved.iter().cloned().chain(added).collect();
                return say("The mods are as they were saved.");
            }
            StartIntent::SaveMods => {
                self.save();
                return say("Saved.");
            }
            StartIntent::SaveModsAndPlay => {
                self.save();
                if self.can_play() && self.parts.iter().all(|p| p.state != PartState::ToCheck) {
                    return say("Saved. The game would start here.");
                }
                self.prepare(needs_work);
                self.then_play = true;
                return say("Saved. The game starts once it is prepared.");
            }
            StartIntent::SwitchMod { id, on } => {
                if let Some(row) = self.mods.iter_mut().find(|m| m.id == id) {
                    row.on = on;
                }
            }
            StartIntent::MoveMod { id, down } => {
                let from = self.mods.iter().position(|m| m.id == id);
                let to = from.and_then(|n| if down { Some(n + 1).filter(|n| *n < self.mods.len()) } else { n.checked_sub(1) });
                if let (Some(from), Some(to)) = (from, to) {
                    self.mods.swap(from, to);
                }
            }
        }
        Reply::Seen
    }

    /// What the page shows now.
    #[must_use]
    pub fn model(&self) -> StartPageModel {
        let part = |(p, def): (&Part, &PartDef)| {
            let seconds = if p.state == PartState::Running { Some(p.done.floor()) } else { p.last };
            PartNow {
                step: STEP.into(),
                id: def.id.clone(),
                label: def.label.clone(),
                without: def.without.clone(),
                can_wait: def.can_wait,
                can_leave: def.can_wait && matches!(p.state, PartState::Missing | PartState::ToCheck | PartState::Failed | PartState::Waiting),
                state: p.state,
                seconds,
                stock: matches!(p.state, PartState::Ready | PartState::ToCheck).then_some(Stock { count: 1, bytes: def.megabytes << 20 }),
                failures: p.failures.iter().map(|line| WorkFailure { step: def.id.clone(), line: line.clone() }).collect(),
            }
        };
        let total = self.work(|_, def| def.seconds).max(f64::MIN_POSITIVE);
        // Not finer than a bar shows: the page is drawn again with every change.
        #[allow(clippy::cast_possible_truncation, reason = "0 to 1")]
        let fraction = ((self.work(|p, _| p.done) / total * 1000.0).floor() / 1000.0) as f32;
        let folder = &self.scene.folders[self.folder];
        StartPageModel {
            title: self.scene.title.clone(),
            version: self.scene.version.clone(),
            play: self.can_play(),
            run: self.run.map(|run| StartRun { fraction, minutes: run.minutes, at_most: false, stopping: run.stopping.is_some() }),
            parts: self.parts.iter().zip(&self.scene.parts).map(part).collect(),
            folders: vec![SetupFolder { step: STEP.into(), label: self.scene.folder_label.clone(), path: folder.path.clone(), lacks: folder.lacks.clone() }],
            mods: StartMods { rows: self.rows(), changed: self.mods != self.saved, prepare: on(&self.mods) != self.prepared.0, locked: false },
            part_by_part: true,
            ..StartPageModel::default()
        }
    }

    fn rows(&self) -> Vec<StartMod> {
        let runs = |id: &str| self.mods.iter().any(|m| m.on && m.id == id);
        let named = |ids: Vec<&String>| ids.into_iter().filter_map(|id| self.scene.def(id)).map(|m| m.name.clone()).collect::<Vec<_>>();
        let row = |(n, row): (usize, &Mod)| {
            let def = self.scene.def(&row.id)?;
            let wins = |other: &&Mod| other.on && self.scene.def(&other.id).is_some_and(|o| o.touches.iter().any(|t| def.touches.contains(t)));
            Some(StartMod {
                id: row.id.clone(),
                name: def.name.clone(),
                version: def.version.clone(),
                about: def.about.clone(),
                files: def.files,
                on: row.on,
                new: row.new,
                missing: false,
                absent: Vec::new(),
                needs: named(def.needs.iter().filter(|id| !runs(id)).collect()),
                refuses: named(def.refuses.iter().filter(|id| runs(id)).collect()),
                loses_to: named(self.mods[n + 1..].iter().filter(wins).map(|m| &m.id).collect()),
                errors: Vec::new(),
                unused: Vec::new(),
                asks: false,
                parts: Vec::new(),
            })
        };
        self.mods.iter().enumerate().filter_map(row).collect()
    }
}
