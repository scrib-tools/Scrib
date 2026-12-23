//! Blows on registered objects in the impact tests' world: made-up ids and numbers.

use super::*;
use crate::Destroyed;
use crate::tests_impact::{app, at, body, dynamic, frame, live, place, register_of};
use sf_ids::PlayerKey;
use sf_physics_bevy::sf_physics::{BodyDesc, ShapeRef};

const CRATE: PlacementId = PlacementId(7);
const POT: PlacementId = PlacementId(8);
const WHO: Option<UserKey> = Some(UserKey::Player(PlayerKey(3)));
const CLUB: TagId = TagId::of("t.club");
const OAK: TagId = TagId::of("t.oak");

/// A blow at chest height of the crate, straight ahead (+z), on each of `ticks` ticks.
fn strike(app: &mut bevy_app::App, nr: u64, amount: f32, ticks: usize) {
    for _ in 0..ticks {
        let rays = vec![(WorldPos::ORIGIN.offset(Vec3::Y * 0.5), Vec3::Z * 1.5)];
        app.world_mut().write_message(Blow { id: BlowId { by: 1, nr, part: 0 }, amount, kind: CLUB, culprit: WHO, rays, radius: 0.05, way: BlowWay::Swing });
        frame(app, 1);
    }
}

fn with_crate() -> bevy_app::App {
    let mut app = app();
    register_of(&mut app, CRATE, 15.0, Some(OAK));
    let id = body(&mut app, BodyDesc::fixed(at(Vec3::new(0.0, 0.5, 1.2)), ShapeRef::Box(Vec3::splat(0.4)), Layer::STATIC));
    place(&mut app, CRATE, id);
    frame(&mut app, 1); // a new body is found after a step
    app
}

fn health(app: &bevy_app::App, p: PlacementId) -> f32 {
    app.world().resource::<Destructibles>().get(p).expect("registered").state.health
}

fn drain<M: Message + Copy>(app: &mut bevy_app::App) -> Vec<M> {
    app.world_mut().resource_mut::<Messages<M>>().drain().collect()
}

#[test]
fn a_blow_counts_once_and_the_last_one_breaks_naming_who() {
    let mut app = with_crate();
    strike(&mut app, 1, 8.0, 1);
    let landed = drain::<BlowLanded>(&mut app);
    strike(&mut app, 1, 8.0, 11);
    assert!((health(&app, CRATE) - 7.0).abs() < 1e-4, "one blow over twelve ticks: {}", health(&app, CRATE));
    assert!(landed.iter().all(|l| l.material == Some(OAK) && l.normal.z < -0.9) && landed.len() == 1, "{landed:?}");
    strike(&mut app, 2, 8.0, 1);
    assert!(!live(&app, CRATE));
    let broken = drain::<Destroyed>(&mut app);
    assert!(broken.len() == 1 && broken[0].0.culprit == WHO, "{broken:?}");
}

#[test]
fn a_factor_of_nothing_does_nothing() {
    let mut app = with_crate();
    app.world_mut().resource_mut::<DestructionRules>().set(CLUB, OAK, 0.0);
    strike(&mut app, 1, 500.0, 3);
    assert!(live(&app, CRATE) && (health(&app, CRATE) - 15.0).abs() < 1e-4);
    assert!(drain::<BlowLanded>(&mut app).is_empty());
}

#[test]
fn a_wall_before_it_keeps_the_blow_off_and_a_light_pot_takes_it() {
    let mut app = with_crate();
    let wall = body(&mut app, BodyDesc::fixed(at(Vec3::new(0.0, 0.5, 0.5)), ShapeRef::Box(Vec3::new(1.0, 0.5, 0.02)), Layer::STATIC));
    frame(&mut app, 1);
    strike(&mut app, 1, 8.0, 2);
    assert!((health(&app, CRATE) - 15.0).abs() < 1e-4);
    app.world_mut().resource_mut::<Physics>().world_mut(&crate::tests_impact::ws()).unwrap().remove(wall);
    register_of(&mut app, POT, 2.0, None);
    let pot = body(&mut app, dynamic(Vec3::new(0.0, 0.5, 0.5), ShapeRef::Sphere(0.1), Layer::DEBRIS, 0.5));
    place(&mut app, POT, pot);
    frame(&mut app, 1);
    strike(&mut app, 2, 8.0, 1);
    assert!(!live(&app, POT));
}

/// Ticks of a blow whose way is level, `up` above the floor and `reach` long.
fn level(app: &mut bevy_app::App, nr: u64, up: f32, reach: f32, way: BlowWay) {
    let rays = vec![(WorldPos::ORIGIN.offset(Vec3::Y * up), Vec3::Z * reach)];
    app.world_mut().write_message(Blow { id: BlowId { by: 1, nr, part: 0 }, amount: 8.0, kind: CLUB, culprit: WHO, rays, radius: 0.05, way });
    frame(app, 1);
}

#[test]
fn a_level_swing_over_a_low_crate_and_a_pot_on_the_floor_meets_them_unless_the_tunable_says_no() {
    let mut app = with_crate();
    register_of(&mut app, POT, 20.0, None);
    let pot = body(&mut app, dynamic(Vec3::new(0.05, 0.12, 0.5), ShapeRef::Sphere(0.12), Layer::DEBRIS, 0.5));
    place(&mut app, POT, pot);
    frame(&mut app, 1);
    app.world_mut().resource_mut::<InteractionSettings>().0.blow_low_m = 0.0;
    level(&mut app, 1, 1.3, 1.5, BlowWay::Swing);
    assert_eq!((health(&app, CRATE), health(&app, POT)), (15.0, 20.0), "the way alone passes over both");
    app.world_mut().resource_mut::<InteractionSettings>().0.blow_low_m = 1.6;
    level(&mut app, 2, 1.3, 1.5, BlowWay::Flight);
    assert_eq!((health(&app, CRATE), health(&app, POT)), (15.0, 20.0), "nor does what flies come down");
    level(&mut app, 3, 1.3, 0.7, BlowWay::Swing);
    assert_eq!((health(&app, CRATE), health(&app, POT)), (15.0, 12.0), "the crate is out of reach");
    level(&mut app, 4, 1.3, 1.5, BlowWay::Swing);
    assert_eq!((health(&app, CRATE), health(&app, POT)), (7.0, 4.0));
}

#[test]
fn what_stands_behind_beside_or_under_a_lid_is_not_met_low() {
    let mut app = app();
    register_of(&mut app, POT, 20.0, None);
    let set = |app: &mut bevy_app::App, at: Vec3| {
        let pot = body(app, dynamic(at, ShapeRef::Sphere(0.12), Layer::DEBRIS, 0.5));
        place(app, POT, pot);
        frame(app, 1);
        pot
    };
    let away = |app: &mut bevy_app::App, id| app.world_mut().resource_mut::<Physics>().world_mut(&crate::tests_impact::ws()).unwrap().remove(id);
    for (nr, at) in [Vec3::new(0.0, 0.12, -0.5), Vec3::new(0.5, 0.12, 0.8)].into_iter().enumerate() {
        let pot = set(&mut app, at);
        level(&mut app, nr as u64, 1.3, 1.5, BlowWay::Swing);
        away(&mut app, pot);
    }
    assert_eq!(health(&app, POT), 20.0);
    let table = body(&mut app, BodyDesc::fixed(at(Vec3::new(0.0, 0.7, 0.9)), ShapeRef::Box(Vec3::new(0.6, 0.02, 0.6)), Layer::STATIC));
    set(&mut app, Vec3::new(0.0, 0.12, 1.0));
    level(&mut app, 7, 1.3, 1.5, BlowWay::Swing);
    assert_eq!(health(&app, POT), 20.0, "under the table");
    away(&mut app, table);
    level(&mut app, 8, 1.3, 1.5, BlowWay::Swing);
    assert_eq!(health(&app, POT), 12.0);
}

/// What is gathered once for a blow is only what lies near it, and what flies on meets what was too far then.
#[test]
fn a_blow_gathers_what_is_near_it_and_a_long_flight_gathers_anew() {
    const FAR: f32 = 60.0;
    let mut app = with_crate();
    register_of(&mut app, POT, 2.0, None);
    let pot = body(&mut app, BodyDesc::fixed(at(Vec3::new(3.0, 0.5, FAR)), ShapeRef::Sphere(0.3), Layer::STATIC));
    place(&mut app, POT, pot);
    frame(&mut app, 1);
    let (physics, streaming) = (app.world().resource::<Physics>(), app.world().resource::<PhysicsStreaming>());
    let ws = crate::tests_impact::ws();
    let ray = |z: f32| (WorldPos::ORIGIN.offset(Vec3::new(3.0, 0.5, z)), Vec3::Z * 2.0);
    let blow = |z| Blow { id: BlowId { by: 9, nr: 1, part: 0 }, amount: 8.0, kind: CLUB, culprit: WHO, rays: vec![ray(z)], radius: 0.05, way: BlowWay::Flight };
    let bodies = [CRATE, POT].map(|p| (streaming.body(&ws, p).expect("placed"), p));
    let near = gather(&blow(0.0), ray(0.0).0, 1.6, physics.world(&ws).expect("a world"), bodies.into_iter());
    assert_eq!(near.into_values().collect::<Vec<_>>(), [CRATE]);
    let mut z = 0.0;
    while z < FAR {
        app.world_mut().write_message(blow(z));
        frame(&mut app, 1);
        z += 2.0;
    }
    assert!(!live(&app, POT) && health(&app, CRATE) == 15.0);
}

#[test]
fn what_flies_is_spent_on_the_first_object() {
    let mut app = with_crate();
    register_of(&mut app, POT, 2.0, None);
    let pot = body(&mut app, dynamic(Vec3::new(0.0, 0.5, 0.5), ShapeRef::Sphere(0.1), Layer::DEBRIS, 0.5));
    place(&mut app, POT, pot);
    frame(&mut app, 1);
    for _ in 0..3 {
        level(&mut app, 1, 0.5, 1.5, BlowWay::Flight);
    }
    assert!(!live(&app, POT));
    assert_eq!(health(&app, CRATE), 15.0, "the pot took it");
}
