//! Whose step an animator's plant event is (BG-317): the player and fighters (action bodies) step like walkers, through
//! the avatar child their animator hangs on; the first-person arms beside it step for nobody.

use std::sync::Arc;

use bevy_app::{App, Update};
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_transform::components::GlobalTransform;
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_anim::EventEdge;
use sf_anim_bevy::AnimEvent;
use sf_audio::StepRows;
use sf_audio_bevy::{PlaySound, PlaySoundScaled, SoundAt};
use sf_character_bevy::ViewArms;
use sf_controller::GroundHit;
use sf_controller_bevy::{Locomotion, Mover, MoverMode, MoverParams, SurfaceId, Surfaces};
use sf_coords::WorldPos;
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_swim_bevy::swim::InWater;

use crate::steps::{Footsteps, StepAudio, add_footsteps, anim_footsteps, landings};
use crate::SpatialListener;

const ROOT: Vec3 = Vec3::new(1.0, 0.0, 0.0);

fn app() -> App {
    let mut db = RecordDb::new();
    sf_audio::register_kinds(&mut db).unwrap();
    let source = db.add_source("base", &[]);
    let done = apply_record_file(&mut db, source, &mw_base::GAME.text("records/step_sounds.ron"), RecordFormat::Ron).unwrap();
    assert!(done.errors.is_empty(), "{:?}", done.errors);
    let mut app = App::new();
    app.add_message::<PlaySound>()
        .add_message::<AnimEvent>()
        .add_message::<PlaySoundScaled>()
        .init_resource::<Surfaces>()
        .init_resource::<InWater>()
        .insert_resource(StepAudio { rows: StepRows::load(&db), ..StepAudio::default() })
        .add_systems(Update, (add_footsteps, anim_footsteps, landings).chain());
    app.world_mut().spawn((SpatialListener::new(0.2), GlobalTransform::default()));
    app
}

fn standing(grounded: bool) -> ActionBody {
    let mut loco = Locomotion::new(WorldPos::default(), 0.0);
    loco.grounded = grounded.then(|| GroundHit::new(WorldPos::default(), Vec3::Y, 0.0, SurfaceId::default()));
    ActionBody::new(loco, MoverParams::default(), WorldPos::default())
}

/// `animator` plants its left foot; who steps.
fn plant(app: &mut App, animator: Entity) -> Vec<Entity> {
    event(app, animator, "left");
    let played: Vec<_> = app.world_mut().resource_mut::<Messages<PlaySound>>().drain().collect();
    played.iter().map(|p| if let SoundAt::Entity(e) = p.at { e } else { panic!("{p:?}") }).collect()
}

fn event(app: &mut App, animator: Entity, foot: &str) {
    app.world_mut().write_message(AnimEvent {
        entity: animator,
        id: 0,
        name: Arc::from(mw_anim::events::FOOTSTEP),
        payload: Some(Arc::from(foot)),
        edge: EventEdge::Point,
        weight: 1.0,
        montage: None,
    });
    app.update();
}

/// The cues with their loudness since the last call, with the switch on.
fn heard(app: &mut App) -> Vec<(String, f32)> {
    app.world_mut().resource_mut::<Messages<PlaySoundScaled>>().drain().map(|p| (p.play.cue.as_str().to_owned(), p.volume)).collect()
}

fn names(played: &[(String, f32)]) -> Vec<&str> {
    played.iter().map(|(c, _)| c.as_str()).collect()
}

/// The shipped table: the ground under the boots, water over both, strokes, and a landing by how hard it is.
#[test]
fn the_ground_the_water_and_a_fall_are_heard() {
    let mut app = app();
    let wood = app.world_mut().resource_mut::<Surfaces>().0.id("wood");
    let e = app.world_mut().spawn((standing(true), GlobalTransform::from_translation(ROOT))).id();
    app.update();
    let body = |app: &mut App, f: &dyn Fn(&mut Locomotion)| f(&mut app.world_mut().get_mut::<ActionBody>(e).unwrap().loco);
    app.world_mut().get_mut::<Footsteps>(e).unwrap().footwear = mw_audio::Footwear::Heavy;
    body(&mut app, &|l| l.grounded = Some(GroundHit::new(WorldPos::default(), Vec3::Y, 0.0, wood)));
    event(&mut app, e, "left");
    assert!(heard(&mut app).is_empty(), "off: no ground");
    let plain: Vec<_> = app.world_mut().resource_mut::<Messages<PlaySound>>().drain().map(|p| p.cue.as_str().to_owned()).collect();
    assert_eq!(plain, ["footheavyleft"]);

    app.world_mut().resource_mut::<StepAudio>().on = true;
    event(&mut app, e, "left");
    let walk = heard(&mut app);
    assert_eq!(names(&walk), ["step_hard_walk_heavy_left", "step_wood_extra"]);
    body(&mut app, &|l| l.motion.velocity = Vec3::X * 6.0);
    event(&mut app, e, "left");
    let run = heard(&mut app);
    assert_eq!(names(&run), ["step_hard_run_heavy_left", "step_wood_extra"], "a run has its own");
    assert!(run[0].1 > walk[0].1, "a run is louder");
    body(&mut app, &|l| l.grounded = Some(GroundHit::new(WorldPos::default(), Vec3::Y, 0.0, SurfaceId::GROUND)));
    event(&mut app, e, "left");
    assert_eq!(names(&heard(&mut app)), ["step_soft_run_heavy_left"], "the land itself");

    app.world_mut().resource_mut::<InWater>().0.insert(e);
    event(&mut app, e, "right");
    assert_eq!(names(&heard(&mut app)), ["step_water"], "feet in water");
    body(&mut app, &|l| (l.grounded, l.mode) = (None, MoverMode::Swim { surface: 1.0 }));
    event(&mut app, e, "swim_left");
    assert_eq!(names(&heard(&mut app)), ["swim_stroke"]);
    app.world_mut().resource_mut::<InWater>().0.clear();

    let mut fall = |mps: f32| {
        body(&mut app, &|l| (l.grounded, l.mode, l.vertical_speed) = (None, MoverMode::Ground, -mps));
        app.update();
        assert!(heard(&mut app).is_empty(), "nothing in the air");
        body(&mut app, &|l| (l.grounded, l.vertical_speed) = (Some(GroundHit::new(WorldPos::default(), Vec3::Y, 0.0, wood)), 0.0));
        app.update();
        let landed = heard(&mut app);
        app.update();
        assert!(heard(&mut app).is_empty(), "once");
        landed
    };
    assert!(fall(0.5).is_empty(), "a kerb");
    let (hop, drop) = (fall(3.0), fall(12.0));
    assert_eq!(names(&hop), ["land_hard_heavy", "step_wood_extra"]);
    assert!(drop[0].1 > hop[0].1, "the harder the louder");
}

/// A sneaking body is silent, or as loud as the slider says.
#[test]
fn sneaking_is_silent() {
    let mut app = app();
    app.world_mut().resource_mut::<StepAudio>().on = true;
    let mut sneaker = ActionCharacter::new(
        sf_action::CharacterId(1),
        sf_action::ActionState::new(sf_action::RuleKey::of("loco")),
        sf_action::CharacterParams::default(),
    );
    sneaker.state.mode.mode = sf_action::Mode::Sneak;
    let e = app.world_mut().spawn((standing(true), sneaker, GlobalTransform::from_translation(ROOT))).id();
    app.update();
    event(&mut app, e, "left");
    assert!(heard(&mut app).is_empty());
    app.world_mut().resource_mut::<StepAudio>().params.sneak_volume = 0.5;
    event(&mut app, e, "left");
    assert_eq!(heard(&mut app).len(), 1);
}

/// A sound a file defines plays like one of the game's own, and every sound the shipped files define is one.
#[test]
fn a_file_can_name_a_sound_the_game_never_used() {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    sf_audio::register_kinds(&mut db).unwrap();
    let source = db.add_source("zorp", &[]);
    let text = r#"[
        define(kind: "SOUN", id: "zorp_gurgle", value: (flags: "", id: "zorp_gurgle", sound_path: "Fx\\zorp\\gurgle.wav", data: (volume: 51, range: (0, 0)))),
        define(kind: "sf.audio.cue", id: "zorp_talks", value: (sounds: ["zorp_gurgle"])),
    ]"#;
    let shipped = mw_base::GAME.text("records/sounds.ron");
    for file in [text, &*shipped] {
        let done = apply_record_file(&mut db, source, file, RecordFormat::Ron).unwrap();
        assert!(done.errors.is_empty(), "{:?}", done.errors);
    }
    let mut sounds = mw_audio::build(&db, |raw| Some(raw.to_owned()));
    let gurgle = sounds.bank.get(&sf_records::RecordId::new("zorp_gurgle")).unwrap();
    assert_eq!((gurgle.path.as_str(), gurgle.volume), ("Sound/Fx/zorp/gurgle.wav", 0.2));
    assert!(sounds.cues.load(&db, &sounds.bank).is_empty());
    assert!(sounds.cues.groups[&sf_records::RecordId::new("zorp_talks")].attenuation.is_some(), "it carries like the game's sounds");
    assert_eq!(sounds.bank.0.len(), 1 + shipped.matches("kind: \"SOUN\"").count());
}

#[test]
fn an_action_bodys_avatar_steps_and_its_view_arms_do_not() {
    let mut app = app();
    let w = app.world_mut();
    let player = w.spawn((standing(true), GlobalTransform::from_translation(ROOT))).id();
    let avatar = w.spawn(ChildOf(player)).id();
    let body = w.spawn(ChildOf(avatar)).id();
    let arms = w.spawn((ViewArms { of: avatar, layers: bevy_camera::visibility::RenderLayers::default() }, ChildOf(player))).id();
    let arms_body = w.spawn(ChildOf(arms)).id();
    assert_eq!(plant(&mut app, body), [player]);
    assert_eq!(plant(&mut app, arms_body), []);
    app.world_mut().entity_mut(player).insert(standing(false));
    assert_eq!(plant(&mut app, body), [], "in the air");
}

/// A walker that turns fighter and back keeps stepping, in the boots it had.
#[test]
fn a_fighter_keeps_its_steps_and_boots() {
    let mut app = app();
    let mover = || Mover::new(WorldPos::default(), 0.0, MoverParams::default(), WorldPos::default());
    let npc = app.world_mut().spawn((mover(), GlobalTransform::from_translation(ROOT))).id();
    let body = app.world_mut().spawn(ChildOf(npc)).id();
    app.update();
    app.world_mut().get_mut::<Footsteps>(npc).unwrap().footwear = mw_audio::Footwear::Heavy;
    app.world_mut().entity_mut(npc).remove::<Mover>().insert(standing(true));
    assert_eq!(plant(&mut app, body), [npc]);
    app.world_mut().entity_mut(npc).remove::<ActionBody>().insert(mover());
    app.update();
    assert_eq!(app.world().get::<Footsteps>(npc).unwrap().footwear, mw_audio::Footwear::Heavy);
}
