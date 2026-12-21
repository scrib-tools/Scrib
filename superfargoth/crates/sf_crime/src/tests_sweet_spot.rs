//! `LW11b`: the sweet spot solver (crime-locks.md "Tests", "Solvers").
#![allow(clippy::float_cmp)] // exact values: set, not computed

use std::collections::BTreeMap;

use sf_records::RecordId;

use crate::challenge::{
    ChallengeEnd, ChallengeEvent, ChallengeInput, ChallengeKindDef, ChallengeMode, ChallengeSolver, ChallengeStart, Params, SolverState,
    resolve_params,
};
use crate::sweet_spot::{SweetSpotSolver, TURN};

fn start(rank: u8, term01: f32, break_chance: f32) -> ChallengeStart {
    ChallengeStart {
        kind: RecordId::new("spot"),
        rules_version: 0,
        seed: 0x00c0_ffee,
        attempt: 0,
        rank,
        term01,
        chance: 0.0,
        tools: 10,
        break_chance,
        keep_on_break: 0.0,
        auto_steps: 0,
        mode: ChallengeMode::Normal,
    }
}

fn params(given: &[(&str, f32)]) -> Params {
    let given: BTreeMap<String, f32> = given.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect();
    let mut warnings = Vec::new();
    let p = resolve_params(SweetSpotSolver.params(), &given, &mut warnings);
    assert!(warnings.is_empty(), "{warnings:?}");
    p
}

struct Run {
    s: ChallengeStart,
    p: Params,
    st: SolverState,
    events: Vec<ChallengeEvent>,
}

impl Run {
    fn new(s: ChallengeStart, p: Params) -> Self {
        let st = SweetSpotSolver.start(&s, &p);
        Self { s, p, st, events: Vec::new() }
    }

    fn step(&mut self, axis: i16, buttons: u8) -> Option<ChallengeEnd> {
        let input = ChallengeInput { tick: 0, axes: [axis, 0], buttons };
        SweetSpotSolver.step(&mut self.st, &self.s, &self.p, Some(&input), &mut self.events)
    }

    /// Steers the pick to `deg` as a player would, by what the view shows.
    fn aim(&mut self, deg: f32) {
        for _ in 0..2000 {
            let off = deg - SweetSpotSolver::view(&self.st, &self.p).aim_deg;
            if off.abs() < 0.2 {
                return;
            }
            // 12 degrees a tick at full scale.
            #[allow(clippy::cast_possible_truncation)]
            let axis = (off / 12.0 * 32767.0).clamp(-32767.0, 32767.0) as i16;
            self.step(axis, 0);
        }
        panic!("never reached {deg}");
    }

    fn spot(&self) -> f32 {
        SweetSpotSolver::spot_deg(&self.st, &self.s, &self.p)
    }

    /// Holds the turn until something happens.
    fn turn(&mut self) -> Option<ChallengeEnd> {
        let before = self.events.len();
        for _ in 0..600 {
            let end = self.step(0, TURN);
            if end.is_some() || self.events.len() > before {
                return end;
            }
        }
        panic!("nothing happened in 10 s");
    }
}

#[test]
fn a_master_lock_opens_notch_by_notch_on_its_spots() {
    let mut r = Run::new(start(4, 0.0, 1.0), params(&[]));
    for done in 1..=3 {
        let at = r.spot();
        r.aim(at);
        let end = r.turn();
        assert_eq!(r.events.last(), Some(&ChallengeEvent::Step { done, of: 3 }));
        assert_eq!(end, (done == 3).then_some(ChallengeEnd::Success));
        // The held button does nothing until it comes up.
        if end.is_none() {
            r.step(0, TURN);
            assert_eq!(SweetSpotSolver::view(&r.st, &r.p).turn01, 0.0);
        }
    }
    assert_eq!(SweetSpotSolver.progress(&r.st), 1.0);
}

#[test]
fn off_the_spot_it_jams_and_near_it_turns_part_way() {
    let mut r = Run::new(start(0, 0.0, 0.0), params(&[]));
    let spot = r.spot();
    let side: f32 = if spot > 0.0 { -1.0 } else { 1.0 };
    // 3 degrees of window each side, then 15 of partial turn: half way through them.
    r.aim(side.mul_add(10.5, spot));
    r.turn();
    let near = SweetSpotSolver::view(&r.st, &r.p).turn01;
    assert_eq!(r.events, vec![ChallengeEvent::Jam]);
    assert!((0.4..0.6).contains(&near), "{near}");
    // Letting go turns it back; far away it does not turn at all.
    for _ in 0..30 {
        r.step(0, 0);
    }
    assert_eq!(SweetSpotSolver::view(&r.st, &r.p).turn01, 0.0);
    r.aim(side.mul_add(40.0, spot));
    r.turn();
    assert_eq!(SweetSpotSolver::view(&r.st, &r.p).turn01, 0.0);
    assert_eq!(r.events.len(), 2);
}

#[test]
fn a_sure_break_snaps_and_mastery_keeps_its_share_of_the_notches() {
    for (keep, left) in [(0.0, 0), (0.5, 1), (1.0, 2)] {
        let mut s = start(4, 0.5, 1.0);
        s.keep_on_break = keep;
        let mut r = Run::new(s, params(&[]));
        for _ in 0..2 {
            let at = r.spot();
            r.aim(at);
            r.turn();
            r.step(0, 0);
        }
        let spot = r.spot();
        r.aim(if spot > 0.0 { -85.0 } else { 85.0 });
        r.turn();
        assert_eq!(r.events.last(), Some(&ChallengeEvent::Snap));
        assert_eq!(SweetSpotSolver::view(&r.st, &r.p).done, left);
    }
}

#[test]
fn the_window_widens_with_the_skill_and_simplified_patches_it() {
    let off = |term01: f32, p: &Params| {
        let mut r = Run::new(start(0, term01, 0.0), p.clone());
        let spot = r.spot();
        r.aim(if spot > 0.0 { spot - 5.0 } else { spot + 5.0 });
        r.turn() == Some(ChallengeEnd::Success)
    };
    let p = params(&[]);
    assert!(!off(0.0, &p), "5 degrees off a 6 degree window");
    assert!(off(1.0, &p), "5 degrees off a 40 degree window");
    let simplified = BTreeMap::from([("window_scale".to_owned(), 2.0), ("break_scale".to_owned(), 0.0), ("hold_to_turn".to_owned(), 0.0)]);
    let kind = ChallengeKindDef { simplified, ..ChallengeKindDef::default() };
    assert!(kind.params_for(ChallengeMode::Normal).is_empty());
    let easy = resolve_params(SweetSpotSolver.params(), &kind.params_for(ChallengeMode::Simplified), &mut Vec::new());
    // A press starts the turn, no holding; a jam never snaps.
    let mut r = Run::new(start(0, 0.0, 1.0), easy);
    let spot = r.spot();
    r.aim(if spot > 0.0 { spot - 5.0 } else { spot + 5.0 });
    r.step(0, TURN);
    let end = (0..200).find_map(|_| r.step(0, 0));
    assert_eq!(end, Some(ChallengeEnd::Success));
    let mut r = Run::new(start(0, 0.0, 1.0), r.p);
    let spot = r.spot();
    r.aim(if spot > 0.0 { -85.0 } else { 85.0 });
    r.turn();
    assert_eq!(r.events, vec![ChallengeEvent::Jam]);
}

#[test]
fn the_same_inputs_give_the_same_run_and_the_spot_lies_in_reach() {
    for seed in 0..200 {
        let mut s = start(4, 1.0, 0.5);
        s.seed = seed;
        let p = params(&[]);
        let mut a = Run::new(s.clone(), p.clone());
        let mut b = Run::new(s, p);
        assert!(a.spot().abs() <= 70.0, "{}", a.spot());
        for i in 0..400_i16 {
            let (axis, buttons) = ((i % 7 - 3) * 9000, u8::from(i % 90 > 40));
            assert_eq!(a.step(axis, buttons), b.step(axis, buttons));
        }
        assert_eq!((a.st, a.events), (b.st, b.events));
    }
}
