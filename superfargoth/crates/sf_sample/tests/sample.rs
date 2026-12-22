//! The sample without a window: the real files, real key presses, fixed time steps.

use std::time::Duration;

use bevy::MinimalPlugins;
use bevy::input::InputPlugin;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use sf_action_bevy::{ActionBody, TICK_HZ};
use sf_coords::WorldPos;
use sf_level::Level;
use sf_sample::{BASE, Content, Feel, Player, SamplePlugin, TUNABLES};
use sf_tunables::SetBy;
use sf_tunables_bevy::{SetTunable, Tunables};

/// Feet this close to the ground's height stand on it, m.
const REST: f32 = 0.02;

struct Run {
    app: App,
    player: Entity,
}

impl Run {
    fn new(content: Content) -> Self {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TransformPlugin, InputPlugin, SamplePlugin::new(content).expect("the files are sound")))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / f64::from(TICK_HZ))));
        app.finish();
        app.cleanup();
        app.update();
        let player = app.world_mut().query_filtered::<Entity, With<Player>>().single(app.world()).expect("one player");
        Self { app, player }
    }

    fn start() -> Self {
        let mut run = Self::new(Content::load("start").expect("the sample's files load"));
        run.frames(120);
        run
    }

    fn frames(&mut self, n: u32) {
        for _ in 0..n {
            self.app.update();
            assert!(self.feet().is_finite(), "the character's position is not a number");
        }
    }

    fn body(&self) -> &ActionBody {
        self.app.world().get::<ActionBody>(self.player).expect("the player has a body")
    }

    fn feet(&self) -> Vec3 {
        WorldPos::ORIGIN.delta_f32(self.body().loco.position)
    }

    fn grounded(&self) -> bool {
        self.body().loco.grounded.is_some()
    }

    fn key(&mut self, key: KeyCode, down: bool) {
        let mut keys = self.app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        if down { keys.press(key) } else { keys.release(key) }
    }

    /// Metres covered over the ground in one second of `keys`, after a second to reach full speed.
    fn speed(&mut self, keys: &[KeyCode]) -> f32 {
        for k in keys { self.key(*k, true); }
        self.frames(60);
        let from = self.feet();
        self.frames(60);
        let covered = (self.feet() - from).with_y(0.0).length();
        for k in keys { self.key(*k, false); }
        self.frames(60);
        covered
    }
}

#[test]
fn the_character_comes_to_rest_on_the_ground() {
    let mut run = Run::start();
    let feet = run.feet();
    assert!(run.grounded() && feet.y.abs() < REST, "feet at {feet}");
    run.frames(300);
    assert!((run.feet() - feet).length() < 1e-3, "it drifts from {feet} to {}", run.feet());
}

#[test]
fn it_moves_when_asked_and_runs_faster_than_it_walks() {
    let walk = Run::start().speed(&[KeyCode::KeyW, KeyCode::CapsLock]);
    let run = Run::start().speed(&[KeyCode::KeyW]);
    let mut sprinter = Run::start();
    let from = sprinter.feet();
    let sprint = sprinter.speed(&[KeyCode::KeyW, KeyCode::ShiftLeft]);
    println!("walk {walk} m/s, run {run} m/s, sprint {sprint} m/s");
    assert!(walk > 0.5, "it walks {walk} m in a second");
    assert!(run > walk && sprint > run, "walk {walk}, run {run}, sprint {sprint}");
    // The spawn faces -z and the camera starts behind it.
    let moved = sprinter.feet() - from;
    assert!(moved.z < 0.0 && moved.x.abs() < 0.1, "forward went {moved}");
}

#[test]
fn a_jump_leaves_the_ground_and_lands() {
    let mut run = Run::start();
    run.key(KeyCode::Space, true);
    let (mut top, mut air) = (0.0_f32, 0);
    for _ in 0..120 {
        run.frames(1);
        top = top.max(run.feet().y);
        air += u32::from(!run.grounded());
    }
    println!("jump: {top} m high, {air} ticks in the air");
    assert!(top > 0.3 && air > 5, "{top} m, {air} ticks");
    assert!(run.grounded() && run.feet().y.abs() < REST, "it didn't land: {}", run.feet());
}

/// One more line in the level's text is one more solid box.
#[test]
fn a_box_added_to_the_text_stands_in_the_way() {
    let text = BASE.text("assets/levels/start.ron");
    let more = text.replacen("objects: [", "objects: [\n(name: \"wall\", shape: Box(size: (6.0, 2.0, 1.0)), at: (0.0, 0.0, 5.0)),", 1);
    assert_ne!(text, more);
    let walk_into = |text: &str| {
        let mut content = Content::load("start").expect("the sample's files load");
        content.level = Level::parse(text).expect("the level parses");
        let mut run = Run::new(content);
        run.frames(120);
        run.key(KeyCode::KeyW, true);
        run.frames(120);
        run.feet().z
    };
    let (free, stopped) = (walk_into(&text), walk_into(&more));
    // The wall's near face is at z = 5.5; the body stops its own radius before it.
    assert!(free < 4.0, "nothing is in the way, yet it stopped at {free}");
    assert!(stopped > 5.5 && stopped < 6.2, "the wall let it through to {stopped}");
}

#[test]
fn the_records_reach_the_character_and_a_change_applies_live() {
    let mut run = Run::start();
    let store = run.app.world().resource::<Tunables>();
    assert!(TUNABLES.iter().all(|t| store.id(t.name()).is_some()), "a tunable is not registered");
    let text = BASE.text("assets/records/tunables.ron");
    assert!(text.contains("sample.move.run_mps"), "the run speed is the file's");
    let before = run.speed(&[KeyCode::KeyS]);
    run.app.world_mut().write_message(SetTunable::new("sample.move.run_mps", "9", SetBy::Console));
    run.frames(2);
    assert!((run.app.world().resource::<Feel>().run - 9.0).abs() < 1e-6);
    let after = run.speed(&[KeyCode::KeyS]);
    assert!(after > 1.5 * before, "run speed {before} then {after} m/s");
}
