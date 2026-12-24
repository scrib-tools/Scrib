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

/// The player at `at` + `by` among the boxes moved by `by`; nothing pressed yet.
struct Place {
    app: App,
    player: Entity,
    by: Vec3,
}

impl Place {
    fn new(list: Boxes, at: Vec3, by: Vec3, nav: Option<NavMeshes>) -> Self {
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
            .init_resource::<Time<Real>>()
            .init_resource::<ArrivalSpot>();
        app.add_plugins(sf_console_bevy::sf_tunables_bevy::TunablesPlugin);
        app.add_message::<FreePlayer>();
        sf_nav_bevy::free_place::add(&mut app);
        app.add_systems(Update, unstuck::free_player);
        if let Some(nav) = nav {
            app.insert_resource(nav);
        }
        let start = pos(at + by);
        let character = ActionCharacter::new(PLAYER_CHARACTER, ActionState::new(RuleKey::of("loco")), CharacterParams::default());
        let body = ActionBody::new(Locomotion::new(start, 0.0), feel::mover_params(), WorldPos::ORIGIN);
        let player = app.world_mut().spawn((PlayerBody, body, character)).id();
        app.insert_resource(PlayerMode { on: true, paused: false, body: Some(player), last_ground: Some(start) });
        Self { app, player, by }
    }

    fn came_in(&mut self, at: Vec3) {
        self.app.world_mut().resource_mut::<ArrivalSpot>().0 = Some((pos(at + self.by), 0.0));
    }

    fn at(&self) -> Vec3 {
        WorldPos::ORIGIN.delta_f32(self.app.world().get::<ActionBody>(self.player).unwrap().loco.position) - self.by
    }

    /// One press, one frame: where the body was put, if it was.
    fn press(&mut self) -> Option<Vec3> {
        let before = self.at();
        self.app.world_mut().entity_mut(self.player).remove::<AwaitingGround>();
        self.app.world_mut().write_message(FreePlayer);
        self.app.update();
        let moved = self.app.world().get::<AwaitingGround>(self.player).is_some();
        assert_eq!(moved, (self.at() - before).length() > 1e-3);
        moved.then(|| self.at())
    }

    fn wait(&mut self, secs: f32) {
        self.app.world_mut().resource_mut::<Time<Real>>().advance_by(std::time::Duration::from_secs_f32(secs));
    }

    fn state(&mut self) -> Mut<'_, ActionCharacter> {
        self.app.world_mut().get_mut::<ActionCharacter>(self.player).unwrap()
    }
}

/// [`Place`], pressed once.
fn freed(list: Boxes, at: Vec3, by: Vec3, nav: Option<NavMeshes>, set: impl FnOnce(&mut App)) -> Option<Vec3> {
    let mut place = Place::new(list, at, by, nav);
    set(&mut place.app);
    place.app.update();
    assert!(place.app.world().get::<AwaitingGround>(place.player).is_none(), "nobody asked");
    place.press()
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

/// Four walls of 3 m around 5 m of floor, open above; more floor outside.
const PIT: [(Vec3, Vec3); 5] = [
    FLOOR,
    (Vec3::new(-2.6, 1.5, 0.0), Vec3::new(0.1, 1.5, 2.7)),
    (Vec3::new(2.6, 1.5, 0.0), Vec3::new(0.1, 1.5, 2.7)),
    (Vec3::new(0.0, 1.5, -2.6), Vec3::new(2.7, 1.5, 0.1)),
    (Vec3::new(0.0, 1.5, 2.6), Vec3::new(2.7, 1.5, 0.1)),
];
const OUTSIDE: Vec3 = Vec3::new(10.0, 0.0, 10.0);

/// The nearest ground in a pit is the pit's: the second press goes on to where the player came in, a press long after does not.
#[test]
fn a_second_press_leads_out_of_a_pit() {
    let pit = |t: Vec3| t.x.abs() < 2.5 && t.z.abs() < 2.5;
    let mut place = Place::new(&PIT, Vec3::ZERO, MIDDLE, None);
    place.came_in(OUTSIDE);
    assert!(place.press().is_some_and(pit), "first the nearest ground");
    place.wait(5.0);
    assert!(place.press().is_some_and(|t| (t - OUTSIDE).length() < 1e-3), "then where the player came in: {}", place.at());

    let mut place = Place::new(&PIT, Vec3::ZERO, MIDDLE, None);
    place.came_in(OUTSIDE);
    assert!(place.press().is_some_and(pit));
    place.wait(sf_nav_bevy::free_place::FREE_PLACE_AGAIN_S.default_value() + 1.0);
    assert!(place.press().is_some_and(pit), "another time, another trouble: {}", place.at());
}

/// A save made inside a wall: it is also where the player came in and last stood. Without that, never through a wall.
#[test]
fn a_body_loaded_inside_a_wall_comes_out() {
    let wall = (Vec3::new(0.0, 1.5, 0.0), Vec3::new(1.0, 1.5, 3.0));
    for nav in [None, Some(mesh(|_, _| false))] {
        let with = nav.is_some();
        let mut place = Place::new(&[FLOOR, wall], Vec3::ZERO, MIDDLE, nav);
        assert_eq!(place.press(), None, "mesh {with}: came in elsewhere, nothing known");
        place.came_in(Vec3::ZERO);
        let to = place.press().unwrap_or_else(|| panic!("mesh {with}: not freed"));
        assert!(to.x.abs() > 1.0 + feel::mover_params().radius && to.y.abs() < 0.05, "mesh {with}: beside the wall: {to}");
    }
}

/// Where the player came in is far away and its ground no longer loaded: the body goes there and is held until it is.
#[test]
fn an_arrival_spot_that_is_not_loaded_still_counts() {
    let far = Vec3::new(400.0, 0.0, 400.0);
    let wall = (Vec3::new(0.0, 1.5, 0.0), Vec3::new(1.0, 1.5, 3.0));
    let mut place = Place::new(&[FLOOR, wall], Vec3::ZERO, MIDDLE, None);
    place.came_in(far);
    assert_eq!(place.press(), None, "no ground there, and none to come");
    let known = tests::knows_the_cell_of(&WorldspaceId::new("test"), pos(far + MIDDLE));
    place.app.insert_resource(known).init_resource::<sf_physics_bevy::PhysicsStreaming>();
    assert!(place.press().is_some_and(|t| (t - far).length() < 1e-2), "{}", place.at());
}

/// Pressed in a fall: the landing at the new place is not that fall's.
#[test]
fn the_fall_is_forgotten() {
    let mut place = Place::new(&[FLOOR], Vec3::ZERO, MIDDLE, None);
    {
        let body = &mut place.state().state.body;
        (body.grounded, body.fall_height, body.air_vspeed) = (false, 40.0, -25.0);
    }
    assert!(place.press().is_some());
    let body = place.state().state.body;
    assert_eq!((body.fall_height, body.air_vspeed), (0.0, 0.0));
}

/// A seated body would sit on at the new place: it stays.
#[test]
fn a_seated_body_stays() {
    let mut place = Place::new(&[FLOOR], Vec3::ZERO, MIDDLE, None);
    place.state().state.seat = Some(sf_action::SeatState {
        target: TargetId(1),
        slot: 0,
        back: sf_anim::RootPose::IDENTITY,
        yaw: 0.0,
        entered: true,
        stand: sf_anim::RootPose::IDENTITY,
        blend_s: 0.0,
    });
    assert_eq!(place.press(), None);
    place.state().state.seat = None;
    assert!(place.press().is_some(), "stood up");
}
