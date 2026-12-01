//! Headless tests for the AI debug labels (slice AIL-1, `docs/specs/ai-debug.md` "Tests"): the
//! exact text per directive source and kind, who is labelled, picking, the tunable override, and
//! that a headless app with labels on runs and draws nothing.

use bevy::MinimalPlugins;
use glam::{DVec3, Vec2};
use sf_ai::{DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, GameTime, Limit, ModernPolicy, Serving, SlotWant};
use sf_console_bevy::{ConsolePlugin, Tunables};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_records::RecordId;
use sf_tunables_bevy::{SetBy, SetTunable};
use sf_world::{Location, PlacementId, WorldspaceId};

use super::*;
use crate::labels::{ascii, labelled, pick_actor, world_height};

const ACTOR: ActorKey = ActorKey(0xabc);
const T0: GameTime = GameTime { day: 0, minute: 8 * 60 };

fn at(x: f64, z: f64) -> Location {
    Location::new(WorldspaceId::new("lab"), WorldPos::from_f64(DVec3::new(x, 0.0, z)))
}

fn stack(specs: &[DirectiveSpec]) -> DirectiveStack {
    let mut s = DirectiveStack::new(ACTOR, T0);
    let mut events = Vec::new();
    for spec in specs {
        s.push(spec.clone(), T0, &ModernPolicy, &mut events);
    }
    s
}

fn lines(specs: &[DirectiveSpec]) -> [String; 2] {
    let world = World::new();
    label_lines(Some(&stack(specs)), &DefaultLabelNames, &world, None)
}

fn pair(a: &str, b: &str) -> [String; 2] {
    [a.to_owned(), b.to_owned()]
}

fn spec(kind: DirectiveKind, source: DirectiveSource) -> DirectiveSpec {
    DirectiveSpec::new(kind, source)
}

#[test]
fn record_directives_omit_their_origin() {
    // Morrowind record packages carry the NPC's own id as origin: it says nothing more.
    let s = spec(DirectiveKind::StayNear { home: at(10.4, -20.6), radius: 5.0 }, DirectiveSource::Record).origin("npc_id");
    assert_eq!(lines(&[s]), pair("stay near lab 10,-21", "record"));
}

#[test]
fn schedule_shows_origin_and_window_end() {
    let until = GameTime { day: 0, minute: 20 * 60 };
    let s = spec(DirectiveKind::GoTo(at(1.0, 2.0)), DirectiveSource::Schedule).origin("shop").limit(Limit::Until(until));
    assert_eq!(lines(&[s]), pair("go to lab 1,2", "schedule: shop until 20:00"));
    let early = GameTime { day: 3, minute: 6 * 60 + 5 };
    let s = spec(DirectiveKind::GoTo(at(1.0, 2.0)), DirectiveSource::Schedule).origin("bed").limit(Limit::Until(early));
    assert_eq!(lines(&[s])[1], "schedule: bed until 06:05");
}

#[test]
fn ambient_names_shelter_and_lamp_round() {
    let shelter = spec(DirectiveKind::GoTo(at(3.0, 4.0)), DirectiveSource::Ambient);
    assert_eq!(lines(&[shelter]), pair("go to lab 3,4", "ambient: shelter"));
    let stay = spec(DirectiveKind::StayNear { home: at(3.0, 4.0), radius: 2.0 }, DirectiveSource::Ambient);
    assert_eq!(lines(&[stay])[1], "ambient: shelter");
    let round = spec(DirectiveKind::Use(PlacementId(0x1234_0000_002a)), DirectiveSource::Ambient);
    assert_eq!(lines(&[round]), pair("use 0000002a", "ambient: lamp round"));
}

#[test]
fn memory_script_and_quest_show_their_origin() {
    let fight = spec(DirectiveKind::Fight(ActorKey(0xff_0000_0007)), DirectiveSource::Memory).origin("vendetta");
    assert_eq!(lines(&[fight]), pair("fight 00000007", "memory: vendetta"));
    let follow = spec(DirectiveKind::Follow(ActorKey(9)), DirectiveSource::Script).origin("escort_script");
    assert_eq!(lines(&[follow]), pair("follow 00000009", "script: escort_script"));
    let escort =
        spec(DirectiveKind::Escort { who: ActorKey(5), to: at(0.0, 9.0) }, DirectiveSource::Quest).origin("q_main");
    assert_eq!(lines(&[escort]), pair("escort 00000005 to lab 0,9", "quest: q_main"));
    let custom = spec(DirectiveKind::Custom(RecordId::new("dance")), DirectiveSource::Quest);
    assert_eq!(lines(&[custom]), pair("custom dance", "quest"));
}

#[test]
fn use_near_before_and_after_a_claim() {
    let want = SlotWant { all: vec!["sit".into(), "seat".into()] };
    let s = spec(DirectiveKind::UseNear { place: at(2.0, 2.0), radius: 3.0, want }, DirectiveSource::Schedule).origin("tavern");
    let st = stack(&[s]);
    let world = World::new();
    assert_eq!(label_lines(Some(&st), &DefaultLabelNames, &world, None), pair("use sit seat at lab 2,2", "schedule: tavern"));
    assert_eq!(
        label_lines(Some(&st), &DefaultLabelNames, &world, Some("sitting on seat")),
        pair("sitting on seat", "schedule: tavern")
    );
    // An activity only replaces a UseNear's line.
    let go = stack(&[spec(DirectiveKind::GoTo(at(0.0, 0.0)), DirectiveSource::Record)]);
    assert_eq!(label_lines(Some(&go), &DefaultLabelNames, &world, Some("sitting on seat"))[0], "go to lab 0,0");
}

#[test]
fn a_for_limit_counts_down_the_minutes_left() {
    let s = spec(DirectiveKind::StayNear { home: at(0.0, 0.0), radius: 5.0 }, DirectiveSource::Record).limit(Limit::For { minutes: 120 });
    assert_eq!(lines(std::slice::from_ref(&s)), pair("stay near lab 0,0", "record for 120 min"));
    let mut st = stack(&[s]);
    let mut events = Vec::new();
    st.advance(GameTime { day: 0, minute: 8 * 60 + 30 }, &ModernPolicy, &mut events);
    assert_eq!(label_lines(Some(&st), &DefaultLabelNames, &World::new(), None)[1], "record for 90 min");
}

#[test]
fn empty_and_suspended_stacks() {
    let world = World::new();
    assert_eq!(label_lines(None, &DefaultLabelNames, &world, None), pair("idle", "no directive"));
    assert_eq!(label_lines(Some(&stack(&[])), &DefaultLabelNames, &world, None), pair("idle", "no directive"));
    let mut st = stack(&[spec(DirectiveKind::GoTo(at(0.0, 0.0)), DirectiveSource::Schedule)]);
    st.serve(Serving::Suspended, T0, &ModernPolicy, &mut Vec::new());
    assert_eq!(label_lines(Some(&st), &DefaultLabelNames, &world, None), pair("busy", "schedule waits"));
}

#[test]
fn the_top_served_directive_is_labelled() {
    // A quest outranks the schedule under ModernPolicy: the quest is served.
    let sched = spec(DirectiveKind::GoTo(at(0.0, 0.0)), DirectiveSource::Schedule).origin("shop");
    let quest = spec(DirectiveKind::GoTo(at(5.0, 5.0)), DirectiveSource::Quest).origin("q1");
    assert_eq!(lines(&[sched, quest]), pair("go to lab 5,5", "quest: q1"));
}

/// A game hook: names places and origins with non-ASCII text.
struct Fancy;

impl LabelNames for Fancy {
    fn place(&self, _: &World, _: &Location) -> String {
        "Caf\u{e9} Ald'ruhn".into()
    }
    fn origin(&self, _: &World, id: &RecordId) -> String {
        format!("<{}>", id.as_str())
    }
    fn object(&self, _: &World, _: PlacementId) -> String {
        "lamp".into()
    }
    fn activity(&self, _: &World, _: Entity) -> Option<String> {
        Some("sitting on stool".into())
    }
}

#[test]
fn non_ascii_names_show_as_question_marks() {
    assert_eq!(ascii("Caf\u{e9} \u{2014} ok"), "Caf? ? ok");
    let s = spec(DirectiveKind::GoTo(at(0.0, 0.0)), DirectiveSource::Script).origin("s");
    let world = World::new();
    assert_eq!(label_lines(Some(&stack(&[s])), &Fancy, &world, None), pair("go to Caf? Ald'ruhn", "script: <s>"));
}

#[test]
fn actor_label_reads_the_store_and_the_installed_hook() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, ConsolePlugin, AiPlugin { timings: false }));
    let want = SlotWant { all: vec!["sit".into()] };
    let s = spec(DirectiveKind::UseNear { place: at(0.0, 0.0), radius: 3.0, want }, DirectiveSource::Record);
    app.world_mut().resource_mut::<AiDirectives>().insert(stack(&[s]));
    let e = app.world_mut().spawn(AiActor(ACTOR)).id();
    // Default hook: no activity, the directive's line.
    assert_eq!(labels::actor_label(app.world(), e, ACTOR), pair("use sit at lab 0,0", "record"));
    app.insert_resource(AiLabelNames(Box::new(Fancy)));
    assert_eq!(labels::actor_label(app.world(), e, ACTOR), pair("sitting on stool", "record"));
    // An actor with no stack.
    assert_eq!(labels::actor_label(app.world(), e, ActorKey(1)), pair("idle", "no directive"));
}

fn settings(range_m: f32, max: usize) -> AiLabelSettings {
    AiLabelSettings { range_m, max, ..AiLabelSettings::default() }
}

#[test]
fn labelled_takes_the_nearest_in_range_and_keeps_the_selected() {
    let a = |k: u128, d: f32| (ActorKey(k), d);
    let actors = [a(1, 30.0), a(2, 5.0), a(3, 50.0), a(4, 12.0), a(5, 12.0), a(6, f32::NAN)];
    let keys = |v: Vec<ActorKey>| v.into_iter().map(|k| k.0).collect::<Vec<_>>();
    assert_eq!(keys(labelled(actors, None, &settings(40.0, 16))), [2, 4, 5, 1]);
    assert_eq!(keys(labelled(actors, None, &settings(40.0, 2))), [2, 4]);
    // The selected one is kept past the range and past the cut, last.
    assert_eq!(keys(labelled(actors, Some(ActorKey(3)), &settings(40.0, 2))), [2, 4, 3]);
    // Already labelled: not twice. Not a body here: not added.
    assert_eq!(keys(labelled(actors, Some(ActorKey(2)), &settings(40.0, 2))), [2, 4]);
    assert_eq!(keys(labelled(actors, Some(ActorKey(99)), &settings(40.0, 2))), [2, 4]);
}

#[test]
fn pick_takes_the_nearest_head_within_the_radius() {
    let heads = [(ActorKey(1), Vec2::new(100.0, 100.0)), (ActorKey(2), Vec2::new(130.0, 100.0))];
    assert_eq!(pick_actor(Vec2::new(120.0, 100.0), heads, 64.0), Some(ActorKey(2)));
    assert_eq!(pick_actor(Vec2::new(90.0, 100.0), heads, 64.0), Some(ActorKey(1)));
    assert_eq!(pick_actor(Vec2::new(400.0, 400.0), heads, 64.0), None);
    // Equidistant: the lower key.
    assert_eq!(pick_actor(Vec2::new(115.0, 100.0), heads, 64.0), Some(ActorKey(1)));
}

#[test]
fn text_height_is_constant_on_screen() {
    // 14 px at 1080p, 10 m away, 90 degree fov: 14 * 10 * 2 / 1080 m.
    let h = world_height(14.0, 10.0, std::f32::consts::FRAC_PI_2);
    assert!((h - 14.0 * 10.0 * 2.0 / 1080.0).abs() < 1e-5, "{h}");
    // Twice as far, twice as tall in the world.
    assert!((world_height(14.0, 20.0, std::f32::consts::FRAC_PI_2) - 2.0 * h).abs() < 1e-5);
}

#[test]
fn an_override_through_the_store_reaches_the_settings() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, ConsolePlugin, AiPlugin { timings: false }));
    app.update();
    assert_eq!(*app.world().resource::<AiLabelSettings>(), AiLabelSettings::default());
    app.world_mut().write_message(SetTunable::new("ai.labels.max", "1", SetBy::Console));
    app.world_mut().write_message(SetTunable::new("ai.labels.range_m", "12.5", SetBy::Console));
    app.update();
    let s = *app.world().resource::<AiLabelSettings>();
    assert_eq!((s.max, s.range_m), (1, 12.5));
    let picked = labelled([(ActorKey(1), 3.0), (ActorKey(2), 1.0)], None, &s);
    assert_eq!(picked, [ActorKey(2)]);
}

#[test]
fn a_headless_app_with_labels_on_runs_and_draws_nothing() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, ConsolePlugin, AiPlugin { timings: false }));
    let var = app.world().resource::<AiLabelVar>().0;
    app.world_mut().write_message(SetTunable::new("ai.labels", "true", SetBy::CommandLine));
    let s = spec(DirectiveKind::GoTo(at(0.0, 0.0)), DirectiveSource::Record);
    app.world_mut().resource_mut::<AiDirectives>().insert(stack(&[s]));
    app.world_mut().spawn(AiActor(ACTOR));
    app.update();
    app.update();
    assert!(app.world().resource::<Tunables>().flag(var));
    // No gizmo plugin: the draw systems (feature `debug`) never run, so no frame is filled.
    #[cfg(feature = "debug")]
    assert!(app.world().resource::<crate::labels_draw::AiLabelFrame>().labels.is_empty());
}
