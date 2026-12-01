//! ai-freetime.md `AI27b`: the free-time pick over a synthetic town day (a 13-15 h storm, dusk at
//! 19:00, dawn at 06:00) as the host drives it, stack per hour; the same dusk and the end of the
//! storm fast-forwarded at tier 0; the shelter order, the gates, the round's nearest-neighbour
//! order and the leave jitter.

use glam::DVec3;
use sf_calendar::{Calendar, CalendarView};
use sf_coords::WorldPos;
use sf_ids::GameInstant;
use sf_world::{Location, PlacementId, WorldspaceId};

use crate::*;

const MIN: u64 = 60_000;
const DAY: u64 = 1440 * MIN;
const TS: f64 = 30.0;

const NPC: ActorKey = ActorKey(0x5C);
const LAMPLIGHTER: ActorKey = ActorKey(0x1A);

/// Day `day`, `h:m`, on a 24 h calendar.
fn t(day: u64, h: u64, m: u64) -> GameInstant {
    GameInstant(day * DAY + (h * 60 + m) * MIN)
}

fn gt(i: GameInstant) -> GameTime {
    GameTime::from_instant(i)
}

fn ext(x: f64) -> Location {
    Location::new(WorldspaceId::new("test.ext"), WorldPos::from_f64(DVec3::new(x, 0.0, 0.0)))
}

fn tavern() -> Location {
    Location::new(WorldspaceId::new("test.tavern"), WorldPos::from_f64(DVec3::new(2.0, 0.0, 0.0)))
}

fn lamp(n: u128) -> PlacementId {
    PlacementId(n)
}

const NIGHT: NightEdges = NightEdges { dusk_h: 19.0, dawn_h: 6.0 };

/// The town: the commoner shelters (and, with `lamplighter_shelters`, the lamplighter too); the
/// lamplighter walks lamps 1-4.
struct Town {
    lamps: Vec<PlacementId>,
    lamplighter_shelters: bool,
    /// Street lamps dark by day (`AI27g`).
    dark_by_day: bool,
}

impl Town {
    fn new() -> Self {
        Self { lamps: vec![lamp(1), lamp(2), lamp(3), lamp(4)], lamplighter_shelters: false, dark_by_day: false }
    }
}

impl AmbientRules for Town {
    fn night(&self) -> NightEdges {
        NIGHT
    }

    fn shelters(&self, actor: ActorKey) -> bool {
        actor == NPC || (actor == LAMPLIGHTER && self.lamplighter_shelters)
    }

    fn lamp_round(&self, actor: ActorKey) -> &[PlacementId] {
        if actor == LAMPLIGHTER { &self.lamps } else { &[] }
    }

    fn lamps_dark_by_day(&self) -> bool {
        self.dark_by_day
    }
}

/// Outdoors is `test.ext`; the only cover is the tavern (no home before MA8, no rays at tier 0).
struct TavernOnly;

impl ShelterEnv for TavernOnly {
    fn outdoors(&self, _actor: ActorKey, at: &Location) -> bool {
        at.worldspace == WorldspaceId::new("test.ext")
    }

    fn public_interior(&self, _actor: ActorKey, _at: &Location) -> Option<Location> {
        Some(tavern())
    }
}

/// Lamps at x 5, -6, 11 (out) and 30 (lit).
struct Lamps;

impl LampEnv for Lamps {
    fn lamp_at(&self, id: PlacementId) -> Option<Location> {
        match id.0 {
            1 => Some(ext(5.0)),
            2 => Some(ext(-6.0)),
            3 => Some(ext(11.0)),
            4 => Some(ext(30.0)),
            _ => None,
        }
    }

    fn lamp_out(&self, id: PlacementId) -> bool {
        id != lamp(4)
    }
}

fn free(rules: &Town) -> FreeTime<'_> {
    FreeTime { rules, shelter: &TavernOnly, lamps: &Lamps, cfg: FreeTimeConfig::default() }
}

fn record_stack(actor: ActorKey, at: GameInstant) -> DirectiveStack {
    let mut s = DirectiveStack::new(actor, gt(at));
    let wander = DirectiveSpec::new(DirectiveKind::StayNear { home: ext(0.0), radius: 5.0 }, DirectiveSource::Record);
    s.push(wander, gt(at), &ModernPolicy, &mut Vec::new());
    s
}

/// (kind, source, lamp) top first.
type Row = Vec<(&'static str, DirectiveSource, Option<u128>)>;

fn shape(s: &DirectiveStack) -> Row {
    s.iter()
        .map(|d| {
            let lamp = if let DirectiveKind::Use(id) = d.spec.kind { Some(id.0) } else { None };
            (d.spec.kind.name(), d.spec.source, lamp)
        })
        .collect()
}

fn storm_at(h: u64) -> f32 {
    match h {
        13 => 0.8,
        14 => 0.4, // below `storm_on`, above `storm_off`: still on (hysteresis)
        15 => 0.2,
        _ => 0.0,
    }
}

const REC: (&str, DirectiveSource, Option<u128>) = ("stay_near", DirectiveSource::Record, None);

/// The day as a tier-1 host plays it: one reading per hour from day 0 12:00 to day 1 07:00,
/// `on_change` on every key edge, `end_shelter` once an actor's leave instant has passed.
/// Hours from 12 (day 0) to `last` (24 and on: day 1). Returns (hour index, commoner row,
/// lamplighter row) and the two stacks at `last`.
fn host_day(rules: &Town, last: u64) -> (Vec<(u64, Row, Row)>, DirectiveStack, DirectiveStack) {
    let cfg = AmbientConfig::default();
    let free = free(rules);
    let mut npc = record_stack(NPC, t(0, 12, 0));
    let mut lighter = record_stack(LAMPLIGHTER, t(0, 12, 0));
    let mut keys = AmbientKeys::first(AmbientInput { storm: 0.0, rain: 0.0, hour: 12.0 }, &cfg, &NIGHT);
    let mut off_at = None;
    let mut rows = Vec::new();
    let mut events = Vec::new();
    for i in 12..=last {
        let (day, h) = (i / 24, i % 24);
        let now = t(day, h, 0);
        #[expect(clippy::cast_precision_loss, reason = "an hour of the day")]
        let input = AmbientInput { storm: storm_at(h), rain: 0.0, hour: h as f32 };
        let after = keys.update(input, &cfg, &NIGHT);
        let change = after.change_from(&keys);
        keys = after;
        if change.shelter == Some(false) {
            off_at = Some(now);
        } else if change.shelter == Some(true) {
            off_at = None;
        }
        for stack in [&mut npc, &mut lighter] {
            let actor = stack.actor();
            if off_at.is_some_and(|off| leave_at(actor, off, &free.cfg) <= now) {
                end_shelter(stack, gt(now), &ModernPolicy, &mut events);
            }
            if !change.is_none() {
                free.on_change(actor, &ext(0.0), keys, change, stack, gt(now), &ModernPolicy, &mut events);
            }
        }
        rows.push((i, shape(&npc), shape(&lighter)));
    }
    (rows, npc, lighter)
}

#[test]
fn a_town_day_stack_per_hour() {
    let rules = Town::new();
    let free = free(&rules);
    // The commoner's leave minute after a 15:00 clear (its hash, fixed).
    let leave = leave_at(NPC, t(0, 15, 0), &free.cfg);
    assert_eq!(leave, t(0, 15, 4));

    let (rows, _, _) = host_day(&rules, 31);
    let shelter: Row = vec![("go_to", DirectiveSource::Ambient, None), ("stay_near", DirectiveSource::Ambient, None), REC];
    let round: Row = vec![
        ("use", DirectiveSource::Ambient, Some(1)),
        ("use", DirectiveSource::Ambient, Some(3)),
        ("use", DirectiveSource::Ambient, Some(2)),
        REC,
    ];
    for (i, npc, lighter) in rows {
        let h = i % 24;
        let npc_want = if (13..=15).contains(&h) && i < 24 { shelter.clone() } else { vec![REC] };
        let lighter_want = if (19..30).contains(&i) { round.clone() } else { vec![REC] };
        assert_eq!(npc, npc_want, "commoner at hour {i}");
        assert_eq!(lighter, lighter_want, "lamplighter at hour {i}");
    }
}

#[test]
fn a_stormy_dusk_pushes_the_round_under_the_shelter_pair() {
    let rules = Town { lamplighter_shelters: true, ..Town::new() };
    let free = free(&rules);
    let mut stack = record_stack(LAMPLIGHTER, t(0, 18, 0));
    let keys = AmbientKeys { storm: true, rain: false, night: true };
    let change = AmbientChange { shelter: None, night: Some(true) };
    let pick = free.on_change(LAMPLIGHTER, &ext(0.0), keys, change, &mut stack, gt(t(0, 19, 0)), &ModernPolicy, &mut Vec::new());
    assert_eq!(pick.shelter.as_ref().map(|s| s.kind), Some(ShelterKind::Public));
    assert_eq!(pick.round, vec![lamp(1), lamp(3), lamp(2)]);
    assert_eq!(
        shape(&stack),
        vec![
            ("go_to", DirectiveSource::Ambient, None),
            ("stay_near", DirectiveSource::Ambient, None),
            ("use", DirectiveSource::Ambient, Some(1)),
            ("use", DirectiveSource::Ambient, Some(3)),
            ("use", DirectiveSource::Ambient, Some(2)),
            REC,
        ]
    );
    // The storm clears: the pair ends, the round is served next.
    assert_eq!(end_shelter(&mut stack, gt(t(0, 20, 0)), &ModernPolicy, &mut Vec::new()), 2);
    assert_eq!(stack.serving().map(|d| d.spec.kind.clone()), Some(DirectiveKind::Use(lamp(1))));
}

// --- Tier 0 -----------------------------------------------------------------------------------

/// Straight routes within a worldspace, none between two (the tavern's door is the host's).
struct FlatEnv;

impl LogicalEnv for FlatEnv {
    #[expect(clippy::cast_possible_truncation, reason = "test routes are short")]
    fn route(&self, _actor: ActorKey, from: &Location, to: &Location) -> Option<RouteRef> {
        (from.worldspace == to.worldspace).then(|| RouteRef {
            from: from.clone(),
            to: to.clone(),
            length_m: from.pos.delta(to.pos).length() as f32,
            speed_mps: 2.0,
        })
    }

    fn point_on(&self, _actor: ActorKey, route: &RouteRef, progress_m: f32) -> Location {
        let (a, b) = (route.from.pos.to_f64(), route.to.pos.to_f64());
        let p = a + (b - a).normalize_or_zero() * f64::from(progress_m).min((b - a).length());
        Location::new(route.from.worldspace.clone(), WorldPos::from_f64(p))
    }

    fn placement(&self, id: PlacementId) -> Option<Location> {
        Lamps.lamp_at(id)
    }

    fn actor_position(&self, _actor: ActorKey, _at: GameInstant) -> Option<Location> {
        None
    }
}

fn view() -> CalendarView {
    CalendarView::new(&Calendar::default()).expect("valid calendar")
}

fn specs(s: &DirectiveStack) -> Vec<(DirectiveId, DirectiveSpec)> {
    s.iter().map(|d| (d.id, d.spec.clone())).collect()
}

#[test]
fn fast_forward_over_dusk_pushes_what_the_host_day_pushed() {
    let cal = view();
    let tr = LogicalTransitions::new();
    let rules = Town::new();
    let env = AmbientEnv { inner: &FlatEnv, free: free(&rules), cal: &cal, keys: AmbientKeys::default(), shelter_off_at: None };
    let ctx = LogicalCtx { env: &env, transitions: &tr, policy: &ModernPolicy, time_scale: TS };
    assert_eq!(env.next_window_edge(LAMPLIGHTER, t(0, 17, 0)), Some(t(0, 19, 0)));
    assert_eq!(env.next_window_edge(NPC, t(0, 17, 0)), None, "no lamps, no storm: no edge");

    // A 3 h wait from 17:00.
    let start = || (record_stack(LAMPLIGHTER, t(0, 17, 0)), LogicalState::new(ext(0.0), t(0, 17, 0)));
    let (mut ff_stack, mut ff_state) = start();
    let mut ff = Vec::new();
    let reached = fast_forward(&mut ff_state, &mut ff_stack, 3.0, &ctx, &ModernFastForward, &mut ff);
    assert_eq!(reached, t(0, 20, 0));

    // The same 3 h a minute at a time.
    let (mut stack, mut state) = start();
    let mut steps = Vec::new();
    for minute in 1..=180 {
        state.step(&mut stack, t(0, 17, 0).plus(minute * MIN), &ctx, &mut steps);
    }
    assert_eq!(ff, steps);
    assert!(ff.is_empty(), "nothing ends: the tier-0 Use holds at the lamp (AI27e finishes it)");
    assert_eq!(specs(&ff_stack), specs(&stack));
    assert_eq!(ff_state, state);

    // The same pushes as the host's day: the round in nearest-neighbour order, nearest on top.
    let (_, _, host) = host_day(&rules, 20);
    assert_eq!(specs(&ff_stack), specs(&host), "ids and specs");
    // Walking to lamp 1 (5 m at 2 m/s, 30x), then holding its use.
    assert_eq!(state.pos, ext(5.0));
    assert_eq!(state.activity, Some(ActivityRef::Use(lamp(1))));
    assert_eq!(state.until, Some(t(1, 6, 0)), "dawn is the next event");

    // Dawn ends the round at tier 0 too.
    let mut done = Vec::new();
    fast_forward(&mut ff_state, &mut ff_stack, 10.5, &ctx, &ModernFastForward, &mut done);
    assert_eq!(shape(&ff_stack), vec![REC]);
    let at = gt(t(1, 6, 0));
    let completed = |id| DirectiveDone { actor: LAMPLIGHTER, id: DirectiveId(id), end: DirectiveEnd::Completed, at };
    assert_eq!(done, vec![completed(3), completed(2), completed(1)], "top first (the wander is id 0)");
}

#[test]
fn the_storm_ends_at_tier_0_at_each_actors_leave_minute() {
    let cal = view();
    let tr = LogicalTransitions::new();
    let rules = Town::new();
    let free = free(&rules);
    let storm = AmbientKeys { storm: true, rain: false, night: false };
    let mut base = record_stack(NPC, t(0, 13, 0));
    let change = AmbientChange { shelter: Some(true), night: None };
    free.on_change(NPC, &ext(0.0), storm, change, &mut base, gt(t(0, 13, 0)), &ModernPolicy, &mut Vec::new());
    assert_eq!(shape(&base).len(), 3, "the pair over the wander");

    // The host's weather event at 15:00: keys off, the clear time noted.
    let env =
        AmbientEnv { inner: &FlatEnv, free, cal: &cal, keys: AmbientKeys::default(), shelter_off_at: Some(t(0, 15, 0)) };
    let ctx = LogicalCtx { env: &env, transitions: &tr, policy: &ModernPolicy, time_scale: TS };
    let leave = leave_at(NPC, t(0, 15, 0), &free.cfg);
    assert_eq!(env.next_window_edge(NPC, t(0, 15, 0)), Some(leave));
    assert_eq!(env.next_window_edge(NPC, leave), None, "one leave edge");
    assert_eq!(env.next_window_edge(LAMPLIGHTER, t(0, 15, 0)), Some(t(0, 19, 0)), "not a shelterer: dusk only");

    let start = || (base.clone(), LogicalState::new(ext(0.0), t(0, 15, 0)));
    let (mut ff_stack, mut ff_state) = start();
    let mut ff = Vec::new();
    fast_forward(&mut ff_state, &mut ff_stack, 1.0, &ctx, &ModernFastForward, &mut ff);
    let (mut stack, mut state) = start();
    let mut steps = Vec::new();
    for minute in 1..=60 {
        state.step(&mut stack, t(0, 15, 0).plus(minute * MIN), &ctx, &mut steps);
    }
    let completed = |id| DirectiveDone { actor: NPC, id: DirectiveId(id), end: DirectiveEnd::Completed, at: gt(leave) };
    assert_eq!(ff, vec![completed(2), completed(1)], "GoTo, then StayNear (the wander is id 0)");
    assert_eq!(steps, ff);
    assert_eq!(shape(&ff_stack), vec![REC]);
    assert_eq!(specs(&ff_stack), specs(&stack));
}

// --- Units ------------------------------------------------------------------------------------

/// Every cover answers (one switch per gate of `find_shelter`, plus the roof ray).
#[expect(clippy::struct_excessive_bools, reason = "a test switchboard")]
struct AllCover {
    home: bool,
    public: bool,
    spot: bool,
    covered: bool,
}

impl ShelterEnv for AllCover {
    fn outdoors(&self, _: ActorKey, at: &Location) -> bool {
        at.worldspace == WorldspaceId::new("test.ext")
    }

    fn covered(&self, _: ActorKey, _: &Location) -> bool {
        self.covered
    }

    fn home(&self, _: ActorKey, _: &Location) -> Option<Location> {
        self.home.then(|| Location::new(WorldspaceId::new("test.home"), WorldPos::ORIGIN))
    }

    fn public_interior(&self, _: ActorKey, _: &Location) -> Option<Location> {
        self.public.then(tavern)
    }

    fn covered_spot(&self, _: ActorKey, _: &Location) -> Option<Location> {
        self.spot.then(|| ext(3.0))
    }
}

#[test]
fn shelter_order_home_public_covered_none() {
    let kind = |home, public, spot| {
        find_shelter(&AllCover { home, public, spot, covered: false }, NPC, &ext(0.0)).map(|s| s.kind)
    };
    assert_eq!(kind(true, true, true), Some(ShelterKind::Home));
    assert_eq!(kind(false, true, true), Some(ShelterKind::Public));
    assert_eq!(kind(false, false, true), Some(ShelterKind::Covered));
    assert_eq!(kind(false, false, false), None);
    let spot = find_shelter(&AllCover { home: false, public: false, spot: true, covered: false }, NPC, &ext(0.0));
    assert_eq!(spot.map(|s| s.at), Some(ext(3.0)));
}

fn shelters(f: &FreeTime<'_>, actor: ActorKey, pos: &Location, keys: AmbientKeys, stack: &DirectiveStack) -> bool {
    f.pick(actor, pos, keys, false, stack).shelter.is_some()
}

#[test]
fn the_gates() {
    let rules = Town::new();
    let all = AllCover { home: false, public: true, spot: false, covered: false };
    let free = FreeTime { rules: &rules, shelter: &all, lamps: &Lamps, cfg: FreeTimeConfig::default() };
    let stack = record_stack(NPC, t(0, 12, 0));
    let storm = AmbientKeys { storm: true, rain: false, night: false };
    let rain = AmbientKeys { storm: false, rain: true, night: false };
    assert!(shelters(&free, NPC, &ext(0.0), storm, &stack));
    assert!(shelters(&free, NPC, &ext(0.0), rain, &stack), "rain counts");
    assert!(!shelters(&free, NPC, &ext(0.0), AmbientKeys::default(), &stack), "fair weather");
    assert!(!shelters(&free, NPC, &tavern(), storm, &stack), "already indoors");
    assert!(!shelters(&free, LAMPLIGHTER, &ext(0.0), storm, &stack), "not a shelterer");
    let roof = AllCover { covered: true, ..all };
    let under = FreeTime { shelter: &roof, ..free };
    assert!(!shelters(&under, NPC, &ext(0.0), storm, &stack), "already under a roof");
    let none = NoAmbientRules(NIGHT);
    let classic = FreeTime { rules: &none, ..free };
    assert!(classic.pick(NPC, &ext(0.0), storm, true, &stack).is_none(), "classic: nobody");
    assert!(classic.pick(LAMPLIGHTER, &ext(0.0), storm, true, &stack).is_none(), "classic: no round");

    // A second edge pushes no second pair, nor a second round.
    let mut stack = record_stack(LAMPLIGHTER, t(0, 19, 0));
    let rules = Town { lamplighter_shelters: true, ..Town::new() };
    let both = FreeTime { rules: &rules, ..free };
    let pick = both.pick(LAMPLIGHTER, &ext(0.0), AmbientKeys { night: true, ..storm }, true, &stack);
    both.apply(&pick, &mut stack, gt(t(0, 19, 0)), &ModernPolicy, &mut Vec::new());
    assert_eq!(stack.len(), 6);
    let again = both.pick(LAMPLIGHTER, &ext(0.0), AmbientKeys { night: true, ..storm }, true, &stack);
    assert!(again.is_none(), "{again:?}");
    // No dusk, no round.
    let fresh = record_stack(LAMPLIGHTER, t(0, 20, 0));
    assert!(free.pick(LAMPLIGHTER, &ext(0.0), AmbientKeys { night: true, ..Default::default() }, false, &fresh).is_none());
}

/// Lamps: 10 and 11 tie at x 4 and x -4, 12 in another worldspace, 13 unplaced, 14 lit.
struct Ties;

impl LampEnv for Ties {
    fn lamp_at(&self, id: PlacementId) -> Option<Location> {
        match id.0 {
            10 => Some(ext(-4.0)),
            11 => Some(ext(4.0)),
            12 => Some(tavern()),
            14 => Some(ext(1.0)),
            _ => None,
        }
    }

    fn lamp_out(&self, id: PlacementId) -> bool {
        id != lamp(14)
    }
}

#[test]
fn round_order_nearest_neighbour_ties_by_id() {
    // From x 0: 10 and 11 tie (4 m), 10 first by id; from 10, 11 (8 m); the tavern lamp last; 13
    // unplaced and 14 lit get none; a duplicate counts once.
    let lamps = [lamp(14), lamp(13), lamp(12), lamp(11), lamp(10), lamp(11)];
    assert_eq!(round_order(&lamps, &ext(0.0), &Ties), vec![lamp(10), lamp(11), lamp(12)]);
    // Nearest-neighbour, not distance from the start: 5, then 11 (6 m from 5), then -6.
    assert_eq!(round_order(&[lamp(1), lamp(2), lamp(3)], &ext(0.0), &Lamps), vec![lamp(1), lamp(3), lamp(2)]);
    assert!(round_order(&[], &ext(0.0), &Lamps).is_empty());
}

#[test]
fn leave_minutes_spread_inside_the_jitter() {
    let cfg = FreeTimeConfig::default();
    let off = t(0, 15, 0);
    let minutes: Vec<u64> = (0..64u128)
        .map(|k| {
            let at = leave_at(ActorKey(k), off, &cfg);
            assert_eq!(at, leave_at(ActorKey(k), off, &cfg), "deterministic");
            assert_eq!(at.0 % MIN, 0, "on a minute");
            (at.0 - off.0) / MIN
        })
        .collect();
    assert!(minutes.iter().all(|m| (1..=10).contains(m)), "strictly after the clear, within 10 min: {minutes:?}");
    let mut distinct = minutes.clone();
    distinct.sort_unstable();
    distinct.dedup();
    assert_eq!(distinct, (1..=10).collect::<Vec<_>>(), "every minute of the spread is used: {minutes:?}");
    // No jitter: the minute after the clear, from any instant inside it.
    let none = FreeTimeConfig { leave_jitter_ms: 0, ..cfg };
    assert_eq!(leave_at(NPC, off, &none), t(0, 15, 1));
    assert_eq!(leave_at(NPC, off.plus(30_000), &none), t(0, 15, 1));
}

/// `AI27g`: rules that keep lamps dark by day give the lamplighter a dawn round of its lit lamps
/// (lamp 4 only), default rules none; the dusk edge ends a dawn round still on the stack and pushes
/// the dusk one; the act at a lamp is "put out" by day and "light" by night, always "light" with the
/// default rules.
#[test]
fn dark_by_day_rules_walk_a_dawn_round_of_the_lit_lamps() {
    let dark = Town { dark_by_day: true, ..Town::new() };
    let classic = Town::new();
    let day = AmbientKeys::default();
    let dawn = AmbientChange { shelter: None, night: Some(false) };
    let mut stack = record_stack(LAMPLIGHTER, t(0, 5, 0));
    let none = free(&classic).on_change(LAMPLIGHTER, &ext(0.0), day, dawn, &mut stack, gt(t(0, 6, 0)), &ModernPolicy, &mut Vec::new());
    assert!(none.is_none(), "default rules: no dawn round");
    assert_eq!(shape(&stack), vec![REC]);

    let pick = free(&dark).on_change(LAMPLIGHTER, &ext(0.0), day, dawn, &mut stack, gt(t(0, 6, 0)), &ModernPolicy, &mut Vec::new());
    assert_eq!(pick.round, vec![lamp(4)], "the lit lamp only");
    assert_eq!(shape(&stack), vec![("use", DirectiveSource::Ambient, Some(4)), REC]);

    // Dusk before the round was walked: it ends, the dusk round of the lamps out replaces it.
    let night = AmbientKeys { night: true, ..day };
    let dusk = AmbientChange { shelter: None, night: Some(true) };
    let mut events = Vec::new();
    let pick = free(&dark).on_change(LAMPLIGHTER, &ext(0.0), night, dusk, &mut stack, gt(t(0, 19, 0)), &ModernPolicy, &mut events);
    assert_eq!(pick.round, vec![lamp(1), lamp(3), lamp(2)]);
    assert_eq!(events.len(), 1, "the dawn round's use ended: {events:?}");
    assert_eq!(
        shape(&stack),
        vec![
            ("use", DirectiveSource::Ambient, Some(1)),
            ("use", DirectiveSource::Ambient, Some(3)),
            ("use", DirectiveSource::Ambient, Some(2)),
            REC,
        ]
    );

    let cal = view();
    for (h, m, want) in [(5, 59, LampAct::Light), (6, 0, LampAct::PutOut), (12, 0, LampAct::PutOut), (18, 59, LampAct::PutOut), (19, 0, LampAct::Light), (23, 0, LampAct::Light)] {
        assert_eq!(lamp_act(&dark, &cal, t(1, h, m)), want, "dark by day at {h}:{m:02}");
        assert_eq!(lamp_act(&classic, &cal, t(1, h, m)), LampAct::Light, "default rules at {h}:{m:02}");
    }
}
