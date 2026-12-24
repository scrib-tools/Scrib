//! A made-up game's workshop: who is a potter by the game's own facts takes the pot, works it and puts it back, who is not
//! finds nothing to do; with the engine's hosts alone (`doing::add`, [`add`] over [`Person`] and `()`). No navmesh: all is
//! in reach; no clips: stand-ins.

use std::time::Duration;

use sf_ai::place::{Area, PlaceKinds};
use sf_ai::{DirectiveSpec, DoNear};
use sf_ai_bevy::AiSchedules;
use sf_calendar::{Calendar, CalendarView};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_world::Location;

use super::*;
use crate::errand::tests::{a_box, app_with, holds, lies, person, room};
use crate::slot_use::NoOrder;
use crate::{Person, doing::PersonFacts};

const WORK: &str = r#"[
    define(kind: "sf.interact.use", id: "box.pick_up", value: (grips: { "main": (at: "body") }, clips: "use.pick_up.box")),
    define(kind: "sf.interact.use", id: "box.put_down", value: (grips: { "main": (at: "body") }, clips: "use.put_down.box")),
    define(kind: "sf.interact.use", id: "box.shape", value: (
        grips: { "main": (at: "body") }, clips: "use.shape.box", channels: [hand_r], held: true, length_s: 0.5,
        marks: { "pressed": (at_s: 0.2, safe: true) }, effects: [add(at: "pressed", quantity: "rough", by: -1.0)],
    )),
    define(kind: "sf.interact.activity", id: "shape_pot", value: (
        roles: {"pot": prop(any: ["box"], within_m: 3.0)},
        start: {"pot": {"rough": 2.0}}, goal: ["prop.pot.rough <= 0"], moves: [(use: "shape", role: "pot")],
    )),
]"#;
const PLACE: &str = r#"[define(kind: "sf.ai.place", id: "workshop", value: (offers: {
    "wheel": (activity: "shape_pot", for: ["work"], when: ["self.trade is potter"]),
}))]"#;

/// What this game knows of a person.
#[derive(Component)]
struct Trade(&'static str);

impl PersonFacts for Query<'static, 'static, &'static Trade> {
    type Known = Option<&'static str>;

    fn of(trades: &Query<'_, '_, &'static Trade>, body: Entity) -> Self::Known {
        trades.get(body).ok().map(|t| t.0)
    }

    fn fact(known: &Self::Known, key: &str) -> FactValue {
        known.filter(|_| key == "self.trade").map_or(FactValue::Missing, |t| FactValue::Id(RecordId::new(t)))
    }
}

struct NoSchedules;

impl sf_ai::ScheduleRules for NoSchedules {
    fn schedule_of(&self, _: ActorKey) -> Option<&sf_ai::ResolvedSchedule> {
        None
    }
}

#[derive(Resource, Default)]
struct Over(Vec<ActivityOver>);

fn workshop() -> App {
    let mut app = app_with(WORK);
    crate::slot_use::add::<Person, WalkerActivity>(&mut app);
    crate::errand::add::<Person, NoOrder>(&mut app);
    add::<Person, ()>(&mut app);
    crate::doing::add::<Query<&Trade>>(&mut app);
    crate::body_lost::add::<Person>(&mut app);
    crate::body_lost::add_empty_hands(&mut app);
    app.init_resource::<AiDirectives>()
        .init_resource::<Over>()
        .insert_resource(AiSchedules::new(NoSchedules, CalendarView::new(&Calendar::default()).unwrap()))
        .add_systems(Update, |mut over: MessageReader<ActivityOver>, mut seen: ResMut<Over>| seen.0.extend(over.read().cloned()));
    let mut db = RecordDb::new();
    sf_ai::register_schedule_kinds(&mut db).unwrap();
    let source = db.add_source("places", &[]);
    let read = apply_record_file(&mut db, source, PLACE, RecordFormat::Ron).unwrap();
    assert!(read.errors.is_empty(), "{:?}", read.errors);
    let (kinds, issues) = PlaceKinds::from_db(&db);
    assert!(issues.is_empty(), "{issues:?}");
    let mut places = app.world_mut().resource_mut::<LifePlaces>();
    places.kinds = kinds;
    places.areas.insert(Area { id: RecordId::new("the shop"), kind: RecordId::new("workshop"), at: here(), reach_m: 4.0 });
    app
}

fn here() -> Location {
    Location::new(room(), WorldPos::ORIGIN)
}

/// Somebody of `trade` at `feet` whose window says: work here.
fn worker(app: &mut App, key: u128, trade: &'static str, feet: Vec3) -> (Entity, DirectiveId) {
    let e = person(app, key, feet);
    let drawn = app.world_mut().spawn(crate::slot_use::tests::animator()).id();
    app.world_mut().get_mut::<Mover>(e).unwrap().animator = Some(drawn);
    app.world_mut().entity_mut(e).insert(Trade(trade));
    let mut stack = DirectiveStack::new(ActorKey(key), GameTime::default());
    let work = DirectiveKind::Do(DoNear::new(here(), 4.0, "work", None));
    let id = stack.push(DirectiveSpec::new(work, DirectiveSource::Record), GameTime::default(), &ModernPolicy, &mut Vec::new());
    app.world_mut().resource_mut::<AiDirectives>().insert(stack);
    (e, id)
}

/// Runs until `done`, at most `s` seconds.
fn until(app: &mut App, s: u32, mut done: impl FnMut(&App) -> bool) -> bool {
    (0..s * 60).any(|_| {
        app.world_mut().resource_mut::<GameClock>().advance(Duration::from_secs_f64(1.0 / 60.0));
        app.update();
        done(app)
    })
}

#[test]
fn only_who_the_games_facts_let_works_the_pot_and_puts_it_back() {
    let mut app = workshop();
    let at = Vec3::new(0.0, 0.0, 0.5);
    let pot = a_box(&mut app, at);
    let (potter, window) = worker(&mut app, 1, "potter", Vec3::ZERO);
    let (smith, _) = worker(&mut app, 2, "smith", Vec3::new(1.5, 0.0, 0.0));

    assert!(until(&mut app, 10, |app| app.world().get::<WalkerActivity>(potter).is_some()), "the potter starts");
    assert_eq!(app.world().get::<WalkerActivity>(potter).unwrap().filled(), [Filled::Prop(pot)]);
    let (mut held, mut smith_works) = (false, false);
    let over = until(&mut app, 60, |app| {
        held |= holds(app, potter);
        smith_works |= app.world().get::<WalkerActivity>(smith).is_some();
        !app.world().resource::<Over>().0.is_empty()
    });
    let done = &app.world().resource::<Over>().0;
    assert!(over && held, "over {over}, held {held}, {:?}", app.world().get::<WalkerActivity>(potter).map(WalkerActivity::doing));
    assert_eq!((done[0].actor, done[0].directive, &done[0].result), (potter, window, &Ok(Outcome::Done)));
    assert!(!smith_works, "the smith is no potter");
    assert!(!holds(&app, potter) && (lies(&app) - at).with_y(0.0).length() < 0.15, "the pot lies at {}", lies(&app));
    let props = &app.world().resource::<LifeProps>().props;
    assert_eq!(props.get(thing_of(PlacementId(1)), "rough"), Some(0.0), "its quantity stays with it");
    assert!(app.world().resource::<AiDirectives>().get(ActorKey(1)).unwrap().get(window).is_some(), "the window goes on");
}

#[test]
fn a_named_activity_ends_its_directive_and_a_lost_body_ends_the_activity() {
    let mut app = workshop();
    a_box(&mut app, Vec3::new(0.0, 0.0, 0.5));
    let (who, _) = worker(&mut app, 1, "nobody", Vec3::ZERO);
    let name = |app: &mut App| {
        let mut stack = DirectiveStack::new(ActorKey(1), GameTime::default());
        let spec = DirectiveSpec::new(DirectiveKind::Custom(RecordId::new("shape_pot")), DirectiveSource::Record);
        let id = stack.push(spec, GameTime::default(), &ModernPolicy, &mut Vec::new());
        app.world_mut().resource_mut::<AiDirectives>().insert(stack);
        id
    };
    let on_stack = |app: &App, id| app.world().resource::<AiDirectives>().get(ActorKey(1)).unwrap().get(id).is_some();

    // Its body is taken while it holds the pot: over at once, the hands empty, the directive kept.
    let id = name(&mut app);
    assert!(until(&mut app, 20, |app| holds(app, who)), "it takes the pot");
    app.world_mut().entity_mut(who).insert(sf_controller_bevy::Held::default());
    assert!(app.world().get::<WalkerActivity>(who).is_none(), "nothing goes on in a held body");
    assert!(until(&mut app, 5, |app| !holds(app, who)), "the hands let go");
    assert_eq!(app.world().resource::<Over>().0[0].result, Ok(Outcome::Preempted));
    assert!(on_stack(&app, id), "it starts afresh when the body is back");

    // Back again: it does it to its end, which takes the directive off.
    app.world_mut().entity_mut(who).remove::<(sf_controller_bevy::Held, Dormant)>();
    assert!(until(&mut app, 60, |app| app.world().resource::<Over>().0.len() == 2), "it goes on");
    assert_eq!(app.world().resource::<Over>().0[1].result, Ok(Outcome::Done));
    assert!(!on_stack(&app, id), "done");
}
