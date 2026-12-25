//! A graph parameter that follows a live switch, in a headless `App`: a made-up graph with a second set of clips behind a
//! made-up tunable.

use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use sf_tunables_bevy::sf_tunables::{Def, def};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesAppExt, TunablesPlugin};

use crate::tests::{asset_of, spawn_plain};
use crate::{AnimAsset, AnimTier, Animator, SfAnimPlugin};

const SECOND_SET: Def<bool> = def!(bool "test.second_set" = false).help("The second set of clips");

/// A character whose clip is `one`, or `two` while `test.second_set` is on (`switch`), blended over a tenth of a second.
fn two_sets(switch: &str) -> Arc<AnimAsset> {
    asset_of(&format!(
        r#"(
        params: [(name: "second", kind: Bool(false){switch})],
        nodes: {{
            "set": StateMachine(states: [(name: "first", node: "a"), (name: "second", node: "b")], transitions: [
                (from: "first", to: "second", when: [IsTrue("second")], blend: Inertialize(0.1)),
                (from: "second", to: "first", when: [IsFalse("second")], blend: Inertialize(0.1)),
            ]),
            "a": Clip(clip: "one"), "b": Clip(clip: "two"),
        }},
        layers: [(node: "set")],
    )"#
    ))
}

const SWITCHED: &str = r#", switch: Some("test.second_set")"#;

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin, TunablesPlugin, SfAnimPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(1.0 / 60.0)));
    app.add_tunable(&SECOND_SET);
    app.update();
    app
}

fn set(app: &mut App, on: bool) {
    app.world_mut().write_message(SetTunable::new("test.second_set", on.to_string(), SetBy::Console));
}

/// The set that plays, and whether it is being blended to.
fn plays(app: &App, e: Entity) -> (usize, bool) {
    let a = app.world().get::<Animator>(e).unwrap();
    (a.instance.current_state(a.asset.graph.node("set").unwrap()).unwrap(), a.instance.inertializing())
}

#[test]
fn a_switch_changes_the_clip_that_plays_and_back() {
    let mut app = app();
    let asset = two_sets(SWITCHED);
    let e = spawn_plain(&mut app, &asset, AnimTier::A0);
    app.update();
    app.update();
    assert_eq!(plays(&app, e), (0, false), "off: the first set");
    for (on, want) in [(true, 1), (false, 0), (true, 1)] {
        set(&mut app, on);
        app.update();
        assert_eq!(plays(&app, e), (want, true), "the switch blends to its set in the frame it is thrown");
        for _ in 0..12 {
            app.update();
        }
        assert_eq!(plays(&app, e), (want, false));
    }
}

#[test]
fn a_character_that_comes_later_or_gets_another_graph_obeys_the_switch_too() {
    let mut app = app();
    set(&mut app, true);
    app.update();
    let asset = two_sets(SWITCHED);
    let e = spawn_plain(&mut app, &asset, AnimTier::A0);
    app.update();
    assert_eq!(plays(&app, e).0, 1, "spawned with the switch on");
    app.world_mut().get_mut::<Animator>(e).unwrap().rebind(two_sets(SWITCHED));
    app.update();
    assert_eq!(plays(&app, e).0, 1, "a graph swapped in during play");
    app.world_mut().entity_mut(e).insert(Animator::new(two_sets(SWITCHED)));
    app.update();
    assert_eq!(plays(&app, e).0, 1, "another animator on the same character");
}

#[test]
fn a_parameter_without_a_switch_and_one_with_an_unknown_switch_stay_the_hosts() {
    let mut app = app();
    let plain = spawn_plain(&mut app, &two_sets(""), AnimTier::A0);
    let unknown = spawn_plain(&mut app, &two_sets(r#", switch: Some("test.nobody_has_this")"#), AnimTier::A0);
    set(&mut app, true);
    app.update();
    app.update();
    assert_eq!((plays(&app, plain).0, plays(&app, unknown).0), (0, 0));
}
