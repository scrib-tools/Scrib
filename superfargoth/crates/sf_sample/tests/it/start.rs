//! The character, its speeds and the level's boxes.

use sf_tunables::SetBy;
use sf_tunables_bevy::{SetTunable, Tunables};
use sf_sample::{Feel, TUNABLES};
use sf_ui_css::UiCssReport;

use super::*;

/// Feet this close to the ground's height stand on it, m.
const REST: f32 = 0.02;

impl Run {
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
