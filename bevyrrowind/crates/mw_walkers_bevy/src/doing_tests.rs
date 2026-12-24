//! A schedule's `Do` window on the walker host ([`crate::doing`]), made-up names: the game's own schedule edges push the
//! directive, the NPC picks an offer of the area around it, performs it and picks again. The room of [`super`]: chair A 2 m
//! east of home, chair B 4 m west.

use sf_ai::place::{Area, PlaceKinds};
use sf_ai::schedule::resolve;
use sf_ai::{DoNear, Doing, PlaceRef, ResolvedSchedule, ScheduleDef, ScheduleRules, doing_of};
use sf_ai_bevy::AiSchedules;
use sf_calendar::{Calendar, CalendarView};
use sf_interaction_bevy::sf_interaction::life::FactValue;
use tes3::esp::Npc;

use super::*;
use crate::doing::ActorFacts;
use sf_people_bevy::doing::LifePlaces;

/// Sitting, standing about, and sitting by a cup (which this room has no cup near enough a chair for).
const THINGS: &str = r#"[
    define(kind: "sf.interact.clip_family", id: "loiter", value: (base: (at: spot))),
    define(kind: "sf.interact.activity", id: "t.perch", value: (bases: ["seat"], roles: {"seat": slot(all: ["seat"])}, moves: [(rest: (60.0, 60.0))])),
    define(kind: "sf.interact.activity", id: "t.loiter", value: (bases: ["loiter"], moves: [(rest: (60.0, 60.0))])),
    define(kind: "sf.interact.activity", id: "t.by_a_cup", value: (
        roles: {"seat": slot(all: ["seat"]), "cup": prop(any: ["tankard"], near: "seat", within_m: 0.5)},
        bases: ["seat"], moves: [(rest: (60.0, 60.0))],
    )),
]"#;

fn at(h: u64, m: u64) -> GameInstant {
    GameInstant::from_minutes(h * 60 + m)
}

fn set_clock(app: &mut App, now: GameInstant) {
    app.world_mut().resource_mut::<GameClock>().now = now;
}

/// The same day for everybody.
struct Everybody(ResolvedSchedule);

impl ScheduleRules for Everybody {
    fn schedule_of(&self, _: ActorKey) -> Option<&ResolvedSchedule> {
        Some(&self.0)
    }
}

/// Toil at home from 09:00 to 20:00 with `offers` (a `sf.ai.place`'s) 6 m around it, at 08:59.
fn toil(app: &mut App, radius_m: f32, offers: &str) {
    let records = format!(
        r#"[define(kind: "sf.ai.schedule", id: "t.day", value: (windows: [(from: "09:00", to: "20:00", place: Anchor("loft"), occasion: "toil", act: Do(radius_m: {radius_m:.1}))])),
            define(kind: "sf.ai.place", id: "net_loft", value: (offers: {{{offers}}}))]"#
    );
    let mut db = RecordDb::new();
    sf_ai::register_schedule_kinds(&mut db).unwrap();
    let src = db.add_source("t", &[]);
    let outcome = apply_record_file(&mut db, src, &records, RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    let cal = CalendarView::new(&Calendar::default()).unwrap();
    let here = Location::new(nav_ws(), home());
    let day = RecordId::new("t.day");
    let def = db.get::<ScheduleDef>(&day).unwrap();
    let sched = resolve(day.clone(), def, &cal, |_: &PlaceRef| Some(here.clone())).unwrap().unwrap();
    let (kinds, issues) = PlaceKinds::from_db(&db);
    assert!(issues.is_empty(), "{issues:?}");
    let mut places = app.world_mut().resource_mut::<LifePlaces>();
    places.kinds = kinds;
    places.areas.insert(Area { id: RecordId::new("t.loft"), kind: RecordId::new("net_loft"), at: here, reach_m: 6.0 });
    // Scale 0: the clock moves by hand.
    app.insert_resource(GameClock::new(at(8, 59), 0.0)).insert_resource(AiSchedules::new(Everybody(sched), cal));
    app.update();
}

fn stack(app: &App, key: u128) -> &DirectiveStack {
    app.world().resource::<AiDirectives>().get(ActorKey(key)).unwrap()
}

/// What `key`'s brain is at.
fn choice(app: &App, key: u128) -> Option<Doing> {
    doing_of(stack(app, key)).cloned()
}

fn offer(app: &App, key: u128) -> Option<String> {
    choice(app, key).map(|d| d.offer)
}

/// What the body of `e` performs, once its base holds it.
fn performs(app: &App, e: Entity) -> Option<String> {
    activity(app, e).filter(|a| a.doing() == "wait").map(|a| a.activity().id.as_str().to_owned())
}

const PERCH: &str = r#""perch": (activity: "t.perch", for: ["toil"], weight: 100000.0, at_once: 1, stay_min: (10.0, 10.0))"#;
const LOITER: &str = r#""loiter": (activity: "t.loiter", for: ["toil"], weight: 0.001)"#;

#[test]
fn a_window_starts_activities_one_at_once_and_its_end_is_polite() {
    let (mut app, _) = room(THINGS);
    let npcs = [1, 2].map(|key| sitter(&mut app, key, Vec3::new(1.0, 0.0, f32::from(u8::try_from(key).unwrap()))));
    toil(&mut app, 3.0, &format!(r#"{PERCH}, {LOITER}, "rite": (activity: "t.loiter", for: ["vigil"], weight: 100000.0)"#));
    assert!(choice(&app, 1).is_none() && activity(&app, npcs[0]).is_none(), "08:59: nothing yet");

    set_clock(&mut app, at(9, 0));
    assert!(until(&mut app, 20, |app| npcs.iter().all(|e| performs(app, *e).is_some())), "{:?}", [1, 2].map(|k| choice(&app, k)));
    let does = npcs.map(|e| performs(&app, e).unwrap());
    let mut sorted = does.clone();
    sorted.sort();
    assert_eq!(sorted, ["t.loiter", "t.perch"], "one perch at once, though there are two chairs; nobody does what is for another occasion");
    let sits = usize::from(does[0] != "t.perch");
    assert_eq!(activity(&app, npcs[sits]).unwrap().filled(), [Filled::Slot(CHAIR_A)], "the nearest chair");
    let key = |i: usize| i as u128 + 1;

    // Its stay over with nothing better: it goes on, and never leaves the chair.
    let first = choice(&app, key(sits)).unwrap();
    assert!(first.until.is_some_and(|u| u >= at(9, 10) && u < at(9, 12)), "{first:?}");
    set_clock(&mut app, at(9, 15));
    until(&mut app, 2, |_| false);
    let on = choice(&app, key(sits)).unwrap();
    assert!(on.since == first.since && on.until > first.until && performs(&app, npcs[sits]).as_deref() == Some("t.perch"), "{on:?}");
    assert!(results(&app).is_empty());

    // The window's end: both leave politely and the routine goes on.
    set_clock(&mut app, at(20, 0));
    assert!(until(&mut app, 20, |app| results(app).len() == 2), "{:?}", results(&app));
    assert!(results(&app).iter().all(|r| *r == Ok(Outcome::Ended)), "{:?}", results(&app));
    app.update();
    for (i, e) in npcs.iter().enumerate() {
        assert_eq!(left(&app, *e, key(i)), [""; 0]);
        assert_eq!(stack(&app, key(i)).iter().map(|d| d.spec.source).collect::<Vec<_>>(), [DirectiveSource::Record]);
    }
}

/// One activity at an area 14 m off, stayed at for ten minutes (game minutes are seconds here); it starts at home.
fn far_off(app: &mut App) -> Entity {
    let npc = sitter(app, 1, Vec3::new(-1.0, 0.0, 1.0));
    toil(app, 15.0, r#""pace": (activity: "t.pace", for: ["toil"], stay_min: (10.0, 10.0))"#);
    let mut places = app.world_mut().resource_mut::<LifePlaces>();
    places.areas = sf_ai::place::Areas::default();
    let there = Location::new(nav_ws(), home().offset(Vec3::X * 14.0));
    places.areas.insert(Area { id: RecordId::new("t.quay"), kind: RecordId::new("net_loft"), at: there, reach_m: 3.0 });
    app.insert_resource(GameClock::new(at(9, 0), 60.0)).add_systems(bevy_app::First, |time: Res<Time<Virtual>>, mut clock: ResMut<GameClock>| {
        clock.advance(time.delta());
    });
    npc
}

const PACE: &str = r#"[
    define(kind: "sf.interact.clip_family", id: "loiter", value: (base: (at: spot))),
    define(kind: "sf.interact.activity", id: "t.pace", value: (bases: ["loiter"], spot: (away_m: (0.5, 1.5)), moves: [(rest: (60.0, 60.0))])),
]"#;

/// The time somebody stays at something is the time they are at it, however far the walk there was (real Balmora,
/// 2026-12-08: what was chosen for 5 minutes was over on the way).
#[test]
fn the_stay_is_counted_from_when_the_body_is_in_place() {
    let (mut app, _) = room(PACE);
    let npc = far_off(&mut app);
    let clock = |app: &App| app.world().resource::<GameClock>().now;
    assert!(until(&mut app, 60, |app| performs(app, npc).is_some()), "{:?} {:?}", choice(&app, 1), results(&app));
    let (since, there) = (choice(&app, 1).expect("at it").since, clock(&app));
    assert!(there.0 - since.0 > 5 * 60_000, "a walk of some minutes: {since:?} to {there:?}");
    assert_eq!(results(&app), [], "it was not given up on the way");
    until(&mut app, 1, |_| false);
    let d = choice(&app, 1).expect("at it");
    let stays = d.until.expect("a stay").0.saturating_sub(there.0);
    assert!((595_000..=605_000).contains(&stays), "ten minutes from when it was there, not {} s", stays / 1000);
}

/// A way that takes longer than the tunable says is given up, and the brain hears of it.
#[test]
fn a_way_too_long_is_given_up() {
    let (mut app, _) = room(PACE);
    let npc = far_off(&mut app);
    tune(&mut app, &sf_interaction_bevy::ACTIVITY_WAY_MAX_S, 2.0);
    assert!(until(&mut app, 8, |app| !results(app).is_empty()), "{:?} {:?}", doing(&app, npc), choice(&app, 1));
    assert!(matches!(results(&app).as_slice(), [Ok(Outcome::Failed(_))]), "{:?}", results(&app));
    app.update();
    app.update();
    assert_eq!(choice(&app, 1), None, "it rests there for `ai.slots.repick_s`, and there is nothing else");
}

/// The stay of one ends and the other, who looks again, finds room: an offer is taken over.
#[test]
fn it_changes_to_another_offer_when_its_stay_is_over() {
    let (mut app, _) = room(THINGS);
    let npc = sitter(&mut app, 1, Vec3::new(1.0, 0.0, 1.0));
    // The perch closes at 10:00.
    toil(&mut app, 3.0, &format!(r#""perch": (activity: "t.perch", for: ["toil"], weight: 100000.0, hours: [("09:00", "10:00")]), {LOITER}"#));
    set_clock(&mut app, at(9, 0));
    assert!(until(&mut app, 20, |app| performs(app, npc).as_deref() == Some("t.perch")));
    let directive = stack(&app, 1).serving().unwrap().id;
    set_clock(&mut app, at(10, 0));
    assert!(until(&mut app, 20, |app| performs(app, npc).as_deref() == Some("t.loiter")), "{:?}", choice(&app, 1));
    assert_eq!(results(&app), [Ok(Outcome::Ended)], "the chair was left politely first");
    assert_eq!(stack(&app, 1).serving().unwrap().id, directive, "one directive for the whole window");
    assert!(app.world().resource::<InteractionClaims>().0.claim_on(CHAIR_A).is_none());
}

/// What the counts say is there and the host cannot bind (a cup, but near no chair) does not start; the brain picks
/// something else at once and leaves it for `ai.slots.repick_s`.
#[test]
fn what_does_not_start_is_not_picked_again_for_now() {
    let (mut app, _) = room(THINGS);
    spawn_item(&mut app, &nav_ws(), 0x77, CUP, home().offset(Vec3::new(0.0, CUP_HALF.y, 3.0)), CUP_HALF);
    let npc = sitter(&mut app, 1, Vec3::new(1.0, 0.0, 1.0));
    until(&mut app, 1, |_| false);
    toil(&mut app, 3.0, &format!(r#""cup": (activity: "t.by_a_cup", for: ["toil"], weight: 100000.0), {LOITER}"#));
    set_clock(&mut app, at(9, 0));
    assert!(until(&mut app, 20, |app| performs(app, npc).as_deref() == Some("t.loiter")), "{:?} {:?}", choice(&app, 1), results(&app));
    assert!(matches!(results(&app).as_slice(), [Err(why)] if why.contains("seat")), "tried once: {:?}", results(&app));
}

/// A shelter from the weather or a lamp round (`Ambient`), a talk or a fight (reactions and what takes the body: the ends of
/// `every_end_at_every_step_leaves_nothing_held_or_claimed`) come first; then the same choice starts afresh.
#[test]
fn what_ranks_above_a_window_comes_first_and_the_choice_waits() {
    let (mut app, _) = room(THINGS);
    let npc = sitter(&mut app, 1, Vec3::new(1.0, 0.0, 1.0));
    toil(&mut app, 3.0, PERCH);
    set_clock(&mut app, at(9, 0));
    assert!(until(&mut app, 20, |app| performs(app, npc).is_some()));
    let was = choice(&app, 1).unwrap();
    let shelter = DirectiveKind::StayNear { home: Location::new(nav_ws(), home()), radius: 1.0 };
    let id = push_from(&mut app, 1, shelter, DirectiveSource::Ambient);
    assert!(until(&mut app, 10, |app| activity(app, npc).is_none()), "{:?}", doing(&app, npc));
    assert_eq!(results(&app), [Ok(Outcome::Preempted)]);
    assert_eq!((stack(&app, 1).serving().unwrap().id, choice(&app, 1)), (id, Some(was.clone())), "the choice waits under it");
    cancel(&mut app, 1, id);
    assert!(until(&mut app, 20, |app| performs(app, npc).as_deref() == Some("t.perch")));
    assert_eq!(choice(&app, 1), Some(was));
}

/// Nothing is offered, or nothing it can do: the window is the stay it was before, a post of radius 0 at its own place.
#[test]
fn a_place_with_nothing_to_do_is_a_plain_stay() {
    for (radius, offers) in [(3.0, ""), (0.0, r#""cup": (activity: "t.by_a_cup", for: ["toil"])"#), (0.0, r#""x": (activity: "t.perch", for: ["toil"], when: ["self.class is netmaker"])"#)] {
        let (mut app, _) = room(THINGS);
        let npc = sitter(&mut app, 1, Vec3::new(1.5, 0.0, 1.5));
        toil(&mut app, radius, offers);
        set_clock(&mut app, at(9, 0));
        assert!(!until(&mut app, 12, |app| activity(app, npc).is_some()), "{offers}");
        assert!(results(&app).is_empty());
        let serving = stack(&app, 1).serving().unwrap();
        assert!(matches!(&serving.spec.kind, DirectiveKind::Do(d) if matches!(&**d, DoNear { doing: None, .. })), "{:?}", serving.spec.kind);
        let off = app.world().get::<Mover>(npc).unwrap().loco.position.delta_f32(home()).with_y(0.0).length();
        assert!(off <= radius + 0.6, "{off} m from its place");
        if radius == 0.0 {
            assert!(app.world().get::<Walker>(npc).unwrap().driver.planner.keeps_post());
        }
    }
}

/// An offer at a landmark is there while the landmark burns in the area; a spot some steps off stays in it.
#[test]
fn an_offer_at_a_landmark_needs_one_in_its_area() {
    let more = r#"[
        define(kind: "sf.interact.clip_family", id: "loiter", value: (base: (at: spot))),
        define(kind: "sf.interact.landmark", id: "t_brazier", value: (is: "glow")),
        define(kind: "sf.interact.activity", id: "t.glow", value: (
            bases: ["loiter"], roles: {"it": landmark(is: "glow", within_m: 1.0)}, spot: (before: "it", off_m: 1.2), moves: [(rest: (60.0, 60.0))],
        )),
        define(kind: "sf.interact.activity", id: "t.pace", value: (bases: ["loiter"], spot: (away_m: (4.0, 9.0)), moves: [(rest: (60.0, 60.0))])),
    ]"#;
    let offers = r#""glow": (activity: "t.glow", for: ["toil"], weight: 100000.0), "pace": (activity: "t.pace", for: ["toil"], weight: 0.001, stay_min: (10.0, 10.0))"#;
    let (mut app, _) = room(more);
    let npc = sitter(&mut app, 1, Vec3::new(1.0, 0.0, 3.0));
    // Outside the area: not there for it.
    super::super::mannerism_tests::light(&mut app, "t_brazier", 900, Vec3::new(0.0, 0.0, 8.0));
    toil(&mut app, 3.0, offers);
    set_clock(&mut app, at(9, 0));
    assert!(until(&mut app, 20, |app| performs(app, npc).as_deref() == Some("t.pace")), "{:?} {:?}", choice(&app, 1), results(&app));
    let off = app.world().get::<Mover>(npc).unwrap().loco.position.delta_f32(home()).with_y(0.0).length();
    assert!(off <= 6.3, "within the area: {off} m from its middle");
    super::super::mannerism_tests::light(&mut app, "t_brazier", 901, Vec3::new(-3.0, 0.0, 3.0));
    set_clock(&mut app, at(9, 15));
    assert!(until(&mut app, 20, |app| performs(app, npc).as_deref() == Some("t.glow")), "{:?} {:?}", choice(&app, 1), results(&app));
    assert_eq!(activity(&app, npc).unwrap().filled(), [Filled::Landmark(PlacementId(901))]);
}

/// A goal reached: it picks again, and the cup it emptied is not there for the next round.
#[test]
fn a_drink_is_done_and_the_next_thing_is_picked() {
    let Some(asset) = humanoid() else { return };
    let (mut app, _, npc, _) = tavern_with(THINGS, asset, Vec3::new(-0.5, 0.0, 1.5));
    toil(&mut app, 3.0, &format!(r#""drink": (activity: "{ROUND}", for: ["toil"], weight: 100000.0), {LOITER}"#));
    set_clock(&mut app, at(9, 0));
    let mut picked = Vec::new();
    let over = until(&mut app, 90, |app| {
        let o = offer(app, NPC);
        if picked.last() != Some(&o) {
            picked.push(o);
        }
        performs(app, npc).as_deref() == Some("t.loiter")
    });
    assert!(over, "{picked:?} {:?}", results(&app));
    assert_eq!(results(&app), [Ok(Outcome::Done)]);
    let picks: Vec<&str> = picked.iter().flatten().map(String::as_str).collect();
    assert_eq!(picks, ["drink", "loiter"]);
    // Much later, with the drink no longer resting: the cup is still empty.
    set_clock(&mut app, at(12, 0));
    app.world_mut().resource_mut::<LifePlaces>().switches.set("t", true);
    until(&mut app, 2, |_| false);
    assert_eq!(offer(&app, NPC).as_deref(), Some("loiter"));
}

#[test]
fn an_actor_has_the_facts_of_its_record() {
    let npc = Npc { class: "Net Maker".into(), faction: "Guild".into(), data: tes3::esp::NpcData { rank: 3, ..Default::default() }, ..Default::default() };
    let facts = ActorFacts::of_npc(&npc);
    let id = |s: &str| FactValue::Id(RecordId::new(s));
    assert_eq!(facts.get("self.class", 9.5), id("net maker"));
    assert_eq!(facts.get("self.faction", 9.5), id("guild"));
    assert_eq!(facts.get("self.rank", 9.5), FactValue::Int(3));
    assert_eq!(facts.get("world.hour", 9.5), FactValue::Float(9.5));
    assert_eq!(facts.get("self.mood", 9.5), FactValue::Missing);
    assert_eq!(ActorFacts::of_npc(&Npc::default()).get("self.rank", 0.0), FactValue::Missing, "no faction, no rank");
}

/// One that wants nothing of the body leaves it to its routine: it is at it (and counted), and walks about as before.
#[test]
fn an_offer_that_wants_nothing_of_the_body_leaves_it_to_its_routine() {
    let (mut app, _) = room(r#"[define(kind: "sf.interact.activity", id: "t.about", value: (moves: [(rest: (9.0, 9.0))]))]"#);
    let npc = sitter(&mut app, 1, Vec3::new(1.0, 0.0, 1.0));
    toil(&mut app, 3.0, r#""about": (activity: "t.about", for: ["toil"], stay_min: (10.0, 10.0))"#);
    set_clock(&mut app, at(9, 0));
    let from = app.world().get::<Mover>(npc).unwrap().loco.position;
    let mut far = 0.0f32;
    until(&mut app, 30, |app| {
        far = far.max(app.world().get::<Mover>(npc).unwrap().loco.position.delta_f32(from).length());
        assert!(activity(app, npc).is_none() && app.world().get::<WalkerBody>(npc).is_some_and(|b| b.asked(Part::Activity).is_none()));
        false
    });
    assert_eq!(offer(&app, 1).as_deref(), Some("about"));
    assert!(far > 0.5, "it wanders: {far} m");
    assert!(results(&app).is_empty(), "nothing failed");
}

/// The shipped places: every offer names a loaded activity this body can play, every fact it asks is answered; the work on
/// stand-ins is in the one group that takes it out.
#[test]
fn the_shipped_offers_can_be_played() {
    let (app, _) = room("");
    let mut db = RecordDb::new();
    mw_ai::schedules::register_schedule_kinds(&mut db).unwrap();
    let src = db.add_source("mw", &[]);
    for file in ["records/places.ron", "records/schedules.ron"] {
        let outcome = apply_record_file(&mut db, src, &mw_base::GAME.text(file), RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    }
    let (kinds, issues) = PlaceKinds::from_db(&db);
    assert!(issues.is_empty(), "{issues:?}");
    let uses = app.world().resource::<ObjectUseData>();
    let animator = humanoid().map(Animator::new);
    for (place, offers) in kinds.iter() {
        for (name, o) in offers {
            let record = uses.life().activities.get(&o.activity).unwrap_or_else(|| panic!("{place}/{name}: no {}", o.activity));
            let Some(animator) = &animator else { continue };
            let row = |stand_ins| sf_people_bevy::doing::plays(uses.table(), uses.life(), record, stand_ins, animator);
            assert!(row(true).playable, "{place}/{name}");
            println!("{place}/{name}: {}, without a clip {:?}", o.activity, row(true).missing);
        }
    }
}

/// The shipped work on stand-ins, through a window: taken, used, and put back when the window ends.
#[test]
fn the_shipped_stand_in_work_runs_and_ends_clean() {
    // The hammer on the table beside the cup, the broom upright on the floor.
    for (id, item, half, at_m) in [
        ("work.sweep", "misc_com_broom_01", Vec3::new(0.1, 0.7, 0.1), Vec3::new(-1.5, 0.0, -1.0)),
        ("work.hammer", "hammer_repair", Vec3::new(0.04, 0.12, 0.04), Vec3::new(1.55, 0.8, 1.3)),
    ] {
        let Some(asset) = humanoid() else { return };
        let (mut app, _, npc, _) = tavern_with("", asset, Vec3::new(-0.5, 0.0, 1.5));
        spawn_item(&mut app, &nav_ws(), 0x78, item, home().offset(at_m + Vec3::Y * (half.y + 0.002)), half);
        until(&mut app, 1, |_| false);
        toil(&mut app, 3.0, &format!(r#""x": (activity: "{id}", for: ["toil"])"#));
        set_clock(&mut app, at(9, 0));
        let mut uses = BTreeSet::new();
        until(&mut app, 25, |app| {
            uses.extend(app.world().get::<ActiveUse>(npc).map(|a| a.use_id.as_str().to_owned()));
            false
        });
        println!("{id}: {uses:?}, at {:?}, now {:?}, {:?}", choice(&app, NPC).map(|c| c.activity), doing(&app, npc), results(&app));
        assert!(uses.contains("hammer.strike") || uses.contains("broom.sweep"), "{id}: {uses:?} {:?}", results(&app));
        assert!(results(&app).is_empty(), "{id}: {:?}", results(&app));
        set_clock(&mut app, at(20, 0));
        assert!(until(&mut app, 20, |app| !results(app).is_empty()), "{id}: {:?}", doing(&app, npc));
        assert_eq!(results(&app), [Ok(Outcome::Ended)], "{id}");
        app.update();
        assert_eq!(left(&app, npc, NPC), [""; 0], "{id}");
    }
}

/// The shipped activities on one's feet, on the baked body and through a window: it has every clip they name, plays them with
/// no stand-in at all, one after another, and leaves clean. Printed: which it played in 40 s.
#[test]
fn the_shipped_standing_activities_play_their_clips() {
    use sf_interaction_bevy::sf_interaction::life::Do;
    let Some(asset) = humanoid() else { return };
    for id in ["rest.warm_hands", "rest.watch", "rest.take_the_air", "rest.tipsy", "rest.kneel_inspect"] {
        let (mut app, _) = room(&mw_base::GAME.text("records/mannerisms.ron"));
        app.add_plugins(SfAnimPlugin);
        set_stand_ins(&mut app, false);
        let npc = spawn_npc(&mut app, NPC, Vec3::new(0.0, 0.0, 3.0), asset.clone());
        super::super::mannerism_tests::light(&mut app, "light_pitfire00", 900, Vec3::new(-2.0, 0.0, 3.0));
        let uses = app.world().resource::<ObjectUseData>();
        let record = uses.life().activities[&RecordId::new(id)].clone();
        let row = sf_people_bevy::doing::plays(uses.table(), uses.life(), &record, false, &Animator::new(asset.clone()));
        assert!(row.playable && row.missing.is_empty(), "{id}: {:?} (a bake without them?)", row.missing);
        let named: BTreeSet<String> = record.entries.iter().filter_map(|e| if let Do::Play(m) = &e.what { Some(m.id.as_str().to_owned()) } else { None }).collect();
        toil(&mut app, 3.0, &format!(r#""x": (activity: "{id}", for: ["toil"])"#));
        set_clock(&mut app, at(9, 0));
        let mut played = Vec::new();
        until(&mut app, 40, |app| {
            let now = activity(app, npc).and_then(|a| a.clip().map(|(c, _)| c.to_owned()));
            if played.last() != Some(&now) {
                played.push(now);
            }
            false
        });
        let played: Vec<String> = played.into_iter().flatten().collect();
        println!("{id}: {played:?}");
        assert!(played.len() >= 2 && played.iter().all(|c| named.contains(&c.to_ascii_lowercase())), "{id}: {played:?} of {named:?}, {:?}", results(&app));
        assert!(results(&app).is_empty(), "{id}: {:?}", results(&app));
        set_clock(&mut app, at(20, 0));
        assert!(until(&mut app, 10, |app| !results(app).is_empty()), "{id}: {:?}", doing(&app, npc));
        assert_eq!(results(&app), [Ok(Outcome::Ended)], "{id}");
        app.update();
        assert_eq!(left(&app, npc, NPC), [""; 0], "{id}");
    }
}
