//! What a hard surface turns away, in the streamed place of [`super`]: real flights at real bodies, from the launch until it lies. A room
//! 9 m deep, well inside the one loaded cell: ground at 0, a wall ahead at `z` = [`WALL_M`] of a made-up surface, one behind at [`BACK_M`]. How it looks nobody has judged here.

use std::f32::consts::FRAC_PI_2;

use sf_combat::projectile::{Launch, ProjectileSpec};
use sf_combat_bevy::projectile::{LaunchProjectile, SfProjectilePlugin};
use sf_controller::{CollisionMesh, StaticShape, SurfaceId, SurfaceSheet, SurfaceTable, SurfaceTexture};
use sf_physics_bevy::sf_physics::{BodyDesc, BodyKind, Layer, MeshShape, ShapeRef};
use sf_physics_bevy::{Physics, PhysicsStreaming};

use super::*;
use crate::shot::Flying;
use crate::shot_tests::Rig;

const WALL_M: f32 = 11.0;
const BACK_M: f32 = 2.0;
/// The dart's half width, m.
const HALF: f32 = 0.02;
/// How far a body may press into another while it is stopped, m.
const PRESS: f32 = 0.03;

/// Bounces off "zorpstuff", sticks in the rest.
fn springy(off: f32) -> Impacts {
    let bounce = Impact::Bounce { off, along: 0.5, spin: 0.4 };
    Impacts { default: Impact::Stick { depth_m: DEPTH }, surfaces: BTreeMap::from([("zorpstuff".to_owned(), bounce)]), ..Impacts::default() }
}

/// The triangles of a box as a level's walls and a cooked model are solid. The first two are the side at -z, below and above its diagonal.
fn hull(half: Vec3, surface: SurfaceId) -> CollisionMesh {
    let positions = (0..8).map(|i| [[-half.x, half.x][i & 1], [-half.y, half.y][i >> 1 & 1], [-half.z, half.z][i >> 2]]).collect();
    let triangles: Vec<[u32; 3]> =
        vec![[0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]];
    let surfaces = vec![surface; triangles.len()];
    CollisionMesh { positions, triangles, surfaces }
}

/// [`hull`], all of `surface`.
fn block(half: Vec3, surface: SurfaceId) -> ShapeRef {
    ShapeRef::Mesh(MeshShape::new(&hull(half, surface)).expect("a mesh"))
}

struct Room {
    field: Field,
    /// A dart as a drawn bow lets it go; its flight is ours.
    flying: Flying,
    token: u64,
}

impl Room {
    /// `ahead`: the surface of the wall ahead.
    fn new(ahead: &str, impact: Impacts) -> Self {
        Self::with(ahead, BodyKind::Fixed, impact)
    }

    /// [`Self::new`], the wall ahead of another `kind`: a door leaf is kinematic.
    fn with(ahead: &str, kind: BodyKind, impact: Impacts) -> Self {
        let mut rig = Rig::with(true, "blunt_twig", |_, _| {});
        rig.draw(90);
        let shot = rig.app.world().resource::<ShotsInFlight>().by_token.values().next().expect("it flies").shot.clone();
        let mut field = Field::with(true, |app| _ = app.add_plugins(SfProjectilePlugin::<Physics>::default()));
        let world = field.app.world_mut();
        let ahead = world.resource_mut::<Surfaces>().0.id(ahead);
        let by = world.spawn_empty().id();
        let mut physics = world.resource_mut::<Physics>();
        let mut solid = |kind: BodyKind, at: Vec3, half: Vec3, surface: SurfaceId| {
            let pose = WorldTransform { pos: WorldPos::from_f64(at.as_dvec3()), ..WorldTransform::IDENTITY };
            physics.insert(&ws(), &BodyDesc::new(kind, pose, block(half, surface), Layer::STATIC));
        };
        solid(BodyKind::Fixed, Vec3::new(5.0, -0.5, 5.0), Vec3::new(60.0, 0.5, 20.0), SurfaceId::default());
        solid(kind, Vec3::new(5.0, 5.0, WALL_M + 0.1), Vec3::new(60.0, 6.0, 0.1), ahead);
        solid(BodyKind::Fixed, Vec3::new(5.0, 5.0, BACK_M - 0.1), Vec3::new(60.0, 6.0, 0.1), SurfaceId::default());
        physics.world_mut(&ws()).unwrap().refresh_queries();
        let spent = Spent { impact, radius: RADIUS, piece: Some(loose_attrs(&worn(3))) };
        Self { field, flying: Flying { shot, by, ammo: RecordId::new(DART), spent, model: None }, token: 0 }
    }

    /// A dart leaves [`here`] along `dir`.
    fn launch(&mut self, dir: Vec3, speed: f32) {
        self.token += 1;
        let spec = ProjectileSpec { radius: RADIUS, speed: (0.0, 0.0), gravity_scale: 0.0, drag: 0.0, life_s: 5.0, owner_grace_s: 0.0, impact: Impacts::default() };
        let launch = Launch { token: self.token, owner: CharacterId(1), spec, from: here(), vel: dir.normalize() * speed, burst_m: 0.0 };
        let world = self.field.app.world_mut();
        world.resource_mut::<ShotsInFlight>().by_token.insert(self.token, self.flying.clone());
        world.write_message(LaunchProjectile(launch));
    }

    /// The corners of `id` where physics has it, and whether it sleeps; `None` before it is a body.
    fn corners(&self, id: PlacementId) -> Option<([Vec3; 8], bool)> {
        let world = self.field.app.world();
        let body = world.resource::<PhysicsStreaming>().body(&ws(), id)?;
        let physics = world.resource::<Physics>().world(&ws())?;
        let pose = physics.pose(body)?;
        let at = WorldPos::ORIGIN.delta_f32(pose.pos);
        let corner = |i: usize| at + pose.rotation * Vec3::new([-HALF, HALF][i & 1], [-HALF, HALF][i >> 1 & 1], [-FRONT, 0.1][i >> 2]);
        Some((std::array::from_fn(corner), physics.is_sleeping(body)?))
    }

    /// Until the one thing in the world sleeps: it and its corners there. Its middle never leaves the room; an end may press into the
    /// ground for a tick as it lands.
    fn comes_to_rest(&mut self, what: &str) -> (PlacementId, [Vec3; 8]) {
        let (mut last, mut deepest) = (None, f32::MAX);
        for _ in 0..5_000 {
            self.field.app.update();
            std::thread::sleep(Duration::from_millis(1));
            let [id] = self.field.lying()[..] else { continue };
            let Some((corners, sleeps)) = self.corners(id) else { continue };
            let c = corners.iter().sum::<Vec3>() / 8.0;
            assert!(c.is_finite() && c.y > 0.0 && c.z < WALL_M && c.z > BACK_M, "{what}: it left the room at {c}");
            deepest = deepest.min(corners.iter().map(|c| c.y).fold(f32::MAX, f32::min));
            if sleeps {
                println!("{what}: {deepest} m at its lowest, lies at {c}");
                return (id, corners);
            }
            last = Some(corners);
        }
        panic!("never at rest: {what}, last {last:?}");
    }
}

/// Head-on, slanting down, nearly along the wall, upwards; then a hard throw off a wall that takes nothing, against the one behind.
#[test]
fn it_comes_to_rest_on_the_ground_before_the_wall_and_can_be_taken() {
    for (dir, speed, off) in [
        (Vec3::Z, 40.0, 0.15),
        (Vec3::new(0.2, -0.3, 1.0), 40.0, 0.15),
        (Vec3::new(1.0, 0.0, 0.9), 40.0, 0.15),
        (Vec3::new(0.0, 0.7, 1.0), 25.0, 0.4),
        (Vec3::Z, 40.0, 0.0),
        // At 100 m/s with nothing taken it went through the thin wall behind: past what physics' CCD holds.
        (Vec3::Z, 60.0, 1.0),
    ] {
        let what = format!("{dir} at {speed} m/s, {off} kept");
        let mut room = Room::new("zorpstuff", springy(off));
        room.launch(dir, speed);
        let (id, corners) = room.comes_to_rest(&what);
        let low = corners.map(|c| c.y).into_iter().fold(f32::MAX, f32::min);
        assert!(low.abs() < PRESS, "{what}: on the ground, not {low}");
        let near = corners.map(|c| c.z).into_iter().fold(f32::MIN, f32::max);
        assert!(near < WALL_M + 1e-2, "{what}: {near} is in the wall");
        assert_eq!((room.field.waiting(), room.field.drawn(id)), (0, 1));

        let request = TakeRequest { player: PlayerId::HOST, target: id, record: RecordId::new(DART), kind: TakeKind::Item };
        room.field.app.world_mut().write_message(request);
        (0..3).for_each(|_| room.field.app.update());
        let pc = &room.field.app.world().resource::<Rpg>().state.pc.loadout;
        let [stack] = pc.inventory().stacks() else { panic!("one stack") };
        assert_eq!((stack.item.as_str(), stack.count, stack.attrs.get(&RecordId::new(mw_rpg::ATTR_HEALTH))), (DART, 1, Some(&AttrValue::Int(3))));
        assert_eq!(room.field.all_drawn(), 0);
    }
}

/// The word of the wall decides, nothing else.
#[test]
fn the_same_dart_sticks_in_the_other_wall() {
    let mut room = Room::new("wobblefoam", springy(0.15));
    room.launch(Vec3::Z, 40.0);
    room.field.until("it lies", |f| f.lying().len() == 1);
    let id = room.field.lying()[0];
    (0..60).for_each(|_| room.field.app.update());
    let (corners, sleeps) = room.corners(id).expect("a body");
    assert!(sleeps);
    let tip = corners.map(|c| c.z).into_iter().fold(f32::MIN, f32::max);
    assert!((tip - WALL_M - DEPTH).abs() < 1e-3 && corners.iter().all(|c| c.y > 1.9), "{corners:?}");
    assert_eq!(room.field.state(id, STATE_OWNER), None);
}

/// A model of two textures, as a bake names them: one triangle's word turns the dart away, its neighbour's in the same mesh holds it.
#[test]
fn one_mesh_turns_it_away_and_holds_it_by_the_textures_of_its_triangles() {
    // The wall's diagonal goes down from the left: straight on is below it, 45 degrees up above.
    for (dir, bounces) in [(Vec3::Z, true), (Vec3::new(0.0, 1.0, 1.0), false)] {
        let mut room = Room::new("", springy(0.25));
        let world = room.field.app.world_mut();
        let mut db = RecordDb::new();
        sf_controller::register_surface_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        for (word, surface) in [("tx_zorp", "zorpstuff"), ("tx_goo", "wobblefoam")] {
            db.define(src, RecordId::new(word), SurfaceTexture { surface: surface.into() }).unwrap();
        }
        let table = SurfaceTable::default();
        table.load(&db, &mut world.resource_mut::<Surfaces>().0);
        let mesh = hull(Vec3::new(60.0, 6.0, 0.1), SurfaceId::DEFAULT);
        let mut triangles = vec![0; mesh.triangles.len()];
        (triangles[0], triangles[1]) = (1, 2);
        let sheet = SurfaceSheet { origin: String::new(), names: vec!["tx_zorp_01".into(), "tx_goo_01".into()], triangles };
        let model = StaticShape::new(&mesh).expect("a shape").with_surfaces(table.surfaces(&sheet));
        // Before the wall of the room, as a cooked model stands there.
        let pose = WorldTransform { pos: WorldPos::from_f64(Vec3::new(5.0, 5.0, WALL_M - 0.4).as_dvec3()), ..WorldTransform::IDENTITY };
        let mut physics = world.resource_mut::<Physics>();
        physics.insert(&ws(), &BodyDesc::new(BodyKind::Fixed, pose, ShapeRef::Mesh(MeshShape::from_static(&model)), Layer::STATIC));
        physics.world_mut(&ws()).unwrap().refresh_queries();

        room.launch(dir, 40.0);
        room.field.until("it lies", |f| f.lying().len() == 1);
        let id = room.field.lying()[0];
        (0..60).for_each(|_| room.field.app.update());
        let motion = room.field.state(id, STATE_OWNER).and_then(|b| ItemMotion::decode(&b));
        assert_eq!(motion.is_some(), bounces, "{dir}: {motion:?}");
        if !bounces {
            let (corners, sleeps) = room.corners(id).expect("a body");
            let tip = corners.map(|c| c.z).into_iter().fold(f32::MIN, f32::max);
            assert!(sleeps && tip > WALL_M - 0.5 && corners.iter().any(|c| c.y > 5.0), "{corners:?}");
        }
    }
}

/// What the wall gives it is what it starts with, turned as it flew and no nearer the wall than it touched.
#[test]
fn it_starts_at_the_wall_with_its_bounce() {
    let mut room = Room::new("zorpstuff", springy(0.25));
    room.launch(Vec3::Z, 40.0);
    room.field.until("it lies", |f| f.lying().len() == 1);
    let id = room.field.lying()[0];
    let (motion, pose) = room.field.overlay(|o| (ItemMotion::decode(o.state(id, STATE_OWNER).unwrap()).unwrap(), o.placed(id).unwrap().1.transform));
    // It may have moved on already, never faster.
    assert!(!motion.asleep && motion.linear.z < 0.0 && motion.linear.length() < 11.0 && motion.angular.length() > 1.0, "{motion:?}");
    assert!(WorldPos::ORIGIN.delta_f32(pose.pos).z + FRONT <= WALL_M - RADIUS + 1e-3, "{pose:?}");
    assert!(room.field.state(id, SMALL_STATE_OWNER).is_some_and(|b| b.is_empty()), "feet pass it");
}

/// Saved in the air and read back: no save carries a velocity (world-reactions.md "Saved at rest"), so it goes on from the ground below.
#[test]
fn saved_in_the_air_it_lies_below_when_it_is_read_back() {
    let mut room = Room::new("zorpstuff", springy(0.15));
    room.launch(Vec3::Z, 40.0);
    let lowest = |c: [Vec3; 8]| c.map(|c| c.y).into_iter().fold(f32::MAX, f32::min);
    room.field.until("it is in the air", |f| f.lying().len() == 1);
    let id = room.field.lying()[0];
    let flies = (0..200).find_map(|_| {
        room.field.app.update();
        room.corners(id).filter(|(c, sleeps)| !sleeps && c[0].z < WALL_M - 0.7)
    });
    let (corners, _) = flies.expect("it left the wall");
    assert!(lowest(corners) > 0.2, "in the air at the save: {corners:?}");
    let mut copy = room.field.overlay(Clone::clone);
    sf_physics_bevy::stream::persist_moved_items(room.field.app.world(), &mut copy);
    let read = PlacementOverlay::from_bytes(&copy.to_bytes()).unwrap();

    let mut room = Room::new("zorpstuff", springy(0.15));
    *room.field.app.world().resource::<WorldOverlay>().0.write().unwrap() = read;
    let placement = room.field.overlay(|o| o.placed(id).unwrap().1.clone());
    spawn_live(room.field.app.world_mut(), &ws(), vec![placement]);
    let (same, corners) = room.comes_to_rest("read back");
    assert!(same == id && lowest(corners).abs() < PRESS && corners.iter().all(|c| c.z < WALL_M), "{corners:?}");
    assert_eq!(room.field.state(id, LOOSE_STATE_OWNER).and_then(|b| LooseItem::decode(&b)), Some(worn(3)));
}

#[test]
fn it_counts_for_the_budget_and_the_switch() {
    let mut room = Room::new("zorpstuff", springy(0.15));
    room.field.app.world_mut().resource_mut::<StickSettings>().max = 1;
    let mut seen = Vec::new();
    for _ in 0..3 {
        room.launch(Vec3::Z, 40.0);
        (0..30).for_each(|_| room.field.app.update());
        room.field.settle();
        seen.extend(room.field.lying());
    }
    assert!(seen.len() == 3 && seen[0] != seen[1] && seen[1] != seen[2], "the next one takes its place: {seen:?}");
    assert_eq!(room.field.all_drawn(), 1);

    let mut room = Room::new("zorpstuff", springy(0.15));
    room.field.app.world_mut().resource_mut::<StickSettings>().enabled = false;
    room.launch(Vec3::Z, 40.0);
    (0..60).for_each(|_| room.field.app.update());
    let world = room.field.app.world();
    assert!(world.resource::<ShotsInFlight>().by_token.is_empty(), "it ended");
    assert_eq!((room.field.waiting(), room.field.lying().len(), room.field.all_drawn()), (0, 0, 0));
}

/// What can move turns it away as well: it bounces, where what sticks would fall.
#[test]
fn it_bounces_off_a_door_too() {
    for (surface, bounces) in [("zorpstuff", true), ("wobblefoam", false)] {
        let mut room = Room::with(surface, BodyKind::Kinematic, springy(0.25));
        room.launch(Vec3::Z, 40.0);
        room.field.until("it lies", |f| f.lying().len() == 1);
        let id = room.field.lying()[0];
        let motion = room.field.state(id, STATE_OWNER).and_then(|b| ItemMotion::decode(&b)).expect("it is awake");
        assert_eq!((motion.linear.z < -5.0, motion == ItemMotion::DROPPED), (bounces, !bounces), "{surface}: {motion:?}");
        let (_, corners) = room.comes_to_rest(surface);
        assert!(corners.iter().all(|c| c.y < 0.2 && c.z < WALL_M + 1e-2), "{surface}: {corners:?}");
    }
}

/// It is still a dart while it falls: the flight ends once, and what lies is turned another way than it flew.
#[test]
fn it_tumbles() {
    let mut room = Room::new("zorpstuff", springy(0.15));
    room.launch(Vec3::Z, 40.0);
    room.field.until("it lies", |f| f.lying().len() == 1);
    let id = room.field.lying()[0];
    let mut turned = 0.0_f32;
    for _ in 0..60 {
        room.field.app.update();
        if let Some((c, _)) = room.corners(id) {
            turned = turned.max((c[0] - c[4]).angle_between(Vec3::Z));
        }
    }
    assert!(turned > FRAC_PI_2 / 2.0, "{turned}");
}
