//! The player's first-person feel layers (superfargoth `docs/specs/first-person-eye.md` design
//! point 4; the maths is `sf_camera::feel`): their numbers as live tunables (`camera.fp.feel.*`),
//! the landings of the fixed ticks and the stride of the pose for the camera rig
//! ([`PlayerCamera::feel_events`]), the wider view on the projection, and the arms that trail the
//! look. Presentation only, in first person and with `camera.fp.rig` on.

use std::collections::HashMap;

use bevy_app::prelude::*;
use bevy_camera::Projection;
use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec3};
use bevy_time::prelude::*;
use bevy_transform::prelude::*;
use mw_combat::sf_tunables::Def;
use mw_game_core::player::PlayerBody;
use mw_walkers_bevy::held_host::HeldHost;
use sf_action::{EventKind, Owner, Tick};
use sf_action_bevy::{ActionCharacter, ActionRules, ActionSystems};
use sf_anim_bevy::{AnimSystems, Animator, world_paused};
use sf_anim_graph::Op;
use sf_camera::eye::RIG;
use sf_camera::feel::{TUNABLES, widened};
use sf_camera::{ArmsLag, FeelParams, Look, Stride, ViewChoice};
use sf_character_bevy::ArmsTrail;
use sf_camera_bevy::{CameraSystems, PlayerCamera};
use sf_console_bevy::sf_tunables_bevy::{Tunables, TunablesAppExt};
use sf_interaction_bevy::ActiveUse;

use crate::avatar::PlayerFeed;
use crate::grip::{HAND_IK_L, HAND_IK_R, HAND_L, HAND_R};

pub(crate) fn add(app: &mut App) {
    app.register_tunables(TUNABLES)
        .add_systems(FixedUpdate, landings.after(ActionSystems::Step))
        .add_systems(Update, (tune, widen).chain())
        .add_systems(
            PostUpdate,
            (
                lag_arms.after(AnimSystems::Evaluate).before(AnimSystems::Apply).run_if(not(world_paused)),
                stride.after(AnimSystems::Apply).before(CameraSystems::Rig),
            ),
        );
}

/// The store's values onto every player camera (one spawned later too); none with the rig off.
fn tune(tunables: Option<Res<Tunables>>, mut cameras: Query<&mut PlayerCamera>) {
    let on = tunables.as_ref().and_then(|t| t.id_of(&RIG).ok().map(|id| t.read(id))).unwrap_or(RIG.default_value());
    let read = |d: &Def<f32>| tunables.as_ref().and_then(|t| t.id_of(d).ok().map(|id| t.read(id))).unwrap_or(d.default_value());
    let feel = on.then(|| FeelParams::from_values(read));
    for mut cam in &mut cameras {
        if cam.params.feel != feel {
            cam.params.feel = feel;
        }
    }
}

/// Each tick's landing of a followed body, with the fall speed it ended. The step's output lasts
/// one tick, the camera runs once a frame: the hardest since the last frame counts.
fn landings(characters: Query<&ActionCharacter>, mut cameras: Query<&mut PlayerCamera>, mut seen: Local<Option<Tick>>) {
    for mut cam in &mut cameras {
        let Ok(c) = characters.get(cam.follow) else { continue };
        // A tick that stepped nothing still holds the last output.
        if seen.replace(c.output.tick) == Some(c.output.tick) || !c.output.events.iter().any(|e| e.kind == EventKind::Land) {
            continue;
        }
        let speed = -c.state.body.air_vspeed;
        cam.feel_events.landing = cam.feel_events.landing.max(speed);
    }
}

/// Where the followed body's drawn stride is between two planted feet: the events its step sounds
/// play on, so the bump and the sound agree.
fn stride(bodies: Query<&PlayerFeed>, animators: Query<&Animator>, mut cameras: Query<&mut PlayerCamera>) {
    for mut cam in &mut cameras {
        let animator = bodies.get(cam.follow).ok().and_then(|feed| animators.get(feed.animator?).ok());
        let Some(a) = animator else { continue };
        cam.feel_events.stride = drawn_stride(a);
    }
}

pub(crate) fn drawn_stride(a: &Animator) -> Option<Stride> {
    let at = a.instance.event_phase(&a.asset.graph, &a.asset.clips, mw_anim::events::FOOTSTEP)?;
    let side = if at.payload.ends_with("left") { 1.0 } else if at.payload.ends_with("right") { -1.0 } else { 0.0 };
    Some(Stride { phase: at.phase, side, share: at.share })
}

/// A camera's own field of view and the wider one written over it, radians.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Wide {
    own: f32,
    written: f32,
}

/// The field of view to write over `now`, and what to remember. A value that is not the one
/// written last is someone else's (a setting, a zoom): the new base. No widening gives the base
/// back exactly.
fn widen_over(now: f32, last: Option<Wide>, widening: f32) -> (f32, Option<Wide>) {
    let own = last.filter(|w| w.written.to_bits() == now.to_bits()).map_or(now, |w| w.own);
    let written = widened(own, widening);
    (written, (widening != 0.0).then_some(Wide { own, written }))
}

/// The wider view with speed ([`PlayerCamera::fov_widening`], of the last frame's rig) on the
/// camera's projection. In `Update`, as the near plane. A camera handed back (no player any
/// more) gets its own back too.
fn widen(mut cameras: Query<(Entity, Option<&PlayerCamera>, &mut Projection)>, mut wide: Local<HashMap<Entity, Wide>>) {
    for (camera, player, mut projection) in &mut cameras {
        let widening = player.map_or(0.0, PlayerCamera::fov_widening);
        let last = wide.get(&camera).copied();
        if last.is_none() && widening == 0.0 {
            continue;
        }
        let Projection::Perspective(now) = &*projection else { continue };
        let now = now.fov;
        let (fov, keep) = widen_over(now, last, widening);
        match keep {
            Some(w) => wide.insert(camera, w),
            None => wide.remove(&camera),
        };
        if fov.to_bits() != now.to_bits()
            && let Projection::Perspective(p) = &mut *projection
        {
            p.fov = fov;
        }
    }
}

/// The arms of the first-person body a little behind the look, on the pose just evaluated (made
/// again every update, so nothing adds up) and before the bones are written. Only while the body
/// moves freely: an attack's blade, a climb, a seat, a held prop and a hand put on something keep
/// the arms where their own clip or target has them.
#[allow(clippy::type_complexity)]
fn lag_arms(
    time: Res<Time<Virtual>>,
    rules: Option<Res<ActionRules>>,
    cameras: Query<&PlayerCamera>,
    bodies: Query<(&Transform, &PlayerFeed, &ActionCharacter, Option<&HeldHost>, Has<ActiveUse>), With<PlayerBody>>,
    mut animators: Query<(&mut Animator, &Transform)>,
    mut own: Query<&mut ArmsTrail>,
    mut lag: Local<ArmsLag>,
) {
    let found = cameras.iter().find_map(|cam| {
        let p = cam.params.feel.filter(|_| cam.view() == ViewChoice::FirstPerson)?;
        Some((cam.look(), p, cam.feel_dip(), bodies.get(cam.follow).ok()?))
    });
    let Some((look, p, dip, (root, feed, character, held, using))) = found else {
        for mut trail in &mut own {
            trail.set_if_neq(ArmsTrail::default());
        }
        lag.reset();
        return;
    };
    let Ok((mut animator, drawn)) = animators.get_mut(feed.animator.unwrap_or(Entity::PLACEHOLDER)) else {
        lag.reset();
        return;
    };
    let owner = rules.as_ref().and_then(|r| r.rules.get(character.state.mov)).map(|r| &r.rule.owner);
    let reaching = [HAND_IK_L, HAND_IK_R].iter().any(|name| animator.param(name).is_some_and(|id| animator.instance.params.get(id)[0] > 0.0));
    let free = matches!(owner, Some(Owner::Sim)) && !held.is_some_and(HeldHost::busy) && !using && !reaching;
    let behind = lag.update(look, free, &p, time.delta_secs());
    // Last frame's dip: the rig runs after the bones are written.
    let lower = dip * p.arms_dip * lag.free();
    let still = behind == Look::default() && lower <= 0.0;
    if still || !animator.posed() {
        for mut trail in own.iter_mut().filter(|_| still) {
            trail.set_if_neq(ArmsTrail::default());
        }
        return;
    }
    // From world axes into the character's model space.
    let body = root.rotation * drawn.rotation;
    let turn = body.inverse() * Quat::from_rotation_y(behind.yaw) * Quat::from_axis_angle(look.right(), behind.pitch) * body;
    let a = &mut *animator;
    // Arms of their own trail alone: the body, its shadow and what others see keep their pose.
    if let Ok(mut trail) = own.single_mut() {
        let roots = [HAND_L, HAND_R].iter().filter_map(|slot| upper_arm(a, slot)).collect();
        trail.set_if_neq(ArmsTrail { turn, offset: body.inverse() * Vec3::NEG_Y * lower, roots });
        return;
    }
    for slot in [HAND_L, HAND_R] {
        let Some(joint) = upper_arm(a, slot) else { continue };
        let parent = a.asset.skeleton.parent(joint).map_or(Quat::IDENTITY, |j| a.output.model.rotation(j));
        let local = a.output.pose.get(joint).rotation;
        a.output.pose.set_rotation(joint, turned(parent, local, turn));
        let at = a.output.pose.get(joint).translation;
        a.output.pose.set_translation(joint, at + parent.inverse() * body.inverse() * Vec3::NEG_Y * lower);
    }
}

/// The first joint of the arm that the graph's hand IK `slot` solves: turned, the whole arm and
/// what its hand holds follow.
fn upper_arm(a: &Animator, slot: &str) -> Option<usize> {
    let hand = a.asset.graph.ik_target(slot)?;
    a.asset.graph.ops.iter().find_map(|e| match &e.op {
        Op::LimbIk { limb, target, .. } if usize::from(*target) == hand => limb.solved().first().map(|&j| usize::from(j)),
        _ => None,
    })
}

/// A joint's local rotation once `turn` (model space) is applied to it about its own origin.
fn turned(parent: Quat, local: Quat, turn: Quat) -> Quat {
    (parent.inverse() * turn * parent * local).normalize()
}

#[cfg(test)]
mod tests {
    use bevy_camera::PerspectiveProjection;
    use sf_console_bevy::sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

    use super::*;

    #[test]
    fn the_tunables_drive_the_feel_layers_live() {
        let mut app = App::new();
        app.add_plugins(TunablesPlugin).register_tunables(sf_camera::eye::TUNABLES).register_tunables(TUNABLES).add_systems(Update, tune);
        let cam = app.world_mut().spawn(PlayerCamera::new(Entity::PLACEHOLDER)).id();
        app.update();
        let feel = |app: &App| app.world().get::<PlayerCamera>(cam).unwrap().params.feel;
        assert_eq!(feel(&app), Some(FeelParams::from_values(Def::default_value)), "on by default");
        app.world_mut().write_message(SetTunable::new("camera.fp.feel.dip_m", "0", SetBy::Console));
        app.update();
        assert_eq!(feel(&app).map(|f| f.dip), Some(0.0));
        app.world_mut().write_message(SetTunable::new("camera.fp.rig", "off", SetBy::Console));
        app.update();
        assert_eq!(feel(&app), None, "no rig, no layers");
    }

    #[test]
    fn the_view_widens_over_the_cameras_own_and_gives_it_back() {
        let own = 70f32.to_radians();
        let (wider, kept) = widen_over(own, None, 0.1);
        assert!(wider > own);
        // Frame after frame it stays over the camera's own, not over itself.
        let (again, kept) = widen_over(wider, kept, 0.1);
        assert_eq!(again.to_bits(), wider.to_bits());
        let (back, none) = widen_over(again, kept, 0.0);
        assert_eq!((back.to_bits(), none), (own.to_bits(), None));
        // Someone zooms meanwhile: theirs is the base from then on.
        let zoomed = 30f32.to_radians();
        let (wide_zoom, kept) = widen_over(zoomed, kept, 0.1);
        assert!(wide_zoom > zoomed && wide_zoom < own);
        assert_eq!(widen_over(wide_zoom, kept, 0.0).0.to_bits(), zoomed.to_bits());
    }

    #[test]
    fn a_camera_that_is_not_widened_is_left_alone() {
        let mut app = App::new();
        app.add_systems(Update, widen);
        let own = PerspectiveProjection { fov: 1.2, ..PerspectiveProjection::default() };
        let plain = app.world_mut().spawn(Projection::Perspective(own.clone())).id();
        let player = app.world_mut().spawn((PlayerCamera::new(Entity::PLACEHOLDER), Projection::Perspective(own))).id();
        app.update();
        for e in [plain, player] {
            let Some(Projection::Perspective(p)) = app.world().get::<Projection>(e) else { panic!("a perspective") };
            assert_eq!(p.fov.to_bits(), 1.2f32.to_bits());
        }
    }

    #[test]
    fn a_turned_joint_turns_in_model_space_whatever_its_parent() {
        let parent = Quat::from_rotation_x(0.7) * Quat::from_rotation_z(-1.1);
        let local = Quat::from_rotation_y(0.4);
        let turn = Quat::from_rotation_y(0.2);
        let model = parent * turned(parent, local, turn);
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            assert!((model * axis - turn * (parent * local) * axis).length() < 1e-5);
        }
        assert!(turned(parent, local, Quat::IDENTITY).angle_between(local) < 1e-3);
    }
}
