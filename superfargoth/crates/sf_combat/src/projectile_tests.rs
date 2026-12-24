use glam::Vec3;
use sf_action::CharacterId;
use sf_coords::WorldPos;

use super::{End, Ended, Impact, Impacts, Launch, ProjectileSet, ProjectileSpec, Target, WorldHit};
use crate::shape::HurtShape;

const DT: f32 = 1.0 / 60.0;
const CASTER: CharacterId = CharacterId(1);

fn spec() -> ProjectileSpec {
    ProjectileSpec { radius: 0.1, speed: (10.0, 30.0), gravity_scale: 0.0, drag: 0.0, life_s: 2.0, owner_grace_s: 0.1, impact: Impacts::default() }
}

fn at(z: f32) -> WorldPos {
    WorldPos::ORIGIN.offset(Vec3::Z * z)
}

fn body(id: u64, z: f32) -> Target {
    Target { id: CharacterId(id), feet: at(z), prev_feet: at(z), yaw: 0.0, hurt: HurtShape::from_capsule(0.3, 1.8), evading: false }
}

/// A bolt from 1 m up at `z`, along +Z.
fn bolt(token: u64, z: f32, speed: f32) -> Launch {
    Launch { token, owner: CASTER, spec: spec(), from: at(z).offset(Vec3::Y), vel: Vec3::Z * speed, burst_m: 0.0 }
}

/// An endless wall whose near face is at `wall` on Z.
fn wall_at(wall: f32) -> impl Fn(WorldPos, Vec3, f32, f32) -> Option<WorldHit> {
    move |from, dir, len, r| {
        let d = (wall - r - WorldPos::ORIGIN.delta_f32(from).z) / dir.z;
        (dir.z > 0.0 && (0.0..=len).contains(&d)).then_some(WorldHit { distance: d, normal: Vec3::NEG_Z, surface: 4, on_mover: true, body: Some(7) })
    }
}

fn fly(l: Launch, targets: &[Target], wall: f32, ticks: usize) -> (Vec<Ended>, ProjectileSet) {
    let (mut set, mut out) = (ProjectileSet::default(), Vec::new());
    set.launch(l, 8, &mut out);
    for _ in 0..ticks {
        set.step(DT, targets, wall_at(wall), &mut out);
    }
    (out, set)
}

fn z(e: &Ended) -> f32 {
    WorldPos::ORIGIN.delta_f32(e.at).z
}

/// 100 m/s is 1.67 m a tick: a wall and a body thinner than that are never skipped, whatever the start offset.
#[test]
fn nothing_is_tunnelled_at_100_mps() {
    for n in 0..1000u16 {
        let from = f32::from(n) * 0.0017;
        let (out, set) = fly(bolt(7, from, 100.0), &[], 10.0, 20);
        assert_eq!((out.len(), out[0].end, out[0].token), (1, End::World, 7), "{from}");
        assert!((z(&out[0]) - 9.9).abs() < 1e-3 && set.is_empty(), "{from}: {}", z(&out[0]));
        let (out, _) = fly(bolt(7, from, 100.0), &[body(2, 10.0)], 11.0, 20);
        assert_eq!((out.len(), out[0].end), (1, End::Character(CharacterId(2))), "{from}");
        // Body radius 0.24 and the bolt's 0.1.
        assert!((z(&out[0]) - 9.66).abs() < 1e-3, "{from}: {}", z(&out[0]));
    }
}

#[test]
fn a_target_that_crosses_the_path_within_a_tick_is_hit() {
    let mut runner = body(2, 1.0);
    runner.prev_feet = at(1.0).offset(Vec3::X * 3.0);
    runner.feet = at(1.0).offset(Vec3::X * -3.0);
    let (out, _) = fly(bolt(1, 0.0, 120.0), &[runner], 99.0, 1);
    assert_eq!(out[0].end, End::Character(CharacterId(2)));
}

#[test]
fn the_earliest_hit_wins_and_ties_go_to_the_lower_id() {
    let hit = |targets: &[Target], wall| fly(bolt(1, 0.0, 600.0), targets, wall, 1).0[0].end;
    assert_eq!(hit(&[body(2, 6.0), body(3, 4.0)], 9.0), End::Character(CharacterId(3)));
    assert_eq!(hit(&[body(2, 6.0)], 3.0), End::World, "the wall is in front");
    for order in [[body(5, 4.0), body(4, 4.0)], [body(4, 4.0), body(5, 4.0)]] {
        assert_eq!(hit(&order, 9.0), End::Character(CharacterId(4)));
    }
}

#[test]
fn an_evading_target_is_passed_through_for_good() {
    let mut dodger = body(2, 2.0);
    dodger.evading = true;
    let (mut set, mut out) = (ProjectileSet::default(), Vec::new());
    set.launch(bolt(1, 1.5, 12.0), 8, &mut out);
    set.step(DT, &[dodger], wall_at(5.0), &mut out);
    assert!(out.is_empty());
    dodger.evading = false;
    for _ in 0..30 {
        set.step(DT, &[dodger], wall_at(5.0), &mut out);
    }
    assert_eq!((out.len(), out[0].end), (1, End::World), "the wall behind stops it");
}

#[test]
fn the_caster_is_spared_at_launch_only() {
    let caster = Target { id: CASTER, ..body(1, 0.0) };
    let (out, set) = fly(bolt(1, 0.0, 14.0), &[caster], 99.0, 20);
    assert!(out.is_empty() && !set.is_empty());
    let slow = Launch { spec: ProjectileSpec { owner_grace_s: 0.0, ..spec() }, ..bolt(1, 0.0, 14.0) };
    assert_eq!(fly(slow, &[caster], 99.0, 1).0[0].end, End::Character(CASTER), "the grace is what spares them");
}

/// Every launch ends exactly once: expiry, the cap, a clear, a launch that goes nowhere.
#[test]
fn every_token_comes_back_once() {
    let (out, set) = fly(bolt(3, 0.0, 10.0), &[], 999.0, 130);
    assert_eq!((out.len(), out[0].end, out[0].token, set.is_empty()), (1, End::Expired, 3, true));
    assert!((z(&out[0]) - 20.0).abs() < 0.2, "2 s at 10 m/s");

    let (mut set, mut out) = (ProjectileSet::default(), Vec::new());
    for token in 0..4 {
        set.launch(bolt(token, 0.0, 10.0), 2, &mut out);
    }
    set.launch(bolt(9, 0.0, 0.0), 2, &mut out);
    set.clear(&mut out);
    set.clear(&mut out);
    let ends: Vec<_> = out.iter().map(|e| (e.token, e.end)).collect();
    assert_eq!(ends, [(0, End::Expired), (1, End::Expired), (9, End::Expired), (2, End::Cleared), (3, End::Cleared)]);
    set.step(DT, &[body(2, 0.2)], wall_at(1.0), &mut out);
    assert_eq!(out.len(), 5, "nothing stale lands after a clear");
}

#[test]
fn gravity_pulls_an_arc_down_and_speed_follows_strength() {
    let lob = Launch { spec: ProjectileSpec { gravity_scale: 1.0, ..spec() }, ..bolt(1, 0.0, 10.0) };
    let (_, set) = fly(lob, &[], 999.0, 60);
    let drop = 1.0 - WorldPos::ORIGIN.delta_f32(set.iter().next().unwrap().1.pos).y;
    assert!((drop - 9.81 * 0.5 * (1.0 + DT)).abs() < 1e-3, "{drop}");
    let heavy = Launch { spec: ProjectileSpec { gravity_scale: 1.0, ..spec() }, ..bolt(1, 0.0, 10.0) };
    let fast = fly(heavy, &[], 999.0, 130).0[0].speed;
    assert!((fast - 10.0_f32.hypot(9.81 * 2.0)).abs() < 0.2, "as fast as it is then, not as it left: {fast}");
    assert!((spec().speed_at(0.5) - 20.0).abs() < 1e-6 && (spec().speed_at(9.0) - 30.0).abs() < 1e-6);
}

/// Where a burst goes off, which way is off the surface, and how far it reaches: only where something was struck.
#[test]
fn what_strikes_says_where_it_bursts_and_what_does_not_strike_never_bursts() {
    let burst = |l: Launch| Launch { burst_m: 4.0, ..l };
    let wall = fly(burst(bolt(1, 0.0, 10.0)), &[], 5.0, 60).0[0];
    assert_eq!((wall.end, wall.normal, wall.burst_m), (End::World, Vec3::NEG_Z, 4.0));
    assert_eq!((wall.surface, wall.on_mover), (4, true), "what it struck is the host's word");
    assert!((wall.speed - 10.0).abs() < 1e-5, "{}", wall.speed);
    let hit = fly(burst(bolt(1, 0.0, 10.0)), &[body(2, 5.0)], 99.0, 60).0[0];
    assert_eq!((hit.end, hit.normal, hit.burst_m), (End::Character(CharacterId(2)), Vec3::NEG_Z, 4.0));
    assert_eq!((hit.surface, hit.on_mover), (0, false));
    let expired = fly(burst(bolt(1, 0.0, 10.0)), &[], 99.0, 130).0[0];
    assert_eq!((expired.end, expired.burst_m), (End::Expired, 0.0));
    let (mut set, mut out) = (ProjectileSet::default(), Vec::new());
    set.launch(burst(bolt(1, 0.0, 10.0)), 8, &mut out);
    set.clear(&mut out);
    assert_eq!((out[0].end, out[0].burst_m), (End::Cleared, 0.0));
}

/// What is left of a projectile is its record's word for the surface; left out, nothing is.
#[test]
fn a_record_says_what_is_left_on_each_surface() {
    let stick = Impact::Stick { depth_m: 0.08 };
    let spec: ProjectileSpec = ron::from_str(
        r#"(radius: 0.03, life_s: 1.0, owner_grace_s: 0.1, impact: (default: Stick(depth_m: 0.08), surfaces: {"zorpstuff": Break, "goo": Drop}, keep: 0.5))"#,
    )
    .unwrap();
    let on = |surface, mover, roll| spec.impact.on(surface, mover, roll);
    assert_eq!([on("default", false, 0.0), on("Zorpstuff", false, 0.0), on("goo", false, 0.0)], [stick, Impact::Break, Impact::Drop]);
    assert_eq!([on("default", true, 0.0), on("zorpstuff", true, 0.0)], [Impact::Drop, Impact::Break], "in what moves nothing stays");
    assert_eq!([on("default", false, 0.49), on("default", false, 0.5), on("goo", false, 0.5)], [stick, Impact::Break, Impact::Break], "half are lost");

    let plain: ProjectileSpec = ron::from_str("(radius: 0.15, life_s: 1.0, owner_grace_s: 0.1)").unwrap();
    assert_eq!(plain.impact, Impacts::default());
    assert_eq!(plain.impact.on("default", false, 0.0), Impact::Vanish);
    let only: ProjectileSpec = ron::from_str("(radius: 0.15, life_s: 1.0, owner_grace_s: 0.1, impact: (default: Drop))").unwrap();
    assert_eq!(only.impact.on("default", false, 0.999), Impact::Drop, "all are kept unless it says less");
}

/// Where a body was struck is told in its own frame at the moment of touch, however it moves and turns afterwards.
#[test]
fn a_struck_body_knows_where_in_its_own_frame() {
    let depth = Impacts { body: super::InBody { depth_m: 0.07 }, ..Impacts::default() };
    let shoot = |target: Target| {
        let l = bolt(1, 0.0, 120.0);
        let l = Launch { from: l.from.offset(Vec3::X * 0.1), spec: ProjectileSpec { impact: depth.clone(), ..l.spec }, ..l };
        let end = fly(l, &[target], 99.0, 1).0[0];
        (end, end.touch.expect("a body was struck"))
    };
    let (end, straight) = shoot(body(2, 1.0));
    assert_eq!((straight.dir, straight.depth_m), (Vec3::Z, 0.07));
    assert!((straight.at - (WorldPos::ORIGIN.delta_f32(end.at) - Vec3::Z)).length() < 1e-5);
    // A quarter turn about +Y takes +Z to +X: what comes along +Z comes along its own -X.
    let (_, turned) = shoot(Target { yaw: std::f32::consts::FRAC_PI_2, ..body(2, 1.0) });
    assert!((turned.dir - Vec3::NEG_X).length() < 1e-6, "{}", turned.dir);
    assert!((turned.at - Vec3::new(-straight.at.z, straight.at.y, straight.at.x)).length() < 1e-5, "{}", turned.at);
    // Running at the shot, 0.6 m in the tick: the touch is on the capsule where the body was then.
    let (_, met) = shoot(Target { prev_feet: at(1.6), ..body(2, 1.0) });
    assert!((met.at - straight.at).length() < 1e-4, "{} {}", met.at, straight.at);
}

#[test]
fn only_a_body_has_a_touch_and_a_record_without_the_word_leaves_nothing_there() {
    let (out, _) = fly(bolt(1, 0.0, 30.0), &[], 1.0, 9);
    assert_eq!((out[0].end, out[0].touch), (End::World, None));
    let read = |text: &str| ron::from_str::<Impacts>(text).expect("reads");
    assert_eq!(read("(default: Drop)").body, super::InBody::default());
    assert_eq!(read("(body: (depth_m: 0.12))"), Impacts { body: super::InBody { depth_m: 0.12 }, ..Impacts::default() });
    assert_eq!(fly(bolt(1, 0.0, 120.0), &[body(2, 1.0)], 99.0, 1).0[0].touch.map(|t| t.depth_m), Some(0.0));
}
