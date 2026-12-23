//! Which of the listed saves are damaged. The list reads each file's head only, so what is broken behind it shows a moment
//! after the list opens: every file is read whole and checked on the IO pool (`sf_save::is_damaged`, which changes
//! nothing), the top row's first, one file at a time, so a long list of large saves is never in memory together. A
//! verdict holds while the screen is open and the file stays as it is; closing the screen drops the rest, but the check
//! under way can't be stopped inside its read, so the list opened again waits for it before the next. A save that
//! could not be read is not called damaged, and is asked for again when the list is filled again.

use std::collections::{BTreeMap, HashMap};
use std::time::SystemTime;

use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use bevy_tasks::futures_lite::future;
use bevy_tasks::{IoTaskPool, Task, TaskPool};
use sf_save_bevy::sf_save::{SaveFs, is_damaged};
use sf_save_bevy::{SaveConfig, SaveStorage};
use sf_ui_screens::{SaveLoadModel, SaveLoadRow, SaveLoadScreen};

use crate::pictures::SavePicture;

/// One state of one save file: written again, it is another.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Written {
    save: SavePicture,
    at: Option<SystemTime>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    Loads,
    Damaged,
    /// It could not be read.
    Unknown,
}

/// The open screen's checks, and the one under way since before it closed.
#[derive(Resource, Default)]
pub(crate) struct Checks {
    /// By row id, the top row first.
    rows: Vec<(String, Written)>,
    known: HashMap<Written, Verdict>,
    running: Option<(Written, Task<Verdict>)>,
}

impl Checks {
    /// [`arrive`] has rows to check or drop, or a check under way.
    pub(crate) fn pending(&self) -> bool {
        !self.rows.is_empty() || self.running.is_some()
    }

    /// `model` lists the saves of `listed` (those whose head reads): the damaged ones known so far are marked, the others'
    /// turn comes in [`arrive`].
    pub(crate) fn show(&mut self, listed: &BTreeMap<String, SavePicture>, model: &mut SaveLoadModel, fs: &dyn SaveFs) {
        let written = |save: &SavePicture| Written { save: save.clone(), at: fs.modified(&save.path).ok() };
        let ids = model.rows().into_iter().filter_map(|row| if let SaveLoadRow::Entry(id) = row { Some(id) } else { None });
        self.rows = ids.filter_map(|id| Some((id.clone(), written(listed.get(&id)?)))).collect();
        let rows = &self.rows;
        self.known.retain(|w, verdict| *verdict != Verdict::Unknown && rows.iter().any(|(_, r)| r == w));
        for (id, _) in rows.iter().filter(|(_, w)| self.known.get(w) == Some(&Verdict::Damaged)) {
            mark(model, id);
        }
    }
}

fn mark(model: &mut SaveLoadModel, id: &str) {
    if let Some(entry) = model.entries.iter_mut().find(|e| e.id == id) {
        entry.damaged = true;
    }
}

/// A finished check goes into its row and the next one starts; with the screen closed the rest is dropped.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn arrive(mut checks: ResMut<Checks>, storage: Res<SaveStorage>, config: Res<SaveConfig>, mut screens: Query<&mut SaveLoadScreen>) {
    if !checks.pending() {
        return;
    }
    if screens.is_empty() {
        checks.rows.clear();
        checks.known.clear();
    }
    let Checks { rows, known, running } = &mut *checks;
    if let Some((written, mut task)) = running.take() {
        if !task.is_finished() {
            *running = Some((written, task));
            return;
        }
        let verdict = future::block_on(future::poll_once(&mut task)).unwrap_or(Verdict::Unknown);
        // A row that went (all of them: the screen closed), or was written again, meanwhile has no use for it.
        if let Some((id, _)) = rows.iter().find(|(_, w)| *w == written) {
            if verdict == Verdict::Damaged {
                warn!("saves: {} is damaged", written.save.path.display());
                for mut screen in &mut screens {
                    mark(&mut screen.model, id);
                }
            }
            known.insert(written, verdict);
        }
    }
    let Some((_, next)) = rows.iter().find(|(_, w)| !known.contains_key(w)) else { return };
    let (fs, limits, path) = (storage.0.clone(), config.limits, next.save.path.clone());
    let task = IoTaskPool::get_or_init(TaskPool::new).spawn(async move {
        match is_damaged(&*fs, &path, &limits) {
            Ok(true) => Verdict::Damaged,
            Ok(false) => Verdict::Loads,
            Err(_) => Verdict::Unknown,
        }
    });
    *running = Some((next.clone(), task));
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex, MutexGuard};
    use std::thread::{self, ThreadId};
    use std::time::{Duration, Instant};

    use bevy_app::prelude::*;
    use sf_save_bevy::sf_save::{FileKind, ReadSeek, SaveFile, SaveMeta, SaveMode, SaveReason, SaveWriter, SectionFlags, SectionKey, SlotDir, StdFs};
    use sf_save_bevy::{SaveRequest, SaveSession, SfSavePlugin};
    use sf_ui_bevy::{ScreenStackRes, UiRegistryRes};
    use sf_ui_screens::{SaveLoadEvent, SaveLoadMode};

    use super::*;
    use crate::menu::{DeferLoads, OpenSaveLoad};

    /// What the whole-file reads did, and what they shall do.
    #[derive(Default)]
    struct Log {
        reads: Vec<(u64, ThreadId)>,
        /// Writes, renames, removals.
        changes: usize,
        /// Another program holds this save.
        locked: Option<u64>,
        now: usize,
        most: usize,
    }

    #[derive(Clone)]
    struct Spy {
        main: ThreadId,
        log: Arc<Mutex<Log>>,
        /// Held by a test: whole-file reads off its thread wait.
        gate: Arc<Mutex<()>>,
    }
    impl Spy {
        fn log(&self) -> MutexGuard<'_, Log> {
            self.log.lock().unwrap()
        }
        fn change<T>(&self, op: io::Result<T>) -> io::Result<T> {
            self.log().changes += 1;
            op
        }
        /// The saves read off this thread so far, by number.
        fn checked(&self) -> Vec<u64> {
            self.log().reads.iter().filter(|r| r.1 != self.main).map(|r| r.0).collect()
        }
    }

    fn number(path: &Path) -> u64 {
        path.file_name().and_then(|n| n.to_str()?.split('-').next()?.parse().ok()).unwrap()
    }

    impl SaveFs for Spy {
        fn write_synced(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
            self.change(StdFs.write_synced(path, bytes))
        }
        fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
            {
                let mut log = self.log();
                log.reads.push((number(path), thread::current().id()));
                log.now += 1;
                log.most = log.most.max(log.now);
            }
            if thread::current().id() != self.main {
                drop(self.gate.lock().unwrap());
            }
            let mut log = self.log();
            log.now -= 1;
            if log.locked == Some(number(path)) {
                return Err(io::ErrorKind::ResourceBusy.into());
            }
            StdFs.read(path)
        }
        fn open(&self, path: &Path) -> io::Result<Box<dyn ReadSeek>> {
            StdFs.open(path)
        }
        fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
            self.change(StdFs.rename(from, to))
        }
        fn sync_dir(&self, dir: &Path) -> io::Result<()> {
            StdFs.sync_dir(dir)
        }
        fn remove(&self, path: &Path) -> io::Result<()> {
            self.change(StdFs.remove(path))
        }
        fn exists(&self, path: &Path) -> bool {
            StdFs.exists(path)
        }
        fn create_dir_all(&self, dir: &Path) -> io::Result<()> {
            StdFs.create_dir_all(dir)
        }
        fn modified(&self, path: &Path) -> io::Result<SystemTime> {
            StdFs.modified(path)
        }
        fn list(&self, dir: &Path) -> io::Result<Vec<PathBuf>> {
            StdFs.list(dir)
        }
        fn list_dirs(&self, dir: &Path) -> io::Result<Vec<PathBuf>> {
            StdFs.list_dirs(dir)
        }
    }

    /// World 7 with these manual saves, damaged behind the head or not, and a list to open. No pictures.
    fn app(root: &Path, saves: &[(u64, bool)]) -> (App, Spy) {
        for (n, damaged) in saves {
            write(root, *n, *damaged);
        }
        let mut app = App::new();
        let spy = Spy { main: thread::current().id(), log: Arc::default(), gate: Arc::default() };
        app.insert_resource(SaveStorage(Arc::new(spy.clone())));
        app.add_plugins(SfSavePlugin { config: SaveConfig { root: root.to_owned(), background: false, ..SaveConfig::default() } });
        app.init_resource::<UiRegistryRes>().init_resource::<ScreenStackRes>().add_message::<SaveLoadEvent>();
        crate::menu::add(&mut app);
        // Systems on the test's thread: what runs elsewhere is a task.
        app.edit_schedule(Update, |s| {
            s.set_executor(bevy_ecs::schedule::SingleThreadedExecutor::new());
        });
        app.world_mut().resource_mut::<SaveSession>().world_id = 7;
        app.update();
        (app, spy)
    }

    fn path(root: &Path, n: u64) -> PathBuf {
        SlotDir::world(root, SaveMode::Single, 7).path_of(n, SaveReason::Manual)
    }

    fn write(root: &Path, n: u64, damaged: bool) {
        let meta = SaveMeta { world_id: 7, save_id: u128::from(n), sequence: n, ..SaveMeta::default() };
        let mut file = SaveWriter::new(FileKind::World, &meta);
        file.add(SectionKey::new("zz", "things").unwrap(), 1, SectionFlags::default(), &[7; 5000]).unwrap();
        let mut bytes = file.finish();
        if damaged {
            *bytes.last_mut().unwrap() ^= 1;
        }
        assert_eq!(SaveFile::open(bytes.clone()).unwrap().verify().len(), usize::from(damaged), "the head is whole");
        std::fs::create_dir_all(path(root, n).parent().unwrap()).unwrap();
        std::fs::write(path(root, n), bytes).unwrap();
    }

    fn open(app: &mut App) {
        app.world_mut().write_message(OpenSaveLoad(SaveLoadMode::Load));
        app.update();
    }

    /// Saves; the list is filled again in the frame after.
    fn save(app: &mut App, request: SaveRequest) {
        app.world_mut().write_message(request);
        app.update();
        app.update();
    }

    fn until(app: &mut App, done: impl Fn(&App) -> bool) {
        let t = Instant::now();
        while !done(app) {
            assert!(t.elapsed() < Duration::from_secs(30));
            thread::sleep(Duration::from_millis(1));
            app.update();
        }
    }

    /// Updates until every row's verdict is there.
    fn settle(app: &mut App) {
        until(app, |app| {
            let checks = app.world().resource::<Checks>();
            checks.running.is_none() && !checks.rows.is_empty()
        });
    }

    /// The rows marked damaged, by the saves' numbers.
    fn marked(app: &mut App) -> Vec<u64> {
        let screen = app.world_mut().query::<&SaveLoadScreen>().single(app.world()).unwrap();
        let mut out: Vec<u64> = screen.model.entries.iter().filter(|e| e.damaged).map(|e| number(Path::new(&e.id))).collect();
        out.sort_unstable();
        out
    }

    fn close(app: &mut App) {
        let screen = app.world_mut().query_filtered::<Entity, With<SaveLoadScreen>>().single(app.world()).unwrap();
        app.world_mut().despawn(screen);
        app.insert_resource(ScreenStackRes::default());
        app.update();
    }

    #[test]
    fn a_save_damaged_past_its_header_is_marked_after_a_moment() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, spy) = app(dir.path(), &[(1, true), (2, false), (3, true), (4, false)]);
        let files = |n: u64| std::fs::read(path(dir.path(), n)).unwrap();
        let before = [1, 2, 3, 4].map(files);
        let gate = spy.gate.lock().unwrap();
        open(&mut app);
        for _ in 0..5 {
            app.update();
        }
        assert_eq!(marked(&mut app), [0; 0], "the list is there before the checks");
        drop(gate);
        settle(&mut app);
        assert_eq!((marked(&mut app), spy.checked()), (vec![1, 3], vec![4, 3, 2, 1]), "from the top");
        let (most, changes) = {
            let log = spy.log();
            (log.most, log.changes)
        };
        assert_eq!((most, changes), (1, 0), "one file at a time, and only read");
        assert_eq!([1, 2, 3, 4].map(files), before);

        // Another save fills the list again: what is known stays, only the new file is checked.
        save(&mut app, SaveRequest::slot(SaveReason::Manual));
        assert_eq!(marked(&mut app), [1, 3], "never gone in between");
        settle(&mut app);
        assert_eq!((marked(&mut app), spy.checked()[4..].to_vec()), (vec![1, 3], vec![5]));
        // A good one over a damaged one: the mark goes with the file it was for.
        save(&mut app, SaveRequest::to_path(path(dir.path(), 3)));
        assert_eq!(marked(&mut app), [1]);
        settle(&mut app);
        assert_eq!((marked(&mut app), spy.checked()[5..].to_vec()), (vec![1], vec![3]));
        close(&mut app);

        // The front end's list; opened again, everything is checked again.
        app.insert_resource(DeferLoads);
        write(dir.path(), 2, true);
        open(&mut app);
        settle(&mut app);
        assert_eq!(marked(&mut app), [1, 2]);
    }

    /// Nobody knows about a save another program holds; it is checked when the list is filled again. A newer version's save
    /// is no damaged one.
    #[test]
    fn a_locked_or_newer_save_is_not_marked() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), 3, true);
        let mut newer = std::fs::read(path(dir.path(), 3)).unwrap();
        newer[4] = u8::MAX;
        std::fs::write(path(dir.path(), 3), newer).unwrap();
        let (mut app, spy) = app(dir.path(), &[(1, true), (2, true)]);
        spy.log().locked = Some(2);
        open(&mut app);
        settle(&mut app);
        assert_eq!(marked(&mut app), [1]);
        spy.log().locked = None;
        save(&mut app, SaveRequest::slot(SaveReason::Manual));
        settle(&mut app);
        assert_eq!(marked(&mut app), [1, 2]);
    }

    /// Closed and opened again while a large save is still being read: never a second one beside it.
    #[test]
    fn reopening_the_list_waits_for_the_check_under_way() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, spy) = app(dir.path(), &[(1, false), (2, true), (3, true)]);
        let gate = spy.gate.lock().unwrap();
        open(&mut app);
        until(&mut app, |_| spy.checked() == [3]);
        for _ in 0..4 {
            close(&mut app);
            open(&mut app);
            for _ in 0..20 {
                thread::sleep(Duration::from_millis(1));
                app.update();
            }
        }
        assert_eq!((spy.checked(), spy.log().now), (vec![3], 1), "one at a time");
        drop(gate);
        settle(&mut app);
        assert_eq!((marked(&mut app), spy.checked(), spy.log().most), (vec![2, 3], vec![3, 2, 1], 1), "its verdict still counts");
    }

    #[test]
    fn closing_the_list_stops_the_checks() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, spy) = app(dir.path(), &[(1, true), (2, true), (3, true)]);
        let gate = spy.gate.lock().unwrap();
        open(&mut app);
        until(&mut app, |_| spy.checked() == [3]);
        close(&mut app);
        drop(gate);
        for _ in 0..50 {
            thread::sleep(Duration::from_millis(1));
            app.update();
        }
        assert_eq!(spy.checked(), [3], "the one under way ends, no other starts");
        let checks = app.world().resource::<Checks>();
        assert!(checks.rows.is_empty() && checks.known.is_empty() && checks.running.is_none());
    }
}
