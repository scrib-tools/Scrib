//! Quicksave and quickload with the real keys, into a folder of the test's own.

use std::path::{Path, PathBuf};

use sf_combat_bevy::Combatant;
use sf_rpg::rules::DialogueTick;
use sf_sample::{Belongings, Creature, Story};
use sf_save_bevy::SaveConfig;
use sf_ui::Layer;
use sf_ui_bevy::{ScreenStackRes, Toasts};
use sf_ui_screens::{DeathChoice, DeathScreen};
use sf_world_bevy::WorldOverlay;

use super::*;

const POST: Vec3 = Vec3::new(-2.5, 0.0, -1.0);

/// The level with the stone at the start's feet, Ann behind it, and `more` replaced.
pub(super) fn yard(more: &[(&str, &str)]) -> Content {
    let mut text = BASE.text("assets/levels/start.ron");
    let near = [("\"sample/stone\", at: (-1.5, 0.0, 8.0)", "\"sample/stone\", at: (0.0, 0.0, 7.2)"), ("\"sample/ann\", at: (5.0, 0.0, 8.0)", "\"sample/ann\", at: (0.0, 0.0, 5.0)")];
    for (from, to) in near.iter().chain(more) {
        assert!(text.contains(from), "{from}");
        text = text.replacen(from, to, 1);
    }
    let mut content = Content::load("start").expect("the sample's files load");
    content.level = Level::parse(&text).expect("the level parses");
    content
}

impl Run {
    pub(super) fn at_home(folder: &Path, content: Content) -> Self {
        let mut run = Self::saving(content, Some(folder));
        run.app.world_mut().resource_mut::<SaveConfig>().background = false;
        run.frames(30);
        run
    }

    /// Presses `key`; what the player is told.
    pub(super) fn told(&mut self, key: KeyCode) -> String {
        self.app.insert_resource(Toasts::default());
        self.tap(key);
        let told: Vec<_> = self.app.world().resource::<Toasts>().queue().visible().iter().map(|t| t.text.clone()).collect();
        assert_eq!(told.len(), 1, "{told:?}");
        told.concat()
    }

    pub(super) fn menu_open(&self) -> bool {
        self.app.world().resource::<ScreenStackRes>().0.top(Layer::Menu).is_some()
    }

    fn set_health(&mut self, who: Entity, health: f32) {
        self.app.world_mut().get_mut::<Combatant>(who).expect("it fights").fighter.vitals.health.cur = health;
    }

    /// What one has, and what lies where.
    pub(super) fn things(&self) -> (Belongings, Vec<u8>) {
        let world = self.app.world();
        (world.resource::<Belongings>().clone(), world.resource::<WorldOverlay>().0.read().expect("free").to_bytes())
    }

    pub(super) fn remembers(&self) -> bool {
        !self.app.world().resource::<Story>().save(DialogueTick(0)).memory.is_empty()
    }

    fn bodies(&mut self) -> (usize, usize) {
        let world = self.app.world_mut();
        (world.query::<&Player>().iter(world).count(), world.query::<&Creature>().iter(world).count())
    }

    /// Nothing of the old game is left: no window, no pause, one body each, and the player walks.
    fn plays_on(&mut self) {
        assert!(!self.menu_open() && !self.app.world().resource::<Time<Virtual>>().is_paused());
        assert_eq!(self.bodies(), (1, 2));
        let from = self.feet();
        assert!(self.until(&[KeyCode::KeyS], 60, |r| r.feet().distance(from) > 0.5), "they cannot walk");
    }
}

pub(super) fn files(folder: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(dir) = folders.pop() {
        for path in std::fs::read_dir(dir).expect("it is read").map(|e| e.expect("an entry").path()) {
            if path.is_dir() { folders.push(path) } else { all.push(path) }
        }
    }
    all.sort();
    all
}

#[test]
fn a_save_made_in_a_talk_comes_back_in_the_same_run_and_in_the_next() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut run = Run::at_home(folder.path(), yard(&[]));
    assert_eq!(run.told(KeyCode::F9), "There is no save to load");
    run.tap(KeyCode::KeyE);
    for key in [KeyCode::KeyI, KeyCode::Enter, KeyCode::KeyI] {
        run.tap(key);
    }
    let (player, post) = (run.player, run.creature(POST));
    run.set_health(player, 37.0);
    run.set_health(post, 0.0);
    assert!(run.until(&[KeyCode::KeyW], 240, |r| r.prompt().is_some_and(|p| p.1.starts_with("Talk"))), "at {}", run.feet());
    run.tap(KeyCode::KeyE);
    assert!(run.menu_open() && run.remembers());
    let (feet, things) = (run.feet(), run.things());
    assert_eq!(things.0.held().map(|s| s.item.to_string()).as_deref(), Some("sample/stone"));
    assert_eq!(run.told(KeyCode::F5), "Saved");
    assert_eq!(files(folder.path()).len(), 1);

    let same = |run: &mut Run| {
        assert_eq!(run.told(KeyCode::F9), "Loaded");
        assert!(run.feet().distance(feet) < 0.05 && (run.health(run.player) - 37.0).abs() < 1e-3, "at {}, not {feet}", run.feet());
        assert!(run.things() == things && run.remembers());
        let post = run.creature(POST);
        assert!(run.health(post) <= 0.0, "the dead stay dead");
        run.plays_on();
    };
    // Out of the talk, then again with the list open and everything changed.
    same(&mut run);
    run.tap(KeyCode::KeyE);
    run.tap(KeyCode::KeyI);
    assert!(run.menu_open() && run.things() != things);
    same(&mut run);

    let mut next = Run::at_home(folder.path(), yard(&[]));
    assert!(!next.remembers() && next.things() != things);
    same(&mut next);
}

#[test]
fn the_dead_cannot_save_and_are_offered_the_last_save() {
    let folder = tempfile::tempdir().expect("a folder");
    // In front of the brute.
    let near = [("at: (0.0, 0.2, 8.0)", "at: (0.0, 0.2, -16.0)")];
    let mut run = Run::at_home(folder.path(), yard(&near));
    assert_eq!(run.told(KeyCode::F5), "Saved");
    let (mut feet, brute) = (run.feet(), run.creature(Vec3::new(0.0, 0.0, -22.0)));
    let (home, full) = (run.at(brute), run.health(brute));
    for with_key in [true, false] {
        let (brute, player) = (run.creature(home), run.player);
        run.set_health(brute, full * 0.5);
        run.set_health(player, 1.0);
        assert!(run.until(&[], 7200, |r| r.health(player) <= 0.0), "it does not hit");
        assert_eq!(run.told(KeyCode::F5), "You cannot save now");
        let offered = |r: &Run| r.app.world().iter_entities().any(|e| e.get::<DeathScreen>().is_some_and(|s| s.focus() == Some(DeathChoice::LoadRecent)));
        assert!(run.until(&[], 600, offered), "no save is offered");
        if with_key { assert_eq!(run.told(KeyCode::F9), "Loaded") } else { run.tap(KeyCode::Enter) }
        run.frames(2);
        let brute = run.creature(home);
        assert!((run.health(brute) - full).abs() < 1e-3 && run.feet().distance(feet) < 0.1, "at {}", run.feet());
        run.plays_on();
        assert_eq!(run.told(KeyCode::F5), "Saved", "the living save");
        feet = run.feet();
        assert_eq!(run.told(KeyCode::F9), "Loaded");
    }
}

#[test]
fn a_file_that_is_no_save_changes_nothing_and_says_so() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut run = Run::at_home(folder.path(), yard(&[]));
    assert_eq!(run.told(KeyCode::F5), "Saved");
    run.tap(KeyCode::KeyE);
    assert_eq!(run.told(KeyCode::F5), "Saved");
    let (kept, player) = (files(folder.path()), run.player);
    let whole = std::fs::read(&kept[1]).expect("it is read");

    // Cut short: the one before it.
    std::fs::write(&kept[1], &whole[..whole.len() / 2]).expect("it is written");
    assert_eq!(run.told(KeyCode::F9), "The newest save is damaged. The one before it is loaded.");
    assert!(run.things().0.0.loadout.inventory().stacks().is_empty() && run.player != player);

    let (things, player) = (run.things(), run.player);
    std::fs::write(&kept[0], b"not a save").expect("it is written");
    assert_eq!(run.told(KeyCode::F9), "This save cannot be loaded");
    assert!(run.player == player && run.things() == things);
    run.plays_on();

    // A sound one of another level.
    std::fs::write(&kept[1], &whole).expect("it is written");
    std::fs::remove_file(&kept[0]).expect("it goes");
    let mut other = Run::at_home(folder.path(), yard(&[("name: \"start\",\n    description", "name: \"other\",\n    description")]));
    let player = other.player;
    assert_eq!(other.told(KeyCode::F9), "There is no save to load");
    assert_eq!(other.player, player);
}
