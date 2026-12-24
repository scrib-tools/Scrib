//! Whose body the focus ray hits: the loaded placements are walked when the thing looked at changes, not every frame, and
//! what is remembered is never wrong. The ray is the game's ([`add_focus`]), the placements and bodies are made up.

use sf_physics::{BodyDesc, ShapeRef};
use sf_script_bevy::Placed;
use sf_world_bevy::WorldspaceRegistry;

use super::*;

/// The thing looked at, among [`CROWD`] others.
const THING: u128 = 7;
const CROWD: u128 = 5000;

fn ws(name: &str) -> WorldspaceId {
    WorldspaceId::new(name)
}

fn placed(record: &str, worldspace: &str) -> Placed {
    Placed { record: record.into(), worldspace: worldspace.into(), position: [0.0; 3], radius: 0.0 }
}

/// A box a metre and a half before the camera of [`rig`], alone in a new physics world.
fn a_box(app: &mut App, worldspace: &str) -> BodyId {
    let mut physics = Physics::default();
    let at = WorldTransform::from_pos(WorldPos::ORIGIN.offset(Vec3::NEG_Z * 1.5));
    let body = physics.insert(&ws(worldspace), &BodyDesc::fixed(at, ShapeRef::Box(Vec3::splat(0.1)), Layer::PROP));
    physics.world_mut(&ws(worldspace)).expect("its world").refresh_queries();
    app.insert_resource(physics);
    body
}

fn own(app: &mut App, worldspace: &str, placement: u128, body: BodyId) {
    app.world_mut().resource_mut::<PhysicsStreaming>().insert_placed(&ws(worldspace), PlacementId(placement), body);
}

fn load(app: &mut App, placement: u128, record: &str, worldspace: &str) {
    app.world_mut().resource_mut::<ScriptPlacements>().loaded.insert(ScriptHandle(placement), placed(record, worldspace));
}

/// A camera in `yard` that looks at a box: the body of placement [`THING`], loaded among [`CROWD`] others.
fn rig() -> (App, BodyId) {
    let mut app = App::new();
    app.init_resource::<WorldspaceRegistry>()
        .init_resource::<PhysicsStreaming>()
        .init_resource::<ScriptPlacements>()
        .init_resource::<FadeTransition>()
        .init_resource::<OwnerScans>()
        .insert_resource(PlayerMode { on: true, paused: false, body: None, last_ground: None });
    add_focus(&mut app, Some(Arc::new(RecordDb::new())));
    let root = WorldspaceRegistry::ensure_in(app.world_mut(), &ws("yard")).root;
    app.world_mut().spawn((mw_doors_bevy::DoorUser, CellCoord::default(), Transform::default(), GlobalTransform::default(), ChildOf(root)));
    let body = a_box(&mut app, "yard");
    for i in 0..CROWD {
        load(&mut app, 100 + i, "crowd", "yard");
    }
    load(&mut app, THING, "thing", "yard");
    own(&mut app, "yard", THING, body);
    (app, body)
}

/// What the player looks at after `frames` frames, and how often that took a walk over the placements.
fn seen(app: &mut App, frames: usize) -> (Option<u128>, usize) {
    app.insert_resource(OwnerScans::default());
    for _ in 0..frames {
        // The game writes the player's own entry every frame (`mw_scripts_bevy::track_player`).
        app.world_mut().resource_mut::<ScriptPlacements>().player = Some(placed("player", "yard"));
        app.update();
    }
    (app.world().resource::<Focus>().hit.map(|h| h.handle.0), app.world().resource::<OwnerScans>().0)
}

#[test]
fn looking_at_one_thing_scans_once() {
    let (mut app, _) = rig();
    assert_eq!(seen(&mut app, 100), (Some(THING), 1));
    // Looking away and back is no new thing.
    let mut camera = app.world_mut().query_filtered::<&mut GlobalTransform, With<mw_doors_bevy::DoorUser>>();
    *camera.single_mut(app.world_mut()).unwrap() = Transform::default().looking_to(Vec3::X, Vec3::Y).into();
    assert_eq!(seen(&mut app, 10), (None, 0));
    let mut camera = app.world_mut().query_filtered::<&mut GlobalTransform, With<mw_doors_bevy::DoorUser>>();
    *camera.single_mut(app.world_mut()).unwrap() = GlobalTransform::default();
    assert_eq!(seen(&mut app, 10), (Some(THING), 0));
}

/// The thing goes and another gets a body with the very same id (a world built anew counts from the start).
#[test]
fn a_body_id_used_again_is_somebody_else() {
    let (mut app, old) = rig();
    assert_eq!(seen(&mut app, 1).0, Some(THING));
    let new = a_box(&mut app, "yard");
    assert_eq!(new, old, "the same id");
    let mut fresh = PhysicsStreaming::default();
    fresh.insert_placed(&ws("yard"), PlacementId(8), new);
    app.insert_resource(fresh);
    load(&mut app, 8, "other", "yard");
    assert_eq!(seen(&mut app, 10), (Some(8), 1), "the old thing is still loaded, but this is not its body");
    // Unloaded with its body still there: nobody's.
    app.world_mut().resource_mut::<ScriptPlacements>().loaded.remove(&ScriptHandle(8));
    assert_eq!(seen(&mut app, 1).0, None);
}

/// Another worldspace has its own bodies: the same id there is another thing, and the same placement id counts only where it is.
#[test]
fn another_worldspace_is_asked_anew() {
    let (mut app, old) = rig();
    assert_eq!(seen(&mut app, 1).0, Some(THING));
    let cellar = WorldspaceRegistry::ensure_in(app.world_mut(), &ws("cellar")).root;
    let mut camera = app.world_mut().query_filtered::<Entity, With<mw_doors_bevy::DoorUser>>();
    let camera = camera.single(app.world()).unwrap();
    app.world_mut().entity_mut(camera).insert(ChildOf(cellar));
    let body = a_box(&mut app, "cellar");
    assert_eq!(body, old, "the same id");
    assert_eq!(seen(&mut app, 1).0, None, "the yard's thing is not in the cellar");
    load(&mut app, 9, "keg", "cellar");
    own(&mut app, "cellar", 9, body);
    assert_eq!(seen(&mut app, 10), (Some(9), 1));
}

/// A body nobody has is remembered as such while neither the placements nor the bodies are written, and its placement
/// is found on the first frame it is there, also when it came while a menu was open.
#[test]
fn a_placement_that_loads_late_is_found_at_once() {
    let (mut app, _) = rig();
    app.world_mut().resource_mut::<ScriptPlacements>().loaded.remove(&ScriptHandle(THING));
    app.update();
    assert!(app.world().resource::<Focus>().hit.is_none());
    app.insert_resource(OwnerScans::default());
    for _ in 0..100 {
        app.update();
    }
    assert_eq!(app.world().resource::<OwnerScans>().0, 0, "nothing was written: still nobody's");
    app.world_mut().resource_mut::<PlayerMode>().paused = true;
    app.update();
    load(&mut app, THING, "thing", "yard");
    app.update();
    app.world_mut().resource_mut::<PlayerMode>().paused = false;
    app.update();
    assert_eq!(app.world().resource::<Focus>().hit.map(|h| h.handle.0), Some(THING));
    // The other way round: loaded, and the body listed later.
    let (mut app, body) = rig();
    app.insert_resource(PhysicsStreaming::default());
    app.update();
    assert!(app.world().resource::<Focus>().hit.is_none());
    own(&mut app, "yard", THING, body);
    app.update();
    assert_eq!(app.world().resource::<Focus>().hit.map(|h| h.handle.0), Some(THING));
}
