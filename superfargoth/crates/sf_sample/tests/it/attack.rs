//! A creature that attacks: it comes and hurts, stays where it sees nobody, goes back, is beaten; dying breaks nothing.

use sf_action_bevy::PhysicsHeld;
use bevy::ecs::message::MessageCursor;
use bevy::input::gamepad::GamepadRumbleRequest;
use sf_combat_bevy::EnemyBars;
use sf_combat_bevy::npc::{NpcEngage, NpcTuning};
use sf_sample::Creature;
use sf_tunables_bevy::Tunables;

use super::*;

/// The level with the start this far in front of the brute, and `line` among its objects.
fn facing_it(gap: f32, line: &str) -> (Run, Entity) {
    let text = BASE.text("assets/levels/start.ron");
    let more = text.replacen("at: (0.0, 0.2, 8.0)", &format!("at: (0.0, 0.2, {:.1})", gap - 22.0), 1).replacen("objects: [", &format!("objects: [\n{line}"), 1);
    assert_ne!(text, more);
    let mut content = Content::load("start").expect("the sample's files load");
    content.level = Level::parse(&more).expect("the level parses");
    let mut run = Run::new(content);
    let brute = run.creature(Vec3::new(0.0, 0.0, -22.0));
    (run, brute)
}

impl Run {
    fn waits(&mut self, most: u32, done: impl Fn(&Self) -> bool) -> bool {
        self.until(&[], most, done)
    }

    fn away(&self, who: Entity) -> f32 {
        self.at(who).distance(self.feet())
    }

    fn fights(&self, who: Entity) -> bool {
        self.app.world().get::<NpcEngage>(who).is_some_and(|e| e.target.is_some())
    }
}

#[test]
fn it_comes_and_hurts_who_stands_before_it_and_waits_for_a_screen() {
    let (mut run, brute) = facing_it(6.0, "");
    let full = run.health(run.player);
    let bar = |r: &Run| r.app.world().resource::<sf_ui_screens::HudView>().bars.iter().find(|b| b.id == "health").map(|b| (b.current, b.label.clone()));
    assert_eq!(bar(&run), Some((full, "Health".to_owned())));
    assert!(run.waits(600, |r| r.away(brute) < 4.0), "it stays {} away", run.away(brute));
    run.tap(KeyCode::KeyI);
    let (there, health) = (run.at(brute), run.health(run.player));
    run.frames(240);
    assert!(run.at(brute) == there && run.health(run.player).to_bits() == health.to_bits(), "it goes on behind the list");
    run.tap(KeyCode::KeyI);
    assert!(run.waits(900, |r| r.health(r.player) < full), "it never hits");
    assert_eq!(bar(&run).map(|b| b.0), Some(run.health(run.player)));
}

#[test]
fn far_away_or_behind_a_wall_it_stays() {
    for (gap, line) in [(17.0, ""), (6.0, "(shape: Box(size: (8.0, 3.0, 0.2)), at: (0.0, 0.0, -19.0), material: Grey),")] {
        let (mut run, brute) = facing_it(gap, line);
        let there = run.at(brute);
        run.frames(600);
        assert!(run.at(brute).distance(there) < 0.05 && !run.fights(brute), "{gap} away it notices");
    }
}

#[test]
fn it_goes_back_when_one_runs_off() {
    let (mut run, brute) = facing_it(7.0, "");
    let home = run.at(brute);
    assert!(run.waits(600, |r| r.at(brute).distance(home) > 2.0), "it does not come");
    // Turned round, and off.
    run.app.world_mut().query::<&mut sf_camera_bevy::PlayerCamera>().single_mut(run.app.world_mut()).expect("a camera").set_look(sf_camera::Look::new(0.0, 0.0));
    assert!(run.until(&[KeyCode::KeyW, KeyCode::ShiftLeft], 900, |r| r.away(brute) > 20.0), "{} away", run.away(brute));
    assert!(run.waits(3600, |r| r.at(brute).distance(home) < 1.0), "it stays at {}", run.at(brute));
    run.frames(120);
    let facing = run.app.world().get::<ActionBody>(brute).expect("a body").loco.motion.yaw.cos();
    assert!(!run.fights(brute) && facing > 0.9, "it faces {facing}");
}

#[test]
fn it_is_beaten_with_the_mouse_and_attacks_no_more() {
    let (mut run, brute) = facing_it(5.0, "");
    assert!(run.waits(600, |r| r.away(brute) < 1.7), "it stays {} away", run.away(brute));
    let blows = (1..40).find(|_| {
        run.swing();
        run.health(brute) <= 0.0
    });
    println!("beaten after {blows:?} blows with {} left", run.health(run.player));
    assert!(blows.is_some() && run.health(run.player) > 0.0);
    let left = run.health(run.player);
    run.frames(600);
    assert_eq!(run.health(run.player).to_bits(), left.to_bits());
    assert!(!run.fights(brute));
}

#[test]
fn at_no_health_one_lies_there_and_the_game_goes_on() {
    let (mut run, brute) = facing_it(4.0, "");
    let player = run.player;
    assert!(run.waits(7200, |r| r.health(player) <= 0.0), "{} left", run.health(player));
    run.frames(60);
    assert!(run.app.world().get::<PhysicsHeld>(player).is_some());
    let there = run.feet();
    run.until(&[KeyCode::KeyW], 60, |_| false);
    run.swing();
    assert!(run.feet().distance(there) < 1e-3, "the dead walk");
    run.frames(1800);
    assert!(!run.fights(brute), "it still fights the dead");
}

#[test]
fn a_table_that_names_what_is_not_there_stops_the_start() {
    let refused = |from: &str, to: &str| {
        let mut content = Content::load("start").expect("the sample's files load");
        let table = content.moves.tactics.get_mut("tactics/brute.ron").expect("the brute's table");
        assert!(table.contains(from));
        *table = table.replacen(from, to, 1);
        SamplePlugin::new(content).err().expect("it starts")
    };
    let e = refused("move: \"slam\"", "move: \"no-such-move\"");
    assert!(e.contains("tactics/brute.ron") && e.contains("no-such-move"), "{e}");
    let e = refused("weight: 2.0", "chain: [(\"no-such-move\", 1.0, false)]");
    assert!(e.contains("no-such-move"), "{e}");
    let e = refused("sheet: \"brute\"", "sheet: \"stick\"");
    assert!(e.contains("sample/brute") || e.contains("not in the sheet"), "{e}");
}

/// As a line of `records/tunables.ron` does.
pub(super) fn set(content: &mut Content, tunable: &str, value: &str) {
    let mut record = content.tunables[0].clone();
    record.0 = tunable.into();
    record.1.value = sf_tunables::presets::RecordValue::Text(value.to_owned());
    content.tunables.push(record);
}

#[test]
fn a_number_of_how_one_fights_is_set_by_a_file() {
    let mut content = Content::load("start").expect("the sample's files load");
    set(&mut content, "combat.npc.duelist.strafe", "0.9");
    let mut run = Run::new(content);
    run.frames(2);
    assert!(run.app.world().resource::<Tunables>().revision() > 0);
    assert!((run.app.world().resource::<NpcTuning>().strafe - 0.9).abs() < 1e-6);
    let world = run.app.world_mut();
    assert_eq!(world.query::<&Creature>().iter(world).filter(|c| c.senses.is_some()).count(), 2, "the brute and the thief");
}

/// A jump comes down slower than what a gamepad feels at the engine's own number; a file's lower one is felt, and the switch ends it.
#[test]
fn how_hard_a_landing_a_gamepad_feels_is_set_by_a_file() {
    let felt = |values: &[(&str, &str)]| {
        let mut content = Content::load("start").expect("the sample's files load");
        for (tunable, value) in values {
            set(&mut content, tunable, value);
        }
        let mut run = Run::new(content);
        run.frames(120);
        run.pad(GamepadButton::DPadDown);
        let mut read = MessageCursor::<GamepadRumbleRequest>::default();
        read.clear(run.app.world().resource::<Messages<GamepadRumbleRequest>>());
        run.key(KeyCode::Space, true);
        let mut thuds = 0;
        for frame in 0..90 {
            run.frames(1);
            if frame == 3 {
                run.key(KeyCode::Space, false);
            }
            thuds += read.read(run.app.world().resource::<Messages<GamepadRumbleRequest>>()).count();
        }
        assert!(run.grounded());
        thuds
    };
    assert_eq!(felt(&[]), 0);
    assert_eq!(felt(&[("combat.feel.thud.fall_mps", "3")]), 1);
    assert_eq!(felt(&[("combat.feel.thud.fall_mps", "3"), ("combat.feel.rumble.enabled", "false")]), 0);
}

/// How long the bar over who was hit stays.
#[test]
fn how_long_a_bar_stays_is_set_by_a_file() {
    let shown = |hold: Option<&str>| {
        let text = BASE.text("assets/levels/start.ron").replacen("placed: [", "placed: [\n(id: \"sample/post\", at: (0.0, 0.0, 7.0)),", 1);
        let mut content = Content::load("start").expect("the sample's files load");
        content.level = Level::parse(&text).expect("the level parses");
        if let Some(hold) = hold {
            set(&mut content, "combat.hud.target.hold_s", hold);
        }
        let mut run = Run::new(content);
        run.frames(120);
        run.swing();
        assert!(run.app.world().resource::<EnemyBars>().target.is_some(), "it was not hit from {}", run.feet());
        run.frames(60);
        run.app.world().resource::<EnemyBars>().target.is_some()
    };
    assert!(shown(None), "3 s as declared");
    assert!(!shown(Some("0.5")));
}
