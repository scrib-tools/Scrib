//! Every solution is flown with the real [`ProjectileSet::step`] against a body that keeps moving.

use glam::Vec3;
use sf_action::CharacterId;
use sf_coords::WorldPos;

use super::*;
use crate::projectile::{End, Impacts, Launch, ProjectileSet, Target};
use crate::shape::HurtShape;

const ITERS: u32 = 5;
const MUZZLE: Vec3 = Vec3::new(0.0, 1.4, 0.0);
const TARGET: CharacterId = CharacterId(2);

fn arrow() -> ProjectileSpec {
    // 9.81 x 0.3466 = 3.4 m/s2.
    ProjectileSpec { radius: 0.02, speed: (42.0, 42.0), gravity_scale: 0.3466, drag: 0.0, life_s: 6.0, owner_grace_s: 0.1, impact: Impacts::default() }
}

fn body(feet: Vec3, prev: Vec3) -> Target {
    let at = |p: Vec3| WorldPos::ORIGIN.offset(p);
    Target { id: TARGET, feet: at(feet), prev_feet: at(prev), yaw: 0.0, hurt: HurtShape::from_capsule(0.3, 1.8), evading: false }
}

/// Shoots from the muzzle at the middle of a body at `feet` that keeps moving at `vel`: what ended the flight and after how long.
fn shoot(spec: &ProjectileSpec, feet: Vec3, vel: Vec3) -> Option<(End, f32, f32)> {
    let b = Ballistics::of(spec, spec.speed.1);
    let hurt = HurtShape::from_capsule(0.3, 1.8);
    let (dir, t) = solve(&b, feet + hurt.bottom.midpoint(hurt.top) - MUZZLE, vel, ITERS)?;
    assert!((dir.length() - 1.0).abs() < 1e-4);
    let (mut set, mut out) = (ProjectileSet::default(), Vec::new());
    let from = WorldPos::ORIGIN.offset(MUZZLE);
    set.launch(Launch { token: 0, owner: CharacterId(1), spec: spec.clone(), from, vel: dir * b.speed, burst_m: 0.0 }, 8, &mut out);
    let mut now = feet;
    for n in 1..=600u16 {
        let prev = now;
        now += vel * DT;
        set.step(DT, &[body(now, prev)], |_, _, _, _| None, &mut out);
        if let Some(e) = out.first() {
            return Some((e.end, f32::from(n) * DT, t));
        }
    }
    None
}

/// The four ways a target 10 to 60 m off can stand or run, at 0, 3 and 6 m/s, on its shooter's floor, above it and below it.
fn every_target() -> impl Iterator<Item = (Vec3, Vec3)> {
    let ways = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z];
    [10.0_f32, 20.0, 35.0, 60.0].into_iter().flat_map(move |z| {
        [0.0_f32, 3.0, 6.0].into_iter().flat_map(move |mps| ways.into_iter().flat_map(move |way| [0.0, 4.0, -4.0].map(|y| (Vec3::new(0.0, y, z), way * mps))))
    })
}

#[test]
fn every_shot_it_solves_hits() {
    let mut n = 0;
    for (feet, vel) in every_target() {
        let (end, took, said) = shoot(&arrow(), feet, vel).unwrap_or_else(|| panic!("no answer for {feet} at {vel}"));
        assert_eq!(end, End::Character(TARGET), "{feet} at {vel}");
        // It touches the near side of the body before the middle it aims at.
        assert!((0.0..0.06).contains(&(said - took + DT)), "{feet} at {vel}: {took} s, said {said}");
        n += 1;
    }
    assert_eq!(n, 144);
}

#[test]
fn drag_is_flown_and_corrected() {
    let bolt = ProjectileSpec { drag: 0.004, ..arrow() };
    for (feet, vel) in every_target() {
        let (end, ..) = shoot(&bolt, feet, vel).unwrap_or_else(|| panic!("no answer for {feet} at {vel}"));
        assert_eq!(end, End::Character(TARGET), "{feet} at {vel}");
    }
}

#[test]
fn what_it_cannot_reach_has_no_answer() {
    let b = Ballistics::of(&arrow(), 42.0);
    let solve = |b: &Ballistics, to: Vec3, vel: Vec3| solve(b, to, vel, ITERS);
    assert!(solve(&b, Vec3::Z * 60.0, Vec3::ZERO).is_some());
    assert_eq!(solve(&b, Vec3::Z * 20.0, Vec3::Z * 43.0), None, "it runs from the arrow, faster");
    assert_eq!(solve(&b, Vec3::Z * 900.0, Vec3::ZERO), None, "past the longest arc");
    assert_eq!(solve(&Ballistics { life_s: 0.4, ..b }, Vec3::Z * 20.0, Vec3::ZERO), None, "it expires on the way");
    assert_eq!(solve(&Ballistics { drag: 0.5, ..b }, Vec3::Z * 60.0, Vec3::ZERO), None, "it never gets that far through this air");
    assert_eq!(solve(&Ballistics { speed: 0.0, ..b }, Vec3::Z * 20.0, Vec3::ZERO), None);
    assert_eq!(solve(&b, Vec3::NAN, Vec3::ZERO), None);
}

#[test]
fn a_direction_turns_left_and_up() {
    let d = turned(Vec3::Z, 90.0, 0.0);
    assert!((d - Vec3::X).length() < 1e-6, "{d}");
    let (yaw, pitch) = angles(turned(Vec3::new(0.6, 0.0, 0.8), 5.0, -7.0));
    assert!((yaw.to_degrees() - (0.6_f32.atan2(0.8).to_degrees() + 5.0)).abs() < 1e-4 && (pitch.to_degrees() + 7.0).abs() < 1e-4);
}
