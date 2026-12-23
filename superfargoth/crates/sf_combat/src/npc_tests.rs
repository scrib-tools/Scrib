//! C6b exact tests (combat-npc.md "Tests"): synthetic reach, a table in the spec's shape.

// The weights compared are exact products of powers of two and small integers.
#![allow(clippy::float_cmp)]

use super::*;
use crate::tokens::{TokenEventKind, step as token_step};

const ME: CharacterId = CharacterId(10);
const PLAYER: CharacterId = CharacterId(1);
const RADIUS: f32 = 0.4;
const TALL: f32 = 1.8;

const TABLE: &str = r#"Tactics(
  sheet: "sword_1h", skill: 0.5,
  react: (guard: (0.1, 0.6)),
  rows: [
    (move: "light1", token: Some(Melee), weight: 3.0, bias: [(TargetPhase(Recovery), 2.0)],
     chain: [("light2", 1.0, false), ("finisher", 1.0, true)]),
    (move: "light2", token: Some(Melee), weight: 2.0, chain_only: true),
    (move: "finisher", token: Some(Melee), chain_only: true),
    (move: "heavy", token: Some(Melee), weight: 1.0, cooldown_s: 4.0, gates: [Not(TargetGuarding)]),
    (move: "lunge", token: Some(Charged), weight: 1.0, band: Some((2.5, 5.0)), cooldown_s: 6.0,
     bias: [(TargetHabit(Dodge), 2.0)]),
  ],
  phases: [],
)"#;

fn tactics() -> Tactics {
    Tactics::from_ron(TABLE).expect("the table parses")
}

/// light: hits after 10 ticks, 1.2 + 0.3 m (1.9 m with the radius), 90°; heavy 30 ticks, 2.2 m, 60°; lunge 25 ticks.
fn reach(mov: &str) -> Option<MoveReach> {
    let r = |startup_ticks, sweep_m, travel_m, arc_deg| MoveReach { startup_ticks, active_ticks: 6, recovery_ticks: 20, travel_m, sweep_m, arc_deg, rise_m: 0.0, drop_m: 0.0 };
    match mov {
        "light1" | "light2" | "finisher" => Some(r(10, 1.2, 0.3, 90.0)),
        "heavy" => Some(r(30, 1.4, 0.4, 60.0)),
        "lunge" => Some(r(25, 1.2, 3.0, 40.0)),
        _ => None,
    }
}

fn any(_: &str) -> bool {
    true
}

/// A book where `ME` holds the kinds given on `PLAYER`.
fn book(kinds: &[TokenKind]) -> TokenBook {
    let mut book = TokenBook::default();
    let reqs: Vec<TokenRequest> = kinds.iter().map(|&kind| TokenRequest { who: ME, target: PLAYER, kind, placement: 1.0 }).collect();
    token_step(&mut book, &TokenTuning::default(), &reqs, &[], Tick(0));
    book
}

fn view(dist_m: f32) -> TargetView {
    TargetView { dist_m, ..TargetView::default() }
}

fn input(book: &TokenBook, view: TargetView, tick: u32) -> PickInput<'_> {
    PickInput {
        who: ME,
        target: PLAYER,
        tick: Tick(tick),
        seed: 42,
        view,
        target_radius_m: RADIUS,
        health_frac: 1.0,
        running: None,
        can_start: &any,
        reach: &reach,
        book,
    }
}

fn ready(c: &Candidates) -> Vec<&str> {
    c.ready.iter().map(|(m, _)| m.as_str()).collect()
}

/// Timing from a compiled move: the test sheet's light1 hits 0.18-0.32 s → startup 10, active 9 (19 - 10) ticks.
#[test]
fn timing_from_a_compiled_move() {
    let sheet = crate::load(include_str!("../tests/data/test_sword.ron"), &|_| Some(0.5)).expect("the test sheet loads");
    let spec = &sheet.moves.moves[&sheet.rule_key("light1")];
    let (startup, active, recovery) = MoveReach::timing(spec);
    assert_eq!((startup, active), (10, 9));
    assert_eq!(recovery, spec.length.0 / 1000 - 19);
    let r = MoveReach::of(spec, 0.3, 1.2, 90.0);
    assert!((r.reach_max(RADIUS) - 1.9).abs() < 1e-6);
}

/// Band and arc: light reaches to 1.9 m within ±45°; heavy to 2.2 m within ±30°; the lunge's band is 2.5-5 m.
#[test]
fn band_and_arc_from_the_reach() {
    let t = tactics();
    let (tune, state) = (PickTuning::default(), NpcState::default());
    let all = book(&[TokenKind::Melee, TokenKind::Charged]);
    assert_eq!(ready(&candidates(&input(&all, view(1.85), 0), &t, &state, &tune)), ["light1", "heavy"]);
    assert_eq!(ready(&candidates(&input(&all, view(2.0), 0), &t, &state, &tune)), ["heavy"]);
    assert_eq!(ready(&candidates(&input(&all, view(3.0), 0), &t, &state, &tune)), ["lunge"]);
    let side = TargetView { bearing_deg: -40.0, ..view(1.5) };
    assert_eq!(ready(&candidates(&input(&all, side, 0), &t, &state, &tune)), ["light1"], "40° is past heavy's ±30°");
    let c = candidates(&input(&all, view(6.0), 0), &t, &state, &tune);
    assert!(c.ready.is_empty());
    let far: Vec<(&str, f32, f32)> = c.far.iter().map(|f| (f.0.as_str(), f.1.0, f.1.1)).collect();
    let want = [("light1", 0.0, 1.9), ("heavy", 0.0, 2.2), ("lunge", 2.5, 5.0)];
    assert_eq!(far.len(), 3);
    for (got, want) in far.iter().zip(want) {
        assert!(got.0 == want.0 && (got.1 - want.1).abs() < 1e-5 && (got.2 - want.2).abs() < 1e-5, "{far:?}");
    }
}

/// What a fighter `own_m` tall does about a target `target_m` tall in reach seen from above, `height_m` over it. Its strikes go as
/// high as its own body and as low as the target's head at its feet, as the host says of one without a measured blade.
fn at_height(height_m: f32, own_m: f32, target_m: f32, tune: &PickTuning) -> NpcIntent {
    let all = book(&[TokenKind::Melee]);
    let v = TargetView { height_m, ..view(1.5) };
    let reach = |m: &str| reach(m).map(|r| MoveReach { rise_m: own_m, drop_m: target_m, ..r });
    pick(&PickInput { reach: &reach, ..input(&all, v, 0) }, &tactics(), &mut NpcState::default(), tune, &TokenTuning::default()).0
}

/// It swings at whoever stands or hovers level with some part of its own body, and closes in on one a storey away.
#[test]
fn a_fighter_attacks_across_a_height_its_body_covers_and_closes_in_past_it() {
    let tune = PickTuning::default();
    // Height over it, own height, the target's height.
    let reached = [(0.0, TALL, TALL), (1.3, TALL, TALL), (-1.3, TALL, TALL), (-1.5, 1.2, TALL), (1.5, TALL, 1.2), (2.5, 3.0, TALL), (-2.5, TALL, 3.0), (1.0, 0.5, TALL)];
    for (h, own, target) in reached {
        assert!(matches!(at_height(h, own, target, &tune), NpcIntent::Attack { .. }), "{h} over, {own} m against {target} m");
    }
    for (h, own, target) in [(2.5, TALL, TALL), (-2.5, TALL, TALL), (-1.5, 3.0, 0.5), (1.5, 0.5, 3.0)] {
        assert!(matches!(at_height(h, own, target, &tune), NpcIntent::Close { .. }), "{h} over, {own} m against {target} m");
    }
}

#[test]
fn how_far_past_its_body_a_fighter_reaches_is_the_tunables() {
    let up_to = |m: f32| PickTuning::from_values(|d| if d.name() == HEIGHT_REACH_M.name() { m } else { d.default_value() }, Def::default_value);
    for h in [2.5, -2.5] {
        assert!(matches!(at_height(h, TALL, TALL, &up_to(2.6)), NpcIntent::Attack { .. }));
        assert!(matches!(at_height(h, TALL, TALL, &up_to(2.4)), NpcIntent::Close { .. }));
    }
}

/// Where it stands for good its openers reach by their sweep alone, and only those whose band begins that near.
#[test]
fn the_reach_of_a_standing_fighter_leaves_out_travel_and_far_bands() {
    let mut t = tactics();
    let hits = |t: &Tactics, dist_m: f32, height_m: f32| standing(t, &reach, RADIUS).any(|s| s.hits(dist_m, height_m, 1.2));
    assert!(hits(&t, 1.79, 0.0) && !hits(&t, 1.81, 0.0), "heavy: 1.4 m and the radius");
    assert!(hits(&t, 1.0, -1.1) && !hits(&t, 1.0, 1.3), "the picker's heights");
    t.rows.retain(|r| r.mov == "lunge" || r.chain_only);
    assert_eq!(standing(&t, &reach, RADIUS).count(), 0);
    // Its shot goes as far as its band does, to any height.
    t.rows.retain(|r| r.mov == "lunge");
    t.rows[0].shoots = true;
    assert!(hits(&t, 4.9, 9.0) && !hits(&t, 5.1, 0.0));
}

/// Someone on a crate over the tunable's height is struck by the moves that go up that far, and only by those.
#[test]
fn a_strike_that_goes_higher_reaches_a_target_higher_up() {
    let (t, tune) = (tactics(), PickTuning::default());
    let all = book(&[TokenKind::Melee]);
    let high = |m: &str| reach(m).map(|r| MoveReach { rise_m: if m == "heavy" { 1.7 } else { 0.4 }, ..r });
    let at = |height_m: f32| {
        let view = TargetView { height_m, ..view(1.5) };
        candidates(&PickInput { reach: &high, ..input(&all, view, 0) }, &t, &NpcState::default(), &tune)
    };
    assert_eq!(ready(&at(1.1)), ["light1", "heavy"]);
    assert_eq!(ready(&at(1.6)), ["heavy"]);
    assert!(ready(&at(1.8)).is_empty());
    assert!(ready(&at(-1.6)).is_empty(), "upwards only");
    let low = |m: &str| reach(m).map(|r| MoveReach { drop_m: if m == "heavy" { 1.7 } else { 0.4 }, ..r });
    let below = |height_m: f32| candidates(&PickInput { reach: &low, ..input(&all, TargetView { height_m, ..view(1.5) }, 0) }, &t, &NpcState::default(), &tune);
    assert_eq!(ready(&below(-1.6)), ["heavy"]);
    assert!(ready(&below(-1.8)).is_empty() && ready(&below(1.6)).is_empty(), "downwards only");
}

/// Filters: a cooling move, a failed gate (heavy never into a guard), a move the sheet can't start now.
#[test]
fn cooldown_gate_and_startable_filters() {
    let t = tactics();
    let tune = PickTuning::default();
    let all = book(&[TokenKind::Melee]);
    let mut state = NpcState::default();
    state.cooldowns.insert(TagId::of("light1"), Tick(100));
    assert_eq!(ready(&candidates(&input(&all, view(1.5), 99), &t, &state, &tune)), ["heavy"], "light1 cools until tick 100");
    assert_eq!(ready(&candidates(&input(&all, view(1.5), 100), &t, &state, &tune)), ["light1", "heavy"]);
    let guarding = TargetView { guard_up: true, ..view(1.5) };
    assert_eq!(ready(&candidates(&input(&all, guarding, 100), &t, &state, &tune)), ["light1"], "Not(TargetGuarding)");
    let only_light = |m: &str| m == "light1";
    let i = PickInput { can_start: &only_light, ..input(&all, view(1.5), 100) };
    assert_eq!(ready(&candidates(&i, &t, &state, &tune)), ["light1"]);
}

/// Weights: repeat penalty halves per time in memory (window `memory_len` 3); bias doubles; the punish rule
/// against `Recovery { 20 }`: light (10 ticks) × 3, heavy (30 ticks) × 0.25.
#[test]
fn repeat_penalty_bias_and_punish_weights() {
    let t = tactics();
    let tune = PickTuning::default();
    let all = book(&[TokenKind::Melee]);
    let mut state = NpcState::default();
    let weights = |state: &NpcState, v: TargetView| candidates(&input(&all, v, 0), &t, state, &tune).ready;
    assert_eq!(weights(&state, view(1.5)), [("light1".to_owned(), 3.0), ("heavy".to_owned(), 1.0)]);
    state.memory.push(TagId::of("light1"));
    assert_eq!(weights(&state, view(1.5))[0].1, 1.5, "once in memory: halved");
    state.memory.push(TagId::of("light1"));
    assert_eq!(weights(&state, view(1.5))[0].1, 0.75, "twice: quartered");
    for _ in 0..3 {
        state.memory.push(TagId::of("heavy"));
    }
    assert_eq!(weights(&state, view(1.5))[0].1, 3.0, "pushed out of the 3-pick window");
    assert_eq!(state.memory.times(TagId::of("light1"), 4), 1, "still in the 4-pick capacity");

    let punish = TargetView { phase: TargetPhase::Recovery { ticks_left: 20 }, ..view(1.5) };
    let fresh = NpcState::default();
    // light1: 3 × bias 2 (TargetPhase(Recovery)) × punish 3 = 18; heavy: 1 × 0.25.
    assert_eq!(weights(&fresh, punish), [("light1".to_owned(), 18.0), ("heavy".to_owned(), 0.25)]);
}

/// A fixed seed gives the same sequence on every run and every peer; light1 (weight 3) outweighs heavy (1).
#[test]
fn a_fixed_seed_picks_the_same_sequence() {
    let t = tactics();
    let tune = PickTuning { memory_len: 0, ..PickTuning::default() };
    let all = book(&[TokenKind::Melee]);
    let run = |seed: u64| -> Vec<String> {
        let mut state = NpcState::default();
        (0..100)
            .map(|tick| {
                let i = PickInput { seed, ..input(&all, view(1.5), tick) };
                state.cooldowns.clear();
                match pick(&i, &t, &mut state, &tune, &TokenTuning::default()).0 {
                    NpcIntent::Attack { mov } => mov,
                    other => panic!("{other:?}"),
                }
            })
            .collect()
    };
    let first = run(42);
    assert_eq!(first, run(42));
    assert_ne!(first, run(43));
    let light = first.iter().filter(|m| *m == "light1").count();
    eprintln!("seed 42: {light} light1 of 100; first ten {:?}", &first[..10]);
    assert!((60..=90).contains(&light), "about 75 of 100: {light}");
    // The golden (a change of the roll, salt or weighting shows here).
    assert_eq!(light, 69);
    let golden = ["light1", "light1", "light1", "heavy", "light1", "light1", "light1", "heavy", "light1", "light1"];
    assert_eq!(first[..10], golden);
}

/// A pick enters the memory and starts its row's cooldown (heavy: 4 s = 240 ticks).
#[test]
fn a_pick_remembers_and_cools() {
    let t = tactics();
    let all = book(&[TokenKind::Melee]);
    let guarded = |m: &str| m == "heavy";
    let mut state = NpcState::default();
    let i = PickInput { can_start: &guarded, ..input(&all, view(1.5), 10) };
    let (intent, req) = pick(&i, &t, &mut state, &PickTuning::default(), &TokenTuning::default());
    assert_eq!((intent, req), (NpcIntent::Attack { mov: "heavy".into() }, None));
    assert_eq!(state.memory.times(TagId::of("heavy"), 4), 1);
    assert_eq!(state.cooldowns.get(&TagId::of("heavy")), Some(&Tick(250)));
    let again = pick(&PickInput { tick: Tick(11), ..i }, &t, &mut state, &PickTuning::default(), &TokenTuning::default()).0;
    assert!(matches!(again, NpcIntent::Wait { .. }), "{again:?}");
}

/// Chains: inside the running move's Accept window only its continuations; `on_hit` ones only after it landed;
/// outside the window, Hold.
#[test]
fn on_hit_chains_only_after_a_landed_hit() {
    let t = tactics();
    let (tune, state) = (PickTuning::default(), NpcState::default());
    let all = book(&[TokenKind::Melee]);
    let run = |accept_open, landed| PickInput { running: Some(Running { mov: "light1", accept_open, landed }), ..input(&all, view(1.5), 0) };
    assert_eq!(ready(&candidates(&run(true, false), &t, &state, &tune)), ["light2"]);
    assert_eq!(ready(&candidates(&run(true, true), &t, &state, &tune)), ["light2", "finisher"]);
    let mut s = NpcState::default();
    assert_eq!(pick(&run(false, true), &t, &mut s, &tune, &TokenTuning::default()).0, NpcIntent::Hold, "window shut");
    let far = PickInput { view: view(4.0), ..run(true, true) };
    assert_eq!(pick(&far, &t, &mut s, &tune, &TokenTuning::default()).0, NpcIntent::Hold, "no continuation in reach: finish the move");
}

/// No legal row in reach → `Close` to the middle of the best-weighted row's band (light1 weight 3: 0.95 m);
/// with only the lunge left (others cooling) → its band's middle, 3.75 m.
#[test]
fn no_row_in_reach_closes_to_the_best_band() {
    let t = tactics();
    let all = book(&[TokenKind::Melee, TokenKind::Charged]);
    let mut state = NpcState::default();
    let (intent, req) = pick(&input(&all, view(8.0), 0), &t, &mut state, &PickTuning::default(), &TokenTuning::default());
    assert!(req.is_none() && matches!(intent, NpcIntent::Close { to_m } if (to_m - 0.95).abs() < 1e-5), "{intent:?}");
    state.cooldowns.insert(TagId::of("light1"), Tick(1000));
    state.cooldowns.insert(TagId::of("heavy"), Tick(1000));
    assert_eq!(pick(&input(&all, view(8.0), 0), &t, &mut state, &PickTuning::default(), &TokenTuning::default()).0, NpcIntent::Close { to_m: 3.75 });
}

/// In reach without the token: `Wait` on the ring (own best reach, the lunge's 1.2 + 3.0 + 0.4 = 4.6 m, + margin
/// 1.5) and a request for the best row's kind, its placement growing with the wait; once granted, the attack.
#[test]
fn in_reach_without_a_token_waits_and_asks() {
    let t = tactics();
    let tokens = TokenTuning::default();
    let none = TokenBook::default();
    let mut state = NpcState::default();
    let (intent, req) = pick(&input(&none, view(1.5), 60), &t, &mut state, &PickTuning::default(), &tokens);
    assert!(matches!(intent, NpcIntent::Wait { ring_m } if (ring_m - 6.1).abs() < 1e-5), "{intent:?}");
    let req = req.expect("a request");
    assert_eq!((req.who, req.target, req.kind), (ME, PLAYER, TokenKind::Melee));
    // light1's reach 1.9: w_dist × (1 - 1.5 / 1.9), nothing waited yet.
    assert!((req.placement - (1.0 - 1.5 / 1.9)).abs() < 1e-6, "{}", req.placement);
    let later = pick(&input(&none, view(1.5), 180), &t, &mut state, &PickTuning::default(), &tokens).1.unwrap();
    assert!((later.placement - req.placement - 0.5 * 0.5).abs() < 1e-6, "2 s of 4 s waited: + w_wait × 0.5");

    let mut granted = TokenBook::default();
    let ev = token_step(&mut granted, &tokens, &[later], &[], Tick(180));
    assert_eq!(ev[0].what, TokenEventKind::Granted);
    let (intent, req) = pick(&input(&granted, view(1.5), 181), &t, &mut state, &PickTuning::default(), &tokens);
    assert!(matches!(intent, NpcIntent::Attack { .. }) && req.is_none(), "{intent:?}");
    assert_eq!(state.waiting_since, None);
}

/// Habit: a noted dodge makes `TargetHabit(Dodge)` pass (the lunge doubles) and fades over `habit_decay_s`.
#[test]
fn a_noted_habit_biases_then_fades() {
    let t = tactics();
    let tune = PickTuning::default();
    let all = book(&[TokenKind::Charged]);
    let mut state = NpcState::default();
    state.memory.note(Answer::Dodge, Tick(0), tune.habit_decay_s);
    let lunge = |state: &NpcState, tick| candidates(&input(&all, view(3.0), tick), &t, state, &tune).ready;
    assert_eq!(lunge(&state, 0), [("lunge".to_owned(), 2.0)]);
    state.memory.decay(Tick(300), tune.habit_decay_s);
    assert!((state.memory.habit(Answer::Dodge) - 0.5).abs() < 1e-6, "5 s of 10 s: half left");
    assert_eq!(lunge(&state, 300), [("lunge".to_owned(), 1.0)], "under habit_min 1: no bias");
}

/// The table round-trips through RON and its picker state through postcard.
#[test]
fn table_and_state_round_trip() {
    let t = tactics();
    assert_eq!(t.rows.len(), 5);
    assert_eq!(t.rows[3].gates, [Gate::Not(Box::new(Gate::TargetGuarding))]);
    assert_eq!(Tactics::from_ron(&ron::to_string(&t).unwrap()).unwrap(), t);
    let mut state = NpcState::default();
    state.memory.push(TagId::of("light1"));
    state.cooldowns.insert(TagId::of("heavy"), Tick(9));
    let back: NpcState = postcard::from_bytes(&postcard::to_allocvec(&state).unwrap()).unwrap();
    assert_eq!(back, state);
}

/// C6f: a strike volume's geometry from its sampled points. A bite 1 m ahead swinging from 30° left to 30° right,
/// radius 0.25, 90° of startup turn: it reaches a body straight ahead as far as the middle point plus the radius, and
/// covers 30° and the volume's own width to each side, plus the turn.
#[test]
fn a_strike_volume_measures_its_sweep_and_arc() {
    let at = |deg: f32, d: f32| Vec3::new(deg.to_radians().sin() * d, 1.0, deg.to_radians().cos() * d);
    let g = MoveGeometry::measure(0.3, [at(-30.0, 1.0), at(0.0, 0.9), at(30.0, 1.0)], 0.25, 0.0, 90.0).unwrap();
    let wide = 30.0 + 0.25_f32.asin().to_degrees();
    assert!((g.sweep_m - 1.15).abs() < 1e-5 && (g.arc_deg - (2.0 * wide + 90.0)).abs() < 1e-3 && g.travel_m == 0.3, "{g:?}");
    // A zero-length strike at the root: only the radius, on every side.
    let g = MoveGeometry::measure(-1.0, [Vec3::ZERO], 0.35, 0.3, 720.0).unwrap();
    assert!(g.travel_m == 0.0 && (g.sweep_m - 0.35).abs() < 1e-5 && g.arc_deg == 360.0, "{g:?}");
}

/// BG-422: a tail that whips far behind and beside its owner gives no reach ahead; one point near the front does, at that
/// point's distance, never the tail's. Before, any of them counted as reach all around.
#[test]
fn a_strike_reaches_ahead_only_where_it_lands_ahead() {
    let at = |deg: f32, d: f32| Vec3::new(deg.to_radians().sin() * d, 0.2, deg.to_radians().cos() * d);
    assert_eq!(MoveGeometry::measure(0.0, [at(170.0, 2.0), at(-100.0, 1.8), at(120.0, 2.0)], 0.35, 0.3, 90.0), None);
    let g = MoveGeometry::measure(0.0, [at(170.0, 2.0), at(0.0, 0.6)], 0.35, 0.3, 0.0).unwrap();
    assert!((g.sweep_m - 0.95).abs() < 1e-5, "{g:?}");
}
