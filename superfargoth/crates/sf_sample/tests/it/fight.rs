//! Fighting: walked up to, hit until it is dead; out of reach and with a screen open nothing; one more creature; wrong names.

use sf_action_bevy::PhysicsHeld;
use sf_combat_bevy::{Combatant, EnemyBars};
use sf_records::{RecordFormat, RecordId, apply_record_file};
use sf_sample::{Blade, Creature, Figure};

use super::*;

const WALK: KeyCode = KeyCode::CapsLock;

impl Run {
    /// The creature nearest to `at`.
    pub(super) fn creature(&mut self, at: Vec3) -> Entity {
        let world = self.app.world_mut();
        let all: Vec<_> = world.query_filtered::<(Entity, &Transform), With<Creature>>().iter(world).map(|(e, t)| (e, t.translation.distance(at))).collect();
        all.into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).expect("a creature").0
    }

    pub(super) fn health(&self, who: Entity) -> f32 {
        self.app.world().get::<Combatant>(who).expect("it fights").fighter.vitals.health.cur
    }

    pub(super) fn at(&self, who: Entity) -> Vec3 {
        WorldPos::ORIGIN.delta_f32(self.app.world().get::<ActionBody>(who).expect("a body").loco.position)
    }

    pub(super) fn mouse(&mut self, down: bool) {
        let mut buttons = self.app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        if down { buttons.press(MouseButton::Left) } else { buttons.release(MouseButton::Left) }
    }

    /// Clicks once and waits the swing out; whether a weapon was seen.
    pub(super) fn swing(&mut self) -> bool {
        self.mouse(true);
        self.frames(3);
        self.mouse(false);
        let mut seen = false;
        for _ in 0..60 {
            self.frames(1);
            seen |= self.blade_seen();
        }
        seen
    }

    /// Whether the player's weapon is seen: they swing.
    pub(super) fn blade_seen(&mut self) -> bool {
        let (player, world) = (self.player, self.app.world_mut());
        world.query_filtered::<(&ChildOf, &Visibility), With<Blade>>().iter(world).any(|(of, v)| of.parent() == player && *v != Visibility::Hidden)
    }

    /// How far a creature's drawn body leans, as the height of its own up.
    fn upright(&mut self, who: Entity) -> f32 {
        let world = self.app.world_mut();
        let figure = world.query_filtered::<(&ChildOf, &Transform), With<Figure>>().iter(world).find(|(of, _)| of.parent() == who);
        (figure.expect("a drawn body").1.rotation * Vec3::Y).y
    }

    /// From the start to the level's post, with the keys.
    fn at_the_post() -> (Self, Entity) {
        let mut run = Self::start();
        let post = run.creature(Vec3::new(-2.5, 0.0, -1.0));
        // It walks on a little after the key.
        let z = run.at(post).z + 0.6;
        assert!(run.until(&[KeyCode::KeyW, WALK], 900, |r| r.feet().z <= z), "it stops at {}", run.feet());
        assert!(run.until(&[KeyCode::KeyA, WALK], 400, |r| r.feet().distance(r.at(post)) < 1.0), "it stops at {}", run.feet());
        (run, post)
    }
}

#[test]
fn the_post_is_hit_until_it_is_dead_and_lies_there() {
    let (mut run, post) = Run::at_the_post();
    let full = run.health(post);
    assert!(run.app.world().resource::<EnemyBars>().target.is_none());
    assert!(run.swing(), "the weapon is seen while it swings");
    assert!(run.health(post) < full, "the post is not hit from {}", run.feet());
    let bar = run.app.world().resource::<EnemyBars>().target.expect("its health is shown");
    assert!(bar.entity == post && bar.health < 1.0);
    assert!(run.upright(post) > 0.99, "it stands again after the blow");
    let blows = (1..50).find(|_| {
        run.swing();
        run.health(post) <= 0.0
    });
    println!("dead after {} blows", 1 + blows.expect("it dies"));
    assert!(run.app.world().get::<PhysicsHeld>(post).is_some());
    assert!(run.upright(post) < 0.1, "it lies there");
    run.frames(120);
    assert!(run.upright(post) < 0.1, "it stays down");
}

#[test]
fn alive_it_blocks_and_dead_it_is_in_nobody_s_way() {
    let walk = |alive: bool| {
        let (mut run, post) = Run::at_the_post();
        if !alive {
            run.app.world_mut().get_mut::<Combatant>(post).expect("it fights").fighter.vitals.health.cur = 0.0;
            run.frames(5);
        }
        let at = run.at(post);
        let through = run.until(&[KeyCode::KeyA, WALK], 240, |r| r.feet().distance(at) < 0.5);
        assert!(run.at(post).distance(at) < 1e-3, "it is pushed along");
        through
    };
    assert!(!walk(true), "one walks through it");
    assert!(walk(false), "dead, it still blocks");
}

#[test]
fn a_swing_out_of_reach_or_with_a_screen_open_does_nothing() {
    let mut run = Run::start();
    let post = run.creature(Vec3::ZERO);
    let full = run.health(post);
    assert!(run.swing(), "it swings at the air");
    assert_eq!(run.health(post).to_bits(), full.to_bits());

    let (mut run, post) = Run::at_the_post();
    run.tap(KeyCode::KeyI);
    assert!(!run.swing(), "a click on the list swings");
    // Held while the list closes, a button is no click on the game.
    run.mouse(true);
    run.frames(5);
    run.tap(KeyCode::KeyI);
    run.frames(60);
    assert_eq!(run.health(post).to_bits(), full.to_bits(), "a click on the list swings after it");
    run.mouse(false);
    run.frames(5);
    run.swing();
    assert!(run.health(post) < full, "after the list one swings again");
}

/// The sample's files with a creature of the test's own, that fights by `moveset`.
fn with_a_creature(moveset: &str) -> Content {
    let mut content = Content::load("start").expect("the sample's files load");
    let record = format!(r#"[define(kind: "sample.creature", id: "test/keg", value: (height: 1.0, radius: 0.3, fight: (moveset: "{moveset}", health: 5.0, stamina: 1.0, attack: 0.0)))]"#);
    let source = content.records.add_source("test", &[]);
    let read = apply_record_file(&mut content.records, source, &record, RecordFormat::Ron).expect("the record parses");
    assert!(read.errors.is_empty(), "{:?}", read.errors);
    let text = BASE.text("assets/levels/start.ron").replacen("placed: [", "placed: [\n(id: \"test/keg\", at: (0.0, 0.0, 6.0)),", 1);
    content.level = Level::parse(&text).expect("the level parses");
    content
}

#[test]
fn one_more_creature_is_a_record_and_a_line() {
    let mut run = Run::new(with_a_creature("post"));
    run.frames(120);
    let keg = run.creature(Vec3::new(0.0, 0.0, 6.0));
    assert_eq!(run.app.world().get::<Name>(keg).map(Name::as_str), Some(RecordId::new("test/keg").as_str()));
    assert!(run.until(&[KeyCode::KeyW, WALK], 240, |r| r.feet().distance(r.at(keg)) < 1.0), "it stops at {}", run.feet());
    run.swing();
    assert!(run.health(keg) <= 0.0, "{} left", run.health(keg));
}

#[test]
fn a_name_that_is_not_there_stops_the_start() {
    let refused = |content: Content| SamplePlugin::new(content).err().expect("it starts");
    let e = refused(with_a_creature("no-such-moves"));
    assert!(e.contains("test/keg") && e.contains("no-such-moves"), "{e}");
    let sheet = |from: &str, to: &str| {
        let mut content = Content::load("start").expect("the sample's files load");
        let text = content.moves.sheets.get_mut("combat/stick.ron").expect("the player's sheet");
        assert!(text.contains(from));
        *text = text.replacen(from, to, 1);
        content
    };
    let e = refused(sheet("slots: [\"stick.left\"]", "slots: [\"no-such-slot\"]"));
    assert!(e.contains("combat/stick.ron") && e.contains("no-such-slot"), "{e}");
    let e = refused(sheet("next: { Light: \"right\" }", "next: { Light: \"no-such-move\" }"));
    assert!(e.contains("combat/stick.ron") && e.contains("no-such-move"), "{e}");
    let e = refused(sheet("slots: [\"stick.left\"]", "slots: [\"post.hit\"]"));
    assert!(e.contains("weapon.ron") && e.contains("post.hit"), "{e}");
}

/// There is no log yet when the files are read: whoever starts the game tells it.
#[test]
fn a_windup_too_short_to_see_is_told_and_stops_nothing() {
    let mut content = Content::load("start").expect("the sample's files load");
    let sheet = content.moves.sheets.get_mut("combat/brute.ron").expect("the brute's sheet");
    let short = sheet.replacen("window: (0.55, 0.72)", "window: (0.05, 0.72)", 1);
    assert_ne!(*sheet, short);
    *sheet = short;
    let game = SamplePlugin::new(content).expect("it starts");
    assert!(matches!(game.warnings(), [one] if one.contains("tactics/brute.ron") && one.contains("move swipe winds up 0.050 s")), "{:?}", game.warnings());
}

/// A creature below the swing: a sheet that says how its fighter leans reaches it, unless a file says that nobody leans.
#[test]
fn a_sheet_that_leans_reaches_a_low_one() {
    let left = |lean: bool, on: bool| {
        let mut content = with_a_creature("post");
        let low = r#"[define(kind: "sample.creature", id: "test/keg", value: (height: 0.5, radius: 0.2, fight: (moveset: "post", health: 5.0, stamina: 1.0, attack: 0.0)))]"#;
        let source = content.records.add_source("low", &[]);
        apply_record_file(&mut content.records, source, low, RecordFormat::Ron).expect("the record parses");
        if lean {
            let sheet = content.moves.sheets.get_mut("combat/stick.ron").expect("the player's sheet");
            *sheet = sheet.replacen("rig: \"none\",", "rig: \"none\", lean: (pivot: 0.55, down: 50.0, up: 25.0, seek: 2.4, cone: 60.0),", 1);
            assert!(sheet.contains("lean: ("));
        }
        if !on {
            let mut record = content.tunables[0].clone();
            record.0 = "combat.lean.enabled".to_owned();
            record.1.value = sf_tunables::presets::RecordValue::Text("false".to_owned());
            content.tunables.push(record);
        }
        let mut run = Run::new(content);
        run.frames(120);
        let keg = run.creature(Vec3::new(0.0, 0.0, 6.0));
        assert!(run.until(&[KeyCode::KeyW, WALK], 240, |r| r.feet().distance(r.at(keg)) < 1.0), "it stops at {}", run.feet());
        run.swing();
        run.health(keg)
    };
    assert!(left(false, true) > 0.0, "upright the stick goes over it");
    assert!(left(true, true) <= 0.0, "leaning it does not reach");
    assert!(left(true, false) > 0.0, "nobody leans, and it is hit");
}
