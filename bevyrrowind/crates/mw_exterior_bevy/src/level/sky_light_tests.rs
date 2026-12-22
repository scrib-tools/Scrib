//! What the owner's GI-sky-1 check asks is there to see (CONTRIBUTING "A check is proven reachable first"): the level loads
//! with its six spots near the start, every spot's roofs and walls draw into the shelter maps and the ground does not,
//! the camera is one the sky visibility reaches (its kit: `mw_devtools_bevy`'s `look_reach_tests`). No window, no GPU, no install.

use std::sync::Arc;

use bevy::light::NotShadowCaster;
use bevy::mesh::skinning::SkinnedMesh;
use bevy::prelude::*;
use mw_game_core::exterior::ExteriorCamera;
use sf_level::{Level, Shape};
use sf_surface_bevy::{NoSurfaceShelter, SurfaceWeatherCamera};
use sf_world_bevy::WorldspaceRegistry;

use super::{ActiveLevel, LevelSetup};

const NAME: &str = "sky-light";

fn level() -> Level {
    super::find(NAME).expect("levels/sky-light.ron parses").1
}

/// The spots, as the level names their parts.
const SPOTS: [(&str, &[&str]); 5] = [
    ("hall", &["hall-north", "hall-south", "hall-end", "hall-roof"]),
    ("alley", &["alley-west", "alley-east"]),
    ("eave", &["house-wall", "eave"]),
    ("bridge", &["bridge-deck", "bridge-pier-west", "bridge-pier-east"]),
    ("stall", &["stall-roof", "stall-post-nw", "stall-post-ne", "stall-post-sw", "stall-post-se"]),
];

/// The six spots (open ground is the ground itself) are within 35 m of the start camera, the roofs, eave and deck are
/// boxes with a thickness (a face that looks down), and the stall has no counter under its roof.
#[test]
fn the_six_spots_are_near_the_start_and_roofs_are_boxes() {
    let level = level();
    let eye = level.cameras[0].eye;
    for (spot, parts) in SPOTS {
        for part in parts {
            let o = level.objects.iter().find(|o| o.name.as_deref() == Some(part)).unwrap_or_else(|| panic!("{spot}: no object {part}"));
            let d = ((o.at.x - eye.x).powi(2) + (o.at.z - eye.z).powi(2)).sqrt();
            assert!(d <= 35.0, "{spot}/{part} is {d:.1} m from the start camera");
            assert!(matches!(o.shape, Shape::Box { .. }), "{part} is a box");
        }
    }
    for roof in ["eave", "bridge-deck", "stall-roof", "hall-roof"] {
        let o = level.objects.iter().find(|o| o.name.as_deref() == Some(roof)).unwrap();
        let Shape::Box { size } = o.shape else { unreachable!() };
        assert!(size.y >= 0.2 && o.at.y > 2.0, "{roof}: a slab with a down-facing side, off the ground");
    }
    // The stall's columns hold nothing but its posts and roof.
    let stall: Vec<&str> = level.objects.iter().filter_map(|o| o.name.as_deref()).filter(|n| n.starts_with("stall")).collect();
    assert_eq!(stall.len(), 5, "a roof and four posts: {stall:?}");
    // The alley's walls are 3 m apart (clear).
    let x = |n: &str| level.objects.iter().find(|o| o.name.as_deref() == Some(n)).map(|o| (o.at.x, if let Shape::Box { size } = o.shape { size.x } else { 0.0 })).unwrap();
    let ((w, ws), (e, es)) = (x("alley-west"), x("alley-east"));
    assert!(((e - es / 2.0) - (w + ws / 2.0) - 3.0).abs() < 1e-3, "the alley is 3 m between its walls");
    assert!(level.surface_weather && level.spawns.iter().any(|s| s.name == "start") && level.actors.is_empty() && level.interior.is_none());
}

/// Spawned the way the game spawns it: every object is a mesh that qualifies as a caster of the shelter maps (the filter of
/// `sf_surface_bevy::shelter`), except the ground.
#[test]
fn every_part_but_the_ground_is_a_shelter_caster() {
    let level = level();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<Assets<Image>>()
        .init_resource::<WorldspaceRegistry>()
        .init_resource::<sf_controller_bevy::Surfaces>()
        .init_resource::<mw_player_bevy::FocusBodies>();
    let ws = super::worldspace(NAME);
    let setup = LevelSetup {
        level: Arc::new(level.clone()),
        worldspace: ws,
        actors: Arc::from(Vec::new()),
        placed: Vec::new(),
        solids: Vec::new(),
        texture_lab: None,
        rock_lab: None,
        camera: String::new(),
    };
    app.insert_resource(ActiveLevel(setup)).add_systems(Update, super::spawn);
    app.update();
    let mut qualifies = Vec::new();
    let mut ground = None;
    let mut q = app.world_mut().query_filtered::<(&Name, Has<NoSurfaceShelter>, Has<NotShadowCaster>, Has<SkinnedMesh>), With<Mesh3d>>();
    for (name, no_shelter, no_shadow, skinned) in q.iter(app.world()) {
        if name.as_str() == "ground" {
            ground = Some(no_shelter);
        } else if !(no_shelter || no_shadow || skinned) {
            qualifies.push(name.to_string());
        }
    }
    assert_eq!(ground, Some(true), "the ground is out of the maps");
    qualifies.sort();
    let mut want: Vec<String> = SPOTS.iter().flat_map(|(_, parts)| parts.iter().map(|p| (*p).to_owned())).collect();
    want.sort();
    assert_eq!(qualifies, want);
}

/// The level's camera is a surface weather camera (without the request it is not, as every level before it).
#[test]
fn a_level_that_asks_gets_the_surface_layer_on_its_camera() {
    let run = |asks: bool| {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<sf_terrain_bevy::TerrainOrigin>().init_resource::<sf_surface_bevy::SurfaceOrigin>();
        if asks {
            app.insert_resource(crate::exterior::LevelSurface);
        }
        app.add_systems(Update, crate::exterior::surface_glue);
        let camera = app.world_mut().spawn(ExteriorCamera).id();
        app.update();
        app.update();
        app.world().get::<SurfaceWeatherCamera>(camera).is_some()
    };
    assert!(run(true), "a level with `surface_weather` marks its camera");
    assert!(!run(false), "a level without it leaves the camera alone");
}

// The kit (shared with `balmora-sky-light`): `mw_devtools_bevy`'s `look_reach_tests`.

/// The scene's flags: noon, clear, the eye adapting, the sky light on at the start.
#[test]
fn the_scene_holds_its_conditions() {
    let text = mw_base::GAME.text("scenes.ron");
    let at = text.find("name: \"level-sky-light\"").expect("the scene is registered");
    let scene = &text[at..text[at..].find("        ),").map_or(text.len(), |e| at + e)];
    for want in ["level: \"sky-light\"", "hour: 12.0", "\"--weather\", \"clear\"", "exposure.mode=auto", "gi.sky.enabled=true", "GI-sky-1"] {
        assert!(scene.contains(want), "the scene lacks {want}");
    }
}
