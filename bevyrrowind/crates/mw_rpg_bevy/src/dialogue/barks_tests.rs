//! DQ-25b headless trigger tests: each trigger the branch has (the greeting's Hello, a cue
//! message as AI and crime will send for Attack, Flee and Thief) gives the exact Voice INFO,
//! with `OpenMW`'s choice 0, the subtitle and the result script run as the speaker.

use std::sync::Arc;
use std::time::Duration;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::{GlobalTransform, Transform};
use mw_game_core::player::{PlayerAvatar, PlayerBody};
use mw_rpg::{MwView, NoSheets};
use mw_walkers_bevy::greeting::{Greeting, HelloAsk};
use sf_character::CharacterState;
use sf_character_bevy::Character;
use sf_coords::{WorldPos, WorldTransform};
use sf_physics_bevy::Physics;
use sf_physics_bevy::sf_physics::{BodyDesc, Layer, ShapeRef};
use sf_records::{RecordDb, RecordId};
use sf_rpg::ActorKey;
use sf_rpg::barks::{BarkCue, BarkCut, BarkLine, BarkPresenter, BarkQueue, BarkUrgency};
use sf_rpg::rules::DialogueTick;
use sf_ui_bevy::Subtitles;
use sf_world::WorldspaceId;
use sf_world_bevy::WorldspaceRoot;
use sf_world_bevy::coords::to_grid;
use tes3::esp::{
    Dialogue, DialogueInfo, DialogueType2, Filter, FilterComparison, FilterFunction, FilterType, FilterValue, Npc, Script,
};

use super::GREET;
use crate::dialogue::checks::LabCommand;
use crate::dialogue::{Rpg, View, id, key};

const NPC: &str = "dq_vo_npc";

fn info(topic: &str, info: &str, sound: &str, text: &str) -> (RecordId, DialogueInfo) {
    let mut i = DialogueInfo { id: info.into(), sound_path: sound.into(), text: text.into(), ..DialogueInfo::default() };
    i.data.speaker_rank = -1;
    i.data.player_rank = -1;
    i.speaker_race = "dark elf".into();
    (mw_rpg::response_id(topic, info), i)
}

fn choice_is(mut i: (RecordId, DialogueInfo), value: i32) -> (RecordId, DialogueInfo) {
    i.1.filters.push(Filter {
        filter_type: FilterType::Function,
        function: FilterFunction::Choice,
        comparison: FilterComparison::Equal,
        value: FilterValue::Integer(value),
        ..Filter::default()
    });
    i
}

/// A Dunmer NPC whose script declares `barked`, and four Voice topics: Hello (voiced), Attack
/// (one INFO wants choice 1, the voiced one choice 0), Flee (no sound), Thief (voiced, its result
/// sets the speaker's `barked`).
fn records() -> RecordDb {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    for topic in ["hello", "attack", "flee", "thief"] {
        db.define(src, id(topic), Dialogue { id: topic.into(), dialogue_type: DialogueType2::Voice, ..Dialogue::default() }).unwrap();
    }
    let mut thief = info("thief", "t1", "Vo\\d\\m\\Thf_1.mp3", "Thief!");
    thief.1.script_text = "set barked to 1".into();
    for (key, i) in [
        info("hello", "h1", "Vo\\d\\m\\Hlo_1.mp3", "Yes? I am %Name."),
        choice_is(info("attack", "a0", "Vo\\d\\m\\Atk_1.mp3", "Never!"), 1),
        choice_is(info("attack", "a1", "Vo\\d\\m\\Atk_0.mp3", "Die!"), 0),
        info("flee", "f1", "", "Run!"),
        thief,
    ] {
        db.define(src, key, i).unwrap();
    }
    let text = "Begin dq_vo\nshort barked\nEnd\n";
    db.define(src, id("dq_vo"), Script { id: "dq_vo".into(), text: text.into(), ..Default::default() }).unwrap();
    let npc = Npc { id: NPC.into(), name: "Dee".into(), race: "Dark Elf".into(), script: "dq_vo".into(), ..Default::default() };
    db.define(src, id(NPC), npc).unwrap();
    db
}

#[derive(Resource, Default)]
struct Heard {
    lines: Vec<BarkLine>,
    cut: Vec<BarkCut>,
}

fn hear(mut lines: MessageReader<BarkLine>, mut cut: MessageReader<BarkCut>, mut heard: ResMut<Heard>) {
    heard.lines.extend(lines.read().cloned());
    heard.cut.extend(cut.read().copied());
}

/// The host with one registered NPC 2 m from the player's body; `presenter`: a voice presenter
/// is present. One `update` = one fixed tick.
fn app(presenter: bool) -> (App, Entity, ActorKey) {
    let mut rpg = Rpg::new(Arc::new(records())).unwrap();
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0));
    super::add(&mut app);
    if presenter {
        app.insert_resource(BarkPresenter);
    }
    let at = Transform::from_xyz(2.0, 0.0, 0.0);
    let character = Character::Record { kind: "npc".into(), id: id(NPC), state: CharacterState::default() };
    let e = app.world_mut().spawn((character, at, GlobalTransform::from(at), Greeting::default())).id();
    let k = key(e, None);
    assert!(rpg.add_actor(k, &id(NPC), ""));
    app.world_mut().spawn((PlayerBody, Transform::default(), GlobalTransform::default()));
    app.init_resource::<Subtitles>().init_resource::<Heard>().insert_resource(rpg).add_systems(Update, hear);
    tick(&mut app);
    // The 0.2 ms wall-clock budget a tick puts a cue off on a busy machine (CI 2026-12-21): these tests are about the pick.
    app.world_mut().resource_mut::<super::BarkSettings>().tick_budget_ms = 60_000.0;
    (app, e, k)
}

/// Updates until one more fixed tick ran (the first frames may run none).
fn tick(app: &mut App) {
    let before = *app.world().resource::<DialogueTick>();
    for _ in 0..4 {
        app.update();
        if *app.world().resource::<DialogueTick>() != before {
            return;
        }
    }
    panic!("no fixed tick ran");
}

fn lines(app: &mut App) -> Vec<(String, String)> {
    let heard = std::mem::take(&mut app.world_mut().resource_mut::<Heard>().lines);
    heard.into_iter().map(|l| (l.concept.as_str().to_owned(), l.line.response.as_str().rsplit('\u{1f}').next().unwrap().to_owned())).collect()
}

fn toasts(app: &App) -> Vec<String> {
    app.world().resource::<Subtitles>().queue().visible().iter().map(|t| t.text.clone()).collect()
}

fn cue(app: &mut App, speaker: ActorKey, concept: &str, urgency: BarkUrgency) {
    let tick = *app.world().resource::<DialogueTick>();
    app.world_mut().write_message(BarkCue::new(speaker, concept, urgency, tick));
}

fn ask_hello(app: &mut App, e: Entity) {
    app.world_mut().get_mut::<Greeting>(e).unwrap().hello = HelloAsk::Asked;
}

fn hello_answer(app: &App, e: Entity) -> HelloAsk {
    app.world().get::<Greeting>(e).unwrap().hello
}

#[test]
fn a_greetings_hello_is_the_voiced_greet_line_answered_in_its_tick() {
    let (mut app, e, k) = app(true);
    ask_hello(&mut app, e);
    tick(&mut app);
    assert_eq!(lines(&mut app), [(GREET.to_owned(), "h1".to_owned())]);
    assert_eq!(hello_answer(&app, e), HelloAsk::Said, "voiced and presented");
    assert_eq!(toasts(&app), ["Yes? I am Dee."], "the subtitle, macros expanded for the speaker");
    // The speaker is busy until the presenter reports the end: a second Hello is refused.
    ask_hello(&mut app, e);
    tick(&mut app);
    assert!(lines(&mut app).is_empty());
    assert_eq!(hello_answer(&app, e), HelloAsk::Refused);
    assert_eq!(app.world().resource::<BarkQueue>().playing(), 1);
    app.world_mut().resource_mut::<BarkQueue>().finished(k);
    assert_eq!(app.world().resource::<BarkQueue>().playing(), 0);
}

#[test]
fn without_a_presenter_lines_end_at_once_and_greetings_pass_silently() {
    let (mut app, e, _) = app(false);
    ask_hello(&mut app, e);
    tick(&mut app);
    assert_eq!(lines(&mut app), [(GREET.to_owned(), "h1".to_owned())], "the line still goes out");
    assert_eq!(hello_answer(&app, e), HelloAsk::Refused, "nobody voices it");
    assert_eq!(app.world().resource::<BarkQueue>().playing(), 0);
}

#[test]
fn attack_flee_and_thief_cues_pick_their_voice_info_with_choice_zero() {
    let (mut app, _, k) = app(true);
    // Attack: the INFO that tests `Choice = 0` passes (`OpenMW` `say`), the `Choice = 1` one fails.
    cue(&mut app, k, "bark.attack", BarkUrgency::Combat);
    tick(&mut app);
    assert_eq!(lines(&mut app), [("bark.attack".to_owned(), "a1".to_owned())]);
    app.world_mut().resource_mut::<BarkQueue>().finished(k);
    // Flee: an INFO without a sound is still the pick; its line ends at once, its subtitle shows.
    for _ in 0..300 {
        tick(&mut app); // past the speaker's gap
    }
    cue(&mut app, k, "bark.flee", BarkUrgency::Combat);
    tick(&mut app);
    assert_eq!(lines(&mut app), [("bark.flee".to_owned(), "f1".to_owned())]);
    assert_eq!(app.world().resource::<BarkQueue>().playing(), 0, "silent: nothing to wait for");
    assert!(toasts(&app).contains(&"Run!".to_owned()));
    // Thief (crime's `OffenceDef.say`): the INFO's result script runs as the speaker.
    for _ in 0..300 {
        tick(&mut app);
    }
    cue(&mut app, k, "bark.thief", BarkUrgency::Reaction);
    tick(&mut app);
    assert_eq!(lines(&mut app), [("bark.thief".to_owned(), "t1".to_owned())]);
    let rpg = app.world().resource::<Rpg>();
    let v = View { c: &rpg.content, s: &rpg.state, g: &rpg.script_locals, sheets: &NoSheets };
    assert_eq!(v.local(k, &id("barked")), Some(1.0), "result script set the speaker's local");
}

/// What Morrowind has no voice for (`dialogue/callouts.ron`) is a subtitle, and the speaker is free again at once.
#[test]
fn a_call_out_without_a_voice_is_a_subtitle() {
    let (mut app, _, k) = app(true);
    cue(&mut app, k, "bark.lost", BarkUrgency::Alarm);
    tick(&mut app);
    let said = lines(&mut app);
    assert!(said.len() == 1 && said[0].1.starts_with("callout.lost."), "{said:?}");
    let shown = toasts(&app);
    let words = app.world().resource::<Rpg>().content.dialogue.pack_text(&id(&said[0].1)).map(str::to_owned);
    assert!(words.is_some() && shown.last() == words.as_ref(), "{shown:?}");
    assert_eq!(app.world().resource::<BarkQueue>().playing(), 0);
}

#[test]
fn an_unknown_speaker_or_a_far_player_gets_no_line() {
    let (mut app, _, k) = app(true);
    cue(&mut app, ActorKey(999), "bark.attack", BarkUrgency::Combat);
    tick(&mut app);
    assert!(lines(&mut app).is_empty(), "no such actor");
    let far = Transform::from_xyz(500.0, 0.0, 0.0);
    let mut bodies = app.world_mut().query_filtered::<Entity, With<PlayerBody>>();
    let body = bodies.single(app.world()).unwrap();
    app.world_mut().entity_mut(body).insert((far, GlobalTransform::from(far)));
    cue(&mut app, k, "bark.attack", BarkUrgency::Combat);
    tick(&mut app);
    assert!(lines(&mut app).is_empty(), "beyond barks.range_m");
}

/// 30 m away with a real wall between: at half the 40 m nobody hears it, at the full share they do, and without the wall too.
#[test]
fn a_wall_silences_a_far_speaker_unless_walls_change_nothing() {
    let said = |wall: bool, mul: f32| {
        let (mut app, _, k) = app(true);
        app.world_mut().resource_mut::<super::BarkSettings>().occluded_mul = mul;
        let ws = WorldspaceId::new("yard");
        let mut physics = Physics::default();
        if wall {
            let pose = WorldTransform::from_pos(WorldPos::ORIGIN.offset(Vec3::X * -14.0));
            physics.insert(&ws, &BodyDesc::fixed(pose, ShapeRef::Box(Vec3::new(0.2, 3.0, 5.0)), Layer::STATIC));
            physics.worlds.set_active(Some(ws.clone()));
            physics.worlds.active_world_mut().expect("the wall").step();
        }
        app.insert_resource(physics);
        let root = app.world_mut().spawn(WorldspaceRoot { id: ws, layer: 1 }).id();
        let (cell, far) = to_grid(WorldPos::ORIGIN.offset(Vec3::X * -28.0));
        let mut bodies = app.world_mut().query_filtered::<Entity, With<PlayerBody>>();
        let body = bodies.single(app.world()).unwrap();
        app.world_mut().entity_mut(body).insert((far, GlobalTransform::from(far), cell, ChildOf(root)));
        cue(&mut app, k, "bark.attack", BarkUrgency::Combat);
        tick(&mut app);
        lines(&mut app).len()
    };
    assert_eq!(said(true, 0.5), 0);
    assert_eq!(said(true, 1.0), 1);
    assert_eq!(said(false, 0.5), 1);
}

/// BG-134: the player's own body is a character standing where the player stands, so it was always the
/// nearest speaker of the talk lab's voice buttons, and no line followed.
#[test]
fn the_players_own_body_is_never_the_nearest_speaker() {
    let (mut app, _, k) = app(true);
    app.world_mut().spawn((Character::record("npc", id("player")), PlayerAvatar, Transform::default(), GlobalTransform::default()));
    crate::dialogue::lab_voices::add(&mut app);
    app.world_mut().write_message(LabCommand::Attack);
    tick(&mut app);
    tick(&mut app);
    let heard = &app.world().resource::<Heard>().lines;
    let said: Vec<_> = heard.iter().map(|l| (l.speaker, l.concept.as_str())).collect();
    assert_eq!(said, [(k, "bark.attack")], "the NPC 2 m away speaks");
}

/// BG-127: the dialogue memory's bounds and window come from the tunables store: a console set
/// of `dialogue.memory.per_speaker` / `dialogue.recency_window_s` reaches the shared memory on
/// the next tick (the defaults before).
#[test]
fn memory_params_follow_the_tunables() {
    use sf_rpg::rules::{DialogueMemory, MemoryParams};
    use sf_tunables_bevy::Tunables;
    let (mut app, _, _) = app(false);
    let params = |app: &App| app.world().resource::<DialogueMemory>().params();
    assert_eq!(params(&app), MemoryParams::defaults(60.0));
    {
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let per = t.id("dialogue.memory.per_speaker").expect("registered by the host");
        t.set_text(per, "3").expect("in range");
        let window = t.id("dialogue.recency_window_s").expect("registered by the host");
        t.set_text(window, "0").expect("in range");
    }
    tick(&mut app);
    assert_eq!(params(&app).per_speaker, 3);
    assert_eq!(params(&app).recency_window_ticks, 0, "0 s: recency off");
    assert_eq!(params(&app).max_entries, sf_rpg::rules::MAX_ENTRIES.default_value());
}
