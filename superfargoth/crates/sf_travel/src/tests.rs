//! TV1 tests (travel.md "Tests"): synthetic networks, made-up names, no game data.

#![expect(clippy::float_cmp, reason = "the compared values are exact in binary")]
#![expect(clippy::cast_precision_loss, reason = "small test counts")]

use glam::{IVec3, Vec3};
use sf_coords::WorldPos;
use sf_ids::{ActorKey, GameInstant, PlayerId};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_tunables::{SetBy, Tunables};
use sf_world::{Location, WorldspaceId};

use crate::*;

fn loc(x: f32, z: f32) -> Location {
    Location::new(WorldspaceId::new("moonfold"), WorldPos::new(IVec3::ZERO, Vec3::new(x, 0.0, z)))
}

fn pose(x: f32, z: f32) -> Pose {
    Pose { at: loc(x, z), yaw: 0.5 }
}

fn stop(key: &str, x: f32, operator: bool) -> Stop {
    Stop {
        key: StopKey::new(key),
        arrive: pose(x, 1.0),
        board: Some(loc(x, 0.0)),
        place: None,
        discover: Discover::Always,
        operator: operator.then(|| OperatorSlot {
            template: RecordId::new("ferryman"),
            actor: Some(ActorKey(7)),
            status: OperatorStatus::Live,
        }),
    }
}

fn route(from: &str, to: &str, directed: bool, length_m: f32) -> TravelRoute {
    TravelRoute {
        from: StopKey::new(from),
        to: StopKey::new(to),
        directed,
        mode: RouteMode::Vehicle(RecordId::new("barge")),
        path: PathRef::Estimate { length_m },
        arrive: None,
        speed_mps: Some(4.0),
        price_rule: RecordId::new("per_head"),
        time_rule: None,
        schedule: Schedule::Always,
        tags: vec![],
    }
}

/// a - b (undirected, 100 m), b -> c (directed, 40 m).
fn network() -> TravelNetwork {
    TravelNetwork {
        kind: RecordId::new("barge-line"),
        stops: vec![stop("a", 0.0, true), stop("b", 100.0, true), stop("c", 140.0, false)],
        routes: vec![route("a", "b", false, 100.0), route("b", "c", true, 40.0)],
    }
}

fn book() -> TravelBook {
    let (book, issues) = TravelBook::build([(RecordId::new("barges"), network())]);
    assert_eq!(issues, []);
    book
}

fn per_head(c: &PriceCtx<'_>) -> i64 {
    100 * (1 + i64::from(c.followers))
}

fn rules() -> TravelRules {
    let mut r = TravelRules::default();
    r.register_price("per_head", per_head);
    r
}

struct Env {
    params: TravelParams,
    rules: TravelRules,
}

impl Env {
    fn new() -> Self {
        Self { params: TravelParams::default(), rules: rules() }
    }

    fn ctx(&self, now: u64, scale: f32, followers: u32) -> QuoteCtx<'_> {
        QuoteCtx {
            now: GameInstant(now),
            time_scale: scale,
            followers,
            params: &self.params,
            rules: &self.rules,
            gate: &OpenGates,
            buyer: &NoBuyer,
        }
    }
}

/// Plain gate facts: everything fine unless a field says otherwise.
#[derive(Default)]
#[expect(clippy::struct_excessive_bools, reason = "one flag per gate fact")]
struct Facts {
    blocked: bool,
    hostiles: bool,
    no_travel: bool,
    undiscovered: Vec<RecordId>,
    needs_missing: bool,
    gold: i64,
    not_aboard: bool,
    adapter_bad: Vec<RecordId>,
}

impl Facts {
    fn rich() -> Self {
        Self { gold: 1_000_000, ..Self::default() }
    }
}

impl GateFacts for Facts {
    fn teleport_blocked(&self) -> bool {
        self.blocked
    }
    fn hostiles_alerted(&self) -> bool {
        self.hostiles
    }
    fn no_travel(&self, _: &GateCtx<'_>) -> bool {
        self.no_travel
    }
    fn discovered(&self, place: &RecordId) -> bool {
        !self.undiscovered.contains(place)
    }
    fn needs_met(&self, _: &GateCtx<'_>) -> bool {
        !self.needs_missing
    }
    fn gold(&self) -> i64 {
        self.gold
    }
    fn all_aboard(&self) -> bool {
        !self.not_aboard
    }
    fn adapter_ok(&self, id: &RecordId, _: &GateCtx<'_>) -> bool {
        !self.adapter_bad.contains(id)
    }
}

mod gates;
mod operators;
mod places;

fn request(followers: &[ActorKey]) -> PlanRequest<'_> {
    PlanRequest { player: PlayerId::HOST, tick: 9, ride_id: RideId(1), followers }
}

fn quote_to(book: &TravelBook, env: &Env, from: &str, to: &str, scale: f32, followers: u32) -> Quote {
    book.destinations(&StopKey::new(from), &env.ctx(1_000, scale, followers))
        .into_iter()
        .find(|q| q.to == StopKey::new(to))
        .expect("destination offered")
}

#[test]
fn arrival_instant_is_now_plus_route_time_at_each_scale() {
    let (book, env) = (book(), Env::new());
    for (scale, k) in [(1.0f32, 1u64), (30.0, 30), (120.0, 120)] {
        let q = quote_to(&book, &env, "a", "b", scale, 0);
        // 100 m at 4 m/s = 25 s.
        assert_eq!(q.cost.game_ms, 25_000 * k);
        let plan = plan_instant(&book, &env.ctx(1_000, scale, 0), &q, &request(&[])).unwrap();
        assert_eq!(plan.ride.arrive_at, GameInstant(1_000 + 25_000 * k));
        assert_eq!(plan.ride.phase, RidePhase::Arrived);
        assert_eq!(plan.ride.s_m, 100.0);
    }
}

#[test]
fn route_time_rounds_up_to_a_whole_ms() {
    // 1 m at 3 m/s = 333.33 ms real -> 334; scale 30 -> 10,020.
    assert_eq!(route_game_ms(1.0, 3.0, 1.0), 334);
    assert_eq!(route_game_ms(1.0, 3.0, 30.0), 10_020);
    assert_eq!(route_game_ms(0.0, 3.0, 30.0), 0);
}

#[test]
fn skip_equals_ticking_at_each_fixed_step() {
    let (book, env) = (book(), Env::new());
    let q = quote_to(&book, &env, "a", "b", 30.0, 0);
    let skipped = plan_instant(&book, &env.ctx(1_000, 30.0, 0), &q, &request(&[])).unwrap().ride;
    for dt_real_ns in [1_000_000_000u64 / 64, 1_000_000_000 / 30] {
        let mut ride = RideState::board(RideId(1), RecordId::new("barges"), (q.from.clone(), q.to.clone()), GameInstant(1_000), &q.cost, q.length_m, skipped.passengers.clone());
        assert_eq!(ride.phase, RidePhase::Boarding);
        let mut ticks = 0u64;
        while ride.phase != RidePhase::Arrived {
            ride.tick(dt_real_ns * 30);
            ticks += 1;
            assert!(ticks < 100_000);
        }
        assert_eq!(ride.arrive_at, skipped.arrive_at);
        assert_eq!(ride.s_m, skipped.s_m);
        assert_eq!(ride, RideState { elapsed_ns: ride.elapsed_ns, ..skipped.clone() });
        assert!(ticks > 1);
    }
}

#[test]
fn tick_moves_along_and_remaining_is_what_a_skip_passes() {
    let (book, env) = (book(), Env::new());
    let q = quote_to(&book, &env, "a", "b", 1.0, 0);
    let mut ride = RideState::board(RideId(1), RecordId::new("barges"), (q.from, q.to), GameInstant(0), &q.cost, q.length_m, vec![]);
    ride.tick(5_000_000_000);
    assert_eq!(ride.phase, RidePhase::UnderWay);
    assert_eq!(ride.s_m, 20.0);
    assert_eq!(ride.remaining_ms(), 20_000);
    ride.skip();
    assert_eq!((ride.phase.clone(), ride.s_m, ride.remaining_ms()), (RidePhase::Arrived, 100.0, 0));
}

#[test]
fn plan_orders_pay_fade_teleport_skip_fade_arrived() {
    let (book, env) = (book(), Env::new());
    let followers = [ActorKey(1), ActorKey(2)];
    let q = quote_to(&book, &env, "a", "b", 1.0, 2);
    let plan = plan_instant(&book, &env.ctx(1_000, 1.0, 2), &q, &request(&followers)).unwrap();
    assert_eq!(plan.ride.fare_paid, 300);
    assert_eq!(plan.ride.passengers.len(), 3);
    assert_eq!(plan.departed.kind, TravelEventKind::Departed);
    let [pay, out, tp, skip, fade_in, arrived] = &plan.effects[..] else { panic!("six effects") };
    assert_eq!(*pay, TravelEffect::Pay { amount: 300 });
    assert_eq!(*out, TravelEffect::FadeOut { secs: 1.0 });
    assert_eq!(
        *tp,
        TravelEffect::Teleport { to: pose(100.0, 1.0), with_followers: true, followers: followers.to_vec(), ring_m: 1.5 }
    );
    assert_eq!(*skip, TravelEffect::SkipClock { ms: 25_000 });
    assert_eq!(*fade_in, TravelEffect::FadeIn { secs: 1.0 });
    assert_eq!(
        *arrived,
        TravelEffect::Event(TravelEvent { tick: 9, player: PlayerId::HOST, ride: RideId(1), kind: TravelEventKind::Arrived })
    );
}

#[test]
fn stale_quote_is_refused_never_bought_at_the_old_price() {
    let (book, env) = (book(), Env::new());
    // Offered for a party of one; the request arrives with two followers: the price moved.
    let q = quote_to(&book, &env, "a", "b", 1.0, 0);
    assert_eq!(plan_instant(&book, &env.ctx(1_000, 1.0, 0), &q, &request(&[ActorKey(1), ActorKey(2)])), Err(PlanError::Stale));
    // The time scale moved.
    assert_eq!(plan_instant(&book, &env.ctx(1_000, 30.0, 0), &q, &request(&[])), Err(PlanError::Stale));
    // The operator left.
    let mut book = book;
    book.set_operator(&StopKey::new("a"), |s| s.status = OperatorStatus::Vacant { since: GameInstant(5) });
    let profile = GateProfile::all_on();
    let facts = Facts::rich();
    let gate = ProfileGate { profile: &profile, facts: &facts };
    assert_eq!(
        plan_instant(&book, &QuoteCtx { gate: &gate, ..env.ctx(1_000, 1.0, 0) }, &q, &request(&[])),
        Err(PlanError::Refused(Refusal::OperatorAbsent))
    );
}

#[test]
fn price_rule_gets_the_follower_count() {
    let (book, env) = (book(), Env::new());
    for n in 0..4 {
        assert_eq!(quote_to(&book, &env, "a", "b", 1.0, n).cost.gold, 100 * i64::from(n + 1));
    }
}

#[test]
fn unknown_rule_and_gate_refuse_the_row_not_the_list() {
    let mut env = Env::new();
    env.rules = TravelRules::default();
    let q = quote_to(&book(), &env, "a", "b", 1.0, 0);
    assert_eq!(q.refusal, Some(Refusal::UnknownRule(RecordId::new("per_head"))));
    let env = Env::new();
    let ctx = QuoteCtx { gate: &Shut, ..env.ctx(0, 1.0, 0) };
    let rows = book().destinations(&StopKey::new("a"), &ctx);
    assert_eq!(rows[0].refusal, Some(Refusal::Adapter(RecordId::new("curfew"))));
}

#[test]
fn directed_routes_list_no_return() {
    let (book, env) = (book(), Env::new());
    let from = |k: &str| -> Vec<StopKey> {
        book.destinations(&StopKey::new(k), &env.ctx(0, 1.0, 0)).into_iter().map(|q| q.to).collect()
    };
    assert_eq!(from("a"), [StopKey::new("b")]);
    assert_eq!(from("b"), [StopKey::new("a"), StopKey::new("c")]);
    assert_eq!(from("c"), []);
}

#[test]
fn landing_pose_is_the_routes_own_forward_else_the_stops() {
    let mut net = network();
    net.routes[0].arrive = Some(pose(99.0, 9.0));
    let (book, _) = TravelBook::build([(RecordId::new("barges"), net)]);
    let fwd = book.find_route(&StopKey::new("a"), &StopKey::new("b")).unwrap();
    let back = book.find_route(&StopKey::new("b"), &StopKey::new("a")).unwrap();
    assert_eq!(book.landing(fwd), Some(&pose(99.0, 9.0)));
    assert_eq!(book.landing(back), Some(&pose(0.0, 1.0)));
}

#[test]
fn custom_time_rule_replaces_route_time() {
    fn half_day(c: &TimeCtx<'_>) -> u64 {
        assert_eq!(c.route_game_ms, 25_000);
        43_200_000
    }
    let mut env = Env::new();
    env.rules.register_time("classic_hours", half_day);
    let mut net = network();
    net.routes[0].time_rule = Some(RecordId::new("classic_hours"));
    let (book, _) = TravelBook::build([(RecordId::new("barges"), net)]);
    assert_eq!(quote_to(&book, &env, "a", "b", 1.0, 0).cost.game_ms, 43_200_000);
}

#[test]
fn bad_data_is_reported_and_the_rest_loads() {
    let mut net = network();
    net.routes.push(route("a", "nowhere", false, 1.0));
    net.stops.push(stop("a", 5.0, false));
    let (book, issues) = TravelBook::build([(RecordId::new("barges"), net)]);
    assert_eq!(
        issues,
        [
            BuildIssue::DuplicateStop(StopKey::new("a")),
            BuildIssue::RouteUnknownStop { network: RecordId::new("barges"), from: StopKey::new("a"), to: StopKey::new("nowhere") },
        ]
    );
    assert_eq!(book.outgoing(&StopKey::new("a")).len(), 1);
}

struct Shut;

impl RouteGate for Shut {
    fn check(&self, _: &GateCtx<'_>) -> Option<Refusal> {
        Some(Refusal::Adapter(RecordId::new("curfew")))
    }
}

fn define(net: &TravelNetwork, id: &str) -> String {
    format!(r#"[define(kind: "sf.travel.network", id: "{id}", value: {})]"#, ron::to_string(net).unwrap())
}

#[test]
fn record_round_trip_and_a_later_mod_replaces_a_network() {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    register_kinds(&mut db).unwrap();
    let mut shorter = network();
    shorter.routes.truncate(1);
    for (i, text) in [define(&network(), "glimmerway"), define(&shorter, "glimmerway")].iter().enumerate() {
        let src = db.add_source(format!("src{i}"), &[]);
        let out = apply_record_file(&mut db, src, text, RecordFormat::Ron).unwrap();
        assert_eq!(out.errors, []);
        if i == 0 {
            let (book, issues) = TravelBook::from_records(&db);
            assert_eq!(issues, []);
            assert_eq!(book.outgoing(&StopKey::new("b")).len(), 2);
        }
    }
    let (book, _) = TravelBook::from_records(&db);
    assert_eq!(book.networks().count(), 1);
    assert_eq!(book.outgoing(&StopKey::new("b")).len(), 1, "the mod's network won");
    assert!(book.find_route(&StopKey::new("b"), &StopKey::new("c")).is_none());
}

#[test]
fn tunable_override_changes_the_plan() {
    let mut store = Tunables::default();
    TravelParams::register(&mut store).unwrap();
    assert_eq!(TravelParams::from_store(&store).unwrap(), TravelParams::default());
    let id = store.id_of(&FOLLOW_RING_M).unwrap();
    store.write(id, 3.0, SetBy::Mod).unwrap();
    let id = store.id_of(&FADE_OUT_S).unwrap();
    store.write(id, 0.25, SetBy::Mod).unwrap();
    let env = Env { params: TravelParams::from_store(&store).unwrap(), rules: rules() };
    let book = book();
    let q = quote_to(&book, &env, "a", "b", 1.0, 0);
    let plan = plan_instant(&book, &env.ctx(0, 1.0, 0), &q, &request(&[])).unwrap();
    assert_eq!(plan.effects[1], TravelEffect::FadeOut { secs: 0.25 });
    assert!(matches!(&plan.effects[2], TravelEffect::Teleport { ring_m, .. } if *ring_m == 3.0));
}

#[test]
fn estimate_scaffold_uses_the_detour_ratio_and_speed_default() {
    let mut net = network();
    net.routes[0].path = PathRef::Baked(PathId(RecordId::new("tbd")));
    net.routes[0].speed_mps = None;
    let (book, _) = TravelBook::build([(RecordId::new("barges"), net)]);
    let env = Env::new();
    // 2D distance a.board (0,0) to b.arrive (100,1) x 1.3 at 4 m/s.
    let q = quote_to(&book, &env, "a", "b", 1.0, 0);
    let flat = (100.0f32 * 100.0 + 1.0).sqrt();
    assert!((q.length_m - flat * 1.3).abs() < 1e-3);
    assert_eq!(q.cost.game_ms, route_game_ms(q.length_m, 4.0, 1.0));
}

#[test]
fn save_round_trip_and_removed_stop_or_route() {
    let mut live = book();
    live.set_operator(&StopKey::new("a"), |s| s.status = OperatorStatus::Vacant { since: GameInstant(42) });
    live.set_operator(&StopKey::new("b"), |s| s.actor = None);
    let env = Env::new();
    let q = quote_to(&book(), &env, "a", "b", 1.0, 0);
    let ride = RideState::board(RideId(3), RecordId::new("barges"), (q.from, q.to), GameInstant(10), &q.cost, q.length_m, vec![Passenger::Player(PlayerId::HOST)]);
    let anchors = [RecallAnchor { player: PlayerId::HOST, at: pose(3.0, 4.0) }];
    let save = TravelSave::capture(&live, std::slice::from_ref(&ride), 4, &anchors);
    assert_eq!(save.operators.len(), 2, "only slots that differ from the record");

    let json = serde_json::to_string(&save).unwrap();
    let back: TravelSave = serde_json::from_str(&json).unwrap();
    assert_eq!(back, save);

    let mut fresh = book();
    let report = back.apply(&mut fresh).unwrap();
    assert_eq!(fresh.stop(&StopKey::new("a")).unwrap().operator.as_ref().unwrap().status, OperatorStatus::Vacant { since: GameInstant(42) });
    assert_eq!(fresh.stop(&StopKey::new("b")).unwrap().operator.as_ref().unwrap().actor, None);
    assert_eq!(report.rides, [LoadedRide { ride: ride.clone(), outcome: RideOutcome::Continue }]);
    assert_eq!((report.next_ride_id, report.anchors, report.dropped_slots), (4, anchors.to_vec(), vec![]));

    // The mod that held stop `b` and the a-b route is removed: the slot drops, the ride lands at its
    // target if it exists, else its origin, else is lost.
    let save = TravelSave::capture(&live, std::slice::from_ref(&ride), 4, &[]);
    let mut only_a = network();
    only_a.stops.retain(|s| s.key.0.as_str() != "b");
    only_a.routes.clear();
    let (mut book_a, _) = TravelBook::build([(RecordId::new("barges"), only_a)]);
    let report = save.clone().apply(&mut book_a).unwrap();
    assert_eq!(report.dropped_slots, [StopKey::new("b")]);
    assert_eq!(report.rides[0].outcome, RideOutcome::Land { stop: StopKey::new("a"), pose: pose(0.0, 1.0) });

    let mut no_route = network();
    no_route.routes.clear();
    let (mut book_r, _) = TravelBook::build([(RecordId::new("barges"), no_route)]);
    let report = save.clone().apply(&mut book_r).unwrap();
    assert_eq!(report.rides[0].outcome, RideOutcome::Land { stop: StopKey::new("b"), pose: pose(100.0, 1.0) });

    let (mut empty, _) = TravelBook::build([]);
    assert_eq!(save.apply(&mut empty).unwrap().rides[0].outcome, RideOutcome::Lost);
}

#[test]
fn save_ignores_unknown_fields_and_refuses_a_newer_version() {
    let json = r#"{"version":1,"future_field":[1,2],"anchors":[]}"#;
    let save: TravelSave = serde_json::from_str(json).unwrap();
    assert_eq!((save.operators.len(), save.next_ride_id), (0, 0));
    let (mut b, _) = TravelBook::build([]);
    let newer = TravelSave { version: SAVE_VERSION + 1, ..save };
    assert_eq!(newer.apply(&mut b).unwrap_err(), SaveError::Newer(SAVE_VERSION + 1));
}

#[test]
#[ignore = "measurement: TravelBook build and destinations time at 2,000 routes; run with --release --nocapture"]
fn measure_build_and_destinations_at_2000_routes() {
    use std::time::Instant;
    let stops: Vec<Stop> = (0..1000).map(|i| stop(&format!("s{i}"), i as f32, i % 2 == 0)).collect();
    let routes: Vec<TravelRoute> = (0..2000).map(|i| route(&format!("s{}", i % 1000), &format!("s{}", (i * 7 + 1) % 1000), false, 50.0 + i as f32)).collect();
    let net = TravelNetwork { kind: RecordId::new("barge-line"), stops, routes };
    let t = Instant::now();
    let (book, issues) = TravelBook::build([(RecordId::new("big"), net.clone())]);
    let build = t.elapsed();
    assert_eq!(issues, []);
    let env = Env::new();
    let ctx = env.ctx(0, 30.0, 2);
    let t = Instant::now();
    let mut rows = 0;
    for i in 0..1000 {
        rows += book.destinations(&StopKey::new(&format!("s{i}")), &ctx).len();
    }
    let per_call = t.elapsed() / 1000;
    println!("sf_travel: build {build:?} (2000 routes); destinations {per_call:?} per call ({rows} rows over 1000 stops)");
}
