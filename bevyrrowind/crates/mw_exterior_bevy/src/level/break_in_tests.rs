//! LW-10 reach (scene `level-break-in`): what the level says of owners, the lock, the jail and the chest for stolen goods
//! reaches the crime host as the actors and things it means, and every row of the panel is a tunable of the game's catalog.

use sf_rpg::ActorKey;
use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_world::PlacementId;

use super::actors::{ActorSetup, placed_id};
use super::{find, kit, law, worldspace};

const LEVEL: &str = "break-in";

#[test]
fn the_house_is_the_traders_its_chest_is_locked_and_the_pen_is_the_jail() {
    let level = find(LEVEL).expect("the level loads").1;
    // As `actors::resolve` keys them, which needs the game's records.
    let actors: Vec<ActorSetup> = (1u128..)
        .zip(&level.actors)
        .map(|(i, def)| ActorSetup { def: def.clone(), kind: "NPC_", placement: PlacementId(i) })
        .collect();
    let trader = actors.iter().find(|a| a.def.spawn == "trader").map(|a| ActorKey(a.placement.0));
    let id = |name: &str| placed_id(&level.name, level.placed_named(name).expect(name).0);
    let things = law::things(&level, &actors);
    assert_eq!(things.len(), 4);
    assert!(things.iter().all(|(_, t)| t.owner == trader && t.owner.is_some()));
    let chest = &things.iter().find(|(p, _)| *p == id("strongbox")).expect("the chest").1;
    assert_eq!(chest.lock, Some(10));
    let ws = worldspace(LEVEL);
    let law = law::law(&level, &ws).expect("a law");
    assert_eq!((&law.worldspace, law.evidence), (&ws, Some(id("evidence"))));
    let pen = level.objects.iter().find(|o| o.name.as_deref() == Some("pen-north")).expect("the pen");
    assert!((law.jail.to_f64().x - f64::from(pen.at.x)).abs() < 1e-3, "in the pen");
    assert!(level.player_items.iter().any(|(item, n)| item.starts_with("pick_") && *n > 0), "a pick to open it with");
}

#[test]
fn the_scene_shows_the_steps_and_its_panel_binds() {
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"level-break-in\"").expect("the scene")..];
    let scene = &scene[..scene.find("\n        ),").expect("its end")];
    assert!(scene.contains("level: \"break-in\"") && scene.contains("\"crime.report.walk=true\"") && scene.contains("\"LW-10\""));
    assert!(scene.contains("\"audio.event.enabled=true\"") && scene.contains("\"AU-11\""));
    let kit: Kit = kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    kit.check_bindings(|t| catalog.id(t).is_some(), |_| false).expect("every row is a tunable of the catalog");
}
