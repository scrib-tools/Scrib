#![allow(clippy::float_cmp)] // "Exactly 0" is the contract: the pass is dropped on it.

use std::f32::consts::FRAC_PI_2;

use glam::Vec3;

use crate::Look;
use crate::edges::{EdgeInput, EdgeLook, EdgeParams, EdgeRig, HIDDEN, HURT, SPRINT};

const DT: f32 = 1.0 / 60.0;

fn calm() -> EdgeInput {
    EdgeInput { sprinting: false, first_person: true, look: Look::default(), health: 1.0, sneaking: false, noticed: 0.0 }
}

fn run(rig: &mut EdgeRig, input: EdgeInput, p: &EdgeParams, seconds: f32) -> EdgeLook {
    let mut out = EdgeLook::default();
    let mut left = seconds;
    while left > 0.0 {
        out = rig.update(&input, p, DT);
        left -= DT;
    }
    out
}

/// The edge with the most red: 0 left, 1 right, 2 top, 3 bottom.
fn reddest(l: &EdgeLook) -> usize {
    (0..4).max_by(|&a, &b| l.red[a].total_cmp(&l.red[b])).unwrap()
}

#[test]
fn a_blow_shows_on_its_side_and_turns_with_the_view() {
    let p = EdgeParams::default();
    let ahead = Look::default().forward();
    let right = Look::default().right();
    for (from, side) in [(-right, 0), (right, 1), (ahead, 2), (-ahead, 3)] {
        let mut rig = EdgeRig::default();
        rig.blow(from, 0.1, &p);
        let l = run(&mut rig, calm(), &p, p.hurt_in + DT);
        assert_eq!(reddest(&l), side, "{l:?}");
        assert!(l.red.iter().enumerate().all(|(i, &r)| i == side || r < 1e-3), "one side only: {l:?}");
    }
    // From the right, then the view turns to face it: ahead.
    let mut rig = EdgeRig::default();
    rig.blow(right, 0.1, &p);
    let facing = EdgeInput { look: Look::from_dir(right), ..calm() };
    assert_eq!(reddest(&run(&mut rig, facing, &p, p.hurt_in + DT)), 2);
    // Looking down does not weaken it.
    let mut rig = EdgeRig::default();
    rig.blow(ahead, 0.1, &p);
    let down = EdgeInput { look: Look::new(0.0, -FRAC_PI_2 * 0.9), ..calm() };
    assert_eq!(reddest(&run(&mut rig, down, &p, p.hurt_in + DT)), 2);
}

#[test]
fn two_blows_from_opposite_sides_do_not_cancel_and_both_end() {
    let p = EdgeParams::default();
    let right = Look::default().right();
    let mut rig = EdgeRig::default();
    rig.blow(right, 1.0, &p);
    rig.blow(-right, 1.0, &p);
    let l = run(&mut rig, calm(), &p, p.hurt_in + DT);
    assert!(l.red[0] > 0.3 && l.red[1] > 0.3, "{l:?}");
    assert_eq!(run(&mut rig, calm(), &p, p.hurt_in + p.hurt_out), EdgeLook::default(), "exactly nothing: no pass");
}

#[test]
fn a_heavy_blow_shows_more_than_a_light_one() {
    let p = EdgeParams::default();
    let red = |share: f32| {
        let mut rig = EdgeRig::default();
        rig.blow(Vec3::X, share, &p);
        run(&mut rig, calm(), &p, p.hurt_in + DT).red.into_iter().fold(0.0, f32::max)
    };
    assert!(red(0.3) > red(0.02) && red(0.02) > 0.0);
}

#[test]
fn low_health_keeps_a_fainter_ring_and_healing_takes_it_away() {
    let p = EdgeParams::default();
    let mut rig = EdgeRig::default();
    let l = run(&mut rig, EdgeInput { health: 0.05, ..calm() }, &p, 10.0);
    assert!(l.red.iter().all(|&r| r > 0.0 && r == l.red[0] && r < p.hurt_opacity), "{l:?}");
    assert_eq!(run(&mut rig, calm(), &p, 10.0), EdgeLook::default());
}

#[test]
fn harm_without_a_side_is_a_ring_and_a_slow_poison_shows_nothing() {
    let p = EdgeParams::default();
    let mut rig = EdgeRig::default();
    rig.harm(0.2, &p);
    let l = rig.update(&calm(), &p, DT);
    assert!(l.red.iter().all(|&r| r > 0.0 && r == l.red[0]), "{l:?}");
    let mut rig = EdgeRig::default();
    let mut most = 0.0f32;
    for _ in 0..600 {
        rig.harm(0.01 * DT, &p);
        most = most.max(rig.update(&calm(), &p, DT).red[0]);
    }
    assert!(most < 0.01, "{most}");
}

#[test]
fn the_sprint_blurs_in_first_person_only_and_goes_soon_after() {
    let p = EdgeParams::default();
    let sprint = EdgeInput { sprinting: true, ..calm() };
    let mut rig = EdgeRig::default();
    assert!(run(&mut rig, sprint, &p, 2.0).blur > 0.0);
    assert_eq!(rig.clone().update(&EdgeInput { first_person: false, ..sprint }, &p, DT), EdgeLook::default(), "at once");
    assert_eq!(run(&mut rig, calm(), &p, p.sprint_out + DT), EdgeLook::default());
}

#[test]
fn the_hidden_rim_lifts_as_someone_notices() {
    let p = EdgeParams::default();
    let sneak = EdgeInput { sneaking: true, ..calm() };
    let mut rig = EdgeRig::default();
    let alone = run(&mut rig, sneak, &p, 2.0);
    assert!(alone.darken > 0.0 && alone.grey > 0.0);
    let glimpsed = run(&mut rig, EdgeInput { noticed: p.hidden_gone * 0.5, ..sneak }, &p, 2.0);
    assert!(glimpsed.darken > 0.0 && glimpsed.darken < alone.darken);
    assert_eq!(run(&mut rig, EdgeInput { noticed: 1.0, ..sneak }, &p, 2.0), EdgeLook::default());
}

#[test]
fn each_strength_at_zero_takes_its_cue_away() {
    let everything = EdgeInput { sprinting: true, sneaking: true, health: 0.0, ..calm() };
    let all = |off: Option<&str>| {
        let p = EdgeParams::from_values(|d| if off.is_none_or(|o| o == d.name()) { 0.0 } else { d.default_value() });
        let mut rig = EdgeRig::default();
        rig.blow(Vec3::X, 1.0, &p);
        run(&mut rig, everything, &p, 0.5)
    };
    assert_eq!(all(Some(SPRINT.name())).blur, 0.0);
    assert_eq!(all(Some(HURT.name())).red, [0.0; 4]);
    assert_eq!(all(Some(HIDDEN.name())).darken, 0.0);
    assert!(all(Some(HIDDEN.name())).blur > 0.0);
    assert_eq!(all(None), EdgeLook::default(), "all of them, every time at 0: no NaN");
}
