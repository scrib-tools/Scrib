//! ai.md "Build plan" AI5 (Bevy-free half): the `sf/ai` shape round-trips byte-identically and
//! carries on identically; a loaded section that breaks a stack's invariants is refused, naming
//! the actor. The section codec, the shape golden and old saves are tested in `sf_save_bevy`.

use sf_coords::WorldPos;
use sf_records::RecordId;
use sf_rpg::GameTime;
use sf_world::{Location, PlacementId, WorldspaceId};

use crate::*;

const GUARD: ActorKey = ActorKey(0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10);
const TRADER: ActorKey = ActorKey(0xA1);
const IDLE: ActorKey = ActorKey(u128::MAX);

fn t(minutes: u32) -> GameTime {
    GameTime { day: minutes / 1440, minute: u16::try_from(minutes % 1440).unwrap() }
}

fn place(ws: &str) -> Location {
    Location::new(WorldspaceId::new(ws), WorldPos::ORIGIN)
}

/// Three actors: one with every kind and both limits, a named served directive and gaps in its
/// ids (a finish, an expiry, a cancel); one suspended; one with an empty stack whose ids moved.
fn world() -> Vec<DirectiveStack> {
    let policy = ModernPolicy;
    let mut events = Vec::new();
    let mut guard = DirectiveStack::new(GUARD, t(60));
    let kinds = [
        DirectiveKind::StayNear { home: place("town"), radius: 4.25 },
        DirectiveKind::GoTo(place("cave")),
        DirectiveKind::Follow(TRADER),
        DirectiveKind::Escort { who: TRADER, to: place("vault") },
        DirectiveKind::Use(PlacementId(0xdead_beef)),
        DirectiveKind::Fight(IDLE),
        DirectiveKind::Custom(RecordId::new("patrol")),
    ];
    for (i, kind) in kinds.into_iter().enumerate() {
        let source = [DirectiveSource::Record, DirectiveSource::Schedule, DirectiveSource::Quest][i % 3];
        let limit = if i % 2 == 0 { Limit::For { minutes: 90 + u32::try_from(i).unwrap() } } else { Limit::Until(t(3000)) };
        let mut spec = DirectiveSpec::new(kind, source).priority(u8::try_from(i).unwrap()).limit(limit);
        if i == 3 {
            spec = spec.repeating().origin("quest_escort");
        }
        guard.push(spec, t(60), &policy, &mut events);
    }
    // dir7 on top for 5 served minutes: it expires at 66.
    let short = DirectiveSpec::new(DirectiveKind::Custom(RecordId::new("bark")), DirectiveSource::Quest).priority(9).limit(Limit::For { minutes: 5 });
    guard.push(short, t(61), &policy, &mut events);
    guard.finish(DirectiveId(1), t(62), &policy, &mut events);
    guard.cancel(DirectiveId(5), t(63), &policy, &mut events);
    guard.advance(t(67), &policy, &mut events);
    guard.serve(Serving::Directive(DirectiveId(4)), t(67), &policy, &mut events);
    guard.advance(t(70), &policy, &mut events);

    let mut trader = DirectiveStack::new(TRADER, t(10));
    let wander = DirectiveSpec::new(DirectiveKind::Custom(RecordId::new("wander")), DirectiveSource::Record).repeating().limit(Limit::For { minutes: 30 });
    trader.push(wander, t(10), &policy, &mut events);
    trader.advance(t(75), &policy, &mut events);
    trader.serve(Serving::Suspended, t(75), &policy, &mut events);

    let mut idle = DirectiveStack::new(IDLE, t(0));
    let id = idle.push(DirectiveSpec::new(DirectiveKind::GoTo(place("x")), DirectiveSource::Script), t(0), &policy, &mut events);
    idle.finish(id, t(1), &policy, &mut events);
    vec![guard, trader, idle]
}

#[test]
fn the_section_key_and_version() {
    assert_eq!(AI_SECTION, "sf/ai");
    assert_eq!(AI_VERSION, 7);
}

#[test]
fn every_actors_stack_round_trips_byte_identically_and_carries_on_identically() {
    let mut live = world();
    // The fixture covers what it claims: gaps, a named served directive, a suspended actor.
    assert_eq!(live[0].iter().map(|d| d.id.0).collect::<Vec<_>>(), [2, 4, 6, 3, 0]);
    assert_eq!(live[0].next_id(), DirectiveId(8));
    assert_eq!(live[0].get(DirectiveId(4)).unwrap().served, 3);
    assert_eq!(live[0].serving().unwrap().id, DirectiveId(4));
    assert_eq!(live[1].serving_mode(), Serving::Suspended);
    assert!(live[2].is_empty());

    let save = AiSave::from_stacks(&live);
    let bytes = postcard::to_stdvec(&save).unwrap();
    let decoded: AiSave = postcard::from_bytes(&bytes).unwrap();
    assert_eq!(decoded, save);
    decoded.check().unwrap();
    let mut loaded = decoded.into_stacks().unwrap();
    // Key order (the section is a sorted map); the same stacks.
    live.sort_by_key(DirectiveStack::actor);
    assert_eq!(loaded, live);
    assert_eq!(postcard::to_stdvec(&AiSave::from_stacks(&loaded)).unwrap(), bytes);

    // The same future: next ids, expiries and `done(id)` answers match.
    let policy = ModernPolicy;
    let mut futures = [Vec::new(), Vec::new()];
    for (stacks, events) in [&mut live, &mut loaded].into_iter().zip(&mut futures) {
        for s in stacks.iter_mut() {
            let next = s.next_id();
            let id = s.push(DirectiveSpec::new(DirectiveKind::Follow(GUARD), DirectiveSource::Memory), t(80), &policy, events);
            assert_eq!(id, next);
            s.serve(Serving::Top, t(90), &policy, events);
            s.advance(t(4000), &policy, events);
        }
    }
    assert_eq!(futures[0], futures[1]);
    assert!(!futures[0].is_empty());
    assert_eq!(loaded, live);
    let guard = loaded.iter().find(|s| s.actor() == GUARD).unwrap();
    assert_eq!(guard.status(DirectiveId(1)), DirectiveStatus::Ended);
    assert_eq!(guard.status(DirectiveId(99)), DirectiveStatus::Unknown);
}

#[test]
fn a_stack_that_breaks_its_invariants_is_refused_naming_the_actor() {
    let good = AiSave::from_stacks(&world());
    let edit = |f: &dyn Fn(&mut SavedStack)| {
        let mut save = good.clone();
        f(save.actors.get_mut(&GUARD).unwrap().directives.as_mut().unwrap());
        save
    };
    let cases: [(AiSave, StackError); 3] = [
        (edit(&|s| s.next_id = 4), StackError::NotIssued { id: DirectiveId(4), next: 4 }),
        (edit(&|s| s.entries[1].id = DirectiveId(2)), StackError::Duplicate { id: DirectiveId(2) }),
        (edit(&|s| s.serving = Serving::Directive(DirectiveId(50))), StackError::ServingNotIssued { id: DirectiveId(50), next: 8 }),
    ];
    for (save, error) in cases {
        let expected = AiSaveError { actor: GUARD, error };
        assert_eq!(save.check(), Err(expected.clone()));
        assert_eq!(save.clone().into_stacks(), Err(expected.clone()));
        assert!(expected.to_string().starts_with("actor 0102030405060708090a0b0c0d0e0f10: "), "{expected}");
    }
    // A served directive that already left is legitimate (serving falls back to the top).
    let left = edit(&|s| s.serving = Serving::Directive(DirectiveId(1)));
    assert_eq!(left.check(), Ok(()));
    assert_eq!(AiSave::default().into_stacks(), Ok(Vec::new()));
}

/// A walker mid-route (woken: due before its `until`) and a standing actor without a stack yet.
fn states() -> Vec<(ActorKey, SavedLogical)> {
    use sf_ids::GameInstant;
    let mut walking = LogicalState::new(place("town"), GameInstant::from_minutes(70));
    walking.route = Some(RouteRef { from: place("town"), to: place("cave"), length_m: 120.5, speed_mps: 1.75 });
    walking.progress_m = 33.25;
    walking.arrive = Some(Arrival::Activity(ActivityRef::Use(PlacementId(0xbeef))));
    walking.arrives = Some(GameInstant(4_321_000));
    walking.until = walking.arrives;
    walking.directive = Some(DirectiveId(4));
    let mut standing = LogicalState::new(place("x"), GameInstant(17));
    standing.activity = Some(ActivityRef::Wait);
    standing.follow = Some(GUARD);
    vec![
        (GUARD, SavedLogical { state: walking, due: Some(GameInstant::ZERO) }),
        (ActorKey(0x0B0D_1E55), SavedLogical { state: standing, due: None }),
    ]
}

/// `MA22b`: v2 carries the tier-0 states beside the stacks, byte for byte, each with its due
/// instant; a state without a stack and a stack without a state both survive.
#[test]
fn tier_zero_states_round_trip_beside_the_stacks() {
    let live = world();
    let save = AiSave::from_parts(&live, states());
    assert_eq!(save.actors.len(), 4);
    assert!(save.actors[&TRADER].logical.is_none());
    assert!(save.actors[&ActorKey(0x0B0D_1E55)].directives.is_none());
    let bytes = postcard::to_stdvec(&save).unwrap();
    let decoded: AiSave = postcard::from_bytes(&bytes).unwrap();
    assert_eq!(decoded, save);
    decoded.check().unwrap();
    let (mut stacks, loaded) = decoded.into_parts().unwrap();
    let mut expected = live;
    expected.sort_by_key(DirectiveStack::actor);
    stacks.sort_by_key(DirectiveStack::actor);
    assert_eq!(stacks, expected);
    let mut want = states();
    want.sort_by_key(|(k, _)| *k);
    assert_eq!(loaded, want);
    assert_eq!(postcard::to_stdvec(&AiSave::from_parts(&stacks, loaded)).unwrap(), bytes);
}

/// `MA22b`: a v1 section (stacks only) migrates to v2 with every stack and no tier-0 state.
#[test]
fn a_v1_section_migrates_with_its_stacks_and_no_states() {
    use crate::save::legacy::v1;
    let live = world();
    let old = v1::AiSave { actors: live.iter().map(|s| (s.actor(), v1::ActorSave { directives: frozen(&s.to_saved()) })).collect() };
    let v1_bytes = postcard::to_stdvec(&old).unwrap();
    let new = postcard::from_bytes::<v1::AiSave>(&v1_bytes).unwrap().migrate().migrate().migrate().migrate().migrate().migrate();
    assert_eq!(new, AiSave::from_stacks(&live));
    assert!(new.actors.values().all(|a| a.logical.is_none() && a.directives.is_some()));
}

/// A live stack (no `UseNear`) read back as v2's frozen form: the same bytes.
/// `save`'s bytes in v5's frozen form (no hostilities): the bytes the v2-v4 tests compare against, since
/// v2 to v5 share one byte layout for the same stacks and v6 adds a field.
fn v5_bytes(s: &AiSave) -> Vec<u8> {
    use save::legacy::v5;
    let actors = s
        .actors
        .iter()
        .map(|(k, a)| (*k, v5::ActorSave { directives: a.directives.as_ref().map(frozen_v6), logical: a.logical.clone() }))
        .collect();
    postcard::to_stdvec(&v5::AiSave { actors }).unwrap()
}

/// A live stack (no `Do`) read back as v6's frozen form: the same bytes.
fn frozen_v6(s: &SavedStack) -> save::legacy::v6::SavedStack {
    postcard::from_bytes(&postcard::to_stdvec(s).unwrap()).unwrap()
}

fn frozen(s: &SavedStack) -> save::legacy::v2::SavedStack {
    postcard::from_bytes(&postcard::to_stdvec(s).unwrap()).unwrap()
}

/// `AI14b`: `UseNear` is appended, so a v2 section's bytes are a v3 section's bytes for the same
/// stacks; the typed step maps every kind to its own.
#[test]
fn a_v2_section_migrates_unchanged_and_its_bytes_are_v3s() {
    use crate::save::legacy::v2;
    let live = world();
    let current = AiSave::from_stacks(&live);
    let bytes = v5_bytes(&current);
    let old = postcard::from_bytes::<v2::AiSave>(&bytes).unwrap();
    assert_eq!(postcard::to_stdvec(&old).unwrap(), bytes);
    assert_eq!(old.migrate().migrate().migrate().migrate().migrate(), current);
    // A v3 stack with a `UseNear` is not v2 data.
    let want = SlotWant { all: vec!["sit".to_owned()] };
    let mut stack = live[0].clone();
    let at = stack.clock();
    let place = Location::new(WorldspaceId::new("test.inn"), WorldPos::ORIGIN);
    stack.push(DirectiveSpec::new(DirectiveKind::UseNear { place, radius: 4.0, want }, DirectiveSource::Schedule), at, &ModernPolicy, &mut Vec::new());
    let v3 = v5_bytes(&AiSave::from_stacks(std::slice::from_ref(&stack)));
    assert!(postcard::from_bytes::<v2::AiSave>(&v3).is_err());
}

/// `AI27a`: `Ambient` is appended, so a v3 section's bytes are a v4 section's bytes for the same
/// stacks; the typed step maps every source to its own, and a v4 `Ambient` entry is not v3 data.
#[test]
fn a_v3_section_migrates_unchanged_and_its_bytes_are_v4s() {
    use crate::save::legacy::v3;
    let live = world();
    let current = AiSave::from_stacks(&live);
    let bytes = v5_bytes(&current);
    let old = postcard::from_bytes::<v3::AiSave>(&bytes).unwrap();
    assert_eq!(postcard::to_stdvec(&old).unwrap(), bytes);
    assert_eq!(old.migrate().migrate().migrate().migrate(), current);
    let mut stack = live[0].clone();
    let at = stack.clock();
    let porch = Location::new(WorldspaceId::new("test.porch"), WorldPos::ORIGIN);
    stack.push(DirectiveSpec::new(DirectiveKind::StayNear { home: porch, radius: 1.5 }, DirectiveSource::Ambient), at, &ModernPolicy, &mut Vec::new());
    let v4 = v5_bytes(&AiSave::from_stacks(std::slice::from_ref(&stack)));
    assert!(postcard::from_bytes::<v3::AiSave>(&v4).is_err());
    let back = postcard::from_bytes::<save::legacy::v5::AiSave>(&v4).unwrap().migrate().migrate();
    assert_eq!(back.into_stacks().unwrap(), [stack]);
}

/// `AI20b`: `Reaction` and `Investigate` are appended, so a v4 section's bytes are a v5 section's bytes for the
/// same stacks; the typed step maps every source and kind to its own, and a v5 investigation is not v4 data.
#[test]
fn a_v4_section_migrates_unchanged_and_its_bytes_are_v5s() {
    use crate::save::legacy::v4;
    let live = world();
    let current = AiSave::from_stacks(&live);
    let bytes = v5_bytes(&current);
    let old = postcard::from_bytes::<v4::AiSave>(&bytes).unwrap();
    assert_eq!(postcard::to_stdvec(&old).unwrap(), bytes);
    assert_eq!(old.migrate().migrate().migrate(), current);
    for (kind, source) in [
        (DirectiveKind::Investigate(Location::new(WorldspaceId::new("test.yard"), WorldPos::ORIGIN)), DirectiveSource::Schedule),
        (DirectiveKind::Custom(RecordId::new("look")), DirectiveSource::Reaction),
    ] {
        let mut stack = live[0].clone();
        let at = stack.clock();
        stack.push(DirectiveSpec::new(kind, source), at, &ModernPolicy, &mut Vec::new());
        let v5 = v5_bytes(&AiSave::from_stacks(std::slice::from_ref(&stack)));
        assert!(postcard::from_bytes::<v4::AiSave>(&v5).is_err());
        let back = postcard::from_bytes::<save::legacy::v5::AiSave>(&v5).unwrap().migrate().migrate();
        assert_eq!(back.into_stacks().unwrap(), [stack]);
    }
}

/// LF-3: `Do` is appended, so a v6 section's bytes are a v7 section's bytes for the same stacks; the typed step keeps
/// everything, and a v7 `Do` is not v6 data but comes back with what it is at.
#[test]
fn a_v6_section_migrates_unchanged_and_v7_keeps_what_an_actor_is_at() {
    use crate::save::legacy::v6;
    use sf_ids::GameInstant;
    let live = world();
    let current = AiSave::from_parts(&live, states());
    let bytes = postcard::to_stdvec(&current).unwrap();
    let old = postcard::from_bytes::<v6::AiSave>(&bytes).unwrap();
    assert_eq!(postcard::to_stdvec(&old).unwrap(), bytes);
    assert_eq!(old.migrate(), current);

    let mut d = DoNear::new(place("reef"), 8.0, "toil", Some("mend"));
    d.doing = Some(Doing { area: "loft".into(), offer: "tar".into(), activity: "mend.hull".into(), since: GameInstant(7), until: Some(GameInstant(99)) });
    d.resting = vec![Rest { area: "loft".into(), activity: "mend.net".into(), until: GameInstant(50) }];
    d.look_at = GameInstant(3);
    let mut stack = live[0].clone();
    let at = stack.clock();
    stack.push(DirectiveSpec::new(DirectiveKind::Do(Box::new(d)), DirectiveSource::Schedule), at, &ModernPolicy, &mut Vec::new());
    let v7 = postcard::to_stdvec(&AiSave::from_stacks(std::slice::from_ref(&stack))).unwrap();
    assert!(postcard::from_bytes::<v6::AiSave>(&v7).is_err());
    assert_eq!(postcard::from_bytes::<AiSave>(&v7).unwrap().into_stacks().unwrap(), [stack]);
}

/// clock.md / ai-as-built "AI5 Clock": the tick's `now` is the saved world clock rounded down,
/// so a directive timer keeps running across a save and load and expires at its exact minute.
#[test]
fn a_directive_timer_advances_across_a_load_on_the_world_clock() {
    use core::time::Duration;
    use sf_ids::clock::MS_PER_MINUTE;
    use sf_ids::{GameClock, GameInstant};
    let policy = ModernPolicy;
    let mut events = Vec::new();
    // 10:00 plus 30 game seconds: rounds down to minute 600.
    let mut clock = GameClock::new(GameInstant(600 * MS_PER_MINUTE + 30_000), 30.0);
    let mut stack = DirectiveStack::new(GUARD, GameTime::from(clock.now));
    let wait = DirectiveSpec::new(DirectiveKind::Custom(RecordId::new("wait")), DirectiveSource::Quest).limit(Limit::For { minutes: 2 });
    let id = stack.push(wait, GameTime::from(clock.now), &policy, &mut events);
    assert_eq!(stack.clock(), t(600));

    // Save both at one tick boundary, load them back.
    let saved_clock = postcard::to_allocvec(&clock).unwrap();
    let saved_stack = postcard::to_allocvec(&stack.to_saved()).unwrap();
    clock = postcard::from_bytes(&saved_clock).unwrap();
    let mut stack = DirectiveStack::from_saved(GUARD, postcard::from_bytes(&saved_stack).unwrap()).unwrap();
    assert_eq!(GameTime::from(clock.now), t(600), "the loaded clock is not behind the stack");

    // 64 Hz fixed ticks at x30 (468.75 game ms each): the timer ends at minute 602, not before.
    let tick = Duration::from_micros(15_625);
    let mut ticks = 0;
    while events.iter().all(|e: &DirectiveDone| e.id != id) {
        clock.advance(tick);
        stack.advance(GameTime::from(clock.now), &policy, &mut events);
        ticks += 1;
        assert!(ticks < 1000, "the timer never fired");
    }
    let done = events.iter().find(|e| e.id == id).unwrap();
    assert_eq!((done.end, done.at), (DirectiveEnd::Expired, t(602)));
    // 90 game seconds from 10:00:30 to 10:02:00 = 192 ticks of 468.75 ms.
    assert_eq!(ticks, 192);
    assert_eq!(clock.now.minutes(), 602);
}
