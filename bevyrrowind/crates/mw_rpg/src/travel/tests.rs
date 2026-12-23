//! TV5 over synthetic records (travel-adapter.md "Tests"): the shipped kind file (`records/travel.ron`) over made-up
//! providers, cells and vehicles, with exact assertions.

use sf_records::{RecordDb, RecordFormat, RecordId, SourceId, apply_record_file};
use sf_tunables::{Tunables, Value};
use sf_travel::{
    OpenGates, OperatorStatus, PathRef, QuoteCtx, RouteMode, StopKey, TravelBook, TravelNetwork, TravelParams,
    TravelRules, route_game_ms,
};
use tes3::esp::{Cell, CellData, CellFlags, Class, Npc, NpcFlags, Reference, TravelDestination};

use super::rules::{self, stat};
use super::{MwTravelParams, TAG_PROVIDER_INTERIOR, TravelBuild, TravelOptions, build};

const FILE: &str = "Fixture.esm";
/// Units per metre.
const M: f32 = 64.0 / 0.9144;

fn npc(id: &str, class: &str, dests: &[(&str, [f32; 3])]) -> Npc {
    Npc {
        id: id.into(),
        class: class.into(),
        race: "Dark Elf".into(),
        script: "SomeScript".into(),
        faction: "SomeFaction".into(),
        data: tes3::esp::NpcData { level: 7, ..Default::default() },
        travel_destinations: dests
            .iter()
            .map(|(cell, at)| TravelDestination { translation: *at, rotation: [0.0; 3], cell: (*cell).into() })
            .collect(),
        ..Npc::default()
    }
}

fn at(id: &str, index: u32, p: [f32; 3]) -> Reference {
    Reference { refr_index: index, id: id.into(), translation: p, ..Reference::default() }
}

/// A cell: `(name, interior, references)`.
type Place = (&'static str, bool, Vec<Reference>);

fn world(kinds_text: &str, places: Vec<Place>, npcs: Vec<Npc>) -> RecordDb {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    sf_travel::register_kinds(&mut db).unwrap();
    sf_travel::register_gate_kinds(&mut db).unwrap();
    super::register_kinds(&mut db).unwrap();
    let src = db.add_source(FILE, &[]);
    let builtin = db.add_source("mw", &[]);
    for text in [mw_base::GAME.text("records/travel.ron"), kinds_text.to_owned()] {
        let outcome = apply_record_file(&mut db, builtin, &text, RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    }
    for (i, (name, interior, refs)) in places.into_iter().enumerate() {
        let flags = if interior { CellFlags::IS_INTERIOR } else { CellFlags::empty() };
        let references = refs.into_iter().map(|r| ((src.0, r.refr_index), r)).collect();
        let grid = (i32::try_from(i).unwrap(), 0);
        let cell = Cell { name: name.into(), data: CellData { flags, grid }, references, ..Cell::default() };
        db.define(src, RecordId::new(&format!("cell:{name}:{i}")), cell).unwrap();
    }
    for n in npcs {
        db.define(src, RecordId::new(&n.id.clone()), n).unwrap();
    }
    db
}

fn net<'a>(b: &'a TravelBuild, id: &str) -> &'a TravelNetwork {
    &b.networks.iter().find(|(n, _)| n.as_str() == id).unwrap_or_else(|| panic!("no network {id}")).1
}

fn keys(n: &TravelNetwork) -> Vec<&str> {
    n.stops.iter().map(|s| s.key.0.as_str()).collect()
}

fn strider(b: &str) -> String {
    format!("mw.travel.stop:strider:{b}")
}

#[test]
fn kind_by_class_vehicle_interior_and_bare_exterior() {
    let places = vec![
        ("", false, vec![
            at("carav", 1, [0.0; 3]),
            at("a_siltstrider", 2, [800.0, 0.0, 0.0]),
            // Not a caravaner, but a gondola stands 11 m away: the vehicle decides.
            at("ferryman", 3, [500_000.0, 0.0, 0.0]),
            at("ex_gondola_01", 4, [500_800.0, 0.0, 0.0]),
            // The same gondola stands 120 m away from this one: no vehicle, bare exterior.
            at("hermit", 5, [900_000.0, 0.0, 0.0]),
            at("ex_gondola_01", 6, [908_400.0, 0.0, 0.0]),
        ]),
        ("Hall", true, vec![at("monk", 7, [0.0; 3])]),
        ("Hall Two", true, vec![]),
    ];
    let npcs = vec![
        npc("carav", "CARAVANER", &[("", [100_000.0, 0.0, 0.0])]),
        npc("ferryman", "Rogue", &[("", [100_000.0, 0.0, 0.0])]),
        npc("hermit", "Pauper", &[("", [100_000.0, 0.0, 0.0])]),
        npc("monk", "Monk", &[("Hall Two", [10.0, 0.0, 0.0])]),
    ];
    let b = build(&world("[]", places, npcs), &TravelOptions::default());
    let strider_net = net(&b, "mw.travel.strider");
    assert_eq!(keys(strider_net)[0], strider("carav"));
    assert_eq!(strider_net.routes[0].mode, RouteMode::Vehicle(RecordId::new("mw.vehicle.strider")));
    assert!(keys(net(&b, "mw.travel.gondola")).contains(&"mw.travel.stop:gondola:ferryman"));
    // The hermit and the monk are both "misc": a vehicle-less hop in the exterior, a flat-fare guide in the interior.
    let misc = net(&b, "mw.travel.misc");
    let route = |from: &str| misc.routes.iter().find(|r| r.from.0.as_str() == from).unwrap();
    let hermit = route("mw.travel.stop:misc:hermit");
    assert_eq!((&hermit.mode, hermit.tags.iter().any(|t| t.as_str() == TAG_PROVIDER_INTERIOR)), (&RouteMode::Teleport, false));
    let monk = route("mw.travel.stop:misc:monk");
    assert!(monk.tags.iter().any(|t| t.as_str() == TAG_PROVIDER_INTERIOR));
    assert_eq!(monk.time_rule.as_ref().unwrap().as_str(), "mw.travel.time.none");
    assert_eq!(b.report.by_kind["misc"].providers, 2);
    // Every route is directed, lands on its own pose, and the strider is bound to its vehicle 11.4 m away.
    assert!(b.networks.iter().flat_map(|(_, n)| &n.routes).all(|r| r.directed && r.arrive.is_some()));
    let bound = b.bindings.iter().find(|v| v.stop.0.as_str() == strider("carav")).unwrap();
    assert_eq!(bound.vehicle, "a_siltstrider");
    assert!((bound.distance_m - 800.0 / M).abs() < 0.01);
    // The hermit's far gondola is not bound.
    assert!(b.bindings.iter().all(|v| v.stop.0.as_str() != "mw.travel.stop:misc:hermit"));
}

#[test]
fn targets_join_stops_or_share_arrival_only_stops_of_their_own_kind() {
    let far = |x: f32| [x, 0.0, 0.0];
    let places = vec![("", false, vec![
        at("carav_a", 1, far(0.0)),
        at("carav_b", 2, far(100_000.0)),
        at("carav_c", 3, far(500_000.0)),
        at("carav_d", 4, far(600_000.0)),
        at("skipper", 5, far(300_000.0)),
    ])];
    let npcs = vec![
        // a: B's stop (14 m off, inside 40 m), then a spot beside the boat provider (other kind), then a lone spot.
        npc("carav_a", "Caravaner", &[("", far(100_000.0 + 1000.0)), ("", far(300_000.0 + 200.0)), ("", far(700_000.0))]),
        // b lists only an arrival-only spot: its route to A does not exist (one way).
        npc("carav_b", "Caravaner", &[("", far(700_000.0 + 1500.0))]),
        // c and d send to spots 21 m apart: one shared arrival-only stop.
        npc("carav_c", "Caravaner", &[("", far(800_000.0))]),
        npc("carav_d", "Caravaner", &[("", far(800_000.0 + 1500.0))]),
        npc("skipper", "Shipmaster", &[("", far(0.0))]),
    ];
    let b = build(&world("[]", places, npcs), &TravelOptions::default());
    let s = net(&b, "mw.travel.strider");
    let k = |from: &str, to: &str| s.routes.iter().filter(|r| r.from.0.as_str() == from && r.to.0.as_str() == to).count();
    // Joined: a -> b exists, b -> a does not.
    assert_eq!((k(&strider("carav_a"), &strider("carav_b")), k(&strider("carav_b"), &strider("carav_a"))), (1, 0));
    // The spot beside the shipmaster is a strider arrival-only stop of its own; the shipmaster's stop is in its own network.
    assert!(keys(s).contains(&"mw.travel.stop:strider:arr:carav_a#1"));
    // (The skipper's own entry lands beside carav_a: an arrival-only boat stop, never carav_a's.)
    assert_eq!(keys(net(&b, "mw.travel.boat")), ["mw.travel.stop:boat:skipper", "mw.travel.stop:boat:arr:skipper#0"]);
    assert!(s.routes.iter().all(|r| !r.to.0.as_str().starts_with("mw.travel.stop:boat")));
    // a#2 and b#0 (21 m apart) share one stop, c#0 and d#0 share one: the first pair in id order names it.
    assert!(keys(s).contains(&"mw.travel.stop:strider:arr:carav_a#2"));
    assert!(!keys(s).contains(&"mw.travel.stop:strider:arr:carav_b#0"));
    assert!(keys(s).contains(&"mw.travel.stop:strider:arr:carav_c#0"));
    assert!(!keys(s).contains(&"mw.travel.stop:strider:arr:carav_d#0"));
    assert_eq!(b.report.by_kind["strider"].entries, 6);
    // An arrival-only stop has no board point and no operator; a provider's stop has both, and lands where its incoming route does.
    let arr = s.stops.iter().find(|x| x.key.0.as_str() == "mw.travel.stop:strider:arr:carav_c#0").unwrap();
    assert!(arr.board.is_none() && arr.operator.is_none());
    let b_stop = s.stops.iter().find(|x| x.key.0.as_str() == strider("carav_b")).unwrap();
    assert!(b_stop.board.is_some() && b_stop.operator.is_some());
    let landing = &s.routes.iter().find(|r| r.to.0.as_str() == strider("carav_b")).unwrap().arrive;
    assert_eq!(landing.as_ref().unwrap(), &b_stop.arrive);
}

#[test]
fn unknown_cells_are_skipped_with_one_error_line_each() {
    let places = vec![("", false, vec![at("carav", 1, [0.0; 3])]), ("Hall", true, vec![])];
    let npcs = vec![npc("carav", "Caravaner", &[("", [90_000.0, 0.0, 0.0]), ("Nowhere", [0.0; 3]), ("hall", [5.0, 0.0, 0.0])])];
    let b = build(&world("[]", places, npcs), &TravelOptions::default());
    assert_eq!(b.report.unknown_cells, ["travel: unknown cell \"Nowhere\" in carav DODT #1"]);
    assert_eq!(net(&b, "mw.travel.strider").routes.len(), 2);
    assert_eq!(b.report.by_kind["strider"].entries, 3);
}

#[test]
fn keys_do_not_change_with_record_order_or_a_moved_provider() {
    let spec = |flip: bool, shift: f32| {
        let mut places = vec![("", false, vec![at("carav_a", 1, [shift, 0.0, 0.0]), at("carav_b", 2, [100_000.0, 0.0, 0.0])])];
        let mut npcs = vec![
            npc("carav_a", "Caravaner", &[("", [100_000.0, 0.0, 0.0]), ("", [300_000.0, 0.0, 0.0])]),
            npc("carav_b", "Caravaner", &[("", [0.0; 3]), ("", [300_100.0, 0.0, 0.0])]),
        ];
        if flip {
            npcs.reverse();
            places[0].2.reverse();
        }
        build(&world("[]", places, npcs), &TravelOptions::default())
    };
    let (one, two) = (spec(false, 0.0), spec(true, 0.0));
    assert_eq!(one.networks, two.networks);
    assert_eq!(one.templates, two.templates);
    let moved = spec(false, 700.0);
    let ks = |b: &TravelBuild| net(b, "mw.travel.strider").stops.iter().map(|s| s.key.clone()).collect::<Vec<_>>();
    assert_eq!(ks(&one), ks(&moved));
    assert_ne!(one.networks, moved.networks);
}

const BALLOON: &str = r#"[
  define(kind: "mw.travel.kind", id: "test.balloon", value: (
    name: "balloon", network: "test.travel.balloon", order: 5,
    classes: ["Aeronaut"], vehicles: ["ex_balloon"],
    mode: Vehicle("test.vehicle.balloon"), schedule: Always,
    price_rule: "mw.travel.price", time_rule: Some("mw.travel.time.classic"), modern_time_rule: None,
    cue: Some("test.cue.puff"), speed_mps: Some(2.0),
  )),
]"#;

struct Stats(f64);

impl sf_travel::BuyerView for Stats {
    fn stat(&self, id: &str) -> f64 {
        match id {
            // All barter terms neutral: the offer is the base price.
            stat::DISPOSITION => 50.0,
            stat::PC_FATIGUE_TERM | stat::NPC_FATIGUE_TERM => 1.0,
            stat::TRAVEL_MULT => 4000.0,
            stat::TRAVEL_TIME_MULT => 16_000.0,
            stat::MAGES_GUILD_TRAVEL => 10.0,
            _ => self.0 * 0.0,
        }
    }
}

fn quote_all(b: &TravelBuild, from: &str, followers: u32) -> Vec<sf_travel::Quote> {
    let (book, issues) = TravelBook::build(b.networks.clone());
    assert!(issues.is_empty(), "{issues:?}");
    let mut r = TravelRules::default();
    rules::register(&mut r);
    let (params, buyer) = (TravelParams::default(), Stats(0.0));
    let ctx = QuoteCtx {
        now: sf_ids::GameInstant::default(),
        time_scale: 30.0,
        followers,
        params: &params,
        rules: &r,
        gate: &OpenGates,
        buyer: &buyer,
    };
    book.destinations(&StopKey::new(from), &ctx)
}

#[test]
fn a_kind_added_by_a_file_only_gets_a_network_routes_a_price_and_a_time() {
    // 82 000 units: 20.5 x 4000 for the fare (20 gold), 5.125 x 16000 for the time (5 hours).
    let places = vec![("", false, vec![
        at("pilot_a", 1, [0.0; 3]),
        at("ex_balloon", 2, [900.0, 0.0, 0.0]),
        at("pilot_b", 3, [82_000.0, 0.0, 0.0]),
    ])];
    let npcs = vec![
        npc("pilot_a", "Aeronaut", &[("", [82_000.0, 0.0, 0.0])]),
        npc("pilot_b", "AERONAUT", &[("", [0.0; 3])]),
    ];
    let db = world(BALLOON, places, npcs);
    let b = build(&db, &TravelOptions::default());
    let n = net(&b, "test.travel.balloon");
    assert_eq!((n.stops.len(), n.routes.len(), n.kind.as_str()), (2, 2, "test.travel.balloon"));
    assert_eq!(n.routes[0].mode, RouteMode::Vehicle(RecordId::new("test.vehicle.balloon")));
    assert_eq!(n.routes[0].tags, [RecordId::new("test.cue.puff")]);
    assert_eq!(n.routes[0].speed_mps, Some(2.0));
    assert_eq!(b.bindings.len(), 1);
    assert_eq!(b.bindings[0].vehicle, "ex_balloon");
    assert_eq!(b.report.by_kind["balloon"].providers, 2);
    for followers in [0, 2] {
        let q = quote_all(&b, "mw.travel.stop:balloon:pilot_a", followers);
        assert_eq!(q.len(), 1);
        assert_eq!(q[0].refusal, None);
        // OpenMW's fare: 20 x (1 + followers); hours 5 as game ms.
        assert_eq!(q[0].cost.gold, 20 * (1 + i64::from(followers)), "fare parity with travel_price");
        assert_eq!(q[0].cost.game_ms, 5 * 3_600_000);
    }
    // The modern preset leaves the time to the route: length over the kind's speed.
    let modern = build(&db, &TravelOptions { modern: true, ..TravelOptions::default() });
    assert!(net(&modern, "test.travel.balloon").routes.iter().all(|r| r.time_rule.is_none()));
    let q = &quote_all(&modern, "mw.travel.stop:balloon:pilot_a", 0)[0];
    let PathRef::Estimate { length_m } = net(&modern, "test.travel.balloon").routes[0].path else { panic!() };
    assert_eq!(q.cost.game_ms, route_game_ms(length_m, 2.0, 30.0));
    assert!(q.cost.game_ms > 0);
}

#[test]
fn an_interior_guide_costs_the_flat_fee_and_no_time() {
    let places = vec![("Hall A", true, vec![at("monk", 1, [0.0; 3])]), ("Hall B", true, vec![at("monk_b", 2, [0.0; 3])])];
    let npcs = vec![
        npc("monk", "Monk", &[("Hall B", [100.0, 0.0, 0.0])]),
        npc("monk_b", "Monk", &[("Hall A", [100.0, 0.0, 0.0])]),
    ];
    let b = build(&world("[]", places, npcs), &TravelOptions::default());
    let q = quote_all(&b, "mw.travel.stop:misc:monk", 0);
    assert_eq!((q[0].cost.gold, q[0].cost.game_ms), (10, 0));
}

#[test]
fn replacement_templates_copy_static_data_and_never_the_original_id() {
    let places = vec![("", false, vec![at("carav", 1, [0.0; 3])])];
    let mut c = npc("carav", "Caravaner", &[("", [90_000.0, 0.0, 0.0])]);
    c.npc_flags = NpcFlags::FEMALE | NpcFlags::ESSENTIAL;
    let mut db = world("[]", places, vec![c]);
    let src = SourceId(0);
    db.define(src, RecordId::new("caravaner"), Class { id: "Caravaner".into(), name: "Caravaner".into(), ..Class::default() }).unwrap();
    let b = build(&db, &TravelOptions::default());
    let stop = &net(&b, "mw.travel.strider").stops[0];
    let slot = stop.operator.as_ref().unwrap();
    assert_eq!((slot.template.as_str(), &slot.status), ("mw.travel.op:mw.travel.stop:strider:carav", &OperatorStatus::Live));
    let (id, t) = &b.templates[0];
    assert_eq!(id, &slot.template);
    assert_eq!((t.race.as_str(), t.class.as_str(), t.data.level, t.name.as_str()), ("Dark Elf", "Caravaner", 7, "Caravaner"));
    assert!(t.npc_flags.contains(NpcFlags::FEMALE) && !t.npc_flags.contains(NpcFlags::ESSENTIAL));
    assert_eq!(t.travel_destinations.len(), 1);
    assert!(t.script.is_empty() && t.faction.is_empty() && t.id != "carav");
    // Defined as records, the template exists before any actor spawns, and the original is untouched.
    let mut defined = RecordDb::new();
    mw_records::register_kinds(&mut defined).unwrap();
    sf_travel::register_kinds(&mut defined).unwrap();
    let s = defined.add_source("t", &[]);
    b.define(&mut defined, s).unwrap();
    assert!(defined.get::<Npc>(&RecordId::new("mw.travel.op:mw.travel.stop:strider:carav")).is_some());
    assert!(defined.get::<Npc>(&RecordId::new("carav")).is_none());
    let (book, _) = TravelBook::from_records(&defined);
    assert!(book.stop(&StopKey::new("mw.travel.stop:strider:carav")).is_some());
}

#[test]
fn a_tunable_override_changes_the_merge_radius() {
    let build_with = |store: &Tunables| {
        let places = vec![("", false, vec![at("carav_a", 1, [0.0; 3]), at("carav_b", 2, [100_000.0, 0.0, 0.0])])];
        let npcs = vec![
            npc("carav_a", "Caravaner", &[("", [100_000.0 + 1000.0, 0.0, 0.0])]),
            npc("carav_b", "Caravaner", &[("", [0.0; 3])]),
        ];
        let opts = TravelOptions { params: MwTravelParams::from_store(store).unwrap(), ..TravelOptions::default() };
        build(&world("[]", places, npcs), &opts)
    };
    let mut store = Tunables::default();
    MwTravelParams::register(&mut store).unwrap();
    let before = build_with(&store);
    assert_eq!(before.report.by_kind["strider"].arrival_only, 0);
    let id = store.id("mw.travel.stop_merge_m").unwrap();
    store.set(id, Value::Float(5.0)).unwrap();
    let after = build_with(&store);
    // 14 m from B's stop is now outside the radius: A's destination gets its own stop.
    assert_eq!(after.report.by_kind["strider"].arrival_only, 1);
}

#[test]
fn the_shipped_kind_file_loads_and_orders_its_rows() {
    let db = world("[]", vec![], vec![]);
    let rows = super::kinds(&db);
    let names: Vec<_> = rows.iter().map(|(_, k)| k.name.as_str()).collect();
    assert_eq!(names, ["strider", "boat", "gondola", "guide", "misc", "misc"]);
}

/// The facts of a quiet moment: gold, and whether enemies hunt the player.
pub(super) struct Facts {
    pub gold: i64,
    pub hunted: bool,
}

impl sf_travel::GateFacts for Facts {
    fn teleport_blocked(&self) -> bool {
        true
    }
    fn hostiles_alerted(&self) -> bool {
        self.hunted
    }
    fn no_travel(&self, _: &sf_travel::GateCtx<'_>) -> bool {
        true
    }
    fn discovered(&self, _: &RecordId) -> bool {
        false
    }
    fn needs_met(&self, _: &sf_travel::GateCtx<'_>) -> bool {
        false
    }
    fn gold(&self) -> i64 {
        self.gold
    }
    fn all_aboard(&self) -> bool {
        false
    }
    fn adapter_ok(&self, _: &RecordId, _: &sf_travel::GateCtx<'_>) -> bool {
        false
    }
}

/// A made-up provider's counter: rows with place, price and hours, each refusal the shipped profile turns on, and a plan
/// that pays first, lands on the entry's own pose and passes the quoted time.
#[test]
fn the_desk_lists_refuses_and_plans_by_the_shipped_profile() {
    use mw_stats::MwGmst;
    use sf_rpg::service::{EntryDetail, EntryRefusal, EntryState};
    use sf_travel::{RideId, TravelEffect, TravelEventKind};
    use super::desk::{DeskCall, TravelDesk};
    use crate::services::{BarterTerms, FollowerPricing, PartyTerms};

    let places = vec![("Reedhome", false, vec![at("carter", 1, [10.0, 10.0, 0.0])]), ("Farmouth", false, vec![])];
    // 32 000 units east is grid (3, 0), which no cell record names; (1, 0) is Farmouth.
    let npcs = vec![npc("carter", "Caravaner", &[("", [16_000.0, 10.0, 0.0]), ("", [32_010.0, 10.0, 0.0])])];
    let db = world("[]", places, npcs);
    let (mut desk, _) = TravelDesk::new(&db, &TravelOptions::default(), TravelParams::default());
    let carter = sf_rpg::ActorKey(mw_world::ids::placement_id(FILE, 1).0);
    let stop = desk.stop_of(carter).expect("bound to the placed NPC").clone();
    let party = PartyTerms { mercantile: 0.0, luck: 0.0, personality: 0.0, fatigue_term: 1.0 };
    let terms = BarterTerms { merchant_is_creature: true, disposition: 50, pc: party, npc: party };
    let gmst = MwGmst::vanilla();
    let call = |facts| DeskCall {
        player: sf_rpg::PlayerId::HOST,
        now: sf_ids::GameInstant(0),
        tick: 3,
        time_scale: 30.0,
        followers: super::desk::Followers::default(),
        terms,
        gmst: &gmst,
        follower_pricing: FollowerPricing::OpenMw,
        facts,
    };
    let rich = Facts { gold: 1000, hunted: false };
    let rows = desk.entries(carter, &call(&rich));
    // 15 990 and 32 000 units: 3 and 8 gold, 0 and 2 hours (fTravelMult 4000, fTravelTimeMult 16000).
    let seen: Vec<_> = rows.iter().map(|r| (r.price, r.state.clone())).collect();
    assert_eq!(seen, [(3, EntryState::Available), (8, EntryState::Available)]);
    assert!(matches!(rows[1].detail, EntryDetail::Destination { hours: 2, .. }));
    assert_eq!(desk.place_name(&stop, &StopKey(rows[0].id.0.clone())), "Farmouth");
    let label = |rows: Vec<sf_rpg::service::ServiceEntry>| rows[1].state.clone();
    let refused = |why: &str| EntryState::Refused(sf_rpg::service::LabelRef(RecordId::new(why)));
    assert_eq!(label(desk.entries(carter, &call(&Facts { gold: 7, hunted: false }))), EntryState::TooExpensive);
    assert_eq!(label(desk.entries(carter, &call(&Facts { gold: 1000, hunted: true }))), refused("travel-refused-hostiles"));

    let plan = desk.plan(carter, &rows[1].id, RideId(0), &call(&rich)).unwrap();
    assert_eq!(plan.effects[0], TravelEffect::Pay { amount: 8 });
    let TravelEffect::Teleport { to, followers, .. } = &plan.effects[2] else { panic!("{:?}", plan.effects) };
    assert_eq!((&to.at.pos, followers.len()), (&mw_world::convert::world_pos([32_010.0, 10.0, 0.0]), 0));
    assert_eq!(plan.effects[3], TravelEffect::SkipClock { ms: 2 * 3_600_000 });
    assert!(matches!(plan.effects.last(), Some(TravelEffect::Event(e)) if e.kind == TravelEventKind::Arrived));
    assert_eq!(desk.plan(carter, &rows[1].id, RideId(0), &call(&Facts { gold: 7, hunted: false })), Err(EntryRefusal::TooExpensive));

    // The operator dies: the same profile refuses its rows.
    assert!(desk.book.set_operator(&stop, |o| o.status = OperatorStatus::Vacant { since: sf_ids::GameInstant(0) }));
    assert_eq!(label(desk.entries(carter, &call(&rich))), refused("travel-refused-operator-absent"));
}

/// The fare counts who comes along: one who never goes inside is no passenger to a hall, but one to the open country.
#[test]
fn the_fare_and_the_passengers_go_by_where_the_route_lands() {
    use super::desk::{DeskCall, Followers, TravelDesk};
    use mw_stats::MwGmst;
    use crate::services::{BarterTerms, FollowerPricing};
    use sf_travel::{RideId, TravelEffect};

    let places = vec![("Cellar", true, vec![at("carter", 1, [10.0, 10.0, 0.0])]), ("Hall", true, vec![])];
    let npcs = vec![npc("carter", "Caravaner", &[("", [80_010.0, 10.0, 0.0]), ("Hall", [10.0, 10.0, 0.0])])];
    let (desk, _) = TravelDesk::new(&world("[]", places, npcs), &TravelOptions::default(), TravelParams::default());
    let carter = sf_rpg::ActorKey(mw_world::ids::placement_id(FILE, 1).0);
    let gmst = MwGmst::vanilla();
    let facts = Facts { gold: 1000, hunted: false };
    let call = |followers| DeskCall {
        player: sf_rpg::PlayerId::HOST,
        now: sf_ids::GameInstant(0),
        tick: 3,
        time_scale: 30.0,
        followers,
        terms: BarterTerms { merchant_is_creature: true, ..BarterTerms::default() },
        gmst: &gmst,
        follower_pricing: FollowerPricing::OpenMw,
        facts: &facts,
    };
    let friends = [sf_rpg::ActorKey(7), sf_rpg::ActorKey(8)];
    let with = call(Followers { outside: &friends, inside: &friends[..1] });
    let alone = desk.entries(carter, &call(Followers::default()));
    let together = desk.entries(carter, &with);
    assert_eq!(alone.len(), 2);
    let mut passengers = Vec::new();
    for (alone, together) in alone.iter().zip(&together) {
        assert_eq!(alone.id, together.id);
        let plan = desk.plan(carter, &together.id, RideId(0), &with).expect("sold at the price shown");
        assert_eq!(plan.effects[0], TravelEffect::Pay { amount: together.price });
        let Some(TravelEffect::Teleport { to, with_followers: true, followers, .. }) = plan.effects.get(2) else { panic!("{plan:?}") };
        assert_eq!(together.price, alone.price * (1 + i64::try_from(followers.len()).unwrap()), "a fare per head");
        passengers.push((to.at.worldspace == mw_world::ids::exterior(), followers.clone()));
    }
    passengers.sort();
    assert_eq!(passengers, [(false, friends[..1].to_vec()), (true, friends.to_vec())]);
}
