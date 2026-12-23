//! The bar and the time left (`progress.rs`), on made-up work with made-up clocks.
#![allow(clippy::float_cmp)] // exact values copied, not computed
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a few whole seconds

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::progress::{EstimateRules, Estimator, Progress, ProgressSnapshot, StageDone, StageNews, StageNow, minutes_shown};

fn estimator() -> Estimator {
    let stages = [("nets", 10.0), ("ropes", 30.0), ("sails", 60.0)];
    Estimator::new(stages.map(|(id, w)| (id.to_owned(), w)), EstimateRules::default())
}

fn at(finished: &[(&str, u64, u64, f64)], stage: Option<(&str, u64, u64, u64, f64)>) -> ProgressSnapshot {
    ProgressSnapshot {
        stage: stage.map(|(id, done, reused, total, seconds)| StageNow { id: id.into(), done, reused, total, seconds }),
        finished: finished.iter().map(|(id, done, reused, seconds)| StageDone { id: (*id).into(), done: *done, reused: *reused, seconds: *seconds }).collect(),
        seconds: 0.0,
    }
}

fn near(got: f32, want: f32) {
    assert!((got - want).abs() < 1e-4, "{got}, not {want}");
}

fn left(estimate: &crate::progress::Estimate) -> u64 {
    estimate.left.expect("known").as_secs_f64().round() as u64
}

#[test]
fn the_pace_of_real_work_gives_the_time_left() {
    let mut e = estimator();
    assert_eq!(e.update(&at(&[], None)).left, None);
    assert_eq!(e.update(&at(&[], Some(("nets", 1, 0, 10, 1.0)))).left, None, "one second says nothing");
    let now = e.update(&at(&[("nets", 10, 0, 20.0)], Some(("ropes", 15, 0, 30, 30.0))));
    near(now.fraction, 0.25);
    assert_eq!((left(&now), now.at_most), (150, false));
}

#[test]
fn what_was_ready_is_no_work_and_makes_it_the_most() {
    let mut e = estimator();
    let now = e.update(&at(&[("nets", 10, 10, 0.1), ("ropes", 30, 30, 0.2)], Some(("sails", 5, 5, 60, 0.1))));
    assert_eq!((now.left, now.at_most), (None, true));
    let now = e.update(&at(&[("nets", 10, 10, 0.1), ("ropes", 30, 30, 0.2)], Some(("sails", 40, 30, 60, 20.0))));
    near(now.fraction, 0.8);
    assert_eq!((left(&now), now.at_most), (40, true));
}

#[test]
fn a_stage_of_unknown_length_creeps_and_never_fills() {
    let mut e = estimator();
    let ropes = |seconds| at(&[("nets", 10, 0, 20.0)], Some(("ropes", 3, 0, 0, seconds)));
    let now = e.update(&ropes(30.0));
    near(now.fraction, 0.25);
    assert_eq!(left(&now), 150);
    let late = e.update(&ropes(6000.0));
    near(late.fraction, 0.385);
    assert!(left(&late) > 6000, "slower than thought");
    let mut first = estimator();
    let now = first.update(&at(&[], Some(("nets", 0, 0, 0, 500.0))));
    near(now.fraction, 0.095);
    assert_eq!(now.left, None, "a guess is not told");
}

#[test]
fn the_bar_never_goes_back_and_ends_full() {
    let mut e = estimator();
    near(e.update(&at(&[("nets", 1, 0, 9.0)], Some(("ropes", 30, 0, 30, 9.0)))).fraction, 0.4);
    near(e.update(&at(&[("nets", 1, 0, 9.0)], Some(("ropes", 0, 0, 30, 0.0)))).fraction, 0.4);
    // One no list has, and one listed that never came.
    let all = [("nets", 1, 0, 9.0), ("barnacles", 1, 0, 3.0), ("sails", 1, 0, 3.0), ("sails", 1, 0, 3.0)];
    near(e.update(&at(&all, None)).fraction, 1.0);
    let mut none = Estimator::new([], EstimateRules::default());
    near(none.update(&at(&[("barnacles", 1, 0, 3.0)], None)).fraction, 1.0);
}

#[test]
fn the_rules_are_followed() {
    let mut e = estimator();
    e.rules = EstimateRules { known_after_s: 1.0, known_after_share: 0.0, unknown_most: 0.5, weight_s: 2.0 };
    assert_eq!(left(&e.update(&at(&[], Some(("nets", 1, 0, 10, 1.0))))), 99);
    near(estimator().update(&at(&[], Some(("nets", 0, 0, 0, 5.0)))).fraction, 0.05);
    let rules = e.rules;
    let mut e = estimator();
    e.rules = rules;
    near(e.update(&at(&[], Some(("nets", 0, 0, 0, 5.0)))).fraction, 0.025);
    near(e.update(&at(&[], Some(("nets", 0, 0, 0, 500.0)))).fraction, 0.05);
}

#[test]
fn the_minutes_told_do_not_flicker() {
    let told = |seconds: u64, at_most, shown| minutes_shown(Duration::from_secs(seconds), at_most, shown);
    assert_eq!([told(230, false, None), told(200, false, Some(4)), told(182, false, Some(4)), told(178, false, Some(4))], [4, 4, 4, 3]);
    assert_eq!([told(62, false, Some(1)), told(58, false, Some(1)), told(62, false, Some(0))], [1, 0, 0]);
    assert_eq!([told(181, true, None), told(130, true, Some(4)), told(119, true, Some(4)), told(20, true, None)], [4, 4, 2, 1]);
}

#[test]
fn a_worker_counts_and_the_listener_hears_each_stage() {
    let clock = Arc::new(AtomicU64::new(0));
    let ticks = clock.clone();
    let progress = Progress::with_clock(move || Duration::from_secs(ticks.load(Ordering::Relaxed)));
    progress.begin("nets", 4);
    progress.add(3);
    progress.reused(1);
    clock.store(7, Ordering::Relaxed);
    assert_eq!(progress.snapshot().stage, Some(StageNow { id: "nets".into(), done: 3, reused: 1, total: 4, seconds: 7.0 }));
    progress.begin("ropes", 0);
    let now = progress.snapshot();
    assert_eq!((now.finished.as_slice(), now.seconds), ([StageDone { id: "nets".into(), done: 3, reused: 1, seconds: 7.0 }].as_slice(), 7.0));
    assert_eq!(now.stage.map(|s| (s.done, s.reused, s.seconds)), Some((0, 0, 0.0)));
    progress.clone().stop();
    assert!(progress.stopped());

    let heard = Arc::new(Mutex::new(Vec::new()));
    let to = heard.clone();
    let progress = Progress::telling(move |news| to.lock().unwrap().push(match news {
        StageNews::Began { id, total } => format!("{id} of {total}"),
        StageNews::Ended(stage) => format!("{} {}", stage.id, stage.done),
    }));
    progress.begin("nets", 2);
    progress.add(2);
    progress.end();
    progress.end();
    assert_eq!(*heard.lock().unwrap(), ["nets of 2", "nets 2"]);
}
