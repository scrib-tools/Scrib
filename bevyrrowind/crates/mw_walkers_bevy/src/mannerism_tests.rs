//! The everyday gestures' host ([`crate::mannerism`]): who makes one when, what it does to the body, and the switch.

use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec3};
use mw_game_core::player::PlayerBody;
use mw_interaction::{LightFacts, light_interactable};
use sf_action_bevy::ActionBody;
use sf_ai::ActorKey;
use sf_ai_bevy::{AiActor, AiAwareness, AiPerceptClock, AiPerceptionSettings};
use sf_anim_bevy::Animator;
use sf_controller::{Locomotion, MoverParams};
use sf_controller_bevy::{Held, Mover};
use sf_coords::WorldPos;
use sf_interaction_bevy::sf_interaction::Frame;
use sf_interaction_bevy::{IndexChange, ObjectUseData};
use sf_interaction_bevy::sf_interaction::data::Vocabulary;
use sf_interaction_bevy::sf_interaction::mannerism::MannerismTable;
use sf_interaction_bevy::sf_interaction::performer::{Ask, Channel, Channels, Strength};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_world::PlacementId;

use super::drive_tests::{app_with, home, nav_ws, spawn_wanderer};
use super::performer_tests::meet;
use super::slot_use_tests::{asset, chair, chairs_app};
use crate::ambient::AmbientShelters;
use crate::in_view::{AiViewer, View};
use crate::mannerism::{Falling, MannerismRun, Mannerisms};
use crate::performer::{Part, WalkerBody, displace};

const HZ: usize = 60;
const SHIPPED: &str = include_str!("../../mw_mods/data/records/mannerisms.ron");
const GRAPH: &str = include_str!("../../mw_graphs/data/animation/graphs/mw_humanoid.animgraph.ron");

fn db(text: &str) -> RecordDb {
    let mut db = RecordDb::new();
    sf_interaction_bevy::sf_interaction::data::register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    let out = apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap();
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    db
}

fn street() -> App {
    app_with(dress)
}

/// The shipped rows, outdoors, seen from 5 m up.
pub(super) fn dress(app: &mut App) {
    let mut data = ObjectUseData::default();
    data.rebuild(&db(SHIPPED), &Vocabulary::default());
    assert!(data.issues().is_empty(), "{:?}", data.issues());
    if !app.is_plugin_added::<TunablesPlugin>() {
        app.add_plugins(TunablesPlugin);
    }
    app.insert_resource(data).insert_resource(AmbientShelters { exterior: nav_ws(), ..AmbientShelters::new(std::collections::BTreeSet::new()) });
    let view = View { eye: home().offset(Vec3::Y * 5.0), rotation: Quat::IDENTITY, fov_y: 1.0, aspect: 1.5 };
    app.world_mut().spawn(AiViewer(view));
}

/// Somebody who stands at `at`, whose body has `clips`.
fn stander(app: &mut App, key: u128, at: Vec3, clips: &[&str]) -> Entity {
    let e = spawn_wanderer(app, &nav_ws(), home().offset(at), key, 7);
    let body = app.world_mut().spawn(Animator::new(asset(&clips.join("\", \"")))).id();
    app.world_mut().get_mut::<Mover>(e).unwrap().animator = Some(body);
    // It stays where it is: every step of its wander is a stand with an idle.
    let mut walker = app.world_mut().get_mut::<super::Walker>(e).unwrap();
    walker.driver.planner.wander.distance = 0.0;
    walker.driver.planner.wander.idle_chances = [100; 8];
    walker.driver.planner.idle_mult = 1.0;
    app.world_mut().entity_mut(e).insert((AiActor(ActorKey(key)), AiAwareness::default()));
    e
}

pub(super) fn set(app: &mut App, id: &str, value: &str) {
    app.world_mut().write_message(SetTunable::new(id, value, SetBy::Console));
    app.update();
}

pub(super) fn run(app: &App, e: Entity) -> Option<&MannerismRun> {
    app.world().get::<MannerismRun>(e)
}

/// Runs until `e` plays a gesture; its clip.
pub(super) fn gesture(app: &mut App, e: Entity, secs: usize) -> Option<String> {
    (0..secs * HZ).find_map(|_| {
        app.update();
        run(app, e).filter(|r| r.plays()).map(|r| r.clip.clone())
    })
}

fn montage(app: &App, e: Entity) -> bool {
    let a = app.world().get::<Animator>(app.world().get::<Mover>(e).unwrap().animator.unwrap()).unwrap();
    a.instance.montage(a.asset.graph.slot(mw_graphs::build::slots::FULL).unwrap()).is_some()
}

#[test]
fn the_shipped_rows_are_valid_and_their_clips_are_in_the_humanoid_graph() {
    let (table, issues) = MannerismTable::from_db(&db(SHIPPED));
    assert!(issues.is_empty(), "{issues:?}");
    assert!(!table.rows().is_empty() && table.landmark_count() > 0);
    for m in table.rows() {
        assert!(GRAPH.contains(&format!("\"{}\": (source:", m.clip)), "{}: no clip {}", m.id.as_str(), m.clip);
        assert!(m.when.near.as_ref().is_none_or(|n| n.landmark == "fire"), "{}: no landmark is that", m.id.as_str());
    }
}

#[test]
fn rain_makes_people_shiver_and_the_body_is_borrowed_until_something_needs_it() {
    let mut app = street();
    let e = stander(&mut app, 1, Vec3::ZERO, &["life.shiver"]);
    assert_eq!(gesture(&mut app, e, 60), None, "dry: the only clip it has does not fit");
    app.insert_resource(Falling(vec![(RecordId::new("mw_precip/rain"), 0.8)]));
    assert_eq!(gesture(&mut app, e, 60).as_deref(), Some("life.shiver"));
    let body = app.world().get::<WalkerBody>(e).unwrap();
    assert_eq!([Channel::Pose, Channel::HandL, Channel::Gaze, Channel::Mouth].map(|c| body.driver(c)), [Some(Part::Gesture), Some(Part::Gesture), Some(Part::Gesture), None]);
    assert!(montage(&app, e));

    // A hand that is needed ends it at once, clip and channels.
    app.world_mut().get_mut::<WalkerBody>(e).unwrap().set(Part::Errand, Some(displace(Channels::HAND_R, Channels::NONE)));
    app.update();
    assert!(run(&app, e).is_none() && !montage(&app, e));
    assert_eq!(app.world().get::<WalkerBody>(e).unwrap().asked(Part::Gesture), None);
}

#[test]
fn a_held_body_loses_its_gesture() {
    let mut app = street();
    let e = stander(&mut app, 1, Vec3::ZERO, &["life.look_around"]);
    assert!(gesture(&mut app, e, 60).is_some());
    app.world_mut().entity_mut(e).insert(Held);
    app.update();
    assert!(run(&app, e).is_none() && !montage(&app, e));
}

#[test]
fn work_done_is_stretched_after() {
    let mut app = street();
    set(&mut app, "interact.mannerism.moment_share", "1.0");
    let e = stander(&mut app, 1, Vec3::ZERO, &["life.stretch"]);
    let work = |app: &mut App, secs: usize| {
        let ask = Ask { strength: Strength::Displace, needs: Channels::POSE, keeps: Channels::NONE };
        app.world_mut().get_mut::<WalkerBody>(e).unwrap().set(Part::Lamp, Some(ask));
        for _ in 0..secs * HZ {
            app.update();
            assert!(run(app, e).is_none(), "a gesture at work");
        }
        app.world_mut().get_mut::<WalkerBody>(e).unwrap().set(Part::Lamp, None);
    };
    app.update();
    work(&mut app, 2);
    assert_eq!(gesture(&mut app, e, 12), None, "two seconds are no work");
    work(&mut app, 10);
    assert_eq!(gesture(&mut app, e, 4).as_deref(), Some("life.stretch"));
}

/// The wired tunables: an override through the store changes who makes gestures, how often, and the Classic switch gives
/// the idles back.
#[test]
fn the_switch_and_an_override_reach_the_bodies() {
    let mut app = street();
    let e = stander(&mut app, 1, Vec3::ZERO, &["life.look_around"]);
    let beast = stander(&mut app, 2, Vec3::X * 4.0, &["other"]);
    for _ in 0..2 {
        app.update();
    }
    let replaced = |app: &App, e: Entity| app.world().get::<Mannerisms>(e).unwrap().replace_idles();
    assert!(replaced(&app, e) && !replaced(&app, beast), "a body with none of the clips keeps its idles");

    set(&mut app, "interact.mannerism.seen_m", "5.0");
    let eye = app.world_mut().query::<&mut AiViewer>().single_mut(app.world_mut()).map(|mut v| v.0.eye = home().offset(Vec3::X * 30.0));
    eye.unwrap();
    assert_eq!(gesture(&mut app, e, 60), None, "nobody near enough to see it");
    set(&mut app, "interact.mannerism.seen_m", "45.0");
    assert!(gesture(&mut app, e, 60).is_some());

    set(&mut app, "mw.rules.ai.mannerisms", "false");
    for _ in 0..HZ {
        app.update();
    }
    assert!(run(&app, e).is_none() && !montage(&app, e) && !replaced(&app, e), "Classic: the idles are back");
    assert_eq!(gesture(&mut app, e, 60), None);
}

fn light(app: &mut App, record: &str, placement: u128, at: Vec3) {
    let facts = LightFacts { radius_m: 7.0, fire: true, carryable: false, negative: false, off_by_default: false };
    let def = light_interactable(&RecordId::new(record), &facts, Vec3::Y * 0.5, true).unwrap();
    let object = Frame { translation: home().offset(at).to_f64().as_vec3(), rotation: Quat::IDENTITY };
    let owner = app.world_mut().spawn_empty().id();
    let insert = IndexChange::Insert { placement: PlacementId(placement), def: Arc::new(def), object, owner, disabled: std::iter::empty().collect() };
    app.world_mut().write_message(insert);
}

#[test]
fn hands_are_warmed_at_a_fire_after_turning_to_it_never_at_a_candle() {
    let mut app = chairs_app(&chair(), dress);
    let e = stander(&mut app, 3, Vec3::new(8.0, 0.0, 8.0), &["life.warm_hands"]);
    let yaw = |app: &App| app.world().get::<Mover>(e).unwrap().loco.motion.yaw;
    light(&mut app, "light_de_candle_01", 900, Vec3::new(8.0, 0.0, 7.2));
    assert_eq!(gesture(&mut app, e, 60), None, "a candle burns too");
    light(&mut app, "light_pitfire00", 901, Vec3::new(9.3, 0.0, 8.0));
    assert_eq!(gesture(&mut app, e, 60).as_deref(), Some("life.warm_hands"));
    assert!((yaw(&app) - FRAC_PI_2).abs() <= 0.3, "it faces the fire (east of it): {}", yaw(&app));
}

#[test]
fn somebody_noticed_is_waved_at_once_not_again_and_again() {
    let mut app = street();
    app.init_resource::<AiPerceptClock>().init_resource::<AiPerceptionSettings>();
    set(&mut app, "interact.mannerism.moment_share", "1.0");
    let e = stander(&mut app, 4, Vec3::ZERO, &["life.wave"]);
    let body = ActionBody::new(Locomotion::new(home(), 0.0), MoverParams::default(), WorldPos::ORIGIN);
    let player = app.world_mut().spawn((PlayerBody, body)).id();
    let waves = |app: &mut App, at: Vec3, secs: usize| {
        (0..secs * HZ).any(|_| {
            meet(app, player, e, at);
            run(app, e).is_some_and(MannerismRun::plays)
        })
    };
    assert!(!waves(&mut app, Vec3::X * 25.0, 5), "too far to wave at");
    assert!(waves(&mut app, Vec3::X * 10.0, 5), "ten meters off, in plain view");
    let yaw = app.world().get::<Mover>(e).unwrap().loco.motion.yaw;
    assert!((yaw - FRAC_PI_2).abs() <= 0.3, "it faces who it waves at: {yaw}");
    app.world_mut().entity_mut(e).remove::<MannerismRun>();
    assert!(!waves(&mut app, Vec3::X * 10.0, 30), "once is enough");
}
