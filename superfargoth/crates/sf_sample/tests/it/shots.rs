//! Throwing: what hits hurts, what misses is picked up, and it ends when nothing is left; a load; one more thrower; wrong names.

use std::collections::BTreeSet;

use bevy::world_serialization::WorldAsset;
use sf_combat_bevy::Combatant;
use sf_combat_bevy::projectile::Projectiles;
use sf_records::{RecordFormat, RecordId, apply_record_file};
use sf_sample::{Creature, Items, Lying, Throws};
use sf_shots_bevy::look::{FlightBody, FlightLook, StandIn};
use sf_tunables::SetBy;
use sf_tunables_bevy::SetTunable;

use super::*;

const WALK: KeyCode = KeyCode::CapsLock;
/// Longer than it takes to see the player, draw and throw.
const SOON: u32 = 900;

/// The yard with one of the test's own in the flinger's place, whose `fight` has these fields; `more`: other records.
fn yard(fight: &str, more: &str) -> Content {
    let mut content = Content::load("fling").expect("the sample's files load");
    let records = format!(
        r#"[{more} define(kind: "sample.creature", id: "test/keg", value: (height: 1.2, radius: 0.3, fight: (health: 5.0, stamina: 1.0, attack: 3.0, {fight}), senses: Some((sight_range: 1.2, sight_gain: 1.0, decay: 3.0))))]"#
    );
    let source = content.records.add_source("test", &[]);
    let read = apply_record_file(&mut content.records, source, &records, RecordFormat::Ron).expect("the records parse");
    assert!(read.errors.is_empty(), "{:?}", read.errors);
    let text = BASE.text("assets/levels/fling.ron");
    let mine = text.replacen("sample/flinger", "test/keg", 1);
    assert_ne!(text, mine);
    content.level = Level::parse(&mine).expect("the level parses");
    content
}

fn throws(item: &str, count: u32) -> String {
    format!(r#"moveset: "fling", throws: Some((item: "{item}", count: {count}))"#)
}

impl Run {
    /// The flights in the air, by their token.
    fn flying(&self) -> BTreeSet<u64> {
        self.app.world().resource::<Projectiles>().0.iter().map(|(_, p)| p.token).collect()
    }

    /// Until something is in the air.
    fn wait_for_a_throw(&mut self) {
        assert!((0..SOON).any(|_| {
            self.frames(1);
            !self.flying().is_empty()
        }), "nothing is thrown");
    }

    /// Steps aside from what is in the air, until it lies.
    fn dodge(&mut self) {
        let full = self.health(self.player);
        self.key(KeyCode::KeyA, true);
        let lies = (0..240).any(|_| {
            self.frames(1);
            self.flying().is_empty() && !self.thrown().is_empty()
        });
        self.key(KeyCode::KeyA, false);
        assert!(lies, "it does not lie anywhere");
        assert_eq!(self.health(self.player).to_bits(), full.to_bits(), "it hit");
    }

    /// What lies in the world, and where.
    fn thrown(&mut self) -> Vec<(String, Vec3)> {
        let world = self.app.world_mut();
        world.query::<(&Lying, &Transform)>().iter(world).map(|(l, t)| (l.0.base.id.to_string(), t.translation)).collect()
    }

    /// Walks there with the keys, until something can be used.
    fn walk_up_to(&mut self, at: Vec3) {
        self.key(WALK, true);
        let there = (0..600).any(|_| {
            let way = at - self.feet();
            for (key, far) in [(KeyCode::KeyA, -way.x), (KeyCode::KeyD, way.x), (KeyCode::KeyW, -way.z), (KeyCode::KeyS, way.z)] {
                self.key(key, far > 0.1);
            }
            self.frames(1);
            self.prompt().is_some()
        });
        for key in [WALK, KeyCode::KeyA, KeyCode::KeyD, KeyCode::KeyW, KeyCode::KeyS] {
            self.key(key, false);
        }
        self.frames(30);
        assert!(there, "nothing to use at {}, it lies at {at}", self.feet());
    }

    fn left(&mut self) -> u32 {
        let world = self.app.world_mut();
        world.query::<&Throws>().single(world).expect("one that throws").left
    }

    /// How many different things flew within `frames`.
    fn count_throws(&mut self, frames: u32) -> usize {
        let mut seen = BTreeSet::new();
        for _ in 0..frames {
            self.frames(1);
            seen.extend(self.flying());
        }
        seen.len()
    }
}

/// It is no perfect shot (`skill` in tactics/fling.ron): what it has either hits or lies somewhere.
#[test]
fn a_throw_that_reaches_the_player_hurts() {
    let mut run = Run::new(Content::load("fling").expect("the sample's files load"));
    let flinger = run.creature(Vec3::ZERO);
    let (full, has) = (run.health(run.player), run.left());
    let attack = run.app.world().get::<Creature>(flinger).expect("a creature").fight.attack;
    run.wait_for_a_throw();
    assert_eq!(run.health(run.player).to_bits(), full.to_bits(), "it hurts before it is there");
    run.count_throws(SOON);
    let hits = (full - run.health(run.player)) / attack;
    println!("{hits} of {has} hit");
    assert!(run.left() == 0 && hits > 0.5, "{hits} hits, {} left", run.left());
    let missed = u16::try_from(run.thrown().len()).expect("few");
    assert!((hits + f32::from(missed) - 6.0).abs() < 1e-3 && has == 6, "{hits} hit and {missed} lie there");
}

#[test]
fn what_misses_lies_there_and_is_picked_up() {
    let mut run = Run::new(yard(&throws("sample/clod", 1), ""));
    run.wait_for_a_throw();
    run.dodge();
    let there = run.thrown();
    let [(item, at)] = &there[..] else { panic!("{there:?}") };
    assert!(item == "sample/clod" && at.y.abs() < 0.02, "{item} at {at}");
    // It is in nobody's way: one walks through it.
    run.walk_up_to(*at);
    assert_eq!(run.prompt(), Some(("E", "Pick up Clod")));
    run.tap(KeyCode::KeyE);
    assert_eq!((run.has(), run.thrown().len()), (vec![("sample/clod".to_owned(), 1)], 0));
}

#[test]
fn it_ends_when_nothing_is_left() {
    let mut run = Run::new(yard(&throws("sample/clod", 2), ""));
    assert_eq!(run.count_throws(SOON), 2);
    assert_eq!(run.left(), 0);
    assert_eq!(run.count_throws(300), 0);
}

#[test]
fn one_more_thrower_with_another_item_is_records() {
    let plank = r#"define(kind: "sf.combat.projectile", id: "sample/plank", value: (radius: 0.05, speed: (9.0, 9.0), gravity_scale: 0.5, life_s: 4.0, owner_grace_s: 0.3, impact: (default: Stick(depth_m: 0.05)))),"#;
    let mut run = Run::new(yard(&throws("sample/plank", 1), plank));
    run.wait_for_a_throw();
    run.dodge();
    let there = run.thrown();
    let [(item, at)] = &there[..] else { panic!("{there:?}") };
    assert!(item == "sample/plank", "{item}");
    // It sticks at the angle it came in, its front end in the ground.
    let world = run.app.world_mut();
    let front = world.query_filtered::<&Transform, With<Lying>>().single(world).expect("one lies").rotation * Vec3::NEG_Z;
    assert!(front.y < -0.1 && at.y > 0.02, "it lies at {at}, its front along {front}");
    run.walk_up_to(*at);
    run.tap(KeyCode::KeyE);
    assert_eq!(run.has(), [("sample/plank".to_owned(), 1)]);
}

#[test]
fn switched_off_nothing_flies() {
    let mut run = Run::new(Content::load("fling").expect("the sample's files load"));
    run.app.world_mut().write_message(SetTunable::new("combat.ranged.enabled", "false", SetBy::Console));
    assert_eq!(run.count_throws(SOON), 0);
    run.app.world_mut().write_message(SetTunable::new("combat.ranged.enabled", "true", SetBy::Console));
    run.wait_for_a_throw();
}

#[test]
fn the_dead_throw_no_more() {
    let mut run = Run::new(Content::load("fling").expect("the sample's files load"));
    run.wait_for_a_throw();
    let flinger = run.creature(Vec3::ZERO);
    run.app.world_mut().get_mut::<Combatant>(flinger).expect("it fights").fighter.vitals.health.cur = 0.0;
    run.frames(120);
    assert_eq!(run.count_throws(300), 0);
}

#[test]
fn a_load_takes_what_is_in_the_air() {
    let home = tempfile::tempdir().expect("a folder");
    let mut run = Run::at_home(home.path(), yard(&throws("sample/clod", 2), ""));
    assert_eq!(run.told(KeyCode::F5), "Saved");
    run.wait_for_a_throw();
    assert_eq!(run.told(KeyCode::F9), "Loaded");
    assert!(run.flying().is_empty() && run.thrown().is_empty(), "it flies on");
    assert_eq!(run.left(), 2);
}

#[test]
fn wrong_names_stop_the_start() {
    let refused = |content: Content, words: &[&str]| {
        let e = SamplePlugin::new(content).err().expect("it starts");
        assert!(words.iter().all(|w| e.contains(w)), "{e}");
    };
    refused(yard(&throws("test/nothing", 1), ""), &["test/keg", "no item `test/nothing`"]);
    refused(yard(&throws("sample/stone", 1), ""), &["test/keg", "sf.combat.projectile", "sample/stone"]);
    let slow = r#"define(kind: "sf.combat.projectile", id: "sample/stone", value: (radius: 0.05, life_s: 4.0, owner_grace_s: 0.3)),"#;
    refused(yard(&throws("sample/stone", 1), slow), &["test/keg", "sample/stone", "no `speed`"]);
    refused(yard(r#"moveset: "fling""#, ""), &["test/keg", "fling", "`throws`"]);
    refused(yard(r#"moveset: "brute", throws: Some((item: "sample/clod", count: 1))"#, ""), &["test/keg", "brute", "source: Shot"]);
    let player = |fight: &str| format!(r#"define(kind: "sample.player", id: "sample/player", value: (health: 100.0, stamina: 100.0, attack: 10.0, {fight})),"#);
    refused(yard(&throws("sample/clod", 1), &player(r#"moveset: "stick", throws: Some((item: "sample/clod", count: 1))"#)), &["sample/player", "only creatures"]);
    refused(yard(&throws("sample/clod", 1), &player(r#"moveset: "fling""#)), &["sample/player", "only creatures"]);
}

#[test]
fn it_flies_as_the_item_it_is() {
    let drawn = |app: &mut App| _ = app.init_asset::<Mesh>().init_asset::<StandardMaterial>().init_asset::<WorldAsset>();
    let mut run = Run::built(yard(&throws("sample/clod", 1), ""), None, false, drawn);
    run.wait_for_a_throw();
    run.frames(3);
    let world = run.app.world_mut();
    let (body, stand_in, mesh) = world.query::<(&FlightBody, &StandIn, &Mesh3d)>().single(world).expect("it is seen");
    assert!(*body == FlightBody::StandIn && matches!(stand_in, StandIn::Thing { .. }), "{stand_in:?}");
    let shape = world.resource::<Items>().0[&RecordId::new("sample/clod")].shape.mesh().positions;
    let seen = world.resource::<Assets<Mesh>>().get(&mesh.0).and_then(|m| m.attribute(Mesh::ATTRIBUTE_POSITION)).and_then(|p| p.as_float3().map(<[_]>::to_vec));
    assert_eq!(seen, Some(shape));
    run.dodge();
    // Then the item itself is seen, and only that.
    run.frames(3);
    let world = run.app.world_mut();
    assert_eq!(world.query::<&FlightLook>().iter(world).count(), 0);
}
