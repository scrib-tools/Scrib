//! `sf/ai` (ai.md "Build plan" AI5: "round trip; old saves load"), through the real section
//! codec: several actors' directive stacks save and load byte-identically and carry on
//! identically; a save from before AI5 loads with no AI state; a newer `sf/ai` and a stack that
//! breaks its invariants are refused, naming the section, before anything applies; a v1 section
//! (`MA22b`) loads with its stacks and no tier-0 states; a v2 one (`AI14b`, before `UseNear`)
//! loads unchanged. The shape goldens are `tests/shapes/sf.ai.v3.json` and the frozen
//! `sf.ai.v1.json` and `sf.ai.v2.json` (`tests_formats.rs`).

use sf_ai::{
    ActorKey, AiSave, DirectiveId, DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, GameTime, Limit,
    ModernPolicy, Serving,
};
use sf_records::RecordId;
use sf_save::{SaveFile, SectionFlags};
use sf_world::{Location, PlacementId, WorldspaceId};

use crate::sections;
use crate::tests::{Ai, app, load, new_game, play, save, state, wire, with_extra};
use crate::{LoadError, LoadRequest, MigrateError, SaveRequest};

const GUARD: ActorKey = ActorKey(0x0bad_cafe_0000_0000_0000_0000_0000_0001);
const TRADER: ActorKey = ActorKey(0x42);
/// A spawned actor: its key is a spawn id from the saved overlay counter.
const SPAWNED: ActorKey = ActorKey(u128::MAX - 7);

fn t(minutes: u32) -> GameTime {
    GameTime { day: minutes / 1440, minute: u16::try_from(minutes % 1440).unwrap() }
}

fn at(ws: &str) -> Location {
    Location::new(WorldspaceId::new(ws), sf_coords::WorldPos::new(glam::IVec3::new(2, 0, -1), glam::Vec3::new(1.5, 0.25, -30.0)))
}

/// Three actors: every kind, both limits, a named served directive and id gaps; a suspended
/// repeat; an emptied stack whose id sequence moved on.
fn stacks() -> Vec<DirectiveStack> {
    let p = ModernPolicy;
    let mut ev = Vec::new();
    let mut guard = DirectiveStack::new(GUARD, t(600));
    let kinds = [
        DirectiveKind::StayNear { home: at("town"), radius: 6.5 },
        DirectiveKind::GoTo(at("mine")),
        DirectiveKind::Follow(TRADER),
        DirectiveKind::Escort { who: TRADER, to: at("fort") },
        DirectiveKind::Use(PlacementId(0x1234_5678_9abc)),
        DirectiveKind::Fight(SPAWNED),
        DirectiveKind::Custom(RecordId::new("sweep_floor")),
    ];
    for (i, kind) in kinds.into_iter().enumerate() {
        let n = u32::try_from(i).unwrap();
        let limit = if i % 2 == 0 { Limit::For { minutes: 120 + n } } else { Limit::Until(t(2000 + n)) };
        let source = [DirectiveSource::Record, DirectiveSource::Script, DirectiveSource::Quest][i % 3];
        guard.push(DirectiveSpec::new(kind, source).priority(u8::try_from(i).unwrap()).limit(limit).origin("q_guard"), t(600), &p, &mut ev);
    }
    guard.finish(DirectiveId(2), t(605), &p, &mut ev);
    guard.cancel(DirectiveId(4), t(606), &p, &mut ev);
    guard.serve(Serving::Directive(DirectiveId(3)), t(610), &p, &mut ev);
    guard.advance(t(640), &p, &mut ev);

    let mut trader = DirectiveStack::new(TRADER, t(0));
    let wander = DirectiveSpec::new(DirectiveKind::Custom(RecordId::new("wander")), DirectiveSource::Record).repeating();
    trader.push(wander.limit(Limit::For { minutes: 45 }), t(0), &p, &mut ev);
    trader.advance(t(100), &p, &mut ev);
    trader.serve(Serving::Suspended, t(100), &p, &mut ev);

    let mut spawned = DirectiveStack::new(SPAWNED, t(500));
    let id = spawned.push(DirectiveSpec::new(DirectiveKind::Follow(GUARD), DirectiveSource::Script), t(500), &p, &mut ev);
    spawned.finish(id, t(501), &p, &mut ev);
    vec![guard, trader, spawned]
}

/// Pushes, serves and advances every stack the same way; returns the events.
fn future(stacks: &mut [DirectiveStack]) -> Vec<sf_ai::DirectiveDone> {
    let mut ev = Vec::new();
    for s in stacks {
        let next = s.next_id();
        let id = s.push(DirectiveSpec::new(DirectiveKind::GoTo(at("inn")), DirectiveSource::Schedule).limit(Limit::Until(t(900))), t(700), &ModernPolicy, &mut ev);
        assert_eq!(id, next);
        s.serve(Serving::Top, t(710), &ModernPolicy, &mut ev);
        s.advance(t(5000), &ModernPolicy, &mut ev);
    }
    ev
}

#[test]
fn ai_stacks_round_trip_through_the_section_codec_and_carry_on_identically() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, y) = new_game(dir.path());
    play(&mut a, &y);
    let live = stacks();
    a.world_mut().resource_mut::<Ai>().0 = AiSave::from_stacks(&live);
    let first = save(&mut a, SaveRequest::quick());
    let f = SaveFile::open(std::fs::read(&first.path).unwrap()).unwrap();
    assert_eq!(f.entry(&sections::key(sections::AI)).unwrap().version, sections::AI_VERSION);
    assert_eq!(sections::key(sections::AI).to_string(), sf_ai::AI_SECTION);

    // A fresh game loads the same state, and re-saves the same section bytes.
    let (mut b, _) = new_game(dir.path());
    load(&mut b, LoadRequest::path(&first.path)).unwrap();
    assert_eq!(state(&b), state(&a));
    let again = save(&mut b, SaveRequest::quick());
    let raw = |p: &std::path::Path| SaveFile::open(std::fs::read(p).unwrap()).unwrap().raw(&sections::key(sections::AI)).unwrap();
    assert_eq!(raw(&again.path), raw(&first.path));

    // The loaded stacks behave like the saved ones: next ids, expiries, `done(id)`.
    let mut loaded = b.world().resource::<Ai>().0.clone().into_stacks().unwrap();
    let mut original = live;
    original.sort_by_key(DirectiveStack::actor);
    assert_eq!(loaded, original);
    let events = future(&mut original);
    assert_eq!(future(&mut loaded), events);
    assert!(events.len() > 3, "{events:?}");
    assert_eq!(loaded, original);
}

#[test]
fn a_save_from_before_ai5_loads_with_no_ai_state() {
    let dir = tempfile::tempdir().unwrap();
    // The released S2 golden (written before `sf/ai` existed).
    let s2 = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/s2.sfsave");
    let f = SaveFile::open(std::fs::read(&s2).unwrap()).unwrap();
    assert!(f.entry(&sections::key(sections::AI)).is_none());
    let mut b = app(dir.path(), false);
    wire(&mut b);
    b.world_mut().resource_mut::<Ai>().0 = AiSave::from_stacks(&stacks());
    let report = load(&mut b, LoadRequest::path(&s2)).unwrap();
    assert!(report.dormant.is_empty(), "{report:?}");
    // Full replace: the actors start from their record defaults (no saved stacks).
    assert_eq!(b.world().resource::<Ai>().0, AiSave::default());
    // And a world without AI state writes no `sf/ai`.
    let again = save(&mut b, SaveRequest::quick());
    assert!(SaveFile::open(std::fs::read(&again.path).unwrap()).unwrap().entry(&sections::key(sections::AI)).is_none());
}

#[test]
fn a_newer_or_broken_sf_ai_is_refused_before_anything_applies() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    let base = save(&mut a, SaveRequest::quick());
    let (mut b, _) = new_game(dir.path());
    b.world_mut().resource_mut::<Ai>().0 = AiSave::from_stacks(&stacks());
    let before = state(&b);
    let key = sections::key(sections::AI);

    let newer = with_extra(&base.path, &[(key.clone(), sections::AI_VERSION + 1, SectionFlags::NONE, vec![0])]);
    let err = load(&mut b, LoadRequest::path(&newer)).unwrap_err();
    assert_eq!(err, LoadError::Migrate(MigrateError::TooNew { key: key.clone(), version: sections::AI_VERSION + 1, current: sections::AI_VERSION }));
    assert!(err.to_string().contains("sf/ai"), "{err}");
    assert_eq!(state(&b), before);

    // A stack whose entries the id sequence never issued (corrupt or forged).
    let mut bad = AiSave::from_stacks(&stacks());
    bad.actors.get_mut(&GUARD).unwrap().directives.as_mut().unwrap().next_id = 1;
    let broken = with_extra(&base.path, &[(key.clone(), sections::AI_VERSION, SectionFlags::NONE, sf_save::encode(&bad))]);
    let err = load(&mut b, LoadRequest::path(&broken)).unwrap_err();
    assert!(
        matches!(&err, LoadError::Check { key: k, message } if *k == key && message.contains(&format!("actor {:032x}", GUARD.0))),
        "{err}"
    );
    assert_eq!(state(&b), before);
}

/// `MA22b`: a save written with `sf/ai` v1 (stacks only) migrates through the typed step and loads
/// every stack exactly, with no tier-0 state; the re-save writes v2.
#[test]
fn a_v1_sf_ai_loads_its_stacks_through_the_step_with_no_tier_zero_states() {
    use sf_ai::save::legacy::v1;
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    let base = save(&mut a, SaveRequest::quick());
    let key = sections::key(sections::AI);
    assert!(SaveFile::open(std::fs::read(&base.path).unwrap()).unwrap().entry(&key).is_none());
    let live = stacks();
    let old = v1::AiSave { actors: live.iter().map(|s| (s.actor(), v1::ActorSave { directives: frozen(s.to_saved()) })).collect() };
    let path = with_extra(&base.path, &[(key.clone(), 1, SectionFlags::NONE, sf_save::encode(&old))]);

    let (mut b, _) = new_game(dir.path());
    let report = load(&mut b, LoadRequest::path(&path)).unwrap();
    assert_eq!(report.migrated, [(key.clone(), 1, sections::AI_VERSION)]);
    let got = b.world().resource::<Ai>().0.clone();
    assert!(got.actors.values().all(|a| a.logical.is_none()), "{got:?}");
    let mut original = live;
    original.sort_by_key(DirectiveStack::actor);
    assert_eq!(got.into_stacks().unwrap(), original);
    let again = save(&mut b, SaveRequest::quick());
    assert_eq!(SaveFile::open(std::fs::read(&again.path).unwrap()).unwrap().entry(&key).unwrap().version, sections::AI_VERSION);
}

/// A live stack in v2's frozen form (the test stacks hold no `UseNear`).
fn frozen(s: sf_ai::SavedStack) -> sf_ai::save::legacy::v2::SavedStack {
    use sf_ai::save::legacy::v2;
    let kind = |k: DirectiveKind| match k {
        DirectiveKind::StayNear { home, radius } => v2::DirectiveKind::StayNear { home, radius },
        DirectiveKind::GoTo(to) => v2::DirectiveKind::GoTo(to),
        DirectiveKind::Follow(who) => v2::DirectiveKind::Follow(who),
        DirectiveKind::Escort { who, to } => v2::DirectiveKind::Escort { who, to },
        DirectiveKind::Use(id) => v2::DirectiveKind::Use(id),
        DirectiveKind::Fight(who) => v2::DirectiveKind::Fight(who),
        DirectiveKind::Custom(id) => v2::DirectiveKind::Custom(id),
        DirectiveKind::UseNear { .. } => panic!("no UseNear in v2"),
        DirectiveKind::Investigate(_) => panic!("no Investigate in v2"),
        DirectiveKind::Do(_) => panic!("no Do in v2"),
    };
    let entries = s
        .entries
        .into_iter()
        .map(|d| v2::Directive {
            id: d.id,
            spec: v2::DirectiveSpec {
                kind: kind(d.spec.kind),
                source: frozen_source(d.spec.source),
                priority: d.spec.priority,
                repeat: d.spec.repeat,
                limit: d.spec.limit,
                origin: d.spec.origin,
            },
            served: d.served,
        })
        .collect();
    v2::SavedStack { entries, next_id: s.next_id, clock: s.clock, serving: s.serving }
}

/// `AI14b`: a v2 `sf/ai` (before `UseNear`) loads every stack and tier-0 state as it was; the
/// re-save writes v3.
#[test]
fn a_v2_sf_ai_loads_unchanged_through_the_step() {
    use sf_ai::save::legacy::v2;
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    let base = save(&mut a, SaveRequest::quick());
    let key = sections::key(sections::AI);
    let live = stacks();
    let old = v2::AiSave {
        actors: live.iter().map(|s| (s.actor(), v2::ActorSave { directives: Some(frozen(s.to_saved())), logical: None })).collect(),
    };
    let path = with_extra(&base.path, &[(key.clone(), 2, SectionFlags::NONE, sf_save::encode(&old))]);
    let (mut b, _) = new_game(dir.path());
    let report = load(&mut b, LoadRequest::path(&path)).unwrap();
    assert_eq!(report.migrated, [(key.clone(), 2, sections::AI_VERSION)]);
    let mut original = live;
    original.sort_by_key(DirectiveStack::actor);
    assert_eq!(b.world().resource::<Ai>().0.clone().into_stacks().unwrap(), original);
    let again = save(&mut b, SaveRequest::quick());
    assert_eq!(SaveFile::open(std::fs::read(&again.path).unwrap()).unwrap().entry(&key).unwrap().version, sections::AI_VERSION);
}

/// A live source in v3's frozen form (the test stacks hold no `Ambient`).
fn frozen_source(s: DirectiveSource) -> sf_ai::save::legacy::v3::DirectiveSource {
    use sf_ai::save::legacy::v3::DirectiveSource as V3;
    match s {
        DirectiveSource::Record => V3::Record,
        DirectiveSource::Schedule => V3::Schedule,
        DirectiveSource::Memory => V3::Memory,
        DirectiveSource::Script => V3::Script,
        DirectiveSource::Quest => V3::Quest,
        DirectiveSource::Ambient => panic!("no Ambient in v3"),
        DirectiveSource::Reaction => panic!("no Reaction in v3"),
    }
}

/// A live stack in v3's frozen form.
fn frozen_v3(s: sf_ai::SavedStack) -> sf_ai::save::legacy::v3::SavedStack {
    use sf_ai::save::legacy::v3;
    let entries = s
        .entries
        .into_iter()
        .map(|d| v3::Directive {
            id: d.id,
            spec: v3::DirectiveSpec {
                kind: frozen_kind_v4(d.spec.kind),
                source: frozen_source(d.spec.source),
                priority: d.spec.priority,
                repeat: d.spec.repeat,
                limit: d.spec.limit,
                origin: d.spec.origin,
            },
            served: d.served,
        })
        .collect();
    v3::SavedStack { entries, next_id: s.next_id, clock: s.clock, serving: s.serving }
}

/// `AI27a`: a v3 `sf/ai` (before the `ambient` source) loads every stack as it was; the re-save
/// writes v4, and an `Ambient` directive pushed after the load survives a save and load.
#[test]
fn a_v3_sf_ai_loads_unchanged_through_the_step_and_v4_keeps_ambient() {
    use sf_ai::save::legacy::v3;
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    let base = save(&mut a, SaveRequest::quick());
    let key = sections::key(sections::AI);
    let live = stacks();
    let old = v3::AiSave {
        actors: live.iter().map(|s| (s.actor(), v3::ActorSave { directives: Some(frozen_v3(s.to_saved())), logical: None })).collect(),
    };
    let path = with_extra(&base.path, &[(key.clone(), 3, SectionFlags::NONE, sf_save::encode(&old))]);
    let (mut b, _) = new_game(dir.path());
    let report = load(&mut b, LoadRequest::path(&path)).unwrap();
    assert_eq!(report.migrated, [(key.clone(), 3, sections::AI_VERSION)]);
    let mut original = live;
    original.sort_by_key(DirectiveStack::actor);
    let mut got = b.world().resource::<Ai>().0.clone().into_stacks().unwrap();
    assert_eq!(got, original);

    let shelter = DirectiveSpec::new(DirectiveKind::StayNear { home: at("porch"), radius: 1.5 }, DirectiveSource::Ambient);
    got[0].push(shelter.clone(), t(700), &ModernPolicy, &mut Vec::new());
    b.world_mut().resource_mut::<Ai>().0 = AiSave::from_stacks(&got);
    let again = save(&mut b, SaveRequest::quick());
    assert_eq!(SaveFile::open(std::fs::read(&again.path).unwrap()).unwrap().entry(&key).unwrap().version, sections::AI_VERSION);
    let (mut c, _) = new_game(dir.path());
    let report = load(&mut c, LoadRequest::path(&again.path)).unwrap();
    assert!(report.migrated.is_empty(), "{:?}", report.migrated);
    let back = c.world().resource::<Ai>().0.clone().into_stacks().unwrap();
    assert_eq!(back, got);
    assert!(back[0].iter().any(|d| d.spec == shelter), "{:?}", back[0]);
}

/// A live kind in v4's frozen form (the test stacks hold no `Investigate`).
fn frozen_kind_v4(k: DirectiveKind) -> sf_ai::save::legacy::v4::DirectiveKind {
    use sf_ai::save::legacy::v4::DirectiveKind as V4;
    match k {
        DirectiveKind::StayNear { home, radius } => V4::StayNear { home, radius },
        DirectiveKind::GoTo(to) => V4::GoTo(to),
        DirectiveKind::Follow(who) => V4::Follow(who),
        DirectiveKind::Escort { who, to } => V4::Escort { who, to },
        DirectiveKind::Use(id) => V4::Use(id),
        DirectiveKind::Fight(who) => V4::Fight(who),
        DirectiveKind::Custom(id) => V4::Custom(id),
        DirectiveKind::UseNear { place, radius, want } => V4::UseNear { place, radius, want },
        DirectiveKind::Investigate(_) => panic!("no Investigate in v4"),
        DirectiveKind::Do(_) => panic!("no Do in v4"),
    }
}

/// A live stack in v4's frozen form (no `Reaction`, no `Investigate`).
fn frozen_v4(s: sf_ai::SavedStack) -> sf_ai::save::legacy::v4::SavedStack {
    use sf_ai::save::legacy::v4;
    let source = |s: DirectiveSource| match s {
        DirectiveSource::Record => v4::DirectiveSource::Record,
        DirectiveSource::Schedule => v4::DirectiveSource::Schedule,
        DirectiveSource::Memory => v4::DirectiveSource::Memory,
        DirectiveSource::Script => v4::DirectiveSource::Script,
        DirectiveSource::Quest => v4::DirectiveSource::Quest,
        DirectiveSource::Ambient => v4::DirectiveSource::Ambient,
        DirectiveSource::Reaction => panic!("no Reaction in v4"),
    };
    let entries = s
        .entries
        .into_iter()
        .map(|d| v4::Directive {
            id: d.id,
            spec: v4::DirectiveSpec {
                kind: frozen_kind_v4(d.spec.kind),
                source: source(d.spec.source),
                priority: d.spec.priority,
                repeat: d.spec.repeat,
                limit: d.spec.limit,
                origin: d.spec.origin,
            },
            served: d.served,
        })
        .collect();
    v4::SavedStack { entries, next_id: s.next_id, clock: s.clock, serving: s.serving }
}

/// `AI20b`: a v4 `sf/ai` (before the `reaction` source and `Investigate`) loads every stack as it was; the
/// re-save writes v5, and a reaction investigation pushed after the load survives a save and load.
#[test]
fn a_v4_sf_ai_loads_unchanged_through_the_step_and_v5_keeps_an_investigation() {
    use sf_ai::save::legacy::v4;
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    let base = save(&mut a, SaveRequest::quick());
    let key = sections::key(sections::AI);
    let live = stacks();
    let old = v4::AiSave {
        actors: live.iter().map(|s| (s.actor(), v4::ActorSave { directives: Some(frozen_v4(s.to_saved())), logical: None })).collect(),
    };
    let path = with_extra(&base.path, &[(key.clone(), 4, SectionFlags::NONE, sf_save::encode(&old))]);
    let (mut b, _) = new_game(dir.path());
    let report = load(&mut b, LoadRequest::path(&path)).unwrap();
    assert_eq!(report.migrated, [(key.clone(), 4, sections::AI_VERSION)]);
    let mut original = live;
    original.sort_by_key(DirectiveStack::actor);
    let mut got = b.world().resource::<Ai>().0.clone().into_stacks().unwrap();
    assert_eq!(got, original);

    let look = DirectiveSpec::new(DirectiveKind::Investigate(at("yard")), DirectiveSource::Reaction).limit(Limit::For { minutes: 10 });
    got[0].push(look.clone(), t(700), &ModernPolicy, &mut Vec::new());
    b.world_mut().resource_mut::<Ai>().0 = AiSave::from_stacks(&got);
    let again = save(&mut b, SaveRequest::quick());
    let (mut c, _) = new_game(dir.path());
    let report = load(&mut c, LoadRequest::path(&again.path)).unwrap();
    assert!(report.migrated.is_empty(), "{:?}", report.migrated);
    let back = c.world().resource::<Ai>().0.clone().into_stacks().unwrap();
    assert_eq!(back, got);
    assert!(back[0].iter().any(|d| d.spec == look), "{:?}", back[0]);
}

/// `AI15a`: a v5 `sf/ai` (before hostilities) loads every stack as it was with no one hostile; the re-save writes
/// v6, and hostilities set after the load (a hit player, an ally's call) survive a save and load exactly.
#[test]
fn a_v5_sf_ai_loads_unchanged_through_the_step_and_v6_keeps_hostilities() {
    use sf_ai::save::legacy::v5;
    use sf_ai::{CombatConfig, HostileReason, Hostilities, PerceptClock, PerceptTarget};
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    let base = save(&mut a, SaveRequest::quick());
    let key = sections::key(sections::AI);
    let live = stacks();
    let old = v5::AiSave {
        actors: live.iter().map(|s| (s.actor(), v5::ActorSave { directives: Some(frozen_v4(s.to_saved()).into()), logical: None })).collect(),
    };
    let path = with_extra(&base.path, &[(key.clone(), 5, SectionFlags::NONE, sf_save::encode(&old))]);
    let (mut b, _) = new_game(dir.path());
    let report = load(&mut b, LoadRequest::path(&path)).unwrap();
    assert_eq!(report.migrated, [(key.clone(), 5, sections::AI_VERSION)]);
    let got = b.world().resource::<Ai>().0.clone();
    assert_eq!(got.combat().count(), 0);
    let mut original = live;
    original.sort_by_key(DirectiveStack::actor);
    assert_eq!(got.clone().into_stacks().unwrap(), original);

    let cfg = CombatConfig::default();
    let mut h = Hostilities::default();
    h.hit(PerceptTarget::Player(sf_ids::PlayerKey(1)), 0.4, PerceptClock::new(30, 0.1), &cfg);
    h.add(PerceptTarget::Actor(TRADER), HostileReason::AllyCalled { by: SPAWNED }, PerceptClock::new(31, 0.1), &cfg);
    b.world_mut().resource_mut::<Ai>().0 = got.with_combat([(GUARD, h.clone())]);
    let again = save(&mut b, SaveRequest::quick());
    let (mut c, _) = new_game(dir.path());
    let report = load(&mut c, LoadRequest::path(&again.path)).unwrap();
    assert!(report.migrated.is_empty(), "{:?}", report.migrated);
    let back = c.world().resource::<Ai>().0.clone();
    assert_eq!(back.combat().collect::<Vec<_>>(), [(GUARD, &h)]);
    assert_eq!(back.into_stacks().unwrap(), original);
}

/// LF-3: a v6 `sf/ai` (before `Do`) loads every stack as it was; the re-save writes v7, and a `Do` with what its actor is
/// at survives a save and load.
#[test]
fn a_v6_sf_ai_loads_unchanged_through_the_step_and_v7_keeps_what_an_actor_is_at() {
    use sf_ai::save::legacy::v6;
    use sf_ai::{DoNear, Doing};
    use sf_ids::GameInstant;
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    let base = save(&mut a, SaveRequest::quick());
    let key = sections::key(sections::AI);
    let live = stacks();
    let old = v6::AiSave {
        actors: live
            .iter()
            .map(|s| (s.actor(), v6::ActorSave { directives: Some(frozen_v4(s.to_saved()).into()), logical: None, combat: None }))
            .collect(),
    };
    let path = with_extra(&base.path, &[(key.clone(), 6, SectionFlags::NONE, sf_save::encode(&old))]);
    let (mut b, _) = new_game(dir.path());
    let report = load(&mut b, LoadRequest::path(&path)).unwrap();
    assert_eq!(report.migrated, [(key.clone(), 6, sections::AI_VERSION)]);
    let mut original = live;
    original.sort_by_key(DirectiveStack::actor);
    let mut got = b.world().resource::<Ai>().0.clone().into_stacks().unwrap();
    assert_eq!(got, original);

    let mut d = DoNear::new(at("reef"), 8.0, "toil", None);
    d.doing = Some(Doing { area: "loft".into(), offer: "tar".into(), activity: "mend.hull".into(), since: GameInstant(1), until: Some(GameInstant(9)) });
    let toil = DirectiveSpec::new(DirectiveKind::Do(Box::new(d)), DirectiveSource::Schedule).limit(Limit::Until(t(900)));
    got[0].push(toil.clone(), t(700), &ModernPolicy, &mut Vec::new());
    b.world_mut().resource_mut::<Ai>().0 = AiSave::from_stacks(&got);
    let again = save(&mut b, SaveRequest::quick());
    let (mut c, _) = new_game(dir.path());
    let report = load(&mut c, LoadRequest::path(&again.path)).unwrap();
    assert!(report.migrated.is_empty(), "{:?}", report.migrated);
    let back = c.world().resource::<Ai>().0.clone().into_stacks().unwrap();
    assert_eq!(back, got);
    assert!(back[0].iter().any(|d| d.spec == toil), "{:?}", back[0]);
}
