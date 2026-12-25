//! WILD-1 is reachable (scene `level-wildlife`): the real level, its animals and the shipped minds, headless.

use std::time::Duration;

use bevy::math::DVec3;
use bevy::time::TimeUpdateStrategy;
use sf_coords::WorldPos;
use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_scenekit_bevy::{KitActions, ScenekitPlugin};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_wildlife_bevy::sf_wildlife::settings::WILDLIFE_ENABLED;
use sf_wildlife_bevy::{WildAnimal, WildlifePlugin};
use sf_world_bevy::big_space::plugin::BigSpaceMinimalPlugins;
use sf_world_bevy::big_space::prelude::FloatingOrigin;
use sf_world_bevy::{WorldPosOf, WorldspaceRegistry, to_grid};

use super::*;

const LEVEL: &str = "wildlife";

/// The level's animals, switched on, with the player's body at its start.
fn show() -> (App, Entity, Level) {
    let level = crate::level::find(LEVEL).expect("the level loads").1;
    let ws = crate::level::worldspace(LEVEL);
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, BigSpaceMinimalPlugins, TunablesPlugin, ScenekitPlugin, WildlifePlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(50)));
    add(&mut app, &level, &ws);
    let entry = WorldspaceRegistry::ensure_in(app.world_mut(), &ws);
    let start = WorldPos::from_f64(level.spawns[0].at.as_dvec3());
    let player = app.world_mut().spawn((PlayerBody, FloatingOrigin, to_grid(start), ChildOf(entry.root))).id();
    app.world_mut().write_message(SetTunable::new("wildlife.enabled", "true", SetBy::Console));
    (app, player, level)
}

/// Runs `seconds`; the most herds seen drinking, hunting and fleeing at once.
fn run(app: &mut App, seconds: u32) -> (usize, usize, usize) {
    let mut most = (0, 0, 0);
    for _ in 0..seconds * 20 {
        app.update();
        let s = app.world().resource::<WildlifeStats>();
        most = (most.0.max(s.drinking), most.1.max(s.hunting), most.2.max(s.fleeing));
    }
    most
}

fn animals(app: &mut App) -> Vec<DVec3> {
    animals_of(app, "")
}

/// Those of `kind`; an empty one: all.
fn animals_of(app: &mut App, kind: &str) -> Vec<DVec3> {
    let all: Vec<Entity> = app.world_mut().query::<(Entity, &WildAnimal)>().iter(app.world()).filter(|(_, a)| kind.is_empty() || a.kind == kind).map(|(e, _)| e).collect();
    all.into_iter().map(|e| app.world_mut().run_system_cached_with(|In(e): In<Entity>, at: WorldPosOf| at.get(e), e).unwrap().unwrap().to_f64()).collect()
}

#[test]
fn every_herd_is_there_drinks_and_is_hunted_one_is_caught_and_none_walks_in_the_pond() {
    let (mut app, _, level) = show();
    let (drinking, hunting, fleeing) = run(&mut app, 180);
    let file = app.world().resource::<Wildlife>().file.clone();
    let all = animals(&mut app);
    let (alive, put) = (app.world().resource::<WildlifeStats>().animals, file.herds.iter().map(|h| h.count as usize).sum::<usize>());
    assert!(alive < put && alive + 3 > put, "the hunter caught one, and did not empty the land: {alive} of {put}");
    assert!(drinking > 0 && hunting > 0 && fleeing > 0, "{drinking} {hunting} {fleeing}");
    let (land, water) = (level.land.expect("a land"), f64::from(level.water.expect("a pond").level));
    for p in all {
        let ground = land.ground(p.xz()).expect("on the land");
        assert!((p.y - ground).abs() < 0.05, "{p} on {ground}");
        assert!(p.y >= water, "{p} is in the pond");
    }
}

/// The start is far enough for peace, and a walk up to a herd drives it away.
#[test]
fn the_player_can_drive_a_herd_away() {
    let (mut app, player, _) = show();
    run(&mut app, 1);
    let first = animals_of(&mut app, "dust hopper")[0];
    app.world_mut().entity_mut(player).insert(to_grid(WorldPos::from_f64(first + DVec3::X * 3.0)));
    assert!(run(&mut app, 2).2 > 0);
}

/// Close to a large one: a warning, long enough to go, then a charge.
#[test]
fn a_large_one_warns_before_it_charges() {
    let (mut app, player, _) = show();
    run(&mut app, 1);
    let ox = animals_of(&mut app, "meadow ox")[0];
    app.world_mut().entity_mut(player).insert(to_grid(WorldPos::from_f64(ox + DVec3::Z * 5.0)));
    let now = |app: &App| *app.world().resource::<WildlifeStats>();
    run(&mut app, 3);
    assert_eq!((now(&app).warning, now(&app).charging), (1, 0));
    let mut charged = false;
    for _ in 0..80 {
        app.update();
        charged |= now(&app).charging > 0;
    }
    assert!(charged);
}

#[test]
fn the_scene_turns_them_on_and_the_panel_binds() {
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"level-wildlife\"").expect("the scene")..];
    let scene = &scene[..scene.find("\n        ),").expect("its end")];
    assert!(scene.contains("level: \"wildlife\"") && scene.contains("\"wildlife.enabled=true\"") && scene.contains("\"WILD-1\", \"WILD-2\""));
    assert!(!WILDLIFE_ENABLED.default_value(), "off in the game");
    let kit: Kit = crate::level::kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    let (mut app, ..) = show();
    crate::level::kit::add(&mut app, Some(LEVEL));
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    let actions = app.world().resource::<KitActions>();
    kit.check_bindings(|t| catalog.id(t).is_some(), |a| actions.has(a)).expect("every row is bound");
    assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["WILD-1", "WILD-2"]);
}

#[test]
fn a_level_without_the_file_has_none() {
    assert!(of(&crate::level::find("spell-range").expect("another level").1, &crate::level::worldspace("spell-range"), 1).is_none());
}
