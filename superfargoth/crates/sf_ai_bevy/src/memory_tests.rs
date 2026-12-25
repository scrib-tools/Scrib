//! `memory`: who sees a deed knows it, word goes round among people who stand together, and only while it is switched on.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time};
use glam::Vec3;
use sf_ai::GameTime;
use sf_ai::memory::{Deed, FactKinds};
use sf_ids::{ActorKey, PlayerKey};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_rpg::exchange::ChatCue;
use sf_rpg::rules::{DialogueTick, FactValue, event};
use std::time::Duration;

use crate::memory::*;
use crate::sight_tests::{PLAYER, Walls, app as sight_app, target, wpos};
use crate::{AiActor, AiObserver};

const SEER: u128 = 1;
const FRIEND: u128 = 2;
const OTHER: u128 = 3;
const PERIOD: f32 = 10.0;

/// The player at the origin. The seer stands 6 m off and faces them; friend and other stand behind a wall, each 2 m further.
fn yard() -> App {
    let mut app = sight_app(60.0);
    app.add_plugins(AiMemoryPlugin::<Walls>::default());
    let mut db = RecordDb::new();
    FactKinds::register(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    let text = r#"[define(kind: "sf.ai.fact_kind", id: "broke_pot", value: (shareable: true, max_hops: 3, salience: 0.8, half_life_days: 10.0))]"#;
    assert!(apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap().errors.is_empty());
    app.insert_resource(AiMemory::from_db(&db));
    app.insert_resource(AiMemorySettings { enabled: true, swap_period_s: PERIOD, ..Default::default() });
    app.world_mut().resource_mut::<Walls>().0.push((Vec3::new(1.0, 0.0, -5.0), Vec3::new(9.0, 3.0, -4.5)));
    target(&mut app, Vec3::ZERO);
    for (key, x) in [(SEER, 0.0), (FRIEND, 2.0), (OTHER, 4.0)] {
        app.world_mut().spawn((AiActor(ActorKey(key)), AiObserver { eye_m: 1.6 }, AiStands { feet: wpos(Vec3::new(x, 0.0, -6.0)), yaw: 0.0, radius: 0.0 }, AiMingles));
    }
    app
}

fn break_pot(app: &mut App) {
    let deed = Deed { kind: RecordId::new("broke_pot"), subject: ActorKey::player(player()), about: None, place: None, value: 1 };
    app.world_mut().write_message(AiDeedDone { deed, at: wpos(Vec3::ZERO) });
    app.world_mut().run_schedule(FixedUpdate);
}

fn player() -> PlayerKey {
    let sf_ai::PerceptTarget::Player(key) = PLAYER else { panic!("the target is a player") };
    key
}

/// One exchange later.
fn wait(app: &mut App) {
    app.world_mut().resource_mut::<Time<Fixed>>().advance_by(Duration::from_secs_f32(PERIOD));
    app.world_mut().run_schedule(FixedUpdate);
}

/// How many mouths it came through to each; `None`: has not heard.
fn hops(app: &App) -> [Option<u8>; 3] {
    let (memory, settings) = (app.world().resource::<AiMemory>(), AiMemorySettings::default());
    let settings = AiMemorySettings { enabled: true, ..settings };
    let recall = memory.recall(&settings, GameTime::default()).unwrap();
    [SEER, FRIEND, OTHER].map(|k| recall.store.known(ActorKey(k), &recall.rules).first().map(|k| k.hops))
}

#[test]
fn who_saw_it_knows_and_word_goes_down_the_row() {
    let mut app = yard();
    break_pot(&mut app);
    assert_eq!(hops(&app), [Some(0), None, None], "a wall hides it from the others");
    wait(&mut app);
    // At this exchange they are seen in company for the first time or have talked once; three more reach the last.
    for _ in 0..3 {
        wait(&mut app);
    }
    assert_eq!(hops(&app), [Some(0), Some(1), Some(2)]);
    let told: Vec<_> = app.world().resource::<Messages<AiNewsTold>>().iter_current_update_messages().map(|t| (t.teller.0, t.listener.0)).collect();
    assert_eq!(told, [(SEER, FRIEND), (FRIEND, OTHER)]);
    // Said aloud, the first had it from nobody and the second from one.
    let settings = AiMemorySettings { enabled: true, ..AiMemorySettings::default() };
    let memory = app.world().resource::<AiMemory>();
    let cues: Vec<_> = app.world().resource::<Messages<AiNewsTold>>().iter_current_update_messages()
        .map(|t| t.cue(memory, &settings, GameTime::default(), DialogueTick(7)).unwrap()).collect();
    let hops = |c: &ChatCue| c.context.iter().find(|(k, _)| *k == event::HOPS).map(|(_, v)| v.clone());
    assert_eq!([hops(&cues[0]), hops(&cues[1])], [Some(FactValue::Int(0)), Some(FactValue::Int(1))]);
    assert!(cues.iter().all(|c| c.concept.as_str().starts_with(NEWS_CONCEPT) && c.tick == DialogueTick(7)));
}

/// Somebody whose own body is a wall to sight still sees past it.
#[test]
fn ones_own_body_hides_nothing() {
    let mut app = yard();
    app.world_mut().resource_mut::<Walls>().0.push((Vec3::new(-0.3, 0.0, -6.3), Vec3::new(0.3, 1.8, -5.7)));
    break_pot(&mut app);
    assert_eq!(hops(&app)[0], None, "a body of no size sees its inside");
    for mut body in app.world_mut().query::<&mut AiStands>().iter_mut(app.world_mut()) {
        body.radius = 0.3;
    }
    break_pot(&mut app);
    assert_eq!(hops(&app)[0], Some(0));
}

#[test]
fn who_walks_past_hears_nothing() {
    let mut app = yard();
    break_pot(&mut app);
    let friend = app.world_mut().query::<(Entity, &AiActor)>().iter(app.world()).find(|(_, a)| a.0.0 == FRIEND).unwrap().0;
    // Near at one exchange, gone at the next, again and again.
    for i in 0..6 {
        let x = if i % 2 == 0 { 2.0 } else { 60.0 };
        app.world_mut().entity_mut(friend).insert(AiStands { feet: wpos(Vec3::new(x, 0.0, -6.0)), yaw: 0.0, radius: 0.0 });
        wait(&mut app);
    }
    assert_eq!(hops(&app), [Some(0), None, None]);
}

#[test]
fn switched_off_nobody_remembers() {
    let mut app = yard();
    app.world_mut().resource_mut::<AiMemorySettings>().enabled = false;
    break_pot(&mut app);
    wait(&mut app);
    assert_eq!(hops(&app), [None; 3]);
    assert!(app.world().resource::<AiMemory>().recall(&AiMemorySettings::default(), GameTime::default()).is_none());
    assert!(memory_save(app.world()).is_none(), "and a save holds nothing of it");
}

#[test]
fn a_save_brings_back_who_knows_what() {
    let mut app = yard();
    break_pot(&mut app);
    let saved = memory_save(app.world()).expect("somebody knows something");
    app.world_mut().resource_mut::<AiMemory>().store = sf_ai::memory::MemoryStore::default();
    memory_load(app.world_mut(), saved);
    assert_eq!(hops(&app), [Some(0), None, None]);
}

#[test]
fn the_switch_and_the_numbers_come_from_the_tunables() {
    use sf_tunables_bevy::{SetBy, SetTunable};
    let mut app = App::new();
    app.add_plugins((bevy::MinimalPlugins, sf_console_bevy::ConsolePlugin)).init_resource::<Walls>();
    app.add_plugins((crate::AiSightPlugin::<Walls>::default(), AiMemoryPlugin::<Walls>::default()));
    app.update();
    assert!(!app.world().resource::<AiMemorySettings>().enabled, "off until the owner has seen it");
    for (name, value) in [("ai.memory.enabled", "true"), ("ai.gossip.swap_period_s", "3"), ("ai.gossip.max_hops", "1")] {
        app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    }
    app.update();
    let s = *app.world().resource::<AiMemorySettings>();
    assert!(s.enabled && (s.swap_period_s - 3.0).abs() < 1e-6 && s.rules.max_hops == 1, "{s:?}");
}
