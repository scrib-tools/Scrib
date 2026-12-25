//! BG-107: a click with the console open selects who and what the game shows there, though no mesh of theirs can be read.

use bevy::MinimalPlugins;
use bevy_app::App;
use bevy_asset::Assets;
use bevy_camera::primitives::Aabb;
use bevy_camera::visibility::Visibility;
use bevy_ecs::prelude::*;
use bevy_input::InputPlugin;
use bevy_math::{Dir3, IVec3, Vec3};
use bevy_mesh::{Mesh, Mesh3d};
use bevy_shape::{Cuboid, Ray3d};
use bevy_transform::TransformPlugin;
use bevy_transform::components::{GlobalTransform, Transform};
use mw_doors_bevy::DoorUser;
use mw_walkers_bevy::{send_to::chosen_actor, walkers::ActorSpace};
use sf_ai_bevy::AiActor;
use sf_character_bevy::CharacterPlacement;
use sf_console_bevy::overlay::{ConsoleOverlayPlugin, ConsolePick, ConsoleSelection};
use sf_console_bevy::sf_tunables_bevy::{SetBy, SetTunable};
use sf_console_bevy::{ConsolePlugin, DevConsole};
use sf_controller::MoverParams;
use sf_controller_bevy::Mover;
use sf_coords::{WorldPos, WorldTransform};
use sf_stats_bevy::sf_stats::ActorKey;
use sf_physics::{BodyDesc, BodyId, Layer, ShapeRef};
use sf_physics_bevy::{Physics, PhysicsStreaming};
use sf_script::Handle;
use sf_script_bevy::{Placed, ScriptPlacements};
use sf_world::{PlacementId, WorldspaceId};
use sf_world_bevy::big_space::prelude::CellCoord;
use sf_world_bevy::WorldspaceRegistry;

use crate::console_pick::{self, BodyVisual};
use crate::FocusBodies;

const GUARD: u128 = 9;
const JAR: u128 = 4;

fn ws() -> WorldspaceId {
    WorldspaceId::new("made up")
}

/// `at` metres from the camera, which stands three grid cells out.
fn from_eye(at: Vec3) -> WorldPos {
    WorldPos::new(IVec3::new(3, 0, 0), Vec3::new(10.0, 2.0, 5.0)).offset(at)
}

/// A free camera (no player), no body in the world yet.
fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, InputPlugin, TransformPlugin, ConsolePlugin, ConsoleOverlayPlugin))
        .init_resource::<Assets<Mesh>>()
        .init_resource::<WorldspaceRegistry>()
        .init_resource::<Physics>()
        .init_resource::<PhysicsStreaming>()
        .init_resource::<ScriptPlacements>()
        .init_resource::<FocusBodies>();
    console_pick::add(&mut app);
    let root = WorldspaceRegistry::ensure_in(app.world_mut(), &ws()).root;
    let eye = Transform::from_xyz(10.0, 2.0, 5.0);
    app.world_mut().spawn((DoorUser, CellCoord::new(3, 0, 0), eye, ChildOf(root)));
    app.update();
    app
}

/// Somebody whose chest is `at` from the camera; their one mesh is on the GPU only.
fn person(app: &mut App, at: Vec3) -> Entity {
    let mut mesh = Mesh::from(Cuboid::new(0.5, 1.8, 0.5));
    let _ = mesh.take_gpu_data().expect("the renderer takes it");
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
    let feet = from_eye(at - Vec3::Y);
    let who = app
        .world_mut()
        .spawn((
            Mover::new(feet, 0.0, MoverParams::default(), feet),
            CharacterPlacement(PlacementId(GUARD)),
            AiActor(ActorKey(GUARD)),
            ActorSpace(ws()),
            Transform::from_translation(at),
            Visibility::default(),
        ))
        .id();
    let bounds = Aabb::from_min_max(Vec3::new(-0.25, -0.9, -0.25), Vec3::new(0.25, 0.9, 0.25));
    app.world_mut().spawn((Mesh3d(mesh), bounds, Transform::default(), Visibility::default(), ChildOf(who)));
    who
}

fn body(app: &mut App, at: Vec3, layer: Layer) -> BodyId {
    let mut physics = app.world_mut().resource_mut::<Physics>();
    let id = physics.insert(&ws(), &BodyDesc::fixed(WorldTransform::from_pos(from_eye(at)), ShapeRef::Box(Vec3::splat(0.4)), layer));
    physics.world_mut(&ws()).expect("the world").refresh_queries();
    id
}

/// A streamed placement of `made_jar`; no entity stands for it.
fn jar(app: &mut App, at: Vec3) {
    let id = body(app, at, Layer::STATIC);
    app.world_mut().resource_mut::<PhysicsStreaming>().insert_placed(&ws(), PlacementId(JAR), id);
    let placed = Placed { record: "made_jar".into(), worldspace: ws().as_str().into(), position: [0.0; 3], radius: 0.4 };
    app.world_mut().resource_mut::<ScriptPlacements>().loaded.insert(Handle(JAR), placed);
}

/// A click whose ray leaves the camera towards `at`; what is selected and what the console says.
fn click(app: &mut App, at: Vec3) -> (Option<Entity>, String) {
    let eye = app.world_mut().query_filtered::<&GlobalTransform, With<DoorUser>>().single(app.world()).unwrap().translation();
    app.world_mut().write_message(ConsolePick { ray: Ray3d::new(eye, Dir3::new(at).unwrap()) });
    app.update();
    let line = app.world().resource::<DevConsole>().log().lines().last().map(|l| l.text.clone()).unwrap_or_default();
    (app.world().resource::<ConsoleSelection>().0, line)
}

#[test]
fn a_clicked_person_is_the_one_the_ai_commands_take() {
    let mut app = app();
    // Far beyond the player's own reach and off the middle of the screen.
    let at = Vec3::new(12.0, 1.0, -30.0);
    let who = person(&mut app, at);
    let (selected, line) = click(&mut app, at);
    assert_eq!(selected, Some(who), "{line}");
    assert_eq!(line, format!("selected {who}"));
    assert_eq!(chosen_actor(app.world()), Ok(ActorKey(GUARD)));
    assert_eq!(click(&mut app, Vec3::X), (None, "nothing there".into()));
    // The reach is the tunable's.
    app.world_mut().write_message(SetTunable::new("console.pick.reach_m", "10", SetBy::Console));
    app.update();
    assert_eq!(click(&mut app, at).0, None, "out of reach");
}

#[test]
fn what_is_nearer_is_clicked() {
    let mut app = app();
    jar(&mut app, Vec3::NEG_Z * 8.0);
    let who = person(&mut app, Vec3::NEG_Z * 5.0);
    assert_eq!(click(&mut app, Vec3::NEG_Z).0, Some(who), "in front of the jar");
    app.world_mut().entity_mut(who).despawn();
    let (selected, line) = click(&mut app, Vec3::NEG_Z);
    assert_eq!((selected, line), (None, format!("nothing to select: made_jar, placement {JAR:032x}")));
    // Somebody behind it, or behind a hill, is not clicked.
    person(&mut app, Vec3::NEG_Z * 12.0);
    assert_eq!(click(&mut app, Vec3::NEG_Z).0, None);
    let hidden = Vec3::X * 12.0;
    person(&mut app, hidden);
    body(&mut app, Vec3::X * 6.0, Layer::TERRAIN);
    assert_eq!(click(&mut app, hidden), (None, "nothing there".into()));
}

#[test]
fn a_levels_own_object_is_clicked_by_its_body() {
    let mut app = app();
    let id = body(&mut app, Vec3::NEG_Z * 5.0, Layer::STATIC);
    let wall = app.world_mut().spawn((Name::new("wall"), BodyVisual { worldspace: ws(), id })).id();
    assert_eq!(click(&mut app, Vec3::NEG_Z), (Some(wall), format!("selected wall ({wall})")));
}
