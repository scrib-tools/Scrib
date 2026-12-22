//! C6c exact tests (combat-npc.md "Tests"): delay, one roll per swing, by-seed odds, gates,
//! parry timing, dodge side, counter, aim error.

// Exact values: products of small decimals compared as the code computes them.
#![allow(clippy::float_cmp)]

use super::*;
use crate::npc::Tactics;

const ME: CharacterId = CharacterId(10);
const PLAYER: CharacterId = CharacterId(1);
const SEED: u64 = 42;

const ODDS: ReactOdds = ReactOdds { guard: (0.1, 0.6), dodge: (0.05, 0.3), parry: (0.0, 0.25), counter: (0.1, 0.5) };

fn swing(start: u32) -> Swing {
    Swing { attacker: PLAYER, start: Tick(start), hit_at: Tick(start + 30), reach_m: 2.5, arc_deg: 90.0, bearing_deg: 10.0, unblockable: false, no_parry: false }
}

fn seen(tick: u32, dist_m: f32, swing: Option<Swing>) -> Seen {
    Seen { tick: Tick(tick), view: TargetView { dist_m, ..TargetView::default() }, swing, ..Seen::default() }
}

fn all(_: Answer) -> bool {
    true
}

fn input<'a>(trace: &'a TargetTrace, tick: u32, skill: f32, can: &'a dyn Fn(Answer) -> bool) -> ReactInput<'a> {
    ReactInput { who: ME, tick: Tick(tick), seed: SEED, skill, trace, can, parry: ParryTiming { open_ticks: 4, window_ticks: 12 } }
}

/// The outcome of one swing started at `start` (hit 60 ticks later), seen once and read 40 ticks later.
fn one(start: u32, odds: &ReactOdds, skill: f32, sw: Swing) -> Option<Reaction> {
    let mut trace = TargetTrace::default();
    trace.push(seen(start, 1.5, Some(Swing { start: Tick(start), hit_at: Tick(start + 60), ..sw })));
    react(&input(&trace, start + 40, skill, &all), odds, &mut NpcState::default(), &ReactTuning::default())
}

#[test]
fn delay_is_the_floor_at_skill_one_and_never_below_200_ms() {
    let t = ReactTuning::default();
    assert_eq!(delay_ticks(1.0, &t), 12, "0.2 s at 60 Hz");
    assert_eq!(delay_ticks(0.0, &t), 27, "0.45 s");
    assert_eq!(delay_ticks(0.5, &t), 20, "0.325 s rounds to 20");
    assert_eq!(delay_ticks(5.0, &t), 12, "skill clamps to 1");
    assert_eq!(delay_ticks(f32::NAN, &t), 27, "NaN reads as skill 0");
    for i in 0..=100u8 {
        let d = delay_ticks(f32::from(i) / 100.0, &t);
        assert!((12..=27).contains(&d), "skill {i}%: {d}");
    }
    // A max set under the floor still waits the floor.
    assert_eq!(delay_ticks(0.0, &ReactTuning { delay_max_s: 0.1, ..t }), 12);
}

#[test]
fn trace_keeps_32_ticks_and_reads_the_delayed_one() {
    let mut trace = TargetTrace::default();
    for tick in 0..40 {
        trace.push(seen(tick, 1.0 + f32::from(u16::try_from(tick).unwrap_or(0)), None));
    }
    assert_eq!(trace.len(), TRACE_CAP);
    assert_eq!(trace.at(Tick(39), 12).map(|s| s.tick), Some(Tick(27)));
    assert_eq!(trace.at(Tick(39), 0).map(|s| s.tick), Some(Tick(39)));
    assert_eq!(trace.at(Tick(5), 12), None, "nothing that old yet");
    trace.push(seen(39, 99.0, None));
    assert_eq!(trace.len(), TRACE_CAP, "same tick replaces");
    assert_eq!(trace.at(Tick(39), 0).map(|s| s.view.dist_m), Some(99.0));
}

#[test]
fn one_roll_per_swing() {
    let sure = ReactOdds { guard: (1.0, 1.0), ..ReactOdds::default() };
    let mut trace = TargetTrace::default();
    for tick in 0..30 {
        trace.push(seen(tick, 1.5, Some(swing(0))));
    }
    let mut state = NpcState::default();
    let t = ReactTuning::default();
    // Not seen yet: the delay hides it.
    assert_eq!(react(&input(&trace, 11, 1.0, &all), &sure, &mut state, &t), None);
    assert_eq!(react(&input(&trace, 12, 1.0, &all), &sure, &mut state, &t), Some(Reaction::Guard));
    for tick in 13..40 {
        assert_eq!(react(&input(&trace, tick, 1.0, &all), &sure, &mut state, &t), None, "tick {tick}");
    }
    assert_eq!(state.reacted_to.get(&PLAYER), Some(&Tick(0)));
    // The next swing rolls again.
    for tick in 30..45 {
        trace.push(seen(tick, 1.5, Some(swing(30))));
    }
    assert_eq!(react(&input(&trace, 44, 1.0, &all), &sure, &mut state, &t), Some(Reaction::Guard));
}

#[test]
fn a_swing_out_of_reach_or_arc_is_not_rolled_for() {
    let sure = ReactOdds { guard: (1.0, 1.0), ..ReactOdds::default() };
    let t = ReactTuning::default();
    let mut state = NpcState::default();
    let mut far = TargetTrace::default();
    far.push(seen(0, 3.0, Some(swing(0))));
    assert_eq!(react(&input(&far, 40, 1.0, &all), &sure, &mut state, &t), None);
    let mut wide = TargetTrace::default();
    wide.push(seen(0, 1.5, Some(Swing { bearing_deg: 50.0, ..swing(0) })));
    assert_eq!(react(&input(&wide, 40, 1.0, &all), &sure, &mut state, &t), None);
    assert!(state.reacted_to.is_empty(), "no roll spent: it may still react once covered");
    let mut near = TargetTrace::default();
    near.push(seen(0, 1.5, Some(swing(0))));
    assert_eq!(react(&input(&near, 40, 1.0, &all), &sure, &mut state, &t), Some(Reaction::Guard));
}

#[test]
fn shares_lerp_by_skill_and_gate() {
    let close = |a: (f32, f32, f32), b: (f32, f32, f32)| (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6 && (a.2 - b.2).abs() < 1e-6;
    assert!(close(shares(&ODDS, 0.5, false, false), (0.35, 0.175, 0.125)));
    assert!(close(shares(&ODDS, 0.0, false, false), (0.1, 0.05, 0.0)));
    assert!(close(shares(&ODDS, 0.5, true, false), (0.0, 0.65, 0.0)), "unblockable: guard and parry go to dodge");
    assert!(close(shares(&ODDS, 0.5, false, true), (0.35, 0.175, 0.0)), "no parry");
    let over = ReactOdds { guard: (1.0, 1.0), dodge: (1.0, 1.0), ..ReactOdds::default() };
    assert!(close(shares(&over, 0.5, false, false), (0.5, 0.5, 0.0)), "scaled to sum 1");
}

/// Counts of (guard, dodge, parry, none) over `n` seeded swings.
fn counts(n: u32, skill: f32, sw: Swing) -> [u32; 4] {
    let mut c = [0; 4];
    for start in 0..n {
        let i = match one(start, &ODDS, skill, sw) {
            Some(Reaction::Guard) => 0,
            Some(Reaction::Dodge(_)) => 1,
            Some(Reaction::Parry { .. }) => 2,
            None => 3,
        };
        c[i] += 1;
    }
    c
}

fn within_binomial(count: u32, n: u32, p: f32) {
    let (n, p) = (f64::from(n), f64::from(p));
    let bound = 4.0 * (n * p * (1.0 - p)).sqrt() + 1.0;
    assert!((f64::from(count) - n * p).abs() <= bound, "{count} vs {} ± {bound}", n * p);
}

#[test]
fn seeded_outcomes_match_the_lerped_odds() {
    let n = 10_000;
    let c = counts(n, 0.5, swing(0));
    for (count, p) in c.iter().zip([0.35, 0.175, 0.125, 0.35]) {
        within_binomial(*count, n, p);
    }
    let u = counts(n, 0.5, Swing { unblockable: true, ..swing(0) });
    assert_eq!((u[0], u[2]), (0, 0), "no guard or parry against an unblockable swing");
    within_binomial(u[1], n, 0.65);
    // Same seed, same swings: the same outcomes.
    assert_eq!(c, counts(n, 0.5, swing(0)));
}

#[test]
fn a_refused_class_gives_nothing() {
    let sure = ReactOdds { parry: (1.0, 1.0), ..ReactOdds::default() };
    let mut trace = TargetTrace::default();
    trace.push(seen(0, 1.5, Some(swing(0))));
    let no_parry = |a: Answer| a != Answer::Parry;
    assert_eq!(react(&input(&trace, 40, 1.0, &no_parry), &sure, &mut NpcState::default(), &ReactTuning::default()), None);
}

#[test]
fn parry_centres_the_window_on_the_hit_within_the_jitter() {
    let sure = ReactOdds { parry: (1.0, 1.0), ..ReactOdds::default() };
    // Window opens 4 ticks after the press and lasts 12: its centre is press + 10.
    for (skill, max_off) in [(1.0_f32, 1_i64), (0.0, 5)] {
        let mut offs = Vec::new();
        for start in 0..200 {
            let Some(Reaction::Parry { press_at }) = one(start, &sure, skill, swing(0)) else { panic!("parry expected") };
            let off = i64::from(press_at.0) + 10 - i64::from(start + 60);
            assert!(off.abs() <= max_off, "skill {skill}: off {off}");
            offs.push(off);
        }
        assert!(offs.iter().any(|o| *o < 0) && offs.iter().any(|o| *o > 0), "skill {skill}: jitter both ways");
    }
    // Never before now: a hit already close presses at once.
    let mut trace = TargetTrace::default();
    trace.push(seen(0, 1.5, Some(Swing { hit_at: Tick(5), ..swing(0) })));
    assert_eq!(react(&input(&trace, 40, 1.0, &all), &sure, &mut NpcState::default(), &ReactTuning::default()), Some(Reaction::Parry { press_at: Tick(40) }));
}

#[test]
fn dodge_leaves_the_arc_on_the_near_side() {
    let sure = ReactOdds { dodge: (1.0, 1.0), ..ReactOdds::default() };
    for (bearing, side) in [(30.0, DodgeSide::Left), (-30.0, DodgeSide::Right), (0.0, DodgeSide::Back)] {
        assert_eq!(one(0, &sure, 1.0, Swing { bearing_deg: bearing, ..swing(0) }), Some(Reaction::Dodge(side)), "bearing {bearing}");
    }
}

#[test]
fn counter_asks_with_the_counter_bonus() {
    let tokens = TokenTuning::default();
    let ci = CounterInput { who: ME, target: PLAYER, tick: Tick(100), seed: SEED, skill: 0.5, answered: Answer::Parry, kind: TokenKind::Melee, dist_m: 1.0, reach_max: 2.0, waited_s: 1.0 };
    let sure = ReactOdds { counter: (1.0, 1.0), ..ReactOdds::default() };
    let req = counter(&ci, &sure, &tokens).expect("sure counter");
    assert_eq!((req.who, req.target, req.kind), (ME, PLAYER, TokenKind::Melee));
    assert_eq!(req.placement, tokens.placement(1.0, 2.0, 1.0, true));
    assert!(req.placement > tokens.placement(1.0, 2.0, 1.0, false));
    assert_eq!(counter(&ci, &ReactOdds::default(), &tokens), None);
    // Lerped odds by seed: 0.3 at skill 0.5.
    let n = 10_000;
    let hits = (0..n).filter(|t| counter(&CounterInput { tick: Tick(*t), ..ci }, &ODDS, &tokens).is_some()).count();
    within_binomial(u32::try_from(hits).unwrap_or(u32::MAX), n, 0.3);
}

#[test]
fn aim_error_formula_is_exact() {
    let t = ReactTuning::default();
    let at = |skill: f32, speed: f32, tick: u32| aim_error(skill, speed, SEED, ME, Tick(tick), &t);
    assert_eq!(at(0.5, 4.0, 0).abs(), 9.0, "6 × 0.5 + 1.5 × 4");
    assert_eq!(at(0.0, 0.0, 0).abs(), 6.0);
    assert_eq!(at(1.0, 0.0, 0).abs(), 0.0);
    assert_eq!(at(0.0, 20.0, 0).abs(), 15.0, "capped");
    assert_eq!(at(0.5, -3.0, 0).abs(), 3.0, "speed is never negative");
    let signs: Vec<bool> = (0..64).map(|tick| at(0.5, 4.0, tick) > 0.0).collect();
    assert!(signs.contains(&true) && signs.contains(&false), "signed by roll");
    assert_eq!(at(0.5, 4.0, 7), at(0.5, 4.0, 7), "deterministic");
}

#[test]
fn table_reads_react_odds_and_default_skill() {
    let t = Tactics::from_ron(r#"Tactics(sheet: "s", react: (guard: (0.1, 0.6), counter: (0.1, 0.5)), rows: [])"#).expect("parses");
    assert_eq!(t.react.guard, (0.1, 0.6));
    assert_eq!(t.react.counter, (0.1, 0.5));
    assert_eq!(t.react.dodge, (0.0, 0.0));
    assert_eq!(t.skill, None);
    let tune = ReactTuning::default();
    assert_eq!(effective_skill(t.skill, 1.0, &tune), 0.5, "skill.default");
    assert_eq!(effective_skill(Some(0.8), 0.5, &tune), 0.4, "× difficulty scale");
    assert_eq!(effective_skill(Some(0.8), 2.0, &tune), 1.0, "clamped");
    let set = Tactics::from_ron("Tactics(skill: 0.7)").expect("bare value");
    assert_eq!(set.skill, Some(0.7));
}

#[test]
fn a_shot_goes_wide_anywhere_within_its_magnitude_and_keeps_its_place() {
    let t = ReactTuning::default();
    let at = |skill: f32, speed: f32, drawn: u32| shot_error(skill, speed, SEED, ME, Tick(drawn), &t);
    assert_eq!(at(1.0, 0.0, 7), (0.0, 0.0), "skill 1 at a standing target");
    assert_eq!(at(0.3, 2.0, 7), at(0.3, 2.0, 7), "one draw, one error");
    let most = t.aim_base_deg * 0.5 + t.aim_per_mps_deg * 2.0;
    let shots: Vec<(f32, f32)> = (0..1000).map(|n| at(0.5, 2.0, n)).collect();
    let (yaw, pitch): (Vec<f32>, Vec<f32>) = shots.iter().copied().unzip();
    for axis in [yaw, pitch] {
        assert!(axis.iter().all(|e| e.abs() <= most));
        // Quarters of the range from one end to the other, 250 each.
        for quarter in 0..4u8 {
            let lo = most * (f32::from(quarter) * 0.5 - 1.0);
            let n = axis.iter().filter(|e| (lo..lo + most * 0.5).contains(*e)).count();
            within_binomial(u32::try_from(n).unwrap(), 1000, 0.25);
        }
    }
    // Both axes on their own: not one along the other.
    let same = shots.iter().filter(|e| e.0 * e.1 > 0.0).count();
    within_binomial(u32::try_from(same).unwrap(), 1000, 0.5);
    let (slow, fast) = (at(0.5, 1.0, 3), at(0.5, 4.0, 3));
    assert!(slow.0 * fast.0 > 0.0 && fast.0.abs() > slow.0.abs(), "the same way, wider at a runner: {slow:?} {fast:?}");
}
