//! What a player aims at (`aim`): the nearest hit on the eye's line, past the player's own depth, and the facing score.

use glam::{Quat, Vec3};
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction::Frame;
use sf_physics_bevy::Physics;
use sf_physics_bevy::sf_physics::{BodyDesc, BodyId, Layer, ShapeRef};
use sf_world::WorldspaceId;

use crate::aim::{AimBody, Facing, by_eye, by_facing};

fn pos(v: Vec3) -> WorldPos {
    WorldPos::ORIGIN.offset(v)
}

/// A world of small fixed boxes at these centres, and their bodies.
fn boxes(list: &[(Vec3, Layer)]) -> (Physics, Vec<BodyId>) {
    let ws = WorldspaceId::new("test");
    let mut physics = Physics::default();
    let ids = list
        .iter()
        .map(|(c, layer)| physics.insert(&ws, &BodyDesc::fixed(WorldTransform::from_pos(pos(*c)), ShapeRef::Box(Vec3::splat(0.1)), *layer)))
        .collect();
    physics.world_mut(&ws).expect("world").refresh_queries();
    (physics, ids)
}

#[test]
fn the_nearest_hit_is_aimed_at_and_a_character_in_front_wins() {
    let ws = WorldspaceId::new("test");
    let (physics, ids) = boxes(&[(Vec3::new(0.0, 0.0, -1.5), Layer::PROP), (Vec3::new(0.0, 0.0, -2.5), Layer::PROP)]);
    let owner = |b: BodyId| ids.iter().position(|i| *i == b);
    let ray = |people: &[AimBody<usize>]| by_eye(physics.world(&ws), WorldPos::ORIGIN, Vec3::NEG_Z, 0.0, 5.0, owner, people);
    let (h, t) = ray(&[]).expect("hits the boxes");
    assert_eq!(h, 0, "the nearer of two items");
    assert!((t - 1.4).abs() < 1e-3, "at its face ({t})");
    // Somebody (feet 1 m down, 1.8 m tall) in front of the item.
    let front = AimBody { handle: 9, feet: pos(Vec3::new(0.0, -1.0, -1.0)), radius: 0.3, height: 1.8 };
    let (h, t) = ray(&[front]).expect("hits them");
    assert_eq!(h, 9);
    assert!((t - 0.7).abs() < 1e-3, "at the chest ({t})");
    // Behind the item they lose; off the line they are missed.
    for feet in [Vec3::new(0.0, -1.0, -2.0), Vec3::new(1.0, -1.0, -1.0)] {
        assert_eq!(ray(&[AimBody { feet: pos(feet), ..front }]).map(|(h, _)| h), Some(0), "{feet}");
    }
    // A wall (a body that is nobody's) blocks everything behind it.
    let (physics, _) = boxes(&[(Vec3::new(0.0, 0.0, -0.5), Layer::STATIC), (Vec3::new(0.0, 0.0, -1.5), Layer::PROP)]);
    assert_eq!(by_eye(physics.world(&ws), WorldPos::ORIGIN, Vec3::NEG_Z, 0.0, 5.0, |_| None, &[front]), None);
}

/// BG-405: in third person somebody between the camera and the player is behind them: what is in front stays aimed at.
#[test]
fn who_stands_behind_the_player_is_not_aimed_at() {
    let ws = WorldspaceId::new("test");
    let (physics, _) = boxes(&[(Vec3::new(0.0, 0.0, -4.5), Layer::PROP)]);
    let behind = AimBody { handle: 9, feet: pos(Vec3::new(0.0, -1.0, -1.5)), radius: 0.3, height: 1.8 };
    let front = AimBody { handle: 8, feet: pos(Vec3::new(0.0, -1.0, -3.8)), ..behind };
    let ray = |arm, people: &[AimBody<u8>]| by_eye(physics.world(&ws), WorldPos::ORIGIN, Vec3::NEG_Z, arm, 2.0, |_| Some(1), people);
    let (h, t) = ray(3.0, &[behind]).expect("the item in front");
    assert_eq!(h, 1);
    assert!((t - 1.4).abs() < 1e-3, "measured from the player ({t})");
    assert_eq!(ray(3.0, &[behind, front]).map(|(h, _)| h), Some(8));
    assert_eq!(ray(0.0, &[behind]).map(|(h, _)| h), Some(9), "first person: they are in front");
}

#[test]
fn a_body_uses_what_it_faces_and_the_nearer_of_two() {
    let who = Facing { feet: WorldPos::ORIGIN, height: 1.8, radius: 0.3, forward: Vec3::NEG_Z, reach: 1.0, angle: 1.0 };
    let half = Vec3::splat(0.2);
    let score = |at: Vec3| by_facing(&who, &Frame { translation: at, rotation: Quat::IDENTITY }, -half, half);
    let (near, at) = score(Vec3::new(0.0, 0.9, -0.8)).expect("in reach");
    assert!((at.z + 0.6).abs() < 1e-3, "its near side ({at})");
    let (far, _) = score(Vec3::new(0.0, 0.9, -1.4)).expect("in reach");
    assert!(near > far, "{near} against {far}");
    assert!(score(Vec3::new(0.0, 0.9, -1.8)).is_none(), "out of reach");
    assert!(score(Vec3::new(0.0, 0.9, 0.8)).is_none(), "behind");
}
