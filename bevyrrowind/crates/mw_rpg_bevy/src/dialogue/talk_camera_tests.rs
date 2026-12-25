//! The open talk screen puts the speaker before the camera, wherever they go, and a closed one lets go.

use std::sync::Arc;

use bevy_app::Update;
use mw_rpg::NoSheets;
use sf_people_bevy::performer::Part;
use sf_controller::{Locomotion, MoverParams};
use sf_ai::PerceptTarget;
use sf_interaction_bevy::sf_interaction::performer::{Ask, Strength};
use sf_records::RecordDb;
use sf_rpg::ActorKey;
use sf_rpg::talk::TalkCause;
use sf_ui_bevy::UiScreenRoot;
use sf_ui_screens::DialogueScreen;
use tes3::esp::Npc;

use super::super::{Rpg, id};
use super::*;

const SPEAKER: u128 = 7;
/// Far from the world's origin, as a player far out in the land is.
const FEET: Vec3 = Vec3::new(5000.0, 12.0, -7000.0);

fn head(head_m: f32) -> Perceivable {
    Perceivable { target: PerceptTarget::Player(mw_game_core::player::HOST_KEY), chest_m: 0.7 * head_m, head_m }
}

#[test]
fn the_camera_has_the_speaker_while_the_talk_is_open() {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    db.define(src, id("talker"), Npc { id: "talker".into(), name: "Talker".into(), ..Default::default() }).unwrap();
    let mut rpg = Rpg::new(Arc::new(db)).unwrap();
    assert!(rpg.add_actor(ActorKey(SPEAKER), &id("talker"), "Balmora"));
    let (talk, view) = rpg.open(ActorKey(SPEAKER), &NoSheets).unwrap();

    let mut app = App::new();
    app.init_resource::<ScreenStackRes>().add_systems(Update, show_speaker);
    let feet = WorldPos::ORIGIN.offset(FEET);
    let body = ActionBody::new(Locomotion::new(feet, 0.0), MoverParams::default(), feet);
    // The drawn world's origin is near the player: its places are not the world's.
    let drawn = Vec3::new(3.0, 0.0, 2.0);
    let player = app.world_mut().spawn((PlayerBody, body, Transform::IDENTITY, GlobalTransform::from_translation(drawn), head(1.7))).id();
    let speaker = app
        .world_mut()
        .spawn((Talkable, CharacterPlacement(sf_world::PlacementId(SPEAKER)), GlobalTransform::from_translation(drawn + Vec3::new(0.0, 0.5, 1.5)), head(1.4)))
        .id();
    let camera = app.world_mut().spawn(PlayerCamera::new(player)).id();
    let shown = |app: &mut App| {
        app.update();
        app.world().get::<CameraTalk>(camera).map(|t| (feet.delta_f32(t.mine), feet.delta_f32(t.theirs)))
    };
    assert_eq!(shown(&mut app), None, "nobody talks");

    let screen = app.world_mut().spawn((UiScreenRoot("dialogue".into()), DialogueScreen::new(view))).id();
    app.insert_resource(ActiveTalk { talk, screen, cause: TalkCause::Activate });
    let screens = mw_boot_bevy::ui_screens::screens();
    app.world_mut().resource_mut::<ScreenStackRes>().0.push(&screens, "dialogue").unwrap();
    let near = |got: Option<(Vec3, Vec3)>, mine: Vec3, theirs: Vec3| {
        let (a, b) = got.expect("a talk before the camera");
        assert!(a.distance(mine) < 1e-3 && b.distance(theirs) < 1e-3, "{a} {b}");
    };
    near(shown(&mut app), Vec3::Y * 1.7, Vec3::new(0.0, 1.9, 1.5));
    app.world_mut().entity_mut(speaker).insert(GlobalTransform::from_translation(drawn + Vec3::X));
    near(shown(&mut app), Vec3::Y * 1.7, Vec3::new(1.0, 1.4, 0.0));

    // Free to turn: no word of the way they face. In a seat: there is one.
    let facing = |app: &mut App| {
        app.update();
        app.world().get::<CameraTalk>(camera).expect("a talk before the camera").facing
    };
    let mover = Mover::new(feet, std::f32::consts::FRAC_PI_2, MoverParams::default(), feet);
    app.world_mut().entity_mut(speaker).insert((WalkerBody::default(), mover));
    assert_eq!(facing(&mut app), None);
    let seat = Ask { strength: Strength::Displace, needs: Channels::POSE, keeps: Channels::POSE };
    app.world_mut().get_mut::<WalkerBody>(speaker).unwrap().set(Part::Slot, Some(seat));
    assert!(facing(&mut app).is_some_and(|f| f.distance(Vec3::X) < 1e-3));

    app.world_mut().resource_mut::<ScreenStackRes>().0.close("dialogue");
    assert_eq!(shown(&mut app), None, "the talk is over");
}

/// Far out in the land the light still knows to the centimetre where the face is, and it goes with the talk.
#[test]
fn the_light_is_told_where_the_faces_are() {
    let at = |v: Vec3| WorldPos::ORIGIN.offset(Vec3::new(500_000.0, 0.0, 0.0)).offset(v);
    let talk = CameraTalk { mine: at(Vec3::new(1.0, 1.7, 0.0)), theirs: at(Vec3::new(0.0, 1.6, -1.5)), facing: None, at: 0.0 };
    let light = seen_from(&talk, at(Vec3::new(0.0, 1.6, 0.2)));
    assert!(light.face.distance(Vec3::new(0.0, 0.0, -1.7)) < 0.01 && light.partner.distance(Vec3::new(1.0, 0.1, -0.2)) < 0.01, "{light:?}");

    let mut app = App::new();
    app.add_systems(Update, light_speaker);
    let camera = app.world_mut().spawn((PlayerCamera::new(Entity::PLACEHOLDER), light)).id();
    app.update();
    assert!(app.world().get::<FaceLight>(camera).is_none(), "nobody is shown");
}
