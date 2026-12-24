//! "I am stuck" over made-up places: a floor, walls, a room, a roof, with and without a navmesh.

use bevy_app::App;
use bevy_math::Vec3;
use sf_nav::{GridBackend, GridCell, GridConfig, PolyFlags};
use sf_nav_bevy::NavMeshes;
use sf_physics::{Layer, ShapeRef};

use super::*;
use crate::unstuck::FreePlayer;

fn pos(v: Vec3) -> WorldPos {
    WorldPos::ORIGIN.offset(v)
}

/// Fixed boxes: middle, half extents.
type Boxes<'a> = &'a [(Vec3, Vec3)];

const FLOOR: (Vec3, Vec3) = (Vec3::new(0.0, -0.25, 0.0), Vec3::new(20.0, 0.25, 20.0));

/// Two walls with 0.5 m between them, under a body's width, 2 m long; the body stands between them.
const WEDGE: [(Vec3, Vec3); 2] = [(Vec3::new(-0.5, 1.5, 0.0), Vec3::new(0.25, 1.5, 1.0)), (Vec3::new(0.5, 1.5, 0.0), Vec3::new(0.25, 1.5, 1.0))];

/// The world's middle is the mesh's corner: x and z from 0 to 40, every metre walkable at height 0 but where `hole` says.
fn mesh(hole: impl Fn(f32, f32) -> bool) -> NavMeshes {
    let mut nav = GridBackend::new(GridConfig { cell_size: 1.0, tile_cells: 40 }).unwrap();
    let rows: Vec<String> = (0..40_u8).map(|z| (0..40_u8).map(|x| if hole(f32::from(x) + 0.5, f32::from(z) + 0.5) { '#' } else { '.' }).collect()).collect();
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    nav.insert_rows(&WorldspaceId::new("test"), mw_walkers_bevy::nav::HUMANOID, 0.5, &rows, |c| {
        (c == '.').then_some(GridCell::new(0.0, mw_bake::nav::GROUND, PolyFlags::WALK))
    })
    .unwrap();
    NavMeshes(Box::new(nav))
}

/// The place's boxes moved by `by`, the player at `at` + `by`; pressed once, one frame.
fn freed(list: Boxes, at: Vec3, by: Vec3, nav: Option<NavMeshes>, set: impl FnOnce(&mut App)) -> Option<Vec3> {
    let ws = WorldspaceId::new("test");
    let mut physics = Physics::default();
    for (c, half) in list {
        physics.insert(&ws, &sf_physics::BodyDesc::fixed(WorldTransform::from_pos(pos(*c + by)), ShapeRef::Box(*half), Layer::STATIC));
    }
    physics.worlds.set_active(Some(ws.clone()));
    physics.world_mut(&ws).expect("world").refresh_queries();
    let mut app = App::new();
    app.insert_resource(physics)
        .insert_resource(ActiveWorldspace(Some(ws)))
        .init_resource::<ArrivalSpot>();
    app.add_plugins(sf_console_bevy::sf_tunables_bevy::TunablesPlugin);
    app.add_message::<FreePlayer>();
    sf_nav_bevy::free_place::add(&mut app);
    app.add_systems(Update, unstuck::free_player);
    if let Some(nav) = nav {
        app.insert_resource(nav);
    }
    let start = pos(at + by);
    let player = app.world_mut().spawn((PlayerBody, ActionBody::new(Locomotion::new(start, 0.0), feel::mover_params(), WorldPos::ORIGIN))).id();
    app.insert_resource(PlayerMode { on: true, paused: false, body: Some(player), last_ground: Some(start) });
    set(&mut app);
    app.update();
    assert!(app.world().get::<AwaitingGround>(player).is_none(), "nobody asked");
    app.world_mut().write_message(FreePlayer);
    app.update();
    let to = WorldPos::ORIGIN.delta_f32(app.world().get::<ActionBody>(player).unwrap().loco.position) - by;
    let moved = app.world().get::<AwaitingGround>(player).is_some();
    assert_eq!(moved, (to - at).length() > 1e-3);
    moved.then_some(to)
}

const MIDDLE: Vec3 = Vec3::new(20.0, 0.0, 20.0);

#[test]
fn a_body_wedged_between_two_walls_comes_free() {
    let list = [FLOOR, WEDGE[0], WEDGE[1]];
    for nav in [None, Some(mesh(|_, _| false))] {
        let with = nav.is_some();
        let to = freed(&list, Vec3::ZERO, MIDDLE, nav, |_| {}).unwrap_or_else(|| panic!("mesh {with}: not freed"));
        assert!(to.y.abs() < 0.05 && to.z.abs() > 1.0 + feel::mover_params().radius, "mesh {with}: out at an end, clear of the walls: {to}");
        assert!(to.length() < 4.0, "mesh {with}: near: {to}");
    }
}

#[test]
fn the_mesh_says_where_one_can_walk() {
    let list = [FLOOR, WEDGE[0], WEDGE[1]];
    // Only the end towards +z can be walked.
    let to = freed(&list, Vec3::ZERO, MIDDLE, Some(mesh(|_, z| z < 21.0)), |_| {}).expect("freed");
    assert!(to.z > 1.0, "{to}");
}

/// A closed room of 4 m with a shelf that wedges the body in its corner; the floor goes on outside.
#[test]
fn nobody_lands_outside_a_closed_room_or_in_a_wall() {
    let wall = |x: f32, z: f32, hx: f32, hz: f32| (Vec3::new(x, 1.5, z), Vec3::new(hx, 1.5, hz));
    let list = [FLOOR, wall(-2.1, 0.0, 0.1, 2.2), wall(2.1, 0.0, 0.1, 2.2), wall(0.0, -2.1, 2.2, 0.1), wall(0.0, 2.1, 2.2, 0.1), wall(-1.2, 1.3, 0.05, 0.7)];
    for nav in [None, Some(mesh(|_, _| false))] {
        let to = freed(&list, Vec3::new(-1.7, 0.0, 1.7), MIDDLE, nav, |_| {}).expect("freed");
        let inside = 2.0 - feel::mover_params().radius;
        assert!(to.x.abs() < inside && to.z.abs() < inside, "in the room, off its walls: {to}");
    }
    // Nothing in the room is free: back to where the player came in, never through the wall.
    let full = [&list[..], &[wall(0.4, 0.0, 1.4, 1.9)]].concat();
    let came_in = Vec3::new(10.0, 0.0, 10.0);
    let to = freed(&full, Vec3::new(-1.7, 0.0, 1.7), MIDDLE, Some(mesh(|_, _| false)), |app| {
        app.world_mut().resource_mut::<ArrivalSpot>().0 = Some((pos(came_in + MIDDLE), 0.0));
    });
    assert_eq!(to.map(|t| (t - came_in).length() < 1e-3), Some(true), "{to:?}");
    assert_eq!(freed(&full, Vec3::new(-1.7, 0.0, 1.7), MIDDLE, None, |_| {}), None, "nowhere to go: stays");
}

/// A platform over a gap, as high as the ground the body stands on, is nearer than the free ground: a roof.
#[test]
fn nobody_lands_on_a_roof() {
    let street = (Vec3::new(0.0, -6.0, 0.0), Vec3::new(20.0, 0.25, 20.0));
    // The ground: a strip along x, 1 m to either side; the body between two walls across it, open towards +x only.
    let ground = (Vec3::new(5.0, -0.25, 0.0), Vec3::new(6.0, 0.25, 1.0));
    let walls = [(Vec3::new(1.5, 1.5, 0.5), Vec3::new(2.5, 1.5, 0.25)), (Vec3::new(1.5, 1.5, -0.5), Vec3::new(2.5, 1.5, 0.25))];
    let roof = (Vec3::new(-4.0, -0.25, 0.0), Vec3::new(1.5, 0.25, 4.0));
    let to = freed(&[street, ground, walls[0], walls[1], roof], Vec3::ZERO, MIDDLE, None, |_| {}).expect("freed");
    assert!(to.x > 4.0 && to.y.abs() < 0.05, "along the ground, not over the gap: {to}");
}

/// The distances are the tunables'.
#[test]
fn an_override_changes_how_far() {
    use sf_console_bevy::sf_tunables_bevy::{Tunables, sf_tunables::SetBy};
    let to = freed(&[FLOOR], Vec3::ZERO, MIDDLE, None, |app| {
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let id = t.0.id_of(&sf_nav_bevy::free_place::FREE_PLACE_LEAST_M).unwrap();
        t.0.write(id, 6.0_f32, SetBy::Console).unwrap();
    });
    assert!(to.is_some_and(|t| (6.0..7.0).contains(&t.length())), "{to:?}");
}
