use std::collections::BTreeMap;

use sf_action::CharacterId;

use super::*;
use crate::projectile::ProjectileId;

const RADIUS: f32 = 0.04;
const DEPTH: f32 = 0.07;

/// Stuck but on "zorpstuff" (breaks) and "wobblefoam" (falls).
fn dart() -> Impacts {
    let surfaces = BTreeMap::from([("zorpstuff".to_owned(), Impact::Break), ("wobblefoam".to_owned(), Impact::Drop)]);
    Impacts { default: Impact::Stick { depth_m: DEPTH }, surfaces, ..Impacts::default() }
}

/// A flight along `dir` that a surface facing `normal` stopped at the origin.
fn ended(dir: Vec3, normal: Vec3) -> Ended {
    let (id, owner) = (ProjectileId(3), CharacterId(1));
    Ended { id, token: 9, owner, at: WorldPos::ORIGIN, dir: dir.normalize(), normal, burst_m: 0.0, end: End::World, surface: 0, on_mover: false, touch: None }
}

fn tip(rest: &Rest) -> Vec3 {
    WorldPos::ORIGIN.delta_f32(rest.tip)
}

#[test]
fn the_surface_what_moves_and_the_share_decide_what_is_left() {
    let ended = ended(Vec3::Z, Vec3::NEG_Z);
    let stuck = |e: &Ended, surface: &str, keep: f32| Rest::of(&Impacts { keep, ..dart() }, e, RADIUS, surface, 0.5).map(|r| r.stuck);
    assert_eq!(stuck(&ended, "plain", 1.0), Some(true));
    assert_eq!(stuck(&ended, "ZorpStuff", 1.0), None, "to pieces, in any case of the name");
    assert_eq!(stuck(&ended, "wobblefoam", 1.0), Some(false));
    assert_eq!(stuck(&Ended { on_mover: true, ..ended }, "plain", 1.0), Some(false), "a door moves away from under it");
    assert_eq!(stuck(&ended, "plain", 0.0), None, "none is kept");
    assert_eq!((stuck(&ended, "plain", 0.4), stuck(&ended, "plain", 0.6)), (None, Some(true)), "a roll of a half");
    assert_eq!(Rest::of(&Impacts::default(), &ended, RADIUS, "plain", 0.0), None, "a record that says nothing leaves nothing");
    for end in [End::Expired, End::Cleared, End::Character(CharacterId(4))] {
        assert_eq!(stuck(&Ended { end, ..ended }, "plain", 1.0), None, "{end:?}");
    }
}

/// From straight on to nearly along the wall: the tip is in it, as deep as the angle lets `DEPTH` go, and right behind the point that
/// was touched. The origin is back along the flight.
#[test]
fn the_tip_is_in_the_surface_at_any_angle() {
    for degrees in [0.0_f32, 30.0, 60.0, 85.0, 89.0] {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let ended = ended(Vec3::new(sin, 0.0, cos), Vec3::NEG_Z);
        let rest = Rest::of(&dart(), &ended, RADIUS, "plain", 0.0).unwrap();
        let at = tip(&rest);
        // The wall is `RADIUS` ahead of the sphere's centre.
        assert!((at.z - RADIUS - DEPTH * cos).abs() < 1e-4 && at.z > RADIUS, "{degrees}: {at}");
        assert!((at - Vec3::Z * RADIUS).length() <= DEPTH + 1e-4, "{degrees}: {at}");
        let origin = WorldPos::ORIGIN.delta_f32(rest.origin(0.5));
        assert!((origin + rest.dir * 0.5 - at).length() < 1e-4, "{degrees}: {origin}");
    }
}

/// What falls is not in what it hit.
#[test]
fn what_falls_starts_outside() {
    let rest = Rest::of(&dart(), &ended(Vec3::Z, Vec3::NEG_Z), RADIUS, "wobblefoam", 0.0).unwrap();
    assert_eq!(tip(&rest), Vec3::ZERO);
}

#[test]
fn the_first_ones_go_but_none_on_its_way() {
    let kept = || vec![(7, 'c'), (2, 'a'), (9, 'd'), (4, 'b')];
    let go = |max, on_its_way: &[char]| {
        let e = over_cap(kept(), max, |id| on_its_way.contains(&id));
        (e.go.into_iter().collect::<String>(), e.waits)
    };
    assert_eq!(go(4, &[]), (String::new(), false));
    assert_eq!(go(9, &[]), (String::new(), false));
    assert_eq!(go(2, &[]), ("ab".into(), false));
    assert_eq!(go(0, &[]), ("abcd".into(), false));
    assert_eq!(go(2, &['a']), ("b".into(), true), "no newer one goes in its stead");
    assert_eq!(go(2, &['d']), ("ab".into(), false), "one that may stay is not asked about");
}
