//! The player's first-person eye on their drawn head (superfargoth `docs/specs/first-person-eye.md`
//! FE1): the rig's numbers as live tunables (`camera.fp.*`) and the drawn head joint, handed to
//! the camera ([`EyeAnchor`]) after the frame's pose is written and before the rig runs, so body
//! and eye are of the same frame. `camera.fp.rig` off is the fixed eye from before, live.
//! Also the numbers of the body that faces the view (FE2, `move.view.*`), into every character's
//! `CharacterParams`; the command bit itself is set beside the view choice (`crate::combat`).

use bevy_app::prelude::*;
use bevy_camera::Projection;
use bevy_ecs::prelude::*;
use bevy_math::Vec4;
use bevy_transform::prelude::*;
use mw_combat::sf_tunables::Def;
use mw_game_core::player::PlayerBody;
use sf_action::{VIEW_FACING_TUNABLES, VIEW_SPRINT_CONE_DEG, VIEW_TURN_LIMIT_DEG};
use sf_action_bevy::{ActionCharacter, ActionSystems};
use sf_anim_bevy::{AnimSystems, Animator};
use sf_camera::{EyeParams, ViewChoice};
use sf_camera::eye::{RIG, TUNABLES};
use sf_camera_bevy::{CameraSystems, EyeAnchor, PlayerCamera};
use sf_console_bevy::sf_tunables_bevy::{Tunables, TunablesAppExt};

use crate::avatar::PlayerFeed;

/// The joint the eye is anchored on.
const HEAD_JOINT: &str = "Bip01 Head";

pub(crate) fn add(app: &mut App) {
    app.register_tunables(TUNABLES)
        .register_tunables(VIEW_FACING_TUNABLES)
        .add_systems(FixedUpdate, tune_facing.before(ActionSystems::Step))
        .add_systems(Update, (tune, near_plane).chain())
        .add_systems(PostUpdate, anchor.after(AnimSystems::Apply).before(CameraSystems::Rig));
}

/// The store's values onto every player camera (one spawned later too).
fn tune(tunables: Option<Res<Tunables>>, mut cameras: Query<&mut PlayerCamera>) {
    let on = tunables.as_ref().and_then(|t| t.id_of(&RIG).ok().map(|id| t.read(id))).unwrap_or(RIG.default_value());
    let read = |d: &Def<f32>| tunables.as_ref().and_then(|t| t.id_of(d).ok().map(|id| t.read(id))).unwrap_or(d.default_value());
    let eye = on.then(|| EyeParams::from_values(read));
    for mut cam in &mut cameras {
        if cam.params.eye != eye {
            cam.params.eye = eye;
        }
    }
}

/// The store's `move.view.*` into every character's params, only where they differ. Read by the
/// chooser alone, for commands that turn the body with the view.
fn tune_facing(tunables: Option<Res<Tunables>>, mut characters: Query<&mut ActionCharacter>) {
    let read = |d: &Def<f32>| tunables.as_ref().and_then(|t| t.id_of(d).ok().map(|id| t.read(id))).unwrap_or(d.default_value());
    let (cone, limit) = (read(&VIEW_SPRINT_CONE_DEG).to_radians(), read(&VIEW_TURN_LIMIT_DEG).to_radians());
    for mut c in &mut characters {
        if (c.params.view_sprint_cone.to_bits(), c.params.view_turn_limit.to_bits()) != (cone.to_bits(), limit.to_bits()) {
            c.params.view_sprint_cone = cone;
            c.params.view_turn_limit = limit;
        }
    }
}

/// The rig's near plane on the player's camera in first person, closer looking down
/// ([`EyeParams::near_at`]); the camera's own comes back when the rig lets go. In `Update`: this
/// frame's look is in (`CameraSystems::Look`) and the projection is read in `PostUpdate`.
fn near_plane(mut cameras: Query<(&PlayerCamera, &mut Projection)>, mut own: Local<Option<f32>>) {
    for (cam, mut projection) in &mut cameras {
        let Projection::Perspective(now) = &*projection else { continue };
        let was = now.near;
        let near = if let Some(rig) = cam.params.eye.filter(|_| cam.view() == ViewChoice::FirstPerson) {
            if own.is_none() {
                *own = Some(was);
            }
            rig.near_at(cam.look().pitch)
        } else {
            own.take().unwrap_or(was)
        };
        if (near - was).abs() > 1e-5
            && let Projection::Perspective(p) = &mut *projection
        {
            p.near = near;
            // Kept on the near plane, or Bevy builds an oblique projection from it.
            p.near_clip_plane = Vec4::new(0.0, 0.0, -1.0, -near);
        }
    }
}

/// The drawn head joint, relative to the body's drawn root in world axes. A frame the graph did
/// not pose (paused) keeps the last one.
fn anchor(
    mut bodies: Query<(Entity, &Transform, &PlayerFeed, &mut EyeAnchor), With<PlayerBody>>,
    animators: Query<&Animator>,
    links: Query<(&Transform, &ChildOf), Without<PlayerBody>>,
) {
    for (body, root, feed, mut eye) in &mut bodies {
        let Some((entity, a)) = feed.animator.and_then(|e| Some((e, animators.get(e).ok()?))) else {
            // Being dressed again: no head to sit on.
            eye.set_if_neq(EyeAnchor(None));
            continue;
        };
        if !a.posed() {
            continue;
        }
        let Some(joint) = a.asset.skeleton.find(HEAD_JOINT) else { continue };
        // Model space up through the dressed character (its race height) to the body's root.
        let mut point = a.output.model.translation(joint);
        let mut at = entity;
        while at != body {
            let Ok((t, parent)) = links.get(at) else { break };
            point = t.transform_point(point);
            at = parent.parent();
        }
        if at == body && point.is_finite() {
            eye.set_if_neq(EyeAnchor(Some(root.rotation * point)));
        }
    }
}

#[cfg(test)]
mod tests {
    use sf_console_bevy::sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

    use super::*;

    #[test]
    fn the_tunables_drive_the_camera_rig_live() {
        let mut app = App::new();
        app.add_plugins(TunablesPlugin).register_tunables(TUNABLES).add_systems(Update, tune);
        let cam = app.world_mut().spawn(PlayerCamera::new(Entity::PLACEHOLDER)).id();
        app.update();
        let eye = |app: &App| app.world().get::<PlayerCamera>(cam).unwrap().params.eye;
        assert_eq!(eye(&app), Some(EyeParams::from_values(Def::default_value)), "on by default");
        app.world_mut().write_message(SetTunable::new("camera.fp.forward_m", "0.3", SetBy::Console));
        app.update();
        assert_eq!(eye(&app).map(|e| e.forward), Some(0.3));
        app.world_mut().write_message(SetTunable::new("camera.fp.rig", "off", SetBy::Console));
        app.update();
        assert_eq!(eye(&app), None, "off: the fixed eye");
    }

    #[test]
    fn the_facing_tunables_reach_every_character_live() {
        use sf_action::{ActionState, CharacterId, CharacterParams, RuleKey};
        let mut app = App::new();
        app.add_plugins(TunablesPlugin).register_tunables(VIEW_FACING_TUNABLES).add_systems(Update, tune_facing);
        let character = ActionCharacter::new(CharacterId(1), ActionState::new(RuleKey::of("loco")), CharacterParams::default());
        let e = app.world_mut().spawn(character).id();
        app.world_mut().write_message(SetTunable::new("move.view.sprint_cone_deg", "20", SetBy::Console));
        app.world_mut().write_message(SetTunable::new("move.view.turn_limit_deg", "90", SetBy::Console));
        app.update();
        app.update();
        let p = app.world().get::<ActionCharacter>(e).unwrap().params;
        assert_eq!((p.view_sprint_cone, p.view_turn_limit), (20f32.to_radians(), 90f32.to_radians()));
    }
}
