//! The main menu and the pause menu, with the real keys and the pad.

use std::path::Path;

use bevy::app::AppExit;
use bevy::window::{CursorOptions, PrimaryWindow};
use sf_app_bevy::AppPhase;
use sf_app_bevy::bevy_state::prelude::State;
use sf_combat_bevy::Combatant;
use sf_interaction_bevy::{DoorRest, Doors, LightRest, Lights};
use sf_rpg::rules::DialogueTick;
use sf_sample::{Creature, Searched, Standing, Story};
use sf_save_bevy::{SaveConfig, SaveSession};
use sf_ui_bevy::ScreenStackRes;
use sf_ui_screens::{MainMenuScreen, PauseMenuScreen, SaveLoadScreen, SheetScreen};
use sf_world::PlacementId;

use super::death::at_the_brute;
use super::save::{files, yard};
use super::*;

const BRUTE: Vec3 = Vec3::new(0.0, 0.0, -22.0);

impl Run {
    fn at_menu(folder: &Path, content: Content) -> Self {
        let mut run = Self::opened(content, Some(folder), true);
        run.app.world_mut().resource_mut::<SaveConfig>().background = false;
        run.frames(30);
        run
    }

    pub(super) fn phase(&self) -> AppPhase {
        *self.app.world().resource::<State<AppPhase>>().get()
    }

    pub(super) fn open(&self, screen: &str) -> bool {
        self.app.world().resource::<ScreenStackRes>().0.is_open(screen)
    }

    /// The main menu's entries.
    fn entries(&mut self) -> Vec<String> {
        let world = self.app.world_mut();
        world.query::<&MainMenuScreen>().single(world).expect("one main menu").model.ids()
    }

    pub(super) fn taps(&mut self, keys: &[KeyCode]) {
        for key in keys {
            self.tap(*key);
        }
    }

    /// Esc, `down` entries further, and yes to its question.
    fn leave_by(&mut self, down: usize) {
        self.tap(KeyCode::Escape);
        assert!(self.open("pause"));
        self.taps(&vec![KeyCode::ArrowDown; down]);
        self.tap(KeyCode::Enter);
        self.taps(&[KeyCode::ArrowLeft, KeyCode::Enter]);
        self.frames(10);
    }

    fn leave_to_menu(&mut self) {
        self.leave_by(4);
        assert_eq!(self.phase(), AppPhase::Frontend);
        assert!(self.open("main_menu") && !self.open("pause") && !self.open("hud"));
    }

    /// Everything of a game that play changes.
    fn game(&mut self) -> String {
        let (feet, things, story) = (self.feet(), self.things(), self.app.world().resource::<Story>().save(DialogueTick(0)));
        let world = self.app.world_mut();
        let lit: Vec<_> = world.resource::<Lights>().iter().map(|(p, l)| (p, l.state)).collect();
        let shut: Vec<_> = world.resource::<Doors>().iter().map(|(p, d)| (p, d.state.open)).collect();
        let mut bodies: Vec<_> = world.query::<(&Transform, &Combatant)>().iter(world).map(|(t, c)| format!("{:.1} {:?}", t.translation, c.fighter.vitals)).collect();
        bodies.sort();
        let mut people: Vec<_> = world.query::<(&Standing, &Transform)>().iter(world).map(|(p, t)| format!("{} {:.2}", p.id, t.rotation)).collect();
        people.sort();
        // As a save holds it: the quest log's revision is another number in every game and no part of what is played.
        let story = sf_save::encode(&story);
        format!("{feet:.1} {things:?} {story:?} {lit:?} {shut:?} {bodies:?} {people:?}")
    }

    fn walks(&mut self) -> bool {
        let from = self.feet();
        self.until(&[KeyCode::KeyS], 60, |r| r.feet().distance(from) > 0.5)
    }
}

#[test]
fn behind_the_first_menu_nothing_acts_and_new_game_starts() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut run = Run::at_menu(folder.path(), at_the_brute(3.0));
    assert_eq!((run.phase(), run.entries()), (AppPhase::Frontend, vec!["new".to_owned(), "options".to_owned(), "quit".to_owned()]));
    let before = run.game();
    run.taps(&[KeyCode::KeyW, KeyCode::KeyE, KeyCode::KeyI, KeyCode::Space, KeyCode::Escape]);
    run.mouse(true);
    run.frames(1200);
    run.mouse(false);
    assert_eq!(run.told(KeyCode::F5), "You cannot save now");
    assert_eq!(run.told(KeyCode::F9), "There is no save to load");
    assert_eq!(run.game(), before);
    assert!(run.phase() == AppPhase::Frontend && !run.open("hud") && files(folder.path()).is_empty());

    run.tap(KeyCode::Enter);
    assert!(run.phase() == AppPhase::InGame && run.open("hud") && !run.menu_open());
    let player = run.player;
    assert!(run.until(&[], 3600, |r| r.health(player) < r.app.world().get::<Combatant>(player).expect("it fights").fighter.vitals.health.max), "the brute stands still");
}

#[test]
fn a_new_game_has_nothing_of_the_old_one_and_leaves_its_saves_alone() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut run = Run::at_menu(folder.path(), yard(&[]));
    run.tap(KeyCode::Enter);
    run.frames(60);
    let first = run.game();
    let chances = run.app.world().resource::<Searched>().clone();
    run.app.world_mut().resource_mut::<Searched>().done.insert(PlacementId(7));

    run.taps(&[KeyCode::KeyE, KeyCode::KeyI, KeyCode::Enter, KeyCode::KeyI]);
    let post = run.creature(Vec3::new(-2.5, 0.0, -1.0));
    run.app.world_mut().get_mut::<Combatant>(post).expect("it fights").fighter.vitals.health.cur = 0.0;
    let world = run.app.world_mut();
    let lamps: Vec<_> = world.resource::<Lights>().iter().map(|(placement, l)| LightRest { placement, lit: !l.state.lit }).collect();
    let doors: Vec<_> = world.resource::<Doors>().iter().map(|(placement, _)| DoorRest { placement, open: true, sign: 1 }).collect();
    assert!(!lamps.is_empty() && !doors.is_empty());
    world.write_message_batch(lamps);
    world.write_message_batch(doors);
    assert!(run.until(&[KeyCode::KeyA], 60, |r| r.feet().x < -1.0));
    assert!(run.until(&[KeyCode::KeyW, KeyCode::KeyD], 240, |r| r.prompt().is_some_and(|p| p.1.starts_with("Talk"))), "at {}", run.feet());
    run.taps(&[KeyCode::KeyE, KeyCode::Escape]);
    assert!(run.remembers() && !run.menu_open());
    let played = run.game();
    assert_eq!(run.told(KeyCode::F5), "Saved");

    run.leave_to_menu();
    assert_eq!(run.entries(), ["continue", "new", "load", "options", "quit"]);
    let old: Vec<_> = files(folder.path()).into_iter().map(|p| (std::fs::read(&p).expect("it is read"), p)).collect();
    assert_eq!(old.len(), 2, "the quicksave and the one made on leaving");
    run.taps(&[KeyCode::ArrowDown, KeyCode::Enter]);
    run.frames(60);
    assert_eq!((run.phase(), run.app.world().resource::<SaveSession>().world_id), (AppPhase::InGame, 0));
    let again = run.game();
    assert_ne!(first, played);
    assert_eq!(again, first);
    let now = run.app.world().resource::<Searched>();
    assert!(now.done.is_empty() && now.seed != chances.seed, "another game finds other things: {now:?}");
    assert_eq!(run.told(KeyCode::F5), "Saved");
    assert!(old.iter().all(|(bytes, path)| std::fs::read(path).expect("it is still there") == *bytes));
    let new = files(folder.path()).into_iter().find(|p| old.iter().all(|(_, o)| o != p)).expect("a new file");
    assert!(old.iter().all(|(_, o)| o.parent() != new.parent()), "the same playthrough");
    assert!(run.walks());
}

#[test]
fn a_fight_stands_still_in_the_pause_and_continue_goes_on_from_it() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut run = Run::at_home(folder.path(), at_the_brute(6.0));
    assert_eq!(run.phase(), AppPhase::InGame, "a level that is named starts at once");
    let (player, brute) = (run.player, run.creature(BRUTE));
    let full = run.health(player);
    assert!(run.until(&[], 7200, |r| r.health(player) < full), "it does not hit");
    run.tap(KeyCode::Escape);
    let (health, at, feet) = (run.health(player), run.at(brute), run.feet());
    run.key(KeyCode::KeyW, true);
    run.frames(600);
    run.key(KeyCode::KeyW, false);
    assert!(run.open("pause") && run.at(brute) == at && run.feet() == feet && run.health(player).to_bits() == health.to_bits());
    run.tap(KeyCode::Escape);
    assert!(!run.menu_open() && run.health(player) > 0.0);

    run.leave_to_menu();
    let (health, feet) = (run.health(run.player), run.feet());
    run.frames(1200);
    assert_eq!(run.health(run.player).to_bits(), health.to_bits());
    assert_eq!(run.told(KeyCode::Enter), "Loaded");
    assert!(run.phase() == AppPhase::InGame && run.open("hud") && !run.menu_open());
    assert!((run.health(run.player) - health).abs() < 1e-3 && run.feet().distance(feet) < 0.1, "at {}, not {feet}", run.feet());
    let world = run.app.world_mut();
    assert_eq!(world.query::<&Creature>().iter(world).count(), 3, "one body each");
}

#[test]
fn escape_closes_the_open_window_first_and_the_pad_pauses_too() {
    let mut run = Run::start();
    run.tap(KeyCode::KeyI);
    assert!(run.open("items"));
    run.tap(KeyCode::Escape);
    assert!(!run.menu_open(), "the list is closed, and nothing opened");
    run.tap(KeyCode::Escape);
    assert!(run.open("pause"));
    run.tap(KeyCode::KeyI);
    let world = run.app.world_mut();
    assert_eq!(world.query::<&SheetScreen>().iter(world).count(), 0, "no list over the pause");
    // Without a folder there are no saves, and no main menu.
    assert_eq!(world.query::<&PauseMenuScreen>().single(world).expect("one").model.entries.len(), 3);
    run.tap(KeyCode::Escape);
    assert!(!run.menu_open() && run.walks());

    run.frames(60);
    run.pad(GamepadButton::Start);
    assert!(run.open("pause"));
    let feet = run.feet();
    run.pad(GamepadButton::South);
    assert!(!run.menu_open());
    run.frames(20);
    assert!(run.feet().distance(feet) < 0.05, "the button that resumes is no jump: from {feet} to {}", run.feet());
}

#[test]
fn a_save_from_the_pause_is_in_the_list_and_quit_saves_first() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut run = Run::at_home(folder.path(), yard(&[]));
    let feet = run.feet();
    run.taps(&[KeyCode::Escape, KeyCode::ArrowDown]);
    assert_eq!(run.told(KeyCode::Enter), "Saved");
    run.tap(KeyCode::Escape);
    assert!(run.walks());
    assert_eq!(run.told(KeyCode::F5), "Saved");
    run.taps(&[KeyCode::Escape, KeyCode::ArrowDown, KeyCode::ArrowDown, KeyCode::Enter]);
    let world = run.app.world_mut();
    let rows = world.query::<&SaveLoadScreen>().single(world).expect("one list").model.clone();
    let titles: Vec<_> = rows.entries.iter().map(|e| (e.title.as_str(), e.subtitle.replace(['\u{2068}', '\u{2069}'], ""))).collect();
    assert_eq!(titles, ["Quicksave", "Saved from the menu"].map(|t| (t, "Minutes played: 0, saved 0 min ago".to_owned())));
    run.tap(KeyCode::ArrowDown);
    assert_eq!(run.told(KeyCode::Enter), "Loaded");
    assert!(run.feet().distance(feet) < 0.1 && !run.menu_open() && run.walks());

    assert!(run.app.should_exit().is_none());
    run.leave_by(5);
    assert_eq!(run.app.should_exit(), Some(AppExit::Success));
    assert_eq!(files(folder.path()).len(), 3);
}

#[test]
fn a_damaged_save_is_no_continue_but_can_be_deleted() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut run = Run::at_home(folder.path(), yard(&[]));
    assert_eq!(run.told(KeyCode::F5), "Saved");
    let kept = files(folder.path());
    std::fs::write(&kept[0], b"not a save").expect("it is written");
    let mut run = Run::at_menu(folder.path(), yard(&[]));
    assert_eq!(run.entries(), ["new", "load", "options", "quit"]);
    run.taps(&[KeyCode::ArrowDown, KeyCode::Enter]);
    assert!(run.open("saveload"));
    assert_eq!(run.told(KeyCode::Enter), "This save cannot be loaded");
    run.taps(&[KeyCode::KeyF, KeyCode::ArrowLeft, KeyCode::Enter]);
    run.frames(10);
    assert!(files(folder.path()).is_empty());
    run.tap(KeyCode::Escape);
    assert!(!run.open("saveload") && run.phase() == AppPhase::Frontend);
    assert_eq!(run.entries(), ["new", "options", "quit"]);
}

/// The same save, continued in two runs, does not decide what the game begun after it finds.
#[test]
fn a_new_game_after_a_load_is_another_one_in_each_run() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut games = Vec::new();
    for start in 1..=3 {
        let mut run = Run::numbered(yard(&[]), Some(folder.path()), true, |_| {}, start);
        run.app.world_mut().resource_mut::<SaveConfig>().background = false;
        run.frames(30);
        if start == 1 {
            run.tap(KeyCode::Enter);
            run.frames(60);
            assert_eq!(run.told(KeyCode::F5), "Saved");
            run.leave_to_menu();
        }
        run.tap(KeyCode::Enter);
        run.frames(60);
        games.push(run.app.world().resource::<Searched>().seed);
        run.leave_to_menu();
        run.taps(&[KeyCode::ArrowDown, KeyCode::Enter]);
        run.frames(60);
        games.push(run.app.world().resource::<Searched>().seed);
    }
    let [loaded, a, _, b, _, c] = games[..] else { panic!("{games:?}") };
    assert!(games[2] == loaded && games[4] == loaded, "each run goes on with the save's number: {games:?}");
    assert!(a != b && b != c && a != c && ![a, b, c].contains(&loaded), "{games:?}");
}

#[test]
fn a_menu_gets_the_mouse_and_play_takes_it_back() {
    let mut run = Run::new(yard(&[]));
    let world = run.app.world_mut();
    let window = world.query_filtered::<Entity, With<PrimaryWindow>>().single(world).expect("the window");
    world.get_mut::<Window>(window).expect("the window").focused = true;
    let shown = |run: &Run| run.app.world().get::<CursorOptions>(window).expect("the window").visible;
    run.frames(3);
    assert!(!shown(&run));
    run.tap(KeyCode::Escape);
    assert!(run.menu_open() && shown(&run));
    run.tap(KeyCode::Escape);
    assert!(!run.menu_open() && !shown(&run));
}
