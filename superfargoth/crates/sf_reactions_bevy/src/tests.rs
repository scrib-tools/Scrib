//! The host half of the reactions, headless, with made-up states over flat ground.

use std::time::Duration;

use bevy_app::App;
use bevy_ecs::change_detection::Tick;
use bevy_ecs::schedule::{IntoSystemSet, Schedules};
use bevy_ecs::system::RunSystemOnce;
use bevy_time::{Fixed, TimePlugin, TimeUpdateStrategy};
use sf_controller::{GroundHit, MoverParams, SurfaceId};
use sf_effects::{EffectOp, REACTION_RECORD, register_kinds};
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_world::WorldspaceId;

use super::*;

pub(crate) const CONTENT: &str = r#"[
  define(kind: "sf.effects.state", id: "glowing", value: (tag: "state.glowing", lasts_s: 4.0, leaves: "cinder", fx: "sparks", fx_m: 0.5, fx_up: 1.0,
    gives_off: (tags: ["heat"], reach_m: 0.6, after_s: 1.0, every_s: 0.5))),
  define(kind: "sf.effects.state", id: "cinder", value: (tag: "state.cinder")),
  define(kind: "sf.effects.state", id: "ablaze", value: (tag: "state.glowing.body", lasts_s: 3.0, pulse: (spell: "singe", every_s: 1.0))),
  define(kind: "sf.effects.state", id: "damp", value: (tag: "state.damp", lasts_s: 2.0, patch_m: 1.0)),
  define(kind: "sf.effects.state", id: "pond", value: (tag: "state.damp.deep", gives_off: (tags: ["water"], every_s: 0.25))),
  define(kind: "sf.effects.state", id: "glazed", value: (tag: "state.glazed", lasts_s: 2.0, patch_m: 1.5, grip: 0.2)),
  define(kind: "sf.effects.state", id: "numb", value: (tag: "state.numb", lasts_s: 1.0, pace: 0.5)),
  define(kind: "sf.effects.reaction", id: "light", value: (on: ["heat"], has: ["fuel"], lacks: ["state"], gives: "glowing")),
  define(kind: "sf.effects.reaction", id: "singe", value: (on: ["heat"], has: ["body"], lacks: ["state"], gives: "ablaze")),
  define(kind: "sf.effects.reaction", id: "douse", value: (on: ["water", "weather.rain", "place.water"], takes: ["state.glowing"], gives: "damp")),
  define(kind: "sf.effects.reaction", id: "glaze", value: (on: ["cold"], has: ["place.ground"], takes: ["state.damp"], gives: "glazed")),
  define(kind: "sf.effects.reaction", id: "numb", value: (on: ["cold"], has: ["body"], gives: "numb")),
]"#;

const DT: f64 = 1.0 / 60.0;
const ME: ActorRef = ActorRef::Player(sf_stats_bevy::sf_stats::PlayerKey(1));

/// Flat ground at 0, and a roof 3 m up east of 50 m.
#[derive(Resource, Default)]
struct Yard;

impl GroundProbe for Yard {
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        for (q, out) in queries.iter().zip(out) {
            let from = q.origin.to_f64();
            let plane = if q.dir.y < 0.0 { Some(0.0) } else { (from.x > 50.0).then_some(3.0) };
            #[allow(clippy::cast_possible_truncation, reason = "a few meters")]
            let hit = plane.map(|y| ((y - from.y) as f32) / q.dir.y).filter(|t| (0.0..=q.max).contains(t));
            *out = hit.map(|t| GroundHit::new(q.origin.offset(q.dir * t), -q.dir, t, SurfaceId::DEFAULT));
        }
    }
}

fn space() -> WorldspaceId {
    WorldspaceId::new("yard")
}

pub(crate) fn at(x: f32) -> WorldPos {
    WorldPos::ORIGIN.offset(Vec3::X * x)
}

fn app(on: bool) -> App {
    app_of(&[CONTENT], on)
}

pub(crate) fn app_of(files: &[&str], on: bool) -> App {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    for file in files {
        assert_eq!(apply_record_file(&mut db, source, file, RecordFormat::Ron).unwrap().errors, []);
    }
    let (rules, issues) = WorldRules::build(&db, |_| true);
    assert_eq!(issues, [], "{REACTION_RECORD}");
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin, SfReactionsPlugin::<Yard>::default()))
        .init_resource::<Yard>()
        .init_resource::<EffectIndex>()
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(DT)))
        .insert_resource(ActiveWorldspace(Some(space())))
        .insert_resource(WorldRulesRes(rules));
    app.update();
    set(&mut app, "magic.world.enabled", on);
    app
}

pub(crate) fn set(app: &mut App, id: &str, value: impl ToString) {
    app.world_mut().write_message(SetTunable::new(id, value.to_string(), SetBy::Console));
    wait(app, 0.05);
}

pub(crate) fn wait(app: &mut App, seconds: f64) {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a few hundred")]
    (0..(seconds / DT).round() as u32).for_each(|_| app.update());
}

pub(crate) fn thing(app: &mut App, own: &[&str], x: f32) -> Entity {
    let own: Vec<Tag> = own.iter().map(|t| Tag::new(t)).collect();
    let made = app.world_mut().run_system_once(move |mut commands: Commands, mut registry: ResMut<WorldspaceRegistry>| {
        let (cell, transform) = to_grid(at(x));
        let root = registry.ensure(&mut commands, &space()).root;
        let reacts = Reacts { own: own.clone(), radius: 0.5, height: 1.0, foot: Vec3::ZERO, owner: None };
        commands.spawn((reacts, cell, transform, Visibility::Inherited, ChildOf(root))).id()
    });
    made.unwrap()
}

pub(crate) fn body(app: &mut App, x: f32) -> Entity {
    let mover = Mover::new(at(x), 0.0, MoverParams::default(), WorldPos::ORIGIN);
    let reacts = Reacts { own: vec![Tag::new("body")], radius: 0.3, height: 1.8, foot: Vec3::ZERO, owner: Some(ME) };
    app.world_mut().spawn((mover, reacts)).id()
}

pub(crate) fn strike(app: &mut App, tag: &str, x: f32) {
    app.world_mut().write_message(Stimulus { tags: vec![Tag::new(tag)], at: at(x), radius: 0.0 });
    wait(app, 0.05);
}

pub(crate) fn on(app: &App, e: Entity) -> Vec<String> {
    let rules = &app.world().resource::<WorldRulesRes>().0;
    app.world().get::<Carrying>(e).unwrap().states().running().map(|s| rules.state_id(s).to_string()).collect()
}

fn looks(app: &mut App) -> usize {
    app.world_mut().query::<&StandingFx>().iter(app.world()).count()
}

#[test]
fn fire_goes_down_the_row_and_leaves_cinders() {
    let mut app = app(true);
    let row = [0.0, 1.5, 3.0, 6.0].map(|x| thing(&mut app, &["fuel"], x));
    strike(&mut app, "heat", 0.0);
    assert_eq!((on(&app, row[0]), on(&app, row[1])), (vec!["glowing".to_owned()], vec![]));
    assert_eq!(looks(&mut app), 1);
    wait(&mut app, 1.1);
    assert_eq!((on(&app, row[1]), on(&app, row[2])), (vec!["glowing".to_owned()], vec![]));
    wait(&mut app, 10.0);
    assert_eq!(row.map(|e| on(&app, e).join(" ")), ["cinder", "cinder", "cinder", ""], "the last stands too far off");
    assert_eq!((looks(&mut app), app.world().resource::<Awake>().carriers()), (0, 0));
    app.world_mut().write_message(StartOver);
    wait(&mut app, 0.05);
    assert_eq!(on(&app, row[0]), Vec::<String>::new());
}

#[test]
fn a_burning_body_is_hurt_by_its_pulse_until_it_stands_in_the_pond() {
    let mut app = app(true);
    app.init_resource::<Released>().add_systems(FixedLast, |mut m: MessageReader<EffectCommand>, mut r: ResMut<Released>| {
        r.0 += m.read().filter(|c| c.target == ME && matches!(&c.ops[..], [EffectOp::Release { source, .. }] if source.as_str() == "singe")).count();
    });
    let e = body(&mut app, 0.0);
    thing(&mut app, &["place.ground", "state.damp.deep"], 5.0);
    strike(&mut app, "heat", 0.0);
    assert_eq!(on(&app, e), ["ablaze"]);
    wait(&mut app, 1.2);
    assert_eq!(app.world().resource::<Released>().0, 2);
    app.world_mut().get_mut::<Mover>(e).unwrap().loco.position = at(5.0);
    wait(&mut app, 0.4);
    assert_eq!(on(&app, e), ["damp"]);
    wait(&mut app, 2.0);
    assert_eq!(app.world().resource::<Released>().0, 2, "no more harm");
}

#[test]
fn whoever_is_in_the_water_does_not_burn_there() {
    let mut app = app(true);
    let e = body(&mut app, 0.0);
    let ashore = body(&mut app, 20.0);
    strike(&mut app, "heat", 0.0);
    strike(&mut app, "heat", 20.0);
    app.insert_resource(Bathed([e].into_iter().collect()));
    wait(&mut app, 0.05);
    assert_eq!((on(&app, e), on(&app, ashore)), (vec!["damp".to_owned()], vec!["ablaze".to_owned()]));
    strike(&mut app, "heat", 0.0);
    assert_eq!(on(&app, e), ["damp"], "not lit again");
    wait(&mut app, 3.0);
    assert_eq!(on(&app, e), ["damp"], "wet for as long as it is in there");
    app.insert_resource(Bathed::default());
    wait(&mut app, 2.2);
    assert_eq!(on(&app, e), Vec::<String>::new(), "it dries");
}

#[derive(Resource, Default)]
struct Released(usize);

#[test]
fn cold_on_bare_ground_is_slippery_until_it_is_gone() {
    let mut app = app(true);
    let e = body(&mut app, 0.0);
    let grip = |app: &App| app.world().get::<Mover>(e).unwrap().params.grip;
    app.world_mut().get_mut::<Mover>(e).unwrap().loco.grounded = Some(GroundHit::new(at(0.0), Vec3::Y, 0.0, SurfaceId::DEFAULT));
    strike(&mut app, "cold", 0.5);
    assert_eq!(app.world().resource::<Awake>().patches(), 1);
    assert!((grip(&app) - 0.2).abs() < 1e-6, "{}", grip(&app));
    app.world_mut().get_mut::<Mover>(e).unwrap().loco.position = at(4.0);
    wait(&mut app, 0.05);
    assert!((grip(&app) - 1.0).abs() < 1e-6);
    app.world_mut().get_mut::<Mover>(e).unwrap().loco.position = at(0.0);
    wait(&mut app, 2.2);
    assert_eq!(app.world().resource::<Awake>().patches(), 0);
    assert!((grip(&app) - 1.0).abs() < 1e-6, "it holds again");
}

#[test]
fn rain_puts_out_what_no_roof_covers() {
    let mut app = app(true);
    let (open, under) = (thing(&mut app, &["fuel"], 0.0), thing(&mut app, &["fuel"], 60.0));
    strike(&mut app, "heat", 0.0);
    strike(&mut app, "heat", 60.0);
    app.insert_resource(Rain(1.0));
    wait(&mut app, 1.1);
    assert_eq!((on(&app, open).join(" "), on(&app, under).join(" ")), ("damp".to_owned(), "glowing".to_owned()));
}

#[test]
fn a_tunable_changes_what_a_strike_reaches_and_how_many_patches_stay() {
    let mut app = app(true);
    let e = thing(&mut app, &["fuel"], 0.0);
    strike(&mut app, "heat", 1.5);
    assert_eq!(on(&app, e), Vec::<String>::new());
    set(&mut app, "magic.world.touch_m", 1.2);
    strike(&mut app, "heat", 1.5);
    assert_eq!(on(&app, e), ["glowing"]);
    set(&mut app, "magic.world.patches_max", 1);
    strike(&mut app, "cold", 10.0);
    strike(&mut app, "cold", 20.0);
    assert_eq!(app.world().resource::<Awake>().patches(), 1);
}

#[test]
fn a_state_with_a_pace_slows_its_body_until_it_ends_or_is_switched_off() {
    let mut app = app(true);
    let e = body(&mut app, 30.0);
    let pace = |app: &App| app.world().get::<Mover>(e).unwrap().params.pace;
    strike(&mut app, "cold", 30.0);
    assert!((pace(&app) - 0.5).abs() < 1e-6, "{}", pace(&app));
    wait(&mut app, 1.2);
    assert!((pace(&app) - 1.0).abs() < 1e-6, "it is over");
    strike(&mut app, "cold", 30.0);
    set(&mut app, "magic.world.enabled", false);
    assert!((pace(&app) - 1.0).abs() < 1e-6, "switched off");
}

/// When the one step last ran.
fn last_run(app: &App) -> Tick {
    let schedule = app.world().resource::<Schedules>().get(FixedUpdate).unwrap();
    let keys = schedule.graph().systems_in_set(step::<Yard>.into_system_set().intern()).unwrap();
    let mut systems = schedule.systems().unwrap();
    systems.find(|(key, _)| keys.contains(key)).unwrap().1.get_last_run()
}

#[test]
fn nothing_runs_at_rest_or_switched_off() {
    let mut app = app(true);
    let e = thing(&mut app, &["fuel"], 0.0);
    body(&mut app, 3.0);
    wait(&mut app, 0.2);
    let runs = |app: &mut App, seconds: f64| {
        let before = last_run(app);
        wait(app, seconds);
        last_run(app) != before
    };
    assert!(!runs(&mut app, 1.0), "at rest");
    strike(&mut app, "heat", 0.0);
    assert!(runs(&mut app, 0.5), "while it glows");
    wait(&mut app, 8.0);
    assert!(!runs(&mut app, 1.0), "a cinder asks for nothing");
    app.world_mut().write_message(StartOver);
    wait(&mut app, 0.1);
    strike(&mut app, "heat", 0.0);
    set(&mut app, "magic.world.enabled", false);
    assert_eq!((on(&app, e), looks(&mut app)), (vec![], 0), "off ends it all");
    strike(&mut app, "heat", 0.0);
    assert!(!runs(&mut app, 1.0), "switched off");
    assert_eq!(on(&app, e), Vec::<String>::new());
}
