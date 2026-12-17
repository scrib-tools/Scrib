//! TV26 framework part: vacancy, delay, out-of-view spawn, arrivals at a vacant stop, orphans.

use super::*;

const DAY_MS: u64 = 86_400_000;

fn view(x: f32, z: f32, fx: f32, fz: f32) -> ViewSample {
    ViewSample { pos: loc(x, z), forward: [fx, 0.0, fz], fov: 1.5 }
}

#[test]
fn vacancy_to_pending_to_spawn_request_to_live() {
    let mut book = book();
    let params = TravelParams::default();
    let mut state = ReplacementState::default();
    let a = StopKey::new("a");
    assert!(book.mark_vacant(&a, GameInstant(1_000)));
    // The first tick turns Vacant into Pending { since + one game day }; nothing spawns yet.
    assert!(book.replacement_tick(&mut state, GameInstant(1_000), &[], &params).is_empty());
    assert_eq!(
        book.stop(&a).unwrap().operator.as_ref().unwrap().status,
        OperatorStatus::Pending { spawn_after: GameInstant(1_000 + DAY_MS) }
    );
    assert!(book.replacement_tick(&mut state, GameInstant(DAY_MS), &[], &params).is_empty(), "one ms early");
    // Past the delay, nobody around: one request, only once.
    let reqs = book.replacement_tick(&mut state, GameInstant(1_000 + DAY_MS), &[], &params);
    assert_eq!(reqs, [SpawnRequest { template: RecordId::new("ferryman"), at: loc(0.0, 0.0), slot: a.clone() }]);
    assert!(state.is_requested(&a));
    assert!(book.replacement_tick(&mut state, GameInstant(2 * DAY_MS), &[], &params).is_empty());
    // The host cancels (could not spawn): it asks again.
    state.cancel(&a);
    assert_eq!(book.replacement_tick(&mut state, GameInstant(2 * DAY_MS), &[], &params).len(), 1);
    // The host reports the new actor.
    assert!(book.operator_spawned(&mut state, &a, ActorKey(99)));
    let slot = book.stop(&a).unwrap().operator.as_ref().unwrap();
    assert_eq!((slot.status.clone(), slot.actor), (OperatorStatus::Live, Some(ActorKey(99))));
    assert!(book.replacement_tick(&mut state, GameInstant(3 * DAY_MS), &[], &params).is_empty());
}

#[test]
fn no_spawn_while_seen_or_close_then_spawn_once_out_of_view() {
    let mut book = book();
    let params = TravelParams::default();
    let mut state = ReplacementState::default();
    book.mark_vacant(&StopKey::new("a"), GameInstant(0));
    let t = GameInstant(DAY_MS);
    // 100 m away looking at the board point (at 0,0): seen.
    let seeing = view(100.0, 0.0, -1.0, 0.0);
    assert!(book.replacement_tick(&mut state, t, std::slice::from_ref(&seeing), &params).is_empty());
    // 100 m away, looking away: out of view and far enough, but a second player is 30 m from it.
    let away = view(100.0, 0.0, 1.0, 0.0);
    let close = view(30.0, 0.0, 1.0, 0.0);
    assert!(book.replacement_tick(&mut state, t, &[away.clone(), close], &params).is_empty());
    // Any one seeing player blocks.
    assert!(book.replacement_tick(&mut state, t, &[away.clone(), seeing], &params).is_empty());
    // Looking away and far, in another worldspace, no views: spawns.
    assert_eq!(book.replacement_tick(&mut state, t, &[away], &params).len(), 1);
}

#[test]
fn a_vacant_stop_still_receives_arrivals_and_only_departures_stop() {
    let mut book = book();
    let env = Env::new();
    book.mark_vacant(&StopKey::new("b"), GameInstant(0));
    let (profile, facts) = (GateProfile::all_on(), Facts::rich());
    let gate = ProfileGate { profile: &profile, facts: &facts };
    let ctx = QuoteCtx { gate: &gate, ..env.ctx(0, 1.0, 0) };
    let to_b = book.destinations(&StopKey::new("a"), &ctx);
    assert_eq!((to_b[0].to.clone(), to_b[0].refusal.clone()), (StopKey::new("b"), None));
    let from_b = book.destinations(&StopKey::new("b"), &ctx);
    assert!(from_b.iter().all(|q| q.refusal == Some(Refusal::OperatorAbsent)));
}

#[test]
fn orphan_check_counts_stops_with_departures_and_no_live_or_pending_operator() {
    let mut book = book();
    // a, b have operators; c has none but only receives (b -> c directed): no departures.
    assert_eq!(book.orphans(), []);
    book.mark_vacant(&StopKey::new("a"), GameInstant(0));
    let orphans = book.orphans();
    assert_eq!(orphans, [Orphan { stop: StopKey::new("a"), network: RecordId::new("barges") }]);
    assert_eq!(orphans[0].log_line(), "travel: orphan stop a (barges)");
    // Pending counts as served.
    book.replacement_tick(&mut ReplacementState::default(), GameInstant(0), &[], &TravelParams::default());
    assert_eq!(book.orphans(), []);
    // A stop with departures and no slot at all is an orphan too.
    let mut net = network();
    net.stops[1].operator = None;
    let (book, _) = TravelBook::build([(RecordId::new("barges"), net)]);
    assert_eq!(book.orphans().len(), 1);
}

#[test]
fn replace_delay_and_distance_tunables_follow_the_store() {
    let mut store = Tunables::default();
    TravelParams::register(&mut store).unwrap();
    let id = store.id_of(&REPLACE_DELAY_S).unwrap();
    store.write(id, 60.0, SetBy::Mod).unwrap();
    let id = store.id_of(&SPAWN_MIN_DIST_M).unwrap();
    store.write(id, 200.0, SetBy::Mod).unwrap();
    let params = TravelParams::from_store(&store).unwrap();
    let mut book = book();
    let mut state = ReplacementState::default();
    book.mark_vacant(&StopKey::new("a"), GameInstant(0));
    let away_150 = view(150.0, 0.0, 1.0, 0.0);
    assert!(book.replacement_tick(&mut state, GameInstant(60_000), &[away_150], &params).is_empty(), "150 m < 200 m");
    assert_eq!(book.replacement_tick(&mut state, GameInstant(60_000), &[], &params).len(), 1, "after 60 s");
}
