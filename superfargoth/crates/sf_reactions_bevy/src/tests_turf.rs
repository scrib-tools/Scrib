//! Growing ground, headless: a made-up meadow of `material.moss` west of 12 m.

use std::sync::Arc;

use super::tests::*;
use super::*;

const MEADOW: &str = r#"[
  define(kind: "sf.effects.state", id: "flaring", value: (tag: "state.glowing.moss", lasts_s: 1.0, leaves: "bald", fx: "sparks",
    gives_off: (tags: ["heat"], reach_m: 0.7, after_s: 0.5, every_s: 1.0))),
  define(kind: "sf.effects.state", id: "bald", value: (tag: "state.bald", lasts_s: 20.0)),
  define(kind: "sf.effects.reaction", id: "flare", value: (on: ["heat"], has: ["material.moss"], lacks: ["state"], gives: "flaring")),
]"#;

fn meadow() -> App {
    let mut app = app_of(&[CONTENT, MEADOW], true);
    app.insert_resource(Turf(Arc::new(|x, _| (x < 12.0).then(|| Growth { height: 0.0, tags: vec![Tag::new("material.moss")] }))));
    app
}

fn cells(app: &mut App) -> Vec<(CellKey, String)> {
    let rules = app.world().resource::<WorldRulesRes>().0.clone();
    let mut all: Vec<_> = app
        .world_mut()
        .query::<(&TurfCell, &Carrying)>()
        .iter(app.world())
        .map(|(c, carrying)| (c.0, carrying.states().running().map(|s| rules.state_id(s).to_string()).collect::<Vec<_>>().join(" ")))
        .collect();
    all.sort();
    all
}

#[test]
fn fire_goes_over_the_meadow_stops_at_its_edge_and_it_grows_back() {
    let mut app = meadow();
    // Near enough to the edge that the ceiling does not end the fire before it.
    strike(&mut app, "heat", 6.1);
    assert_eq!(cells(&mut app), [((4, -1), "flaring".to_owned()), ((4, 0), "flaring".to_owned())], "only where it struck: on the border of two");
    wait(&mut app, 0.6);
    assert_eq!(cells(&mut app).len(), 12, "and then all around them");
    wait(&mut app, 6.0);
    let all = cells(&mut app);
    assert!(all.iter().all(|((x, _), _)| *x < 8), "bare ground from 12 m on: {all:?}");
    assert!(all.iter().any(|((x, _), _)| *x == 7), "up to its edge");
    assert_eq!(all.iter().find(|(key, _)| *key == (4, 0)).map(|(_, s)| s.as_str()), Some("bald"));
    assert!(all.len() <= 150);
    wait(&mut app, 45.0);
    assert_eq!((cells(&mut app).len(), app.world().resource::<Awake>().cells(), app.world().resource::<Awake>().carriers()), (0, 0, 0));
}

#[test]
fn a_full_meadow_catches_no_more_and_the_fire_ends() {
    let mut app = meadow();
    set(&mut app, "magic.world.turf_cells_max", 20);
    strike(&mut app, "heat", 0.1);
    for _ in 0..40 {
        wait(&mut app, 0.2);
        assert!(cells(&mut app).len() <= 20);
    }
    let all = cells(&mut app);
    assert_eq!(all.len(), 20);
    assert!(all.iter().all(|(_, s)| s == "bald"), "{all:?}");
    set(&mut app, "magic.world.turf_cells_max", 0);
    strike(&mut app, "heat", -60.0);
    assert_eq!(cells(&mut app).len(), 20, "none: grass does not burn");
}

#[test]
fn the_cells_are_as_wide_as_the_tunable_says() {
    let mut app = meadow();
    set(&mut app, "magic.world.turf_cell_m", 4.0);
    strike(&mut app, "heat", 9.0);
    assert_eq!(cells(&mut app), [((2, -1), "flaring".to_owned()), ((2, 0), "flaring".to_owned())]);
}

#[test]
fn a_burning_thing_lights_the_meadow_it_lights_who_stands_in_it_and_water_stops_it() {
    let mut app = meadow();
    let post = thing(&mut app, &["fuel"], 0.1);
    let far = body(&mut app, 6.0);
    app.world_mut().write_message(Told { who: post, what: Tell::Meets(vec![Tag::new("heat")]) });
    wait(&mut app, 0.1);
    assert_eq!(cells(&mut app), [], "it glows, the meadow does not yet");
    wait(&mut app, 1.1);
    assert!(!cells(&mut app).is_empty());
    wait(&mut app, 2.5);
    assert_eq!(on(&app, far), ["ablaze"]);
    // Every cell that glows is put out, so none lights the next.
    app.world_mut().write_message(Stimulus { tags: vec![Tag::new("water")], at: at(0.0), radius: 40.0 });
    wait(&mut app, 0.1);
    let all = cells(&mut app);
    assert!(all.iter().all(|(_, s)| s == "damp" || s == "bald damp" || s == "damp bald" || s == "bald"), "{all:?}");
    let known = all.len();
    wait(&mut app, 1.5);
    assert!(cells(&mut app).len() <= known, "it goes no further");
}

#[test]
fn what_does_nothing_else_to_moss_makes_a_patch_as_on_bare_ground() {
    let mut app = meadow();
    strike(&mut app, "cold", 0.0);
    let awake = app.world().resource::<Awake>();
    assert_eq!((awake.patches(), awake.cells()), (1, 0));
}

#[test]
fn ground_far_below_does_not_catch_and_off_or_over_ends_it() {
    let mut app = meadow();
    app.insert_resource(Turf(Arc::new(|_, _| Some(Growth { height: -4.0, tags: vec![Tag::new("material.moss")] }))));
    strike(&mut app, "heat", 0.0);
    assert_eq!(cells(&mut app), []);
    let mut app = meadow();
    strike(&mut app, "heat", 0.0);
    assert!(!cells(&mut app).is_empty());
    app.world_mut().write_message(StartOver);
    wait(&mut app, 0.05);
    assert_eq!((cells(&mut app).len(), app.world().resource::<Awake>().cells()), (0, 0));
    strike(&mut app, "heat", 0.0);
    set(&mut app, "magic.world.enabled", false);
    assert_eq!((cells(&mut app).len(), app.world().resource::<Awake>().cells()), (0, 0));
}
