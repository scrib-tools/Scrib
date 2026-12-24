//! What items do by themselves: a blade dulls, a lamp burns, both stay as they are when put down or saved; one more is a file.

use sf_combat_bevy::Combatant;
use sf_records::{RecordFormat, RecordId, apply_record_file};
use sf_rpg::{AttrValue, Attrs};
use sf_sample::{Belongings, Laid, Shines};
use sf_ui_screens::SheetScreen;

use super::*;

const WALK: KeyCode = KeyCode::CapsLock;
/// In reach of a swing.
const POST: Vec3 = Vec3::new(-2.5, 0.0, -1.0);

/// The level, with `records` on top and one `item` in the hand.
fn holding(item: &str, records: &str, folder: Option<&std::path::Path>) -> Run {
    let mut content = Content::load("start").expect("the sample's files load");
    let source = content.records.add_source("test", &[]);
    let read = apply_record_file(&mut content.records, source, records, RecordFormat::Ron).expect("the records parse");
    assert!(read.errors.is_empty(), "{:?}", read.errors);
    let mut run = Run::saving(content, folder);
    if folder.is_some() {
        run.app.world_mut().resource_mut::<sf_save_bevy::SaveConfig>().background = false;
    }
    run.frames(60);
    let mut has = run.app.world_mut().resource_mut::<Belongings>();
    let stack = has.0.loadout.add(RecordId::new(item), 1, Attrs::new()).expect("room");
    has.hold(stack);
    run.frames(2);
    run
}

impl Run {
    /// Where the piece in the hand stands; `None`: as new, or nothing is held.
    fn meter(&self, name: &str) -> Option<f32> {
        match self.app.world().resource::<Belongings>().held()?.attrs.get(&RecordId::new(name))? {
            AttrValue::Float(v) => Some(*v),
            other => panic!("{other:?}"),
        }
    }

    fn attack(&self) -> f32 {
        self.app.world().get::<Combatant>(self.player).expect("it fights").fighter.offense.attack
    }

    fn shines(&mut self) -> Option<f32> {
        let world = self.app.world_mut();
        world.query::<&Shines>().iter(world).next().map(|s| s.0)
    }

    fn walks_to_the_post(&mut self) -> Entity {
        let post = self.creature(POST);
        assert!(self.until(&[KeyCode::KeyW, WALK], 900, |r| r.feet().z <= POST.z + 0.6));
        assert!(self.until(&[KeyCode::KeyA, WALK], 400, |r| r.feet().distance(POST) < 1.0));
        post
    }
}

#[test]
fn a_blade_hits_harder_and_dulls_with_its_blows() {
    let mut run = holding("sample/blade", "[]", None);
    let sharp = run.attack();
    let post = run.walks_to_the_post();
    let full = run.health(post);
    assert_eq!(run.meter("edge"), None, "carried, it stays new");
    run.swing();
    let first = full - run.health(post);
    assert!(first > 0.0, "it never hits");
    assert_eq!(run.meter("edge"), Some(19.0));
    // Worn down to nothing: the hand's own blow.
    let mut has = run.app.world_mut().resource_mut::<Belongings>();
    let stack = has.held().expect("the blade").id;
    has.0.loadout.set_attr(stack, RecordId::new("edge"), Some(AttrValue::Float(0.0))).expect("it is there");
    run.frames(2);
    let dull = run.attack();
    assert!((sharp - 1.5 * dull).abs() < 1e-3, "{sharp} sharp, {dull} dull");
    let mut has = run.app.world_mut().resource_mut::<Belongings>();
    has.hold(stack);
    run.frames(2);
    assert!((run.attack() - dull).abs() < 1e-3, "the bare hand hits with {}", run.attack());
}

#[test]
fn a_lamp_burns_in_the_hand_and_dims() {
    let mut run = holding("sample/lamp", "[]", None);
    run.frames(300);
    let left = run.meter("fuel").expect("it burns");
    assert!((294.0..=296.0).contains(&left), "{left}");
    let shines = run.shines().expect("it gives light");
    assert!((shines - left / 300.0).abs() < 1e-4, "{shines}");
    // The list says how much is left, and the game waits behind it.
    run.tap(KeyCode::KeyI);
    run.frames(300);
    assert_eq!(run.meter("fuel"), Some(left));
    let world = run.app.world_mut();
    let screen = world.query::<&SheetScreen>().iter(world).next().expect("the list");
    let row = &screen.model.columns[0][0].rows[0];
    assert_eq!((row.name.as_str(), row.detail.clone()), ("Lamp", format!("Fuel: {left} / 300 s")));
    assert!(row.progress.is_some_and(|p| (p - left / 300.0).abs() < 1e-4));
    run.tap(KeyCode::KeyI);
    let stack = run.app.world().resource::<Belongings>().held().expect("the lamp").id;
    run.app.world_mut().resource_mut::<Belongings>().hold(stack);
    run.frames(300);
    assert_eq!(run.shines(), None, "put away, it is dark");
    let has = run.app.world().resource::<Belongings>();
    let fuel = has.0.loadout.inventory().stacks()[0].attrs.get(&RecordId::new("fuel")).cloned();
    assert_eq!(fuel, Some(AttrValue::Float(left)), "put away, it does not burn");
}

/// Two items that look the same share the drawn thing in the hand, but not its light.
#[test]
fn a_dark_twin_of_the_lamp_gives_no_light() {
    let mut content = Content::load("start").expect("the sample's files load");
    let source = content.records.add_source("test", &[]);
    let twin = r#"[define(kind: "sample.item", id: "test/twin", value: (
        name: "Twin", interact: "sample/item", shape: Cylinder(radius: 0.08, height: 0.25), material: Yellow, hold: (0.4, 0.8, 0.3),
    ))]"#;
    let read = apply_record_file(&mut content.records, source, twin, RecordFormat::Ron).expect("the records parse");
    assert!(read.errors.is_empty(), "{:?}", read.errors);
    content.items = sf_sample::items(&content.records);
    let mut run = Run::new(content);
    run.frames(60);
    let mut has = run.app.world_mut().resource_mut::<Belongings>();
    let [lamp, dark] = ["sample/lamp", "test/twin"].map(|id| has.0.loadout.add(RecordId::new(id), 1, Attrs::new()).expect("room"));
    has.hold(lamp);
    run.frames(2);
    let world = run.app.world_mut();
    let held = world.query_filtered::<Entity, With<Shines>>().single(world).expect("the lamp shines");
    // What the view does; there is none in a test.
    world.entity_mut(held).insert(PointLight::default());
    world.resource_mut::<Belongings>().hold(dark);
    run.frames(2);
    let there = run.app.world().get_entity(held).expect("it looks the same, so it stays");
    assert!(!there.contains::<Shines>() && !there.contains::<PointLight>());
}

/// Put down, picked up, saved and loaded: the fuel is the same.
#[test]
fn a_used_one_stays_used_in_the_world_and_in_a_save() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut run = holding("sample/lamp", "[]", Some(folder.path()));
    run.frames(200);
    assert_eq!(run.prompt(), Some(("E", "Put down Lamp")));
    run.tap(KeyCode::KeyE);
    let laid: Vec<Attrs> = run.app.world().resource::<Laid>().0.values().cloned().collect();
    assert!(matches!(laid.as_slice(), [one] if one.get(&RecordId::new("fuel")).is_some()), "{laid:?}");
    assert_eq!(run.told(KeyCode::F5), "Saved");
    run.frames(120);
    assert_eq!(run.prompt(), Some(("E", "Pick up Lamp")));
    let taken = |run: &mut Run| {
        run.tap(KeyCode::KeyE);
        assert!(run.app.world().resource::<Laid>().0.is_empty());
        run.app.world().resource::<Belongings>().0.loadout.inventory().stacks().iter().map(|s| s.attrs.clone()).collect::<Vec<_>>()
    };
    assert_eq!(taken(&mut run), laid);
    assert_eq!(run.told(KeyCode::F9), "Loaded");
    run.frames(60);
    assert_eq!(run.app.world().resource::<Belongings>().0.loadout.inventory().stacks(), []);
    assert_eq!(run.prompt(), Some(("E", "Pick up Lamp")), "after a load");
    assert_eq!(taken(&mut run), laid);
}

/// A made-up item with a meter of its own is two records; it warns, runs out and is gone.
#[test]
fn one_more_that_burns_away_is_a_file() {
    let torch = r#"[
        define(kind: "sample.item", id: "test/torch", value: (name: "Torch", interact: "sample/item", shape: Box(size: (0.1, 0.4, 0.1)), hold: (0.4, 0.8, 0.3))),
        define(kind: "sf.effects.item", id: "test/torch", value: (
            meters: { "pitch": (title: "Pitch", max: 4.0, warn_below: 2.5, at_zero: UseUp, gives: { "light": (0.5, 1.0) }) },
            changes: { "burns": (on: Every(0.5), meter: "pitch", by: -1.0) },
        )),
    ]"#;
    let mut run = {
        let mut content = Content::load("start").expect("the sample's files load");
        let source = content.records.add_source("test", &[]);
        let read = apply_record_file(&mut content.records, source, torch, RecordFormat::Ron).expect("the records parse");
        assert!(read.errors.is_empty(), "{:?}", read.errors);
        content.items = sf_sample::items(&content.records);
        Run::new(content)
    };
    run.frames(60);
    let mut has = run.app.world_mut().resource_mut::<Belongings>();
    let stack = has.0.loadout.add(RecordId::new("test/torch"), 2, Attrs::new()).expect("room");
    has.hold(stack);
    let mut told = Vec::new();
    for _ in 0..180 {
        run.frames(1);
        told.extend(run.app.world().resource::<sf_ui_bevy::Toasts>().queue().visible().iter().map(|t| t.text.clone()).filter(|t| !told.contains(t)).collect::<Vec<_>>());
    }
    assert_eq!(told, ["Torch: Pitch is running low", "Torch: Pitch is used up"]);
    assert_eq!((run.has(), run.shines()), (vec![("test/torch".to_owned(), 1)], None));
}

#[test]
fn a_mistake_stops_the_start_by_name() {
    for (set, says) in [
        (r#""changes.dulls.meter": "egde""#, "`sample/blade`: changes.dulls.meter: the item has no meter `egde` (written by test)"),
        (r#""changes.dulls.on": Dies"#, "nothing in this game tells of `Dies`"),
        (r#""meters.edge.gives": {"weight": (0.0, 1.0)}"#, "`sample/blade`: nothing here asks for the number `weight`"),
    ] {
        let mut content = Content::load("start").expect("the sample's files load");
        let source = content.records.add_source("test", &[]);
        let patch = format!(r#"[patch(kind: "sf.effects.item", id: "sample/blade", set: {{{set}}})]"#);
        apply_record_file(&mut content.records, source, &patch, RecordFormat::Ron).expect("the records parse");
        let told = SamplePlugin::new(content).err().expect("it is refused");
        assert!(told.contains(says), "{told}");
    }
}
