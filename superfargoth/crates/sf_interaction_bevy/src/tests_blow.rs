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
        app.world_mut().write_message(Blow { id: BlowId { by: 1, nr, part: 0 }, amount, kind: CLUB, culprit: WHO, rays, radius: 0.05 });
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
