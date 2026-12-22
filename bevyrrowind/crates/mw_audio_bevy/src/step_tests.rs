//! Whose step an animator's plant event is (BG-317): the player and fighters (action bodies) step like walkers, through
//! the avatar child their animator hangs on; the first-person arms beside it step for nobody.

use std::sync::Arc;

use bevy_app::{App, Update};
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_transform::components::GlobalTransform;
use sf_action_bevy::ActionBody;
use sf_anim::EventEdge;
use sf_anim_bevy::AnimEvent;
use sf_audio::FootstepMap;
use sf_audio_bevy::{PlaySound, SoundAt};
use sf_character_bevy::ViewArms;
use sf_controller::GroundHit;
use sf_controller_bevy::{Locomotion, Mover, MoverParams, SurfaceId};
use sf_coords::WorldPos;
use sf_records::RecordId;

use crate::{Footsteps, MwAudio, SpatialListener, add_footsteps, anim_footsteps};

const ROOT: Vec3 = Vec3::new(1.0, 0.0, 0.0);

fn app() -> App {
    let mut map = FootstepMap::default();
    map.insert("left", None, RecordId::new("step left"));
    let mut app = App::new();
    app.add_message::<PlaySound>()
        .add_message::<AnimEvent>()
        .insert_resource(MwAudio { doors: std::collections::HashMap::default(), footsteps: map })
        .add_systems(Update, (add_footsteps, anim_footsteps).chain());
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
    app.world_mut().write_message(AnimEvent {
        entity: animator,
        id: 0,
        name: Arc::from(mw_anim::events::FOOTSTEP),
        payload: Some(Arc::from("left")),
        edge: EventEdge::Point,
        weight: 1.0,
        montage: None,
    });
    app.update();
    let played: Vec<_> = app.world_mut().resource_mut::<Messages<PlaySound>>().drain().collect();
    played.iter().map(|p| if let SoundAt::Entity(e) = p.at { e } else { panic!("{p:?}") }).collect()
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
