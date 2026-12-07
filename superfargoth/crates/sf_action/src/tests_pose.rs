//! Procedural enter and exit (pose.rs): a pose slot whose enter or exit clip is missing is
//! walked to its stand pose, eased onto the slot frame over `SeatSense::blend_s` and back out, with
//! the loop shown blending in; a baked clip still wins; no blend time keeps the old refusal.

use std::f32::consts::PI;

use glam::Vec3;
use sf_anim::RootPose;

use super::*;
use crate::tests_seat::{ENTER, LOOP, Run, SLOT, WorldSeat, press, slots, yaw_diff};

const APPROACH: &str = "interact.sit.approach";
const EXIT: &str = "interact.sit.exit";
const BLEND_S: f32 = 0.6;
/// The stand-in mover's turn rate, rad/s (as `tests_approach.rs`).
const TURN_RATE: f32 = 10.0;

#[allow(clippy::cast_precision_loss)]
fn dt() -> f32 {
    1.0 / TICK_HZ as f32
}

/// Only the loop: no enter or exit clip (a bake that kept the pose but not its transitions).
fn loop_only() -> SlotTable {
    SlotTable::new()
        .with("loco.move", SlotInfo::looping())
        .with("air.fall", SlotInfo::looping())
        .with("air.jump", SlotInfo::once(0.3))
        .with("air.land.normal", SlotInfo::once(0.25))
        .with("air.land.hard", SlotInfo::once(0.5))
        .with(LOOP, SlotInfo::looping())
}

/// A seat 1.2 m ahead facing back at the user, its stand pose 0.45 m in front of it.
fn seat() -> WorldSeat {
    let at = Vec3::new(0.0, 0.0, 1.2);
    WorldSeat { enter: RootPose::new(at, PI), exit: RootPose::new(at - Vec3::Z * 0.45, PI) }
}

/// A bed: the lie frame on the mattress (0.5 m up), the stand pose beside it, turned a quarter.
fn bed() -> WorldSeat {
    let at = Vec3::new(0.0, 0.5, 1.5);
    WorldSeat { enter: RootPose::new(at, std::f32::consts::FRAC_PI_2), exit: RootPose::new(Vec3::new(0.0, 0.0, 0.8), PI) }
}

fn run(seat: WorldSeat, table: SlotTable) -> Run {
    let mut r = Run::new(Some(seat));
    r.slots = table;
    r.blend_s = BLEND_S;
    r
}

/// One tick, then a stand-in mover where no warp places the body.
fn tick(r: &mut Run, cmd: Command) {
    r.step(cmd);
    if r.out.warp.is_some() {
        return;
    }
    let i = r.out.intent;
    r.feet += i.desired_velocity * dt();
    if let Some(f) = i.desired_facing {
        r.yaw += yaw_diff(f, r.yaw).clamp(-TURN_RATE * dt(), TURN_RATE * dt());
    }
}

fn at(r: &Run, id: &str) -> bool {
    r.state.mov == RuleKey::of(id)
}

/// Ticks `cmd` until the move is `id`, recording the enter's blend outputs.
fn until(r: &mut Run, id: &str, cmd: Command, max: usize, blends: &mut Vec<Option<PoseBlend>>) {
    for _ in 0..max {
        if at(r, id) {
            return;
        }
        tick(r, cmd);
        if let Some(w) = r.out.warp {
            blends.push(w.blend);
        }
    }
    assert!(at(r, id), "never reached {id}: events {:?}, refusals {:?}", r.log, r.out.refusals);
}

fn assert_posed(r: &Run, pose: RootPose) {
    assert!((r.feet - pose.position).length() <= 0.03, "feet {} vs {}", r.feet, pose.position);
    assert!(yaw_diff(r.yaw, pose.yaw).abs() <= 5f32.to_radians(), "yaw {} vs {}", r.yaw, pose.yaw);
}

/// Sits through the procedural enter onto `seat`; returns the blends seen.
fn sit(r: &mut Run, seat: WorldSeat) -> Vec<Option<PoseBlend>> {
    let mut blends = Vec::new();
    until(r, ENTER, Command::default(), 400, &mut blends);
    until(r, LOOP, Command::default(), 200, &mut blends);
    assert_posed(r, seat.enter);
    assert_eq!(r.count(EventKind::SeatEntered(SLOT)), 1);
    assert_eq!(r.count(EventKind::SeatRefused(SLOT)), 0, "{:?}", r.log);
    blends
}

#[test]
fn a_seat_with_only_its_loop_walks_to_the_stand_pose_and_eases_onto_the_frame() {
    let seat = seat();
    let mut r = run(seat, loop_only());
    tick(&mut r, Command::default());
    assert!(at(&r, APPROACH), "the procedural enter from 1.2 m refuses, the approach walks: {:?}", r.out.refusals);
    assert_eq!(r.refused(ENTER), Some(Refused::MaxCorrection));
    let blends = sit(&mut r, seat);
    let show = Some(PoseBlend { show: Some(SlotKey::of(LOOP)), secs: BLEND_S });
    // The last warp output is the hold's first tick: no blend.
    let (hold, enter) = blends.split_last().expect("the enter ran");
    assert!(!enter.is_empty() && enter.iter().all(|b| *b == show), "the enter shows the loop blending in: {blends:?}");
    assert_eq!(*hold, None);
    // Seated: held on the frame, the loop playing, no blend.
    for _ in 0..30 {
        tick(&mut r, Command::default());
    }
    assert!(at(&r, LOOP));
    assert_eq!(r.out.slot, Some(SlotKey::of(LOOP)));
    assert_eq!(r.out.warp.map(|w| w.blend), Some(None));
    assert_posed(&r, seat.enter);
}

#[test]
fn the_procedural_exit_eases_back_onto_the_stand_pose_and_releases() {
    let seat = seat();
    let mut r = run(seat, loop_only());
    sit(&mut r, seat);
    tick(&mut r, press(ActionClass::Jump));
    assert!(at(&r, EXIT), "{:?}", r.out.refusals);
    assert_eq!(r.out.warp.and_then(|w| w.blend), Some(PoseBlend { show: None, secs: BLEND_S }));
    let mut seen = Vec::new();
    until(&mut r, "loco", Command::default(), 100, &mut seen);
    assert_posed(&r, seat.exit);
    assert_eq!(r.count(EventKind::SeatExited(SLOT)), 1);
}

#[test]
fn a_bed_lies_down_procedurally_and_gets_up_beside_it() {
    let bed = bed();
    let mut r = run(bed, loop_only());
    sit(&mut r, bed);
    tick(&mut r, press(ActionClass::Interact));
    let mut seen = Vec::new();
    until(&mut r, "loco", Command::default(), 100, &mut seen);
    assert_posed(&r, bed.exit);
    assert_eq!(r.count(EventKind::SeatExited(SLOT)), 1);
}

#[test]
fn a_baked_enter_clip_still_wins_over_the_procedural_one() {
    let seat = seat();
    let mut r = run(seat, slots());
    let mut blends = Vec::new();
    until(&mut r, ENTER, Command::default(), 400, &mut blends);
    tick(&mut r, Command::default());
    assert!(at(&r, ENTER));
    assert_eq!(r.out.warp.map(|w| w.blend), Some(None), "the baked clip plays, not the blend");
}

#[test]
fn no_blend_time_refuses_a_missing_clip_as_before() {
    let mut r = run(seat(), loop_only());
    r.blend_s = 0.0;
    tick(&mut r, Command::default());
    assert_eq!(r.refused(ENTER), Some(Refused::NoRootPath));
    assert_eq!(r.count(EventKind::SeatRefused(SLOT)), 1);
}

#[test]
fn a_sense_that_changes_mid_blend_does_not_move_the_enter_off_its_slot() {
    let seat = seat();
    let mut r = run(seat, loop_only());
    // Walk the approach in, then start the procedural enter.
    let mut blends = Vec::new();
    until(&mut r, ENTER, Command::default(), 400, &mut blends);
    for _ in 0..6 {
        tick(&mut r, Command::default());
    }
    assert!(at(&r, ENTER), "still blending in");
    // The exit pick changes (and the blend time with it): the enter still lands on the slot it started for.
    let moved = WorldSeat { exit: RootPose::new(seat.exit.position + Vec3::new(0.3, 0.0, -0.2), seat.exit.yaw + 0.8), ..seat };
    r.seat = Some(moved);
    r.blend_s = BLEND_S * 2.0;
    until(&mut r, LOOP, Command::default(), 200, &mut blends);
    assert_posed(&r, seat.enter);
    assert_eq!(r.count(EventKind::SeatEntered(SLOT)), 1);
}
