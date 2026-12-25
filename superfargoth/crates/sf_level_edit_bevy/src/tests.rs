//! A made-up yard changed from the console, asked by a click's ray, by the bodies in it and by the file it is saved as.

use bevy_app::App;
use bevy_ecs::system::RunSystemOnce;
use bevy_transform::components::Transform;
use glam::DVec3;
use sf_console_bevy::overlay::ConsoleSelection;
use sf_console_bevy::{ConsolePickers, ConsolePlugin, ConsoleSubmit, DevConsole};
use sf_controller::ProbeQuery;
use sf_coords::WorldPos;
use sf_level_bevy::place::take_down;
use sf_physics::Layer;
use sf_physics_bevy::Physics;

use super::*;

const YARD: &str = r#"(name: "yard", cameras: [(name: "all", eye: (5.0, 5.0, 5.0), target: (0.0, 0.0, 0.0))], objects: [
    (name: "floor", shape: Ground(size: (40.0, 40.0))),
    (name: "block", shape: Box(size: (1.0, 2.0, 1.0)), at: (0.0, 0.0, -5.0)),
    (name: "crate", shape: Box(size: (0.5, 0.5, 0.5)), at: (4.0, 0.0, 0.0), dynamic: 5.0),
    (name: "bell", shape: Box(size: (0.5, 0.5, 0.5)), at: (-4.0, 0.0, 0.0), interact: "made/bell"),
])"#;

fn ws() -> WorldspaceId {
    WorldspaceId::new("yard")
}

fn yard(folder: Option<PathBuf>) -> App {
    let mut app = App::new();
    app.add_plugins((ConsolePlugin, LevelEditPlugin)).init_resource::<Physics>().insert_resource(LevelEditHost {
        level: |_| Some((Level::parse(YARD).expect("the level parses"), ws())),
        folder,
        built: |world, placed, object| {
            world.entity_mut(placed.entity).insert(Built(object.yaw));
        },
    });
    place::add(&mut app);
    stand(&mut app, YARD);
    app
}

#[derive(Component)]
struct Built(f32);

fn stand(app: &mut App, text: &str) {
    let level = Level::parse(text).expect("the level parses");
    app.world_mut().run_system_once(move |mut host: LevelHost| host.place(&level, &ws()).len()).expect("it is built");
}

/// Runs a line; what the console said to it.
fn line(app: &mut App, text: &str) -> String {
    let from = app.world().resource::<DevConsole>().log().next_seq();
    app.world_mut().write_message(ConsoleSubmit::exec(text));
    app.update();
    app.world().resource::<DevConsole>().log().since(from).map(|l| l.text.clone()).collect::<Vec<_>>().join("; ")
}

/// Selects by a click from the middle of the yard, at half a crate's height, along `along`; the name of what it met.
fn click(app: &mut App, along: Vec3) -> Option<String> {
    // Without Bevy's own propagation: nothing here stands beyond the cell in the middle.
    let world = app.world_mut();
    let moved: Vec<_> = world.query::<(Entity, &Transform)>().iter(world).map(|(e, t)| (e, GlobalTransform::from(*t))).collect();
    for (e, t) in moved {
        world.entity_mut(e).insert(t);
    }
    let ray = Ray3d::new(Vec3::Y * 0.25, along.try_into().expect("a direction"));
    let (hits, errors) = ConsolePickers::cast(world, ray);
    assert!(errors.is_empty(), "{errors:?}");
    let entity = hits.into_iter().find_map(|h| h.entity);
    world.resource_mut::<ConsoleSelection>().0 = entity;
    Some(world.get::<Name>(entity?)?.to_string())
}

/// How high something solid stands at (x, z).
fn top(app: &mut App, x: f64, z: f64) -> f32 {
    let mut physics = app.world_mut().resource_mut::<Physics>();
    let world = physics.world_mut(&ws()).expect("its physics");
    world.refresh_queries();
    let from = WorldPos::from_f64(DVec3::new(x, 20.0, z));
    20.0 - world.probe(Layer::STATIC | Layer::PROP).cast(&ProbeQuery::ray(from, Vec3::NEG_Y, 30.0)).map_or(30.0, |(_, hit)| hit.distance)
}

fn bodies(app: &App) -> usize {
    app.world().resource::<Physics>().worlds.body_count()
}

#[test]
fn a_moved_object_is_met_and_solid_where_it_went_and_undo_brings_it_back() {
    let mut app = yard(None);
    assert_eq!(click(&mut app, Vec3::NEG_Z).as_deref(), Some("block"));
    assert!((top(&mut app, 0.0, -5.0) - 2.0).abs() < 1e-3);
    let said = line(&mut app, "level.move 3 0.5 0");
    assert!(said.contains("block: at 3.00 0.50 -5.00"), "{said}");
    assert!((top(&mut app, 3.0, -5.0) - 2.5).abs() < 1e-3 && top(&mut app, 0.0, -5.0).abs() < 1e-3, "its body went with it");
    assert_eq!(bodies(&app), 4);
    let still = app.world().resource::<ConsoleSelection>().0.expect("it stays selected");
    assert!(app.world().get::<Built>(still).is_some(), "the game was told");
    assert_eq!(click(&mut app, Vec3::NEG_Z), None, "nothing is met at the old place");
    assert_eq!(click(&mut app, Vec3::new(3.0, 0.3, -4.5)).as_deref(), Some("block"));
    line(&mut app, "level.undo");
    assert!((top(&mut app, 0.0, -5.0) - 2.0).abs() < 1e-3);
    assert_eq!(click(&mut app, Vec3::NEG_Z).as_deref(), Some("block"));
    assert!(line(&mut app, "level.undo").contains("nothing to undo"));
}

#[test]
fn turned_scaled_copied_and_deleted_each_step_goes_back() {
    let mut app = yard(None);
    click(&mut app, Vec3::NEG_Z);
    line(&mut app, "level.turn 450");
    let block = app.world().resource::<ConsoleSelection>().0.expect("selected");
    assert_eq!(app.world().get::<Built>(block).map(|b| b.0), Some(90.0));
    line(&mut app, "level.scale 2");
    assert!((top(&mut app, 0.9, -5.0) - 4.0).abs() < 1e-3);
    let said = line(&mut app, "level.copy");
    assert!(said.contains("block-2"), "{said}");
    assert_eq!(bodies(&app), 5);
    // The copy stands where a turned block's side is: two metres along the way its x points.
    assert!((top(&mut app, 0.0, -7.9) - 4.0).abs() < 1e-3);
    line(&mut app, "level.delete");
    assert_eq!((bodies(&app), app.world().resource::<ConsoleSelection>().0), (4, None));
    for left in [5, 4, 4, 4] {
        line(&mut app, "level.undo");
        assert_eq!(bodies(&app), left);
    }
    assert!((top(&mut app, 0.0, -5.0) - 2.0).abs() < 1e-3 && top(&mut app, 0.9, -5.0).abs() < 1e-3);
}

#[test]
fn a_loose_object_is_loose_again_where_it_was_put() {
    let mut app = yard(None);
    assert_eq!(click(&mut app, Vec3::X).as_deref(), Some("crate"));
    line(&mut app, "level.move 0 1 3");
    let crate_ = app.world().resource::<ConsoleSelection>().0.expect("selected");
    assert!(app.world().get::<LevelProp>(crate_).is_some());
    assert!((top(&mut app, 4.0, 3.0) - 1.5).abs() < 1e-3);
    assert_eq!(bodies(&app), 4);
}

#[test]
fn what_cannot_be_is_refused_and_changes_nothing() {
    let mut app = yard(None);
    assert!(line(&mut app, "level.move 1 0 0").contains("nothing selected"));
    assert_eq!(click(&mut app, Vec3::NEG_X).as_deref(), Some("bell"));
    assert!(line(&mut app, "level.move 1 0 0").contains("something uses this object"));
    click(&mut app, Vec3::NEG_Z);
    assert!(line(&mut app, "level.scale 0").contains("more than 0"));
    assert!(line(&mut app, "level.save hall").contains("saves no levels"));
    assert_eq!(bodies(&app), 4);
    assert!(line(&mut app, "level.undo").contains("nothing to undo"));
}

#[test]
fn the_saved_file_is_the_level_as_it_stands() {
    let folder = std::env::temp_dir().join(format!("sf_level_edit-{}", std::process::id()));
    let mut app = yard(Some(folder.clone()));
    click(&mut app, Vec3::NEG_Z);
    line(&mut app, "level.move 3 0 0");
    line(&mut app, "level.copy");
    click(&mut app, Vec3::X);
    line(&mut app, "level.delete");
    assert!(line(&mut app, "level.save ../hall").contains("letters"));
    let said = line(&mut app, "level.save hall");
    assert!(said.contains("saved"), "{said}");
    let read = |file: &str| Level::parse(&std::fs::read_to_string(folder.join(file)).expect("it is there")).expect("it parses");
    let level = read("hall.ron");
    let names: Vec<_> = level.objects.iter().map(|o| (o.name.as_deref().unwrap_or_default(), o.at.x)).collect();
    assert_eq!((level.name.as_str(), names), ("hall", vec![("floor", 0.0), ("block", 3.0), ("bell", -4.0), ("block-2", 4.0)]));
    line(&mut app, "level.undo");
    line(&mut app, "level.save hall");
    assert_eq!(read("hall.ron").objects.len(), 5, "its own file is written over");
    std::fs::write(folder.join("theirs.ron"), "mine").expect("written");
    assert!(line(&mut app, "level.save theirs").contains("choose another name"));
    assert_eq!(std::fs::read_to_string(folder.join("theirs.ron")).expect("there"), "mine");
    std::fs::remove_dir_all(folder).expect("cleaned up");
}

/// The level left and entered again is its file's: no old change is taken back into it.
#[test]
fn a_level_built_again_begins_anew() {
    let mut app = yard(None);
    click(&mut app, Vec3::NEG_Z);
    line(&mut app, "level.move 3 0 0");
    app.world_mut().run_system_once(take_down).expect("it is taken down");
    let root = app.world().resource::<WorldspaceRegistry>().get(&ws()).expect("its worldspace").root;
    app.world_mut().despawn(root);
    app.world_mut().insert_resource(WorldspaceRegistry::default());
    stand(&mut app, YARD);
    assert!(line(&mut app, "level.undo").contains("nothing to undo"));
    assert_eq!(click(&mut app, Vec3::NEG_Z).as_deref(), Some("block"));
}
