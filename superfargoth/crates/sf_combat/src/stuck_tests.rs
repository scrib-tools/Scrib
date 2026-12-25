use std::collections::BTreeMap;

use sf_action::CharacterId;

use super::*;
use crate::projectile::ProjectileId;

const RADIUS: f32 = 0.04;
const DEPTH: f32 = 0.07;
const SPEED: f32 = 40.0;

/// Stuck but on "zorpstuff" (breaks) and "wobblefoam" (falls).
fn dart() -> Impacts {
    let surfaces = BTreeMap::from([("zorpstuff".to_owned(), Impact::Break), ("wobblefoam".to_owned(), Impact::Drop)]);
    Impacts { default: Impact::Stick { depth_m: DEPTH }, surfaces, ..Impacts::default() }
}

/// A flight along `dir` that a surface facing `normal` stopped at the origin.
fn ended(dir: Vec3, normal: Vec3) -> Ended {
    let (id, owner) = (ProjectileId(3), CharacterId(1));
    Ended { id, token: 9, owner, at: WorldPos::ORIGIN, dir: dir.normalize(), speed: SPEED, normal, burst_m: 0.0, end: End::World, surface: 0, on_mover: false, body: None, touch: None }
}

fn tip(rest: &Rest) -> Vec3 {
    WorldPos::ORIGIN.delta_f32(rest.tip)
}

#[test]
fn the_surface_what_moves_and_the_share_decide_what_is_left() {
    let ended = ended(Vec3::Z, Vec3::NEG_Z);
    let stuck = |e: &Ended, surface: &str, keep: f32| Rest::of(&Impacts { keep, ..dart() }, e, RADIUS, surface, 0.5, false).map(|r| r.how == Leaves::Stuck);
    assert_eq!(stuck(&ended, "plain", 1.0), Some(true));
    assert_eq!(stuck(&ended, "ZorpStuff", 1.0), None, "to pieces, in any case of the name");
    assert_eq!(stuck(&ended, "wobblefoam", 1.0), Some(false));
    let on_door = Ended { on_mover: true, ..ended };
    assert_eq!(stuck(&on_door, "plain", 1.0), Some(false), "a door moves away from under it");
    let carried = Rest::of(&dart(), &on_door, RADIUS, "plain", 0.5, true).unwrap();
    assert_eq!(carried, Rest::of(&dart(), &ended, RADIUS, "plain", 0.5, false).unwrap(), "one that takes it along holds it as a wall does");
    assert_eq!(stuck(&ended, "plain", 0.0), None, "none is kept");
    assert_eq!((stuck(&ended, "plain", 0.4), stuck(&ended, "plain", 0.6)), (None, Some(true)), "a roll of a half");
    assert_eq!(Rest::of(&Impacts::default(), &ended, RADIUS, "plain", 0.0, false), None, "a record that says nothing leaves nothing");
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
        let rest = Rest::of(&dart(), &ended, RADIUS, "plain", 0.0, false).unwrap();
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
    let rest = Rest::of(&dart(), &ended(Vec3::Z, Vec3::NEG_Z), RADIUS, "wobblefoam", 0.0, false).unwrap();
    assert_eq!(tip(&rest), Vec3::ZERO);
}

/// What the surface `normal` makes of a flight along `dir`.
fn flung(dir: Vec3, normal: Vec3, off: f32, along: f32, spin: f32) -> Flung {
    let impacts = Impacts { default: Impact::Bounce { off, along, spin }, ..Impacts::default() };
    let rest = Rest::of(&impacts, &ended(dir, normal), RADIUS, "plain", 0.0, false).unwrap();
    assert_eq!((tip(&rest), rest.dir), (Vec3::ZERO, dir.normalize()), "from where it touched, as it flew");
    let Leaves::Flung(flung) = rest.how else { panic!("{:?}", rest.how) };
    flung
}

fn close(a: Vec3, b: Vec3) -> bool {
    (a - b).length() < 1e-3
}

#[test]
fn it_leaves_mirrored_less_what_the_surface_takes() {
    let head_on = flung(Vec3::Z, Vec3::NEG_Z, 0.25, 0.5, 0.0);
    assert!(close(head_on.linear, Vec3::NEG_Z * 10.0) && head_on.angular == Vec3::ZERO, "{head_on:?}");
    // 3-4-5: 24 m/s into the wall, 32 along it.
    let slanting = flung(Vec3::new(4.0, 0.0, 3.0), Vec3::NEG_Z, 0.25, 0.5, 0.0);
    assert!(close(slanting.linear, Vec3::new(16.0, 0.0, -6.0)), "{slanting:?}");
    let grazing = flung(Vec3::new(1.0, 0.0, 0.01), Vec3::NEG_Z, 0.25, 1.0, 0.0);
    assert!(close(grazing.linear, Vec3::new(39.998, 0.0, -0.1)), "{grazing:?}");
    let overhead = flung(Vec3::new(3.0, 4.0, 0.0), Vec3::NEG_Y, 0.5, 0.5, 0.0);
    assert!(close(overhead.linear, Vec3::new(12.0, -16.0, 0.0)), "off a ceiling down: {overhead:?}");
    let floor = flung(Vec3::NEG_Y, Vec3::Y, 0.5, 0.5, 0.0);
    assert!(close(floor.linear, Vec3::Y * 20.0), "{floor:?}");
}

/// Shares of nothing and all, beyond both and no number at all: never into the surface, never faster than it came, always finite.
#[test]
fn whatever_the_record_says_it_neither_enters_nor_gains() {
    let dir = Vec3::new(4.0, 0.0, 3.0);
    assert_eq!(flung(dir, Vec3::NEG_Z, 0.0, 0.0, 0.0).linear, Vec3::ZERO);
    assert!(close(flung(dir, Vec3::NEG_Z, 1.0, 1.0, 0.0).linear, Vec3::new(32.0, 0.0, -24.0)));
    let shares = [f32::NEG_INFINITY, -1.0, 0.0, 0.3, 1.0, 7.0, f32::INFINITY, f32::NAN];
    // The last one leaves the surface already, as a cast that starts in it may say.
    for dir in [Vec3::Z, dir, Vec3::new(1.0, 0.0, 1e-4), Vec3::new(0.2, -1.0, 0.1), Vec3::new(0.0, 1.0, -0.5)] {
        for (off, along) in shares.iter().flat_map(|a| shares.map(|b| (*a, b))) {
            for spin in [0.0, 0.4, f32::NAN, f32::INFINITY] {
                let f = flung(dir, Vec3::NEG_Z, off, along, spin);
                assert!(f.linear.is_finite() && f.angular.is_finite(), "{dir} {off} {along} {spin}: {f:?}");
                assert!(f.linear.dot(f.normal) >= -1e-4 && f.linear.length() <= SPEED + 1e-3, "{dir} {off} {along}: {f:?}");
            }
        }
    }
}

/// The push on the tip turns it: the tip goes away from the surface. Straight on it goes nose down.
#[test]
fn it_tumbles_the_way_its_tip_was_pushed() {
    let f = flung(Vec3::new(4.0, 0.0, 3.0), Vec3::NEG_Z, 0.25, 1.0, 0.1);
    let tip_goes = f.angular.cross(Vec3::new(0.8, 0.0, 0.6));
    assert!(tip_goes.dot(Vec3::NEG_Z) > 0.0 && f.angular.dot(f.linear).abs() < 1e-3, "{f:?}");
    assert!((f.angular.length() - 3.0).abs() < 1e-3, "30 m/s changed: {}", f.angular.length());
    let f = flung(Vec3::Z, Vec3::NEG_Z, 0.25, 1.0, 0.1);
    assert!(close(f.angular.cross(Vec3::Z), Vec3::NEG_Y * 5.0), "{f:?}");
    let f = flung(Vec3::NEG_Y, Vec3::Y, 0.25, 1.0, 0.1);
    assert!((f.angular.length() - 5.0).abs() < 1e-3 && f.angular.y == 0.0, "straight down too: {f:?}");
}

/// A thing broader than the flying sphere starts with every corner outside, and no further off than that needs.
#[test]
fn what_bounces_starts_outside_however_broad_it_is() {
    let front = 0.5;
    for (half, slim) in [(0.02, true), (0.3, false)] {
        let bounds = [Vec3::new(-half, -half, -front), Vec3::new(half, half, 0.1)];
        for dir in [Vec3::Z, Vec3::new(1.0, 0.3, 0.4), Vec3::new(1.0, 0.0, 0.01)] {
            let impacts = Impacts { default: Impact::Bounce { off: 0.2, along: 0.5, spin: 0.1 }, ..Impacts::default() };
            let rest = Rest::of(&impacts, &ended(dir, Vec3::NEG_Z), RADIUS, "plain", 0.0, false).unwrap();
            // Models face -Z.
            let rotation = Quat::from_rotation_arc(Vec3::NEG_Z, rest.dir);
            let at = WorldPos::ORIGIN.delta_f32(rest.placed(front, bounds, rotation));
            let corners = (0..8).map(|i| at + rotation * Vec3::new(bounds[i & 1].x, bounds[i >> 1 & 1].y, bounds[i >> 2].z));
            let deepest = corners.map(|c| c.z).fold(f32::MIN, f32::max);
            assert!(deepest <= RADIUS + 1e-4, "{half} {dir}: {deepest} past {RADIUS}");
            let moved = (at - WorldPos::ORIGIN.delta_f32(rest.origin(front))).length();
            assert!(moved < 1e-6 || (deepest - RADIUS).abs() < 1e-4, "{half} {dir}: {moved}");
            assert!(!slim || moved < 1e-6 || dir.z < 0.5, "{half} {dir}: {moved}");
        }
    }
}

#[test]
fn a_bounce_breaks_by_its_share_and_knows_no_mover() {
    let bounce = Impact::Bounce { off: 0.2, along: 0.5, spin: 0.1 };
    let surfaces = BTreeMap::from([("zorpstuff".to_owned(), bounce)]);
    let impacts = Impacts { keep: 0.5, surfaces, ..dart() };
    assert_eq!([impacts.on("Zorpstuff", true, 0.49), impacts.on("zorpstuff", false, 0.49)], [bounce; 2]);
    assert_eq!(impacts.on("zorpstuff", false, 0.5), Impact::Break);
    let how = |surface: &str| Rest::of(&impacts, &ended(Vec3::Z, Vec3::NEG_Z), RADIUS, surface, 0.0, false).unwrap().how;
    assert!(matches!(how("zorpstuff"), Leaves::Flung(_)) && how("plain") == Leaves::Stuck);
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
