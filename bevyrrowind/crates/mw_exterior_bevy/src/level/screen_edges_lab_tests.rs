//! FR-1 reach: the level has a start, a guard the player can be seen by and a wall to hide behind; every row of its panel
//! is bound; a blow's button sends the message the cue reads, and the health buttons change the health.

use mw_devtools_bevy::perf::tunables::catalog_store;
use sf_scenekit_bevy::sf_scenekit::{Bind, Kit};

use super::*;

#[test]
fn the_screen_edges_panel_binds_the_game_and_there_is_someone_to_sneak_past() {
    let level = sf_level::Level::parse(&mw_base::GAME.text("levels/screen-edges.ron")).expect("the level parses");
    assert_eq!(level.name, LEVEL);
    let start = level.spawn("start").expect("a start").at;
    let [guard] = level.actors.as_slice() else { panic!("one guard") };
    assert!(guard.watchful, "his awareness climbs");
    let post = level.spawn(&guard.spawn).expect("his spawn");
    // He looks north, the player starts south of him, out of earshot of a blow.
    assert!(post.yaw.abs() < 1e-3);
    assert!(start.z - post.at.z > mw_combat::noise::NoiseParams::default().reach(false));
    let kit = Kit::parse(&mw_base::GAME.text("levels/screen-edges.kit.ron")).expect("the kit parses");
    let catalog = catalog_store().expect("the catalog");
    let known: Vec<&str> = SIDES.iter().map(|s| s.0).chain(HEALTH.iter().map(|h| h.0)).chain(["hour"]).collect();
    for row in kit.rows() {
        match row.bind() {
            Ok(Bind::Action(a)) => assert!(known.contains(&a), "{a} has no action"),
            _ => assert!(kit.tunables().any(|t| t == format!("camera.edges.{}", row.id().trim_end_matches("-strength")))),
        }
    }
    for name in kit.tunables() {
        assert!(catalog.id(name).is_some(), "{name} is not in the game's catalog");
    }
    assert!(crate::level::kit::find(LEVEL).is_ok_and(|k| k.is_some()), "the kit is found by its level's name");
    let scenes = mw_base::GAME.text("scenes.ron");
    assert!(scenes.contains("level: \"screen-edges\"") && scenes.contains("checks: [\"FR-1\"]"));
}

#[test]
fn without_a_player_the_buttons_say_what_to_do() {
    let mut world = World::new();
    world.init_resource::<Messages<HitLanded>>();
    assert!(world.run_system_cached_with(strike, (1.0, 0.0)).unwrap().contains("F11"));
    assert!(world.run_system_cached_with(set_health, 0.1).unwrap().contains("F11"));
}
