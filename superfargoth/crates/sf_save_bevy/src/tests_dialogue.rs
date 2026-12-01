//! `sf/dialogue` (dialogue-rules.md "Co-op, determinism, saves"), through the real section codec:
//! dialogue memory saves its stamps as ages and loads them rebased onto the loading session's
//! tick, re-saving the same bytes; a save from before the section loads an empty memory and an
//! empty memory writes no section; a newer `sf/dialogue` is refused before anything applies. The
//! shape golden is `tests/shapes/sf.dialogue.v1.json` (`tests_formats.rs`).

use sf_rpg::ActorKey;
use sf_rpg::rules::{
    DIALOGUE_SECTION, DialogueMemory, DialogueMemorySave, DialogueTick, FactValue, MemScope, MemScopeKey, MemoryView,
};
use sf_rpg::rules::{FollowUp, FollowWho};
use sf_rpg::walk::{WALKTALK_SECTION, WalkSave, WalkState, WalkTalksSave};
use sf_rpg::{ConversationCtx, DialogueSession, PlayerId, RecordId, ShownLine};
use sf_save::{SaveFile, SectionFlags};

use crate::sections;
use crate::tests::{DIALOGUE_PARAMS, Dialogue, HERO, WalkTalks, app, load, new_game, play, save, wire, with_extra};
use crate::{LoadError, LoadRequest, MigrateError, SaveRequest};

const GUARD: ActorKey = ActorKey(0x0bad_cafe_0000_0000_0000_0000_0000_0007);

/// A guard who said "halt" (once per player, stamped) and remembers warning the player.
fn memory_at(tick: u64) -> Dialogue {
    let seed = DialogueMemorySave {
        once: vec![(MemScopeKey::Player(HERO), RecordId::new("halt"))],
        last: vec![(MemScopeKey::Speaker(GUARD), RecordId::new("halt"), 0)],
        facts: vec![(MemScopeKey::Speaker(GUARD), "warned".to_owned(), 1, Some(600))],
    };
    let mut mem = DialogueMemory::restore(&seed, DialogueTick(1_000), DIALOGUE_PARAMS);
    mem.bind_player(PlayerId::HOST, HERO);
    Dialogue { mem, tick: DialogueTick(tick) }
}

#[test]
fn dialogue_memory_round_trips_as_ages() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, y) = new_game(dir.path());
    play(&mut a, &y);
    a.world_mut().insert_resource(memory_at(1_300));
    let first = save(&mut a, SaveRequest::quick());
    let f = SaveFile::open(std::fs::read(&first.path).unwrap()).unwrap();
    let key = sections::key(sections::DIALOGUE);
    assert_eq!(key.to_string(), DIALOGUE_SECTION);
    assert_eq!(f.entry(&key).unwrap().version, sections::DIALOGUE_VERSION);

    // A new session at tick 5 loads the memory 300 ticks old, with 300 ticks left on the fact.
    let (mut b, _) = new_game(dir.path());
    b.world_mut().resource_mut::<Dialogue>().tick = DialogueTick(5);
    load(&mut b, LoadRequest::path(&first.path)).unwrap();
    let mut loaded = b.world().resource::<Dialogue>().clone();
    loaded.mem.bind_player(PlayerId::HOST, HERO);
    let halt = RecordId::new("halt");
    let guard = MemScope::Speaker(GUARD);
    assert_eq!(loaded.tick, DialogueTick(5));
    assert_eq!(loaded.mem.fired_ago(&halt, guard, DialogueTick(5)), Some(300));
    assert_eq!(loaded.mem.fact(guard, "warned", DialogueTick(304)), FactValue::Int(1));
    assert_eq!(loaded.mem.fact(guard, "warned", DialogueTick(305)), FactValue::Missing);
    assert!(loaded.mem.once_spent(&halt, MemScope::Player(PlayerId::HOST)));

    // Same ages at its own tick: the same section bytes.
    let again = save(&mut b, SaveRequest::quick());
    let raw = |p: &std::path::Path| SaveFile::open(std::fs::read(p).unwrap()).unwrap().raw(&key).unwrap();
    assert_eq!(raw(&again.path), raw(&first.path));
}

#[test]
fn a_save_from_before_the_section_loads_an_empty_memory() {
    let dir = tempfile::tempdir().unwrap();
    let s2 = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/s2.sfsave");
    let f = SaveFile::open(std::fs::read(&s2).unwrap()).unwrap();
    assert!(f.entry(&sections::key(sections::DIALOGUE)).is_none());
    let mut b = app(dir.path(), false);
    wire(&mut b);
    b.world_mut().insert_resource(memory_at(1_300));
    let report = load(&mut b, LoadRequest::path(&s2)).unwrap();
    assert!(report.dormant.is_empty(), "{report:?}");
    assert!(b.world().resource::<Dialogue>().mem.is_empty(), "full replace: nothing remembered");
    let again = save(&mut b, SaveRequest::quick());
    assert!(
        SaveFile::open(std::fs::read(&again.path).unwrap()).unwrap().entry(&sections::key(sections::DIALOGUE)).is_none(),
        "an empty memory writes no section"
    );
}

#[test]
fn a_newer_sf_dialogue_is_refused_before_anything_applies() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    let base = save(&mut a, SaveRequest::quick());
    let (mut b, _) = new_game(dir.path());
    b.world_mut().insert_resource(memory_at(1_300));
    let before = b.world().resource::<Dialogue>().clone();
    let key = sections::key(sections::DIALOGUE);
    let newer = with_extra(&base.path, &[(key.clone(), sections::DIALOGUE_VERSION + 1, SectionFlags::NONE, vec![0])]);
    let err = load(&mut b, LoadRequest::path(&newer)).unwrap_err();
    assert_eq!(
        err,
        LoadError::Migrate(MigrateError::TooNew { key, version: sections::DIALOGUE_VERSION + 1, current: sections::DIALOGUE_VERSION })
    );
    assert!(err.to_string().contains("sf/dialogue"), "{err}");
    assert_eq!(*b.world().resource::<Dialogue>(), before);
}

/// A guide's walking talk, paused 120 ticks ago, one line in.
fn walk_talks() -> WalkTalks {
    WalkTalks(WalkTalksSave {
        talks: vec![WalkSave {
            speaker: GUARD,
            player: HERO,
            pause_m: 12.0,
            resume_m: 6.0,
            history: vec![ShownLine { topic: RecordId::new("tour"), response: RecordId::new("w1"), text: "This way.".into() }],
            next: Some(FollowUp { concept: RecordId::new("walk.t2"), delay_ticks: 0, who: FollowWho::Speaker }),
            played: 1,
            paused_age: 120,
        }],
    })
}

/// `sf/walktalk` through the real codec: a paused talk round trips (same bytes on re-save) and
/// restores paused at its unplayed step; a save without the section loads none, and no open talk
/// writes no section. The shape golden is `tests/shapes/sf.walktalk.v1.json`.
#[test]
fn a_paused_walking_talk_round_trips_and_loads_paused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, y) = new_game(dir.path());
    play(&mut a, &y);
    a.world_mut().insert_resource(walk_talks());
    let first = save(&mut a, SaveRequest::quick());
    let key = sections::key(sections::WALKTALK);
    assert_eq!(key.to_string(), WALKTALK_SECTION);
    let f = SaveFile::open(std::fs::read(&first.path).unwrap()).unwrap();
    assert_eq!(f.entry(&key).unwrap().version, sections::WALKTALK_VERSION);

    let (mut b, _) = new_game(dir.path());
    load(&mut b, LoadRequest::path(&first.path)).unwrap();
    let loaded = b.world().resource::<WalkTalks>().clone();
    assert_eq!(loaded, walk_talks());
    let ctx = ConversationCtx { player: PlayerId::HOST, speaker: GUARD, speaker_base: RecordId::new("guide"), choice: None };
    let session = DialogueSession::restore_walking(&loaded.0.talks[0], ctx, DialogueTick(1_000));
    assert_eq!(session.walk().unwrap().state, WalkState::Paused { since: DialogueTick(880), host: false });
    assert_eq!(session.walk().unwrap().next, walk_talks().0.talks[0].next);
    let again = save(&mut b, SaveRequest::quick());
    let raw = |p: &std::path::Path| SaveFile::open(std::fs::read(p).unwrap()).unwrap().raw(&key).unwrap();
    assert_eq!(raw(&again.path), raw(&first.path));
}

#[test]
fn a_save_without_sf_walktalk_loads_no_walking_talk() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    let none = save(&mut a, SaveRequest::quick());
    let key = sections::key(sections::WALKTALK);
    assert!(SaveFile::open(std::fs::read(&none.path).unwrap()).unwrap().entry(&key).is_none(), "no open talk, no section");
    let (mut b, _) = new_game(dir.path());
    b.world_mut().insert_resource(walk_talks());
    load(&mut b, LoadRequest::path(&none.path)).unwrap();
    assert!(b.world().resource::<WalkTalks>().0.is_empty(), "full replace: no walking talk");
}
