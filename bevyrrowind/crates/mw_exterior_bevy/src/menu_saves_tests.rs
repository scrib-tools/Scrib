//! Continue's line and picture over made-up saves, through the real menu (the main menu's test app).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant, SystemTime};

use bevy::ecs::message::Messages;
use bevy::prelude::*;
use sf_save_bevy::sf_save::{Limits, ReadSeek, SaveFile, SaveFs, SaveReason, SectionFlags, StdFs, read_meta, verifies};
use sf_save_bevy::{Picture, SaveConfig, SaveDisplay, SaveDone, SavePictures, SaveRequest, SaveSession, SaveStorage, SfSavePlugin};
use sf_tunables_bevy::{SetBy, Tunables, Value};
use sf_ui_screens::{MainMenuEntry, MainMenuFocus, MainMenuParts, SaveLoadChoice, SaveLoadEvent, SaveLoadScreen};

use crate::main_menu::tests::{choose, menu, release_with, temp_root};
use crate::main_menu::{CONTINUE, LOAD, MAIN_MENU, NEW_GAME, OPTIONS, QUIT};
use crate::pause_menu::OPTIONS as OPTIONS_SCREEN;
use crate::pause_menu::tests::{frames, open, tap};

const ALL: [&str; 5] = [CONTINUE, NEW_GAME, LOAD, OPTIONS, QUIT];

/// One made-up save: where, on which day, and a picture of one grey.
struct Made(&'static str, f64, Option<u8>);

/// Manual saves of one playthrough, oldest first, written into `root` by an earlier run.
fn play(root: &Path, saves: &[Made]) -> Vec<PathBuf> {
    let mut app = App::new();
    app.add_plugins(SfSavePlugin { config: SaveConfig { root: root.to_path_buf(), background: false, ..default() } })
        .insert_resource(sf_world_bevy::WorldOverlay::default())
        .insert_resource(sf_sky_bevy::GameClock::default());
    mw_saves_bevy::register(&mut app);
    // The tunables' values are in after the first update.
    app.update();
    let mut p = app.world_mut().resource_mut::<SavePictures>();
    (p.on, p.color_bits, p.wait) = (true, 8, Duration::from_secs(3600));
    let mut save = |Made(place, days, shade): &Made| {
        app.insert_resource(SaveDisplay { location_label: (*place).into(), game_days: *days, ..default() });
        app.world_mut().resource_mut::<SaveSession>().play_time = Duration::from_mins(62);
        app.world_mut().resource_mut::<SavePictures>().set_source(shade.is_some());
        app.world_mut().write_message(SaveRequest::slot(SaveReason::Manual));
        app.update();
        if let Some(c) = shade {
            let mut p = app.world_mut().resource_mut::<SavePictures>();
            let ask = p.take_ask().expect("asked");
            p.answer(ask.id, Picture::new(64, 36, [*c, *c, *c, 255].repeat(64 * 36)));
            app.update();
        }
        let done: Vec<_> = app.world_mut().resource_mut::<Messages<SaveDone>>().drain().collect();
        done[0].0.as_ref().expect("saved").path.clone()
    };
    saves.iter().map(&mut save).collect()
}

fn set(app: &mut App, name: &str, value: Value) {
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let id = tunables.id(name).unwrap_or_else(|| panic!("no tunable {name}"));
    tunables.set_noted(id, value, SetBy::User, None).expect("in range");
}

fn modern(app: &mut App) {
    set(app, "ui.main_menu.look", Value::Str("modern".into()));
}

/// The modern menu over `root`, pictures switched as given.
fn start(root: &Path, pictures: bool) -> App {
    release_with(root, |app| {
        modern(app);
        set(app, "save.thumbnail.on", Value::Bool(pictures));
    })
}

fn entry(app: &mut App, id: &str) -> Option<MainMenuEntry> {
    menu(app).model.entry(id).cloned()
}

fn line(app: &mut App) -> String {
    entry(app, CONTINUE).expect("Continue").detail
}

/// Updates until `done`, at most a while.
fn until(app: &mut App, what: &str, mut done: impl FnMut(&mut App) -> bool) {
    let t = Instant::now();
    while !done(app) {
        assert!(t.elapsed() < Duration::from_secs(30), "{what}");
        frames(app, 1);
        thread::sleep(Duration::from_millis(1));
    }
    frames(app, 1);
}

/// The grey the menu's picture part shows; `None` while it is hidden.
fn pictured(app: &mut App) -> Option<u8> {
    let part = app.world_mut().query::<&MainMenuParts>().single(app.world()).expect("the menu is drawn").picture();
    if app.world().get::<Node>(part).expect("a node").display == Display::None {
        return None;
    }
    let image = &app.world().get::<ImageNode>(part).expect("an image").image;
    app.world().resource::<Assets<Image>>().get(image).expect("there").data.as_ref().expect("pixels").first().copied()
}

/// Continue names the newest save as the list words it, and shows its picture while it has the focus, by keys, and not
/// under another entry or the quit question.
#[test]
fn continue_names_and_pictures_the_newest_save() {
    let root = temp_root("line");
    play(&root, &[Made("Old Mill", 0.5, Some(40)), Made("Grey Harbour", 1.0 + 19.0 / 24.0, Some(200))]);
    let mut app = start(&root, true);
    assert_eq!(menu(&mut app).model.ids(), ALL);
    let line = line(&mut app);
    let parts: Vec<&str> = line.split(" · ").collect();
    assert_eq!(parts.len(), 3, "place, date, time played: {line}");
    assert_eq!(parts[0], "Grey Harbour");
    assert!(parts[1].starts_with("Day 2 - ") && parts[1].ends_with(" 7 p.m."), "{line}");
    assert!(parts[2].starts_with("Played 1 h 2 min"), "{line}");
    until(&mut app, "the picture", |app| pictured(app).is_some());
    assert_eq!(pictured(&mut app), Some(200));

    // The same date as the list's row for it, the same time played as among its facts.
    choose(&mut app, LOAD);
    frames(&mut app, 3);
    let list = app.world_mut().query::<&SaveLoadScreen>().single(app.world()).expect("the list").model.clone();
    let row = list.entries.iter().find(|e| e.title == "Grey Harbour").expect("listed");
    assert!(row.subtitle.contains(parts[1]), "{} / {line}", row.subtitle);
    assert!(row.facts.iter().any(|(_, value)| parts[2].ends_with(value.as_str())), "{:?} / {line}", row.facts);
    tap(&mut app, KeyCode::Escape);

    tap(&mut app, KeyCode::ArrowDown);
    assert_eq!(menu(&mut app).focus(), &MainMenuFocus::Entry(NEW_GAME.into()));
    assert_eq!(pictured(&mut app), None, "New game has none");
    tap(&mut app, KeyCode::ArrowUp);
    assert_eq!(pictured(&mut app), Some(200));
    choose_quit(&mut app);
    assert_eq!(pictured(&mut app), None, "Quit asks");
    let _ = std::fs::remove_dir_all(&root);
}

/// Down to Quit and Enter: it asks.
fn choose_quit(app: &mut App) {
    for _ in 0..4 {
        tap(app, KeyCode::ArrowDown);
    }
    tap(app, KeyCode::Enter);
    assert!(menu(app).asking_quit());
}

/// No picture with the option off, and it follows the option; a save without one shows none.
#[test]
fn the_picture_follows_its_option_and_its_save() {
    let root = temp_root("option");
    play(&root, &[Made("Grey Harbour", 1.0, Some(200))]);
    let mut app = start(&root, false);
    frames(&mut app, 20);
    assert!(entry(&mut app, CONTINUE).is_some_and(|e| e.picture.is_none() && !e.detail.is_empty()));
    set(&mut app, "save.thumbnail.on", Value::Bool(true));
    until(&mut app, "the picture", |app| pictured(app) == Some(200));
    set(&mut app, "save.thumbnail.on", Value::Bool(false));
    frames(&mut app, 3);
    assert_eq!(pictured(&mut app), None);

    let _ = std::fs::remove_dir_all(&root);

    play(&root, &[Made("Grey Harbour", 1.0, Some(200)), Made("Old Mill", 2.0, None)]);
    let mut app = start(&root, true);
    assert!(line(&mut app).starts_with("Old Mill"));
    frames(&mut app, 20);
    assert_eq!(pictured(&mut app), None, "not an older save's");
    let _ = std::fs::remove_dir_all(&root);
}

/// A damaged newest save is not promised: the line and picture are of the one before it, which is what Continue opens.
/// The damage is past the part a list reads. With none that loads the entries stay, without a line.
#[test]
fn a_damaged_newest_save_is_not_named() {
    let root = temp_root("named");
    let saves = play(&root, &[Made("Old Mill", 0.5, Some(40)), Made("Grey Harbour", 1.0, Some(200))]);
    // One section of the world is bad: what a list reads, the place among it, is whole.
    let mut bytes = std::fs::read(&saves[1]).expect("the save");
    let bad = {
        let file = SaveFile::open(bytes.clone()).expect("whole");
        let of_the_world = file.entries().iter().skip(1).find(|e| e.stored_len > 0 && !e.flags.contains(SectionFlags::OPTIONAL)).expect("a section");
        let stored = file.stored(&of_the_world.key).expect("its bytes").to_vec();
        bytes.windows(stored.len()).rposition(|w| w == stored).expect("in the file")
    };
    bytes[bad] ^= 0xff;
    std::fs::write(&saves[1], &bytes).expect("damage the save");
    let (_, meta) = read_meta(&mut io::Cursor::new(&bytes), &Limits::default()).expect("a list reads it");
    assert_eq!(meta.location_label, "Grey Harbour");
    assert!(!verifies(&StdFs, &saves[1]));
    let mut app = start(&root, true);
    assert!(line(&mut app).starts_with("Old Mill"), "{}", line(&mut app));
    until(&mut app, "the picture", |app| pictured(app).is_some());
    assert_eq!(pictured(&mut app), Some(40));
    tap(&mut app, KeyCode::Enter);
    frames(&mut app, 3);
    let opened = app.world().resource::<SaveSession>().last_path.clone();
    assert_eq!(opened.as_ref(), Some(&saves[0]), "what the line said");

    std::fs::write(&saves[0], b"not a save").expect("damage the save");
    let mut app = start(&root, true);
    let menu = menu(&mut app);
    assert_eq!(menu.model.ids(), ALL);
    assert_eq!(menu.model.entry(CONTINUE).map(|e| e.detail.as_str()), Some(""));
    let _ = std::fs::remove_dir_all(&root);
}

/// Deleting the newest save in the list: line and picture are the next one's once it closes; the last one deleted, Continue
/// and Load go.
#[test]
fn a_delete_changes_what_continue_says() {
    let root = temp_root("delete");
    let saves = play(&root, &[Made("Old Mill", 0.5, Some(40)), Made("Grey Harbour", 1.0, Some(200))]);
    let mut app = start(&root, true);
    until(&mut app, "the picture", |app| pictured(app) == Some(200));
    let delete = |app: &mut App, path: &Path| {
        choose(app, LOAD);
        frames(app, 3);
        let screen = app.world_mut().query_filtered::<Entity, With<SaveLoadScreen>>().single(app.world()).expect("the list");
        let list = &app.world().resource::<mw_saves_bevy::menu::SaveList>().0;
        let id = list.iter().find(|(_, p)| *p == path).map(|(id, _)| id.clone()).expect("listed");
        app.world_mut().write_message(SaveLoadEvent { screen, choice: SaveLoadChoice::Delete(id) });
        frames(app, 2);
        assert!(!path.exists());
        tap(app, KeyCode::Escape);
        frames(app, 2);
    };
    delete(&mut app, &saves[1]);
    assert!(line(&mut app).starts_with("Old Mill"), "{}", line(&mut app));
    until(&mut app, "the picture", |app| pictured(app) == Some(40));
    delete(&mut app, &saves[0]);
    assert_eq!(menu(&mut app).model.ids(), [NEW_GAME, OPTIONS, QUIT]);
    assert_eq!(pictured(&mut app), None);
    let _ = std::fs::remove_dir_all(&root);
}

/// A disk that answers only once let go, and which threads asked it.
#[derive(Default)]
struct Slow {
    go: Mutex<bool>,
    went: Condvar,
    asked: Mutex<Vec<ThreadId>>,
    /// Those that asked for what is in a file.
    read: Mutex<Vec<ThreadId>>,
}

impl Slow {
    fn wait(&self) {
        self.asked.lock().unwrap().push(thread::current().id());
        let mut go = self.go.lock().unwrap();
        let t = Instant::now();
        while !*go {
            assert!(t.elapsed() < Duration::from_secs(30), "never let go");
            go = self.went.wait_timeout(go, Duration::from_millis(100)).unwrap().0;
        }
    }

    fn let_go(&self) {
        *self.go.lock().unwrap() = true;
        self.went.notify_all();
    }
}

struct SlowFs(Arc<Slow>);

impl SaveFs for SlowFs {
    fn write_synced(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        StdFs.write_synced(path, bytes)
    }
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.0.read.lock().unwrap().push(thread::current().id());
        self.0.wait();
        StdFs.read(path)
    }
    fn open(&self, path: &Path) -> io::Result<Box<dyn ReadSeek>> {
        self.0.read.lock().unwrap().push(thread::current().id());
        self.0.wait();
        StdFs.open(path)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        StdFs.rename(from, to)
    }
    fn sync_dir(&self, dir: &Path) -> io::Result<()> {
        StdFs.sync_dir(dir)
    }
    fn remove(&self, path: &Path) -> io::Result<()> {
        StdFs.remove(path)
    }
    fn exists(&self, path: &Path) -> bool {
        self.0.wait();
        StdFs.exists(path)
    }
    fn create_dir_all(&self, dir: &Path) -> io::Result<()> {
        StdFs.create_dir_all(dir)
    }
    fn modified(&self, path: &Path) -> io::Result<SystemTime> {
        StdFs.modified(path)
    }
    fn list(&self, dir: &Path) -> io::Result<Vec<PathBuf>> {
        self.0.wait();
        StdFs.list(dir)
    }
    fn list_dirs(&self, dir: &Path) -> io::Result<Vec<PathBuf>> {
        self.0.wait();
        StdFs.list_dirs(dir)
    }
}

/// The modern menu over a slow disk, waiting `wait_s` for it.
fn start_slow(root: &Path, wait_s: f64) -> (App, Arc<Slow>) {
    let slow = Arc::new(Slow::default());
    let app = start_over(&slow, root, wait_s, modern);
    (app, slow)
}

fn start_over(slow: &Arc<Slow>, root: &Path, wait_s: f64, look: impl Fn(&mut App)) -> App {
    release_with(root, |app| {
        look(app);
        app.insert_resource(SaveStorage(Arc::new(SlowFs(slow.clone()))));
        app.world_mut().resource_mut::<SaveConfig>().background = true;
        set(app, "save.thumbnail.on", Value::Bool(true));
        // Systems on the test's thread: what runs elsewhere is a task.
        app.edit_schedule(Update, |s| {
            s.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new());
        });
        set(app, "ui.main_menu.wait_s", Value::Float(wait_s));
    })
}

/// The classic look: every entry is there at once, by the files' names; no save is opened on the frame, and none at all before
/// Continue is chosen, which passes a damaged newest one over. A look chosen meanwhile keeps the entries and the focus.
#[test]
fn the_classic_entries_are_there_at_once() {
    let root = temp_root("classic");
    let saves = play(&root, &[Made("Old Mill", 0.5, None), Made("Grey Harbour", 1.0, Some(200))]);
    std::fs::write(&saves[1], b"not a save").expect("damage the save");
    let slow = Arc::new(Slow::default());
    slow.let_go();
    let mut app = start_over(&slow, &root, 10.0, |app| set(app, "ui.main_menu.look", Value::Str("classic".into())));
    assert_eq!(menu(&mut app).model.ids(), ALL);
    assert!(slow.read.lock().unwrap().is_empty(), "names only");

    tap(&mut app, KeyCode::ArrowDown);
    modern(&mut app);
    until(&mut app, "the line", |app| {
        assert_eq!(menu(app).model.ids(), ALL, "the entries stay");
        !line(app).is_empty()
    });
    assert!(line(&mut app).starts_with("Old Mill"), "what Continue opens");
    set(&mut app, "ui.main_menu.look", Value::Str("classic".into()));
    frames(&mut app, 3);
    assert_eq!((menu(&mut app).model.ids(), pictured(&mut app)), (ALL.map(String::from).to_vec(), None));
    assert_eq!(menu(&mut app).focus(), &MainMenuFocus::Entry(NEW_GAME.into()));

    assert!(!slow.read.lock().unwrap().contains(&thread::current().id()), "off the frame");
    tap(&mut app, KeyCode::ArrowUp);
    tap(&mut app, KeyCode::Enter);
    until(&mut app, "the save before it", |app| app.world().resource::<SaveSession>().last_path.as_ref() == Some(&saves[0]));

    // A backup alone is a save too.
    let bak = saves[0].with_extension("sfsave.bak");
    std::fs::rename(&saves[0], &bak).expect("only the backup is left");
    std::fs::remove_file(&saves[1]).expect("deleted");
    let mut app = start_over(&slow, &root, 10.0, |app| set(app, "ui.main_menu.look", Value::Str("classic".into())));
    assert_eq!(menu(&mut app).model.ids(), ALL);
    std::fs::copy(&bak, &saves[1]).expect("a second save");

    // Every save gone while the list is open: the entries follow when it closes.
    let mut app = start_over(&slow, &root, 10.0, |app| set(app, "ui.main_menu.look", Value::Str("classic".into())));
    choose(&mut app, LOAD);
    frames(&mut app, 3);
    for file in std::fs::read_dir(saves[0].parent().expect("its folder")).expect("read") {
        std::fs::remove_file(file.expect("a file").path()).expect("deleted");
    }
    tap(&mut app, KeyCode::Escape);
    frames(&mut app, 2);
    assert_eq!(menu(&mut app).model.ids(), [NEW_GAME, OPTIONS, QUIT]);
    let _ = std::fs::remove_dir_all(&root);
}

/// The saves are read off the frame. Until they are, the menu shows no entry rather than one that moves; then all come at
/// once with Continue focused.
#[test]
fn the_entries_come_together_and_nothing_is_read_on_the_frame() {
    let root = temp_root("slow");
    play(&root, &[Made("Grey Harbour", 1.0, Some(200))]);
    let (mut app, slow) = start_slow(&root, 10.0);
    frames(&mut app, 5);
    assert!(menu(&mut app).model.ids().is_empty(), "not known yet");
    assert!(open(&app, MAIN_MENU));
    slow.let_go();
    until(&mut app, "the entries", |app| {
        let ids = menu(app).model.ids();
        assert!(ids.is_empty() || ids == ALL, "never some of them: {ids:?}");
        !ids.is_empty()
    });
    assert_eq!(menu(&mut app).focus(), &MainMenuFocus::Entry(CONTINUE.into()));
    until(&mut app, "the picture", |app| pictured(app) == Some(200));
    let asked = slow.asked.lock().unwrap();
    assert!(!asked.is_empty() && !asked.contains(&thread::current().id()), "off the frame");
    drop(asked);
    let _ = std::fs::remove_dir_all(&root);
}

/// Past the wait the other entries show. A late Continue takes the focus from a player who did nothing, never from one who
/// moved (even back) or opened something.
#[test]
fn a_late_continue_takes_no_focus_from_the_player() {
    let root = temp_root("focus");
    play(&root, &[Made("Grey Harbour", 1.0, None)]);
    let entry = |id: &str| MainMenuFocus::Entry(id.into());
    let cases: [(&[KeyCode], &str); 4] = [
        (&[], CONTINUE),
        (&[KeyCode::ArrowDown], OPTIONS),
        (&[KeyCode::ArrowDown, KeyCode::ArrowUp], NEW_GAME),
        (&[KeyCode::ArrowDown, KeyCode::Enter], OPTIONS),
    ];
    for (keys, kept) in cases {
        let (mut app, slow) = start_slow(&root, 0.0);
        until(&mut app, "the entries that are known", |app| !menu(app).model.ids().is_empty());
        assert_eq!(menu(&mut app).model.ids(), [NEW_GAME, OPTIONS, QUIT]);
        assert_eq!(menu(&mut app).focus(), &entry(NEW_GAME));
        for key in keys {
            tap(&mut app, *key);
        }
        slow.let_go();
        until(&mut app, "Continue", |app| menu(app).model.ids() == ALL);
        assert_eq!(menu(&mut app).focus(), &entry(kept), "{keys:?}");
        assert_eq!(open(&app, OPTIONS_SCREEN), keys.contains(&KeyCode::Enter), "{keys:?}");
        assert!(line(&mut app).starts_with("Grey Harbour"));
    }
    let _ = std::fs::remove_dir_all(&root);
}
