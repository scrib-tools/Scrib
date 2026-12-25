//! Items: walked to, picked up, listed, held, put down and picked up again; one more in the text.

use sf_records::{RecordFormat, RecordId, apply_record_file};
use sf_sample::{Belongings, Feel, Held, Look, Lying, items};
use sf_tunables::SetBy;
use sf_tunables_bevy::SetTunable;
use sf_ui_screens::SheetScreen;
use sf_world::PlacementOverlay;
use sf_world_bevy::WorldOverlay;

use super::*;

const WALK: KeyCode = KeyCode::CapsLock;

impl Run {
    /// Where the items lie, west to east.
    fn lying(&mut self) -> Vec<Vec3> {
        let world = self.app.world_mut();
        let mut all: Vec<Vec3> = world.query::<(&Lying, &Transform)>().iter(world).map(|(_, t)| t.translation).collect();
        all.sort_by(|a, b| a.x.total_cmp(&b.x));
        all
    }

    /// How many of each item the character has.
    pub(super) fn has(&self) -> Vec<(String, u32)> {
        self.app.world().resource::<Belongings>().0.loadout.inventory().stacks().iter().map(|s| (s.item.to_string(), s.count)).collect()
    }

    /// The rows of the open list: name, number, in the hand.
    pub(super) fn list(&mut self) -> Option<Vec<(String, String, bool)>> {
        let world = self.app.world_mut();
        let screen = world.query::<&SheetScreen>().iter(world).next()?;
        Some(screen.model.columns.iter().flatten().flat_map(|s| &s.rows).map(|r| (r.name.clone(), r.value.clone(), r.chosen)).collect())
    }

    /// Where the held item is, from the feet.
    fn held(&mut self) -> Option<Vec3> {
        let world = self.app.world_mut();
        world.query_filtered::<&Transform, (With<Held>, With<Look>)>().iter(world).next().map(|t| t.translation)
    }

    /// The first row of the list is taken in the hand, with the keys alone.
    fn hold_first(&mut self) {
        for key in [KeyCode::KeyI, KeyCode::Enter, KeyCode::KeyI] {
            self.tap(key);
        }
        assert!(self.held().is_some() && self.list().is_none());
    }

    /// The level's stone picked up.
    fn with_the_stone() -> Self {
        let mut run = Self::start();
        assert!(run.until(&[KeyCode::KeyA, WALK], 240, |r| r.prompt().is_some()), "no prompt at {}", run.feet());
        assert_eq!(run.prompt(), Some(("E", "Pick up Stone")));
        run.tap(KeyCode::KeyE);
        assert_eq!(run.has(), [("sample/stone".to_owned(), 1)]);
        run
    }
}

#[test]
fn an_item_is_picked_up_listed_held_put_down_and_picked_up_again() {
    let mut run = Run::with_the_stone();
    assert_eq!((run.lying().len(), run.prompt()), (1, None), "taken, it is gone from the world");
    let from = run.feet();
    assert!(run.until(&[KeyCode::KeyA, WALK], 240, |r| r.feet().x < from.x - 1.5), "its collider still blocks at {}", run.feet());

    run.tap(KeyCode::KeyI);
    assert_eq!(run.list(), Some(vec![("Stone".into(), "1".into(), false)]));
    let at = run.feet();
    run.until(&[KeyCode::KeyA], 30, |_| false);
    assert_eq!(run.feet(), at, "the game waits while the list is open");
    run.tap(KeyCode::Enter);
    assert_eq!(run.list(), Some(vec![("Stone".into(), "1".into(), true)]));
    run.tap(KeyCode::Enter);
    assert_eq!((run.held(), run.has().len()), (None, 1), "chosen again, it is put away");
    run.tap(KeyCode::Enter);
    run.tap(KeyCode::Escape);
    assert_eq!(run.list(), None);
    assert_eq!(run.held(), Some(Vec3::new(-0.4, 0.8, 0.25)), "at the right hand, as its record says");

    assert_eq!(run.prompt(), Some(("E", "Put down Stone")));
    run.tap(KeyCode::KeyE);
    assert_eq!((run.held(), run.has()), (None, vec![]));
    run.frames(120);
    let (feet, stone) = (run.feet(), run.lying()[1]);
    println!("feet {feet}, stone {stone}");
    assert!(stone.y.abs() < 0.02 && stone.x < feet.x - 0.4 && (stone.z - feet.z).abs() < 0.1, "{stone}, the character at {feet}");
    assert_eq!(run.prompt(), Some(("E", "Pick up Stone")));
    run.tap(KeyCode::KeyE);
    assert_eq!((run.has(), run.lying().len()), (vec![("sample/stone".to_owned(), 1)], 1));
}

/// Against a wall it goes beside the character, never into the wall or the character.
#[test]
fn an_item_put_down_at_a_wall_stays_on_this_side() {
    let mut run = Run::with_the_stone();
    run.hold_first();
    // The wall of the door is ahead, its left part at x = 1.4.
    run.until(&[KeyCode::KeyD, WALK], 240, |r| r.feet().x > 0.9);
    run.until(&[KeyCode::KeyW, WALK], 480, |_| false);
    assert!(run.feet().z < 1.6 && run.feet().z > 1.1, "not at the wall: {}", run.feet());
    assert_eq!(run.prompt(), Some(("E", "Put down Stone")), "at {}", run.feet());
    run.tap(KeyCode::KeyE);
    let (feet, lying) = (run.feet(), run.lying());
    let stone = *lying.last().expect("it lies somewhere");
    println!("feet {feet}, stone {stone}");
    assert!(stone.z > 1.1 + 0.12 && stone.y.abs() < 0.02, "in the wall: {stone}");
    assert!((stone - feet).with_y(0.0).length() > 0.42, "in the character: {stone}, {feet}");
}

/// One more record and one more line are one more item; what changed goes through text and bytes and back.
#[test]
fn a_new_item_is_a_record_and_a_line_and_the_state_is_plain_data() {
    let line = r#"placed: [(id: "test/cone", at: (0.0, 0.0, 6.0)), (id: "test/cone", at: (0.0, 0.0, 4.0)),"#;
    let mut content = Content::load("start").expect("the sample's files load");
    content.level = Level::parse(&BASE.text("assets/levels/start.ron").replacen("placed: [", line, 1)).expect("the level parses");
    let mut unknown = Content::load("start").expect("the sample's files load");
    unknown.level = content.level.clone();
    assert!(SamplePlugin::new(unknown).is_err(), "an unknown item is refused");
    let source = content.records.add_source("test", &[]);
    let text = r#"[define(kind: "sample.item", id: "test/cone", value: (
        name: "Paper cone", interact: "sample/item", shape: Cylinder(radius: 0.1, height: 0.3), hold: (0.1, 1.0, 0.5)))]"#;
    let read = apply_record_file(&mut content.records, source, text, RecordFormat::Ron).expect("the record parses");
    assert!(read.errors.is_empty(), "{:?}", read.errors);
    content.items = items(&content.records);
    let mut run = Run::new(content);
    run.frames(120);
    for n in 1..=2 {
        assert!(run.until(&[KeyCode::KeyW, WALK], 240, |r| r.prompt().is_some()), "no prompt at {}", run.feet());
        assert_eq!(run.prompt(), Some(("E", "Pick up Paper cone")));
        run.tap(KeyCode::KeyE);
        assert_eq!(run.has(), [("test/cone".to_owned(), n)]);
    }
    run.hold_first();
    assert_eq!(run.held(), Some(Vec3::new(-0.1, 1.0, 0.5)));

    run.tap(KeyCode::KeyE);
    let world = run.app.world();
    let has = world.resource::<Belongings>();
    assert_eq!(has.0.loadout.inventory().count(&RecordId::new("test/cone")), 1, "one is put down, one is left");
    let text = ron::to_string(has).expect("it is written");
    assert_eq!(&ron::from_str::<Belongings>(&text).expect("it is read"), has);
    let overlay = world.resource::<WorldOverlay>().0.read().expect("free").clone();
    assert_eq!(PlacementOverlay::from_bytes(&overlay.to_bytes()).expect("it is read"), overlay);
    // The world follows the state: unchanged from the text, everything lies where it did.
    assert_eq!(run.lying().len(), 3);
    *run.app.world().resource::<WorldOverlay>().0.write().expect("free") = PlacementOverlay::new();
    run.app.world_mut().resource_mut::<WorldOverlay>().set_changed();
    run.frames(2);
    assert_eq!(run.lying().len(), 4);
}

/// The pad's button that opens the list closes it too.
#[test]
fn the_pad_opens_and_closes_the_list() {
    let mut run = Run::start();
    run.pad(GamepadButton::North);
    assert!(run.list().is_some());
    run.pad(GamepadButton::North);
    assert!(run.list().is_none());
}

/// Two games can give two things put down the same id: the loaded one's is what lies there.
#[test]
fn a_loaded_world_replaces_what_lies_under_the_same_id() {
    let put = |walk: u32| {
        let mut run = Run::with_the_stone();
        run.hold_first();
        run.until(&[KeyCode::KeyS, WALK], walk, |_| false);
        run.tap(KeyCode::KeyE);
        run
    };
    let (mut here, mut there) = (put(1), put(120));
    let saved = there.app.world().resource::<WorldOverlay>().0.read().expect("free").clone();
    assert_ne!(here.lying(), there.lying());
    *here.app.world().resource::<WorldOverlay>().0.write().expect("free") = saved;
    here.app.world_mut().resource_mut::<WorldOverlay>().set_changed();
    here.frames(2);
    assert_eq!(here.lying(), there.lying());
}

#[test]
fn the_gap_to_an_item_put_down_is_the_tunable_s() {
    let put = |gap: &str| {
        let mut run = Run::with_the_stone();
        run.app.world_mut().write_message(SetTunable::new("sample.items.put_gap_m", gap, SetBy::Console));
        run.hold_first();
        run.tap(KeyCode::KeyE);
        assert!((run.app.world().resource::<Feel>().put_gap - gap.parse::<f32>().expect("a number")).abs() < 1e-6);
        (run.lying()[1] - run.feet()).with_y(0.0).length()
    };
    let (near, far) = (put("0.2"), put("0.8"));
    assert!((far - near - 0.6).abs() < 0.02, "{near} then {far}");
}
