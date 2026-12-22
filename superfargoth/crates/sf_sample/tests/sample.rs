//! The sample without a window: the real files, real key presses, fixed time steps.

use std::time::Duration;

use bevy::MinimalPlugins;
use bevy::image::TextureAtlasPlugin;
use bevy::input::InputPlugin;
use bevy::picking::{InteractionPlugin, PickingPlugin};
use bevy::prelude::*;
use bevy::text::TextPlugin;
use bevy::time::TimeUpdateStrategy;
use bevy::ui::UiPlugin;
use sf_action_bevy::{ActionBody, TICK_HZ};
use sf_coords::WorldPos;
use sf_interaction_bevy::Lights;
use sf_level::Level;
use sf_records::{RecordFormat, apply_record_file};
use sf_sample::{BASE, Content, Feel, HudPlugin, Player, SamplePlugin, TUNABLES};
use sf_tunables::SetBy;
use sf_tunables_bevy::{SetTunable, Tunables};
use sf_ui_css::UiCssReport;
use sf_ui_screens::hud::HudParts;

/// Feet this close to the ground's height stand on it, m.
const REST: f32 = 0.02;

struct Run {
    app: App,
    player: Entity,
    hud: Option<Entity>,
}

impl Run {
    fn new(content: Content) -> Self {
        let mut app = App::new();
        app.add_plugins((content.styles(), MinimalPlugins, TransformPlugin, InputPlugin))
            .add_plugins((AssetPlugin::default(), WindowPlugin::default(), ImagePlugin::default(), TextureAtlasPlugin, TextPlugin, PickingPlugin, InteractionPlugin, UiPlugin))
            .add_plugins((SamplePlugin::new(content).expect("the files are sound"), HudPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / f64::from(TICK_HZ))));
        app.finish();
        app.cleanup();
        app.update();
        let player = app.world_mut().query_filtered::<Entity, With<Player>>().single(app.world()).expect("one player");
        let hud = app.world_mut().query_filtered::<Entity, With<HudParts>>().single(app.world()).ok();
        Self { app, player, hud }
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

    /// Runs with `keys` down until `done`, at most `most` frames; whether it got there.
    fn until(&mut self, keys: &[KeyCode], most: u32, done: impl Fn(&Self) -> bool) -> bool {
        for k in keys { self.key(*k, true); }
        let there = (0..most).any(|_| {
            self.frames(1);
            done(self)
        });
        for k in keys { self.key(*k, false); }
        self.frames(30);
        there
    }

    fn tap(&mut self, key: KeyCode) {
        self.key(key, true);
        self.frames(3);
        self.key(key, false);
        self.frames(5);
    }

    /// The key and the verb the HUD shows, `None` while it shows no prompt.
    fn prompt(&self) -> Option<(&str, &str)> {
        let world = self.app.world();
        let hud = self.hud.and_then(|root| world.get::<HudParts>(root)).expect("the HUD is open");
        let text = |part: Entity| world.get::<Text>(part).map_or("", |t| t.0.as_str());
        let shown = world.get::<Node>(hud.prompt()).is_some_and(|n| n.display != Display::None);
        shown.then(|| (text(hud.prompt_glyph()), text(hud.prompt_text())))
    }

    /// Whether each lamp is on, by its place west to east.
    fn lamps(&self) -> Vec<bool> {
        let mut all: Vec<_> = self.app.world().resource::<Lights>().iter().map(|(_, l)| (l.at.x, l.state.lit)).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.into_iter().map(|(_, lit)| lit).collect()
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

/// The sample's level with one more object, a kind of usable at (0, 0, 5): straight ahead of the spawn.
fn with_object(kind: &str, change: impl FnOnce(&mut Content)) -> Run {
    let text = BASE.text("assets/levels/start.ron");
    let line = format!("objects: [\n(name: \"more\", shape: Box(size: (0.4, 1.2, 0.4)), at: (0.0, 0.0, 5.0), interact: Some(\"{kind}\")),");
    let mut content = Content::load("start").expect("the sample's files load");
    content.level = Level::parse(&text.replacen("objects: [", &line, 1)).expect("the level parses");
    change(&mut content);
    let mut run = Run::new(content);
    run.frames(120);
    run
}

#[test]
fn the_lamp_of_the_level_is_walked_to_and_turned_on_and_off() {
    let mut run = Run::start();
    assert_eq!((run.prompt(), run.lamps()), (None, vec![false]), "nothing in reach at the start");
    run.tap(KeyCode::KeyE);
    assert_eq!(run.lamps(), [false], "used from out of reach");
    // It stands two metres to the left, three ahead.
    assert!(run.until(&[KeyCode::KeyW, KeyCode::CapsLock], 240, |r| r.feet().z < 5.2), "it walks up: {}", run.feet());
    assert!(run.until(&[KeyCode::KeyA, KeyCode::CapsLock], 240, |r| r.prompt().is_some()), "no prompt at {}", run.feet());
    assert_eq!(run.prompt(), Some(("E", "Turn on")));
    run.tap(KeyCode::KeyE);
    assert_eq!((run.prompt(), run.lamps()), (Some(("E", "Turn off")), vec![true]));
    run.tap(KeyCode::KeyE);
    assert_eq!((run.prompt(), run.lamps()), (Some(("E", "Turn on")), vec![false]));
    // Turned round on the spot, it is still in reach and no longer in front.
    run.until(&[KeyCode::KeyD], 12, |_| false);
    assert_eq!(run.prompt(), None, "facing away at {}", run.feet());
    run.tap(KeyCode::KeyE);
    assert_eq!(run.lamps(), [false], "used behind the back");
}

/// One more line in the level's text is one more lamp, with its own state.
#[test]
fn a_second_lamp_in_the_text_works_by_itself() {
    let mut run = with_object("sample/lamp", |_| {});
    assert!(run.until(&[KeyCode::KeyW], 120, |r| r.prompt().is_some()), "no prompt at {}", run.feet());
    run.tap(KeyCode::KeyE);
    assert_eq!(run.lamps(), [false, true]);
}

/// One more record is one more kind, here one that starts lit; the prompt shows the key bound in `controls.toml`.
#[test]
fn a_new_kind_is_a_record_and_the_prompt_names_the_bound_key() {
    let mut run = with_object("test/fire", |content| {
        let source = content.records.add_source("test", &[]);
        let text = r#"[define(kind: "sf.interact.def", id: "test/fire", value: (
            slots: { "light": Some((kind: Light((radius_m: 3.0, intensity: 0.5, lit_default: true)), verb: "snuff", requires: (all: ["lit"]))) },
        ))]"#;
        let read = apply_record_file(&mut content.records, source, text, RecordFormat::Ron).expect("the record parses");
        assert!(read.errors.is_empty(), "{:?}", read.errors);
        let bound = BASE.text("assets/controls.toml").replace("key:KeyE", "key:KeyF");
        content.controls = toml::from_str(&bound).expect("the controls parse");
    });
    assert!(run.until(&[KeyCode::KeyW], 120, |r| r.prompt().is_some()), "no prompt at {}", run.feet());
    assert_eq!(run.prompt(), Some(("F", "Turn off")));
    run.tap(KeyCode::KeyE);
    assert_eq!(run.lamps(), [false, true], "E is not bound");
    run.tap(KeyCode::KeyF);
    assert_eq!((run.lamps(), run.prompt()), (vec![false, false], None), "it has no verb to light it again");
}

#[test]
fn the_theme_colours_the_prompt() {
    let mut run = Run::start();
    let hud = run.hud.and_then(|root| run.app.world().get::<HudParts>(root)).expect("the HUD is open").prompt_glyph();
    let key = Color::srgb_u8(255, 200, 90);
    assert!(BASE.text("assets/ui/theme.css").contains("--key: rgb(255, 200, 90)"));
    // The sheet loads on another thread.
    let coloured = (0..500).any(|_| {
        run.frames(1);
        std::thread::sleep(Duration::from_millis(1));
        run.app.world().get::<TextColor>(hud).is_some_and(|c| c.0.to_srgba().to_u8_array() == key.to_srgba().to_u8_array())
    });
    let issues = &run.app.world().resource::<UiCssReport>().issues;
    assert!(coloured && issues.is_empty(), "{issues:?}");
}
