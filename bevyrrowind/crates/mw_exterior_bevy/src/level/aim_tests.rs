//! BG-240: what the player's focus ray meets among a level's own objects. The bodies are the ones `level::spawn` makes,
//! the ray is the game's (`mw_player_bevy::add_focus`); no install is needed.

use bevy::ecs::system::RunSystemOnce;
use mw_doors_bevy::DoorUser;
use mw_game_core::player::PlayerMode;
use mw_player_bevy::Focus;
use sf_records::RecordDb;
use sf_script_bevy::ScriptPlacements;
use sf_world_bevy::FadeTransition;

use super::*;

/// The level's bodies in the world and a camera with the game's focus ray, looking nowhere yet.
pub(super) fn stand(app: &mut App, level: Level) {
    let ws = worldspace(&level.name);
    let setup =
        LevelSetup { level: Arc::new(level), worldspace: ws.clone(), actors: Arc::from(Vec::new()), placed: Vec::new(), solids: Vec::new(), texture_lab: None, rock_lab: None, camera: String::new() };
    app.init_resource::<WorldspaceRegistry>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<Assets<Image>>()
        .init_resource::<Physics>()
        .init_resource::<Surfaces>()
        .init_resource::<ScriptPlacements>()
        .init_resource::<FadeTransition>()
        .insert_resource(PlayerMode { on: true, paused: false, body: None, last_ground: None })
        .insert_resource(ActiveLevel(setup));
    mw_player_bevy::add_focus(app, Some(Arc::new(RecordDb::new())));
    app.world_mut().run_system_once(spawn).expect("the level is built");
    app.world_mut().resource_mut::<Physics>().world_mut(&ws).expect("the level's bodies").refresh_queries();
    let root = WorldspaceRegistry::ensure_in(app.world_mut(), &ws).root;
    app.world_mut().spawn((DoorUser, CellCoord::default(), Transform::default(), GlobalTransform::default(), ChildOf(root)));
}

/// The camera at `eye`, turned to `at`.
pub(super) fn look(app: &mut App, eye: Vec3, at: Vec3) {
    let (cell, transform) = to_grid(WorldPos::from_f64(eye.as_dvec3()));
    let transform = transform.looking_to(at - eye, Vec3::Y);
    let mut camera = app.world_mut().query_filtered::<(&mut CellCoord, &mut Transform, &mut GlobalTransform), With<DoorUser>>();
    let (mut c, mut t, mut g) = camera.single_mut(app.world_mut()).expect("one camera");
    (*c, *t, *g) = (cell, transform, transform.into());
}

const YARD: &str = r#"(name: "yard", cameras: [(name: "all", eye: (5.0, 5.0, 5.0), target: (0.0, 0.0, 0.0))], objects: [
    (name: "floor", shape: Ground(size: (20.0, 20.0))),
    (name: "gong", shape: Box(size: (0.5, 1.5, 0.5)), at: (2.0, 0.0, 0.0), interact: Some("made/gong")),
    (name: "wall", shape: Box(size: (0.5, 1.5, 0.5)), at: (-2.0, 0.0, 0.0)),
    (name: "crate", shape: Box(size: (0.5, 0.5, 0.5)), at: (0.0, 0.0, 2.0), dynamic: Some(5.0), interact: Some("made/crate")),
    (name: "ghost", shape: Box(size: (0.5, 1.5, 0.5)), at: (0.0, 0.0, -2.0), collide: false, interact: Some("made/ghost")),
])"#;

#[test]
fn the_ray_finds_the_level_objects_that_name_a_def() {
    let level = Level::parse(YARD).expect("the level parses");
    let points = sf_level_bevy::points::points(&level);
    let of = |def: &str| points.iter().find(|p| p.def.as_str() == def).map(|p| p.placement.0).expect("a point");
    let mut app = App::new();
    stand(&mut app, level);
    let mut seen = |at: Vec3| {
        look(&mut app, Vec3::new(0.0, 1.0, 0.0), at);
        app.update();
        let f = app.world().resource::<Focus>();
        assert_eq!(f.hit.map(|h| h.handle), f.target.as_ref().map(|t| t.handle));
        f.target.as_ref().map(|t| (t.handle.0, t.record.clone(), t.name.clone(), t.verb.is_some()))
    };
    assert_eq!(seen(Vec3::new(2.0, 1.0, 0.0)), Some((of("made/gong"), "made/gong".into(), "gong".into(), false)), "a static one, by its level name without a text");
    assert_eq!(seen(Vec3::new(0.0, 0.4, 2.0)), Some((of("made/crate"), "made/crate".into(), "crate".into(), false)), "a loose one");
    assert_eq!(seen(Vec3::new(-2.0, 1.0, 0.0)), None, "a wall names no def");
    assert_eq!(seen(Vec3::new(0.0, 1.0, -2.0)), None, "nothing to hit without a collider");

    let placements = app.world().resource::<ScriptPlacements>();
    assert!(placements.loaded.is_empty(), "scripts and saves never hear of them");
    app.world_mut().resource_mut::<FocusBodies>().clear();
    look(&mut app, Vec3::new(0.0, 1.0, 0.0), Vec3::new(2.0, 1.0, 0.0));
    app.update();
    assert!(app.world().resource::<Focus>().hit.is_none(), "the level is gone");
}
