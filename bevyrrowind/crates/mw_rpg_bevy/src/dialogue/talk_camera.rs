//! While the talk screen is open the player's camera shows the person talked to ([`CameraTalk`]; superfargoth
//! dialogue-presentation.md "As built: the first shot"): they stand where the screen's layout leaves room for them. The shot itself, and its
//! switch `camera.talk.on`, are the camera's. Somebody whose body is taken (a seat, work in hand) does not turn to the player
//! (`mw_walkers_bevy::greeting`): the camera hears which way they face.
//! The same person gets the light on their face ([`FaceLight`], `light.face.enabled`).

use bevy_app::{App, PostUpdate};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_transform::components::{GlobalTransform, Transform};
use mw_game_core::player::PlayerBody;
use sf_people_bevy::performer::WalkerBody;
use sf_action_bevy::ActionBody;
use sf_ai_bevy::Perceivable;
use sf_camera_bevy::{CameraSystems, CameraTalk, PlayerCamera};
use sf_character_bevy::CharacterPlacement;
use sf_controller::forward;
use sf_controller_bevy::Mover;
use sf_coords::WorldPos;
use sf_interaction_bevy::sf_interaction::performer::Channels;
use sf_sky_bevy::face_light::{FaceLight, FaceLightSystems};
use sf_ui_bevy::ScreenStackRes;
use sf_ui_screens::talk_layout::TalkLayouts;

use super::{ActiveTalk, Talkable, key};

/// The eye line of a speaker that says none, metres over its feet (a person of 1.75 m).
// tunables: const (fallback: every actor's body gives its own)
const EYE_LINE_M: f32 = 1.6;

pub(super) fn add(app: &mut App) {
    app.add_systems(PostUpdate, show_speaker.before(CameraSystems::Rig).run_if(resource_exists::<ActiveTalk>.or_else(any_with_component::<CameraTalk>)));
    app.add_systems(
        PostUpdate,
        light_speaker
            .after(CameraSystems::Rig)
            .before(FaceLightSystems)
            .run_if(any_with_component::<CameraTalk>.or_else(any_with_component::<FaceLight>)),
    );
}

type Speaker<'a> = (Entity, Option<&'a CharacterPlacement>, &'a GlobalTransform, Option<&'a Perceivable>, Option<(&'a WalkerBody, &'a Mover)>);

/// Puts, keeps and takes away the [`CameraTalk`]. Another screen over the talk (barter) keeps it.
#[allow(clippy::needless_pass_by_value)] // Bevy system params
pub(crate) fn show_speaker(
    mut commands: Commands,
    active: Option<Res<ActiveTalk>>,
    stack: Res<ScreenStackRes>,
    layouts: Option<Res<TalkLayouts>>,
    speakers: Query<Speaker<'_>, With<Talkable>>,
    players: Query<(&ActionBody, &Transform, &GlobalTransform, Option<&Perceivable>), With<PlayerBody>>,
    cameras: Query<(Entity, &PlayerCamera, Option<&CameraTalk>)>,
) {
    let speaker = active.filter(|_| stack.0.is_open("dialogue")).and_then(|a| speakers.iter().find(|(e, placement, ..)| key(*e, *placement) == a.talk.speaker));
    let at = layouts.map_or(0.0, |l| l.person());
    let eyes = |p: Option<&Perceivable>| Vec3::Y * p.map_or(EYE_LINE_M, |p| p.head_m);
    for (camera, cam, now) in &cameras {
        let next = speaker.zip(players.get(cam.follow).ok()).map(|((_, _, them, their, walker), (body, drawn, me, my))| {
            let feet = body.frame_origin.offset(drawn.translation);
            let fixed = walker.filter(|(body, _)| !body.lends(Channels::POSE));
            CameraTalk {
                mine: feet.offset(eyes(my)),
                theirs: feet.offset(them.translation() - me.translation() + eyes(their)),
                facing: fixed.map(|(_, mover)| forward(mover.loco.motion.yaw)),
                at,
            }
        });
        match next {
            Some(next) if now != Some(&next) => {
                commands.entity(camera).insert(next);
            }
            None if now.is_some() => {
                commands.entity(camera).remove::<CameraTalk>();
            }
            _ => {}
        }
    }
}

/// The talk's two faces from the camera's place.
fn seen_from(talk: &CameraTalk, eye: WorldPos) -> FaceLight {
    FaceLight { face: eye.delta_f32(talk.theirs), partner: eye.delta_f32(talk.mine) }
}

/// Whom the camera shows gets the light, seen from where the camera is now.
pub(crate) fn light_speaker(mut commands: Commands, mut cameras: Query<(Entity, &PlayerCamera, Option<&CameraTalk>, Option<&mut FaceLight>)>) {
    for (camera, cam, talk, light) in &mut cameras {
        let next = talk.zip(cam.pose()).map(|(t, pose)| seen_from(t, pose.eye));
        match (next, light) {
            (Some(next), Some(mut light)) => {
                light.set_if_neq(next);
            }
            (Some(next), None) => {
                commands.entity(camera).insert(next);
            }
            (None, Some(_)) => {
                commands.entity(camera).remove::<FaceLight>();
            }
            (None, None) => {}
        }
    }
}

#[cfg(test)]
#[path = "talk_camera_tests.rs"]
mod tests;
