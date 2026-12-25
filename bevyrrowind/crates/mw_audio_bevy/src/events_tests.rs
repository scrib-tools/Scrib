//! Locks, traps, chests and raised skills are heard by their records: which cue, where, and nothing while the switch is off.

use std::sync::Arc;

use bevy_app::App;
use bevy_ecs::message::{Message, Messages};
use bevy_math::Vec3;
use bevy_transform::components::GlobalTransform;
use mw_rpg_bevy::inventory::ContainerOpened;
use sf_audio::EventSounds;
use sf_audio_bevy::{PlaySound, SoundAt};
use sf_crime::{LockOutcome, REASON_LOCKED};
use sf_crime_bevy::LockAttempted;
use sf_ids::PlayerId;
use sf_interaction_bevy::sf_interaction::TagId;
use sf_interaction_bevy::UseRefused;
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_script::Handle;
use sf_script_bevy::{Activated, Placed, ScriptPlacements};
use sf_stats_bevy::StatMessage;
use sf_world::PlacementId;

use crate::events::{EventAudio, add};

const DOOR: u128 = 7;
const BOX: u128 = 8;
const GATE: u128 = 9;
const CAM: Vec3 = Vec3::new(1.0, 1.6, 0.0);

/// Made-up things and sounds.
const RECORDS: &str = r#"[
    define(kind: "DOOR", id: "zorp_door", value: (flags: "", id: "zorp_door", name: "", mesh: "", script: "", open_sound: "", close_sound: "")),
    define(kind: "DOOR", id: "zorp_gate", value: (flags: "", id: "zorp_gate", name: "", mesh: "", script: "", open_sound: "Zorp Gate Opens", close_sound: "")),
    define(kind: "sf.audio.event", id: "locked", value: (cue: "rattle", on: { "door": "clunk", "zorp gate opens": "clang" })),
    define(kind: "sf.audio.event", id: "opened", value: (on: { "zorp_box": "creak" })),
    define(kind: "sf.audio.event", id: "lock.opened", value: (cue: "click")),
    define(kind: "sf.audio.event", id: "trap.sprung", value: (cue: "none")),
]"#;

fn app(on: bool) -> App {
    let mut db = RecordDb::new();
    sf_audio::register_kinds(&mut db).unwrap();
    mw_records::register_kinds(&mut db).unwrap();
    let source = db.add_source("made up", &[]);
    let done = apply_record_file(&mut db, source, RECORDS, RecordFormat::Ron).unwrap();
    assert!(done.errors.is_empty(), "{:?}", done.errors);
    let db = Arc::new(db);

    let mut app = App::new();
    app.add_plugins(sf_tunables_bevy::TunablesPlugin)
        .init_resource::<sf_audio_bevy::AudioBank>()
        .init_resource::<sf_audio_bevy::AudioCues>()
        .add_message::<PlaySound>();
    add(&mut app, &db);
    let placed = |record: &str, z: f64| Placed { record: record.into(), worldspace: "test".into(), position: [100.0, 5.0, z], radius: 0.0 };
    let mut placements = ScriptPlacements { player: Some(placed("player", -40.0)), ..Default::default() };
    placements.loaded.insert(Handle(DOOR), placed("zorp_door", -43.0));
    placements.loaded.insert(Handle(GATE), placed("zorp_gate", -44.0));
    placements.loaded.insert(Handle(BOX), placed("zorp_box", -42.0));
    app.insert_resource(placements);
    app.world_mut().spawn((mw_doors_bevy::DoorUser, GlobalTransform::from_translation(CAM)));
    // The first frame puts the switch at its default: off.
    app.update();
    assert!(!app.world().resource::<EventAudio>().on);
    app.world_mut().resource_mut::<EventAudio>().on = on;
    app
}

/// What is heard of one message.
fn heard<M: Message>(app: &mut App, message: M) -> Vec<PlaySound> {
    app.world_mut().write_message(message);
    app.update();
    app.world_mut().resource_mut::<Messages<PlaySound>>().drain().collect()
}

fn at(cue: &str, z: f32) -> Vec<PlaySound> {
    vec![PlaySound { cue: RecordId::new(cue), at: SoundAt::Point(CAM + Vec3::new(0.0, 0.0, z)) }]
}

fn refused(target: u128, reason: &str) -> UseRefused {
    UseRefused { activation: Activated { target: Handle(target), actor: sf_script_bevy::PLAYER, verb: None }, verb: None, reason: TagId::of(reason) }
}

fn tried(object: u128, outcome: LockOutcome) -> LockAttempted {
    LockAttempted { player: PlayerId::HOST, object: PlacementId(object), outcome, tick: 1 }
}

fn opened(target: u128) -> ContainerOpened {
    ContainerOpened { player: PlayerId::HOST, target: PlacementId(target), record: RecordId::new("zorp_box") }
}

#[test]
fn a_thing_is_heard_by_its_id_its_kind_or_the_event_where_it_stands() {
    let mut app = app(true);
    assert_eq!(heard(&mut app, refused(DOOR, REASON_LOCKED)), at("clunk", -3.0));
    assert_eq!(heard(&mut app, refused(GATE, REASON_LOCKED)), at("clang", -4.0), "by the sound it opens with");
    assert_eq!(heard(&mut app, refused(BOX, REASON_LOCKED)), at("rattle", -2.0));
    assert_eq!(heard(&mut app, refused(BOX, "zorped")), vec![], "another reason");
    assert_eq!(heard(&mut app, tried(BOX, LockOutcome::Unlocked)), at("click", -2.0));
    assert_eq!(heard(&mut app, opened(BOX)), at("creak", -2.0));
    assert_eq!(heard(&mut app, opened(DOOR)), vec![], "no sound for it");
    assert_eq!(heard(&mut app, tried(BOX, LockOutcome::TrapSprung)), vec![], "said to be silent");
    assert_eq!(heard(&mut app, tried(BOX, LockOutcome::Failed)), vec![], "no record");
    assert_eq!(heard(&mut app, tried(99, LockOutcome::Unlocked)), vec![], "not loaded");
}

#[test]
fn off_nothing_is_heard() {
    let mut app = app(false);
    assert_eq!(heard(&mut app, refused(DOOR, REASON_LOCKED)), vec![]);
    assert_eq!(heard(&mut app, tried(BOX, LockOutcome::Unlocked)), vec![]);
}

#[test]
fn a_raised_skill_of_the_player_is_heard_once() {
    use sf_stats_bevy::sf_stats::{Cause, CauseKind, IncreaseSource, StatEvent, StatIdx, StatOwner};
    let mut db = RecordDb::new();
    sf_audio::register_kinds(&mut db).unwrap();
    let source = db.add_source("made up", &[]);
    apply_record_file(&mut db, source, r#"[define(kind: "sf.audio.event", id: "skill.raised", value: (cue: "ding"))]"#, RecordFormat::Ron).unwrap();
    let mut app = app(true);
    app.world_mut().resource_mut::<EventAudio>().sounds = EventSounds::load(&db);
    let raise = |owner, source| StatMessage(StatEvent::SkillRaised { owner, skill: StatIdx(0), base: 6.0, source, cause: Cause { kind: CauseKind::Combat, source: None, tick: 1 } });
    let player = StatOwner::Player(sf_ids::PlayerKey(1));
    app.world_mut().write_message(raise(player, IncreaseSource::Usage));
    assert_eq!(heard(&mut app, raise(player, IncreaseSource::Usage)), vec![PlaySound { cue: RecordId::new("ding"), at: SoundAt::Listener }]);
    assert_eq!(heard(&mut app, raise(player, IncreaseSource::Penalty)), vec![]);
}

/// The shipped file: every event names a cue that the file defines.
#[test]
fn the_shipped_events_name_shipped_cues() {
    let mut db = RecordDb::new();
    sf_audio::register_kinds(&mut db).unwrap();
    let source = db.add_source("base", &[]);
    let done = apply_record_file(&mut db, source, &mw_base::GAME.text("records/event_sounds.ron"), RecordFormat::Ron).unwrap();
    assert!(done.errors.is_empty(), "{:?}", done.errors);
    let sounds = EventSounds::load(&db);
    assert!(sounds.all().into_iter().all(|c| db.get::<sf_audio::CueDef>(c).is_some()));
    let cue = |event, words: &[&str]| sounds.cue(event, words).map(RecordId::as_str);
    assert_eq!((cue("locked", &["door"]), cue("locked", &["container"])), (Some("door_locked"), Some("chest_locked")));
    assert_eq!(cue("locked", &["door stone open", "door"]), Some("door_locked_stone"));
}
