//! [`crate::follow`]: each threshold from both sides, no flicker between them, the speeds.

use crate::follow::{EscortTuning, FollowPace, FollowTuning, follow_speed, follow_step};

const T: FollowTuning = FollowTuning {
    stand_m: 4.0,
    band_m: 0.5,
    run_m: 8.0,
    walk_m: 6.0,
    next_m: 3.0,
    join_m: 5.0,
    run_ratio: 2.0,
    catch_up_ratio: 1.5,
    max_mps: 7.0,
    match_share: 0.5,
    reaim_m: 1.0,
    reaim_share: 0.1,
    face_deg: 45.0,
};

use FollowPace::{Run, Stand, Walk};

#[test]
fn each_threshold_from_both_sides() {
    for (distance, was, want) in [
        // Stop and start: 4 +- 0.5.
        (4.5, Stand, Stand),
        (4.51, Stand, Walk),
        (3.51, Walk, Walk),
        (3.5, Walk, Stand),
        (3.5, Run, Stand),
        // Run past 8, walk again under 6.
        (8.0, Walk, Walk),
        (8.01, Walk, Run),
        (8.01, Stand, Run),
        (6.0, Run, Run),
        (5.99, Run, Walk),
    ] {
        assert_eq!(follow_step(distance, was, false, &T), want, "{distance} m after {was:?}");
    }
    // Behind a leader it cannot keep up with at a walk, a runner runs on until it stops; a walker does not start to.
    assert_eq!(follow_step(5.0, Run, true, &T), Run);
    assert_eq!(follow_step(3.5, Run, true, &T), Stand);
    assert_eq!(follow_step(5.0, Walk, true, &T), Walk);
}

#[test]
fn nothing_flickers_around_a_threshold() {
    for at in [3.5_f32, 4.5, 6.0, 8.0] {
        for start in [Stand, Walk, Run] {
            let (mut pace, mut changes) = (start, 0);
            for i in 0..100 {
                let next = follow_step(at + if i % 2 == 0 { 0.1 } else { -0.1 }, pace, false, &T);
                changes += i32::from(next != pace);
                pace = next;
            }
            assert!(changes <= 2, "{changes} changes around {at} m from {start:?}");
        }
    }
}

#[test]
#[allow(clippy::float_cmp)] // the same products
fn speeds_catch_up_then_match() {
    assert_eq!(follow_speed(Stand, 1.0, 2.0, 3.0, &T), 0.0);
    // Walking: its own speed when behind or the leader hardly moves, else the leader's.
    assert_eq!(follow_speed(Walk, 7.0, 2.0, 1.5, &T), 2.0);
    assert_eq!(follow_speed(Walk, 5.0, 2.0, 1.5, &T), 1.5);
    assert_eq!(follow_speed(Walk, 5.0, 2.0, 0.5, &T), 2.0);
    assert_eq!(follow_speed(Walk, 5.0, 2.0, 3.0, &T), 2.0);
    // Running: faster than the leader when behind, as fast when close, never past the cap.
    assert_eq!(follow_speed(Run, 9.0, 2.0, 0.0, &T), 4.0);
    assert_eq!(follow_speed(Run, 9.0, 2.0, 4.0, &T), 6.0);
    assert_eq!(follow_speed(Run, 9.0, 2.0, 80.0, &T), 7.0);
    assert_eq!(follow_speed(Run, 5.0, 2.0, 4.0, &T), 4.0);
    // A body that walks faster than the cap is not slowed by it.
    assert_eq!(follow_speed(Run, 9.0, 9.0, 1.0, &T), 9.0);
}

#[test]
#[allow(clippy::float_cmp)] // the same sums
fn the_second_follower_keeps_every_distance_larger() {
    let next = T.for_place(false);
    assert_eq!((next.stand_m, next.run_m, next.walk_m, next.band_m), (7.0, 11.0, 9.0, 0.5));
    assert_eq!(T.for_place(true), T);
    assert!(T.joins(8.9) && !T.joins(9.0));
    // Far away a moving leader is aimed at less often.
    assert!(T.reaims(1.1, 5.0) && !T.reaims(0.9, 5.0));
    assert!(!T.reaims(4.9, 50.0) && T.reaims(5.1, 50.0));
}

#[test]
fn an_escort_waits_and_goes_on_at_its_own_distances() {
    let t = EscortTuning { wait_m: 6.0, resume_m: 3.0 };
    assert!(!t.waits(Some(7.0), false, 1.0) && t.waits(Some(7.1), false, 1.0), "half its size on top");
    assert!(t.waits(Some(4.1), true, 1.0) && !t.waits(Some(4.0), true, 1.0));
    assert!(t.waits(None, false, 1.0), "nobody to lead here");
    // Between the two it keeps doing what it did; a resume distance past the other one does not flicker.
    assert!(!t.waits(Some(5.0), false, 1.0) && t.waits(Some(5.0), true, 1.0));
    let odd = EscortTuning { resume_m: 9.0, ..t };
    assert!(odd.waits(Some(8.0), false, 1.0) && odd.waits(Some(8.0), true, 1.0));
}
