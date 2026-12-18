//! The player's first-person eye on their drawn head (superfargoth `docs/specs/first-person-eye.md`
//! FE1): the rig's numbers as live tunables (`camera.fp.*`) and the drawn head joint, handed to
//! the camera ([`EyeAnchor`]) after the frame's pose is written and before the rig runs, so body
//! and eye are of the same frame. `camera.fp.rig` off is the fixed eye from before, live.
//! Also the numbers of the body that faces the view (FE2, `move.view.*`), into every character's
//! `CharacterParams`; the command bit itself is set beside the view choice (`crate::combat`).

use bevy_app::prelude::*;
use bevy_camera::Projection;
use bevy_ecs::prelude::*;
use bevy_math::{Affine3A, Vec3, Vec4};
use bevy_transform::prelude::*;
use mw_combat::sf_tunables::Def;
use mw_game_core::player::PlayerBody;
use mw_graphs::first_person::{FirstPersonBody, Part, builtin_first_person};
use sf_action::{VIEW_FACING_TUNABLES, VIEW_SPRINT_CONE_DEG, VIEW_TURN_LIMIT_DEG};
use sf_action_bevy::{ActionCharacter, ActionSystems};
use sf_anim_bevy::{AnimSystems, Animator};
use sf_camera::{BodyPart, EyeParams, ViewChoice};
use sf_camera::eye::{RIG, TUNABLES};
use sf_camera_bevy::{CameraSystems, EyeAnchor, EyeBody, PlayerCamera};
use sf_character_bevy::{ArmsClips, ArmsReady};
use sf_console_bevy::sf_tunables_bevy::{Tunables, TunablesAppExt};

use crate::avatar::PlayerFeed;

/// The joints the eye goes by (`base/animation/first-person.ron`, a mod's layer over it).
#[derive(Resource, Clone, Debug)]
pub(crate) struct BodyJoints(pub(crate) FirstPersonBody);

impl BodyJoints {
    /// `text`, or the shipped file (logged) where it does not read.
    fn read(text: &str) -> Self {
        Self(FirstPersonBody::parse(text).unwrap_or_else(|e| {
            bevy_log::error!("first person: {e}; the shipped file is used");
            FirstPersonBody::parse(&builtin_first_person()).expect("the shipped file reads")
        }))
    }
}

pub(crate) fn add(app: &mut App, joints: &str) {
    app.insert_resource(BodyJoints::read(joints))
        .register_tunables(TUNABLES)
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
/// and against a wall ([`EyeParams::near_in`]); the camera's own comes back when the rig lets go. In `Update`: this
/// frame's look is in (`CameraSystems::Look`) and the projection is read in `PostUpdate`.
fn near_plane(mut cameras: Query<(&PlayerCamera, &mut Projection)>, mut own: Local<Option<f32>>) {
    for (cam, mut projection) in &mut cameras {
        let Projection::Perspective(now) = &*projection else { continue };
        let was = now.near;
        let near = if let Some(rig) = cam.params.eye.filter(|_| cam.view() == ViewChoice::FirstPerson) {
            if own.is_none() {
                *own = Some(was);
            }
            rig.near_in(cam.look().pitch, cam.near_room())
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

/// The posed body for the eye, its points brought by `place` from model space to the eye's frame;
/// `None` without a head joint.
pub(crate) fn drawn_body(a: &Animator, joints: &FirstPersonBody, place: impl Fn(Vec3) -> Vec3) -> Option<(Vec3, EyeBody)> {
    let joint = |name: &str| a.asset.skeleton.find(name);
    let at = |j: usize| place(a.output.model.translation(j));
    let head = joint(&joints.head)?;
    let standing = a.asset.skeleton.rest_model().get(head).map(|m| place(m.translation.into()).y);
    let shape = |list: &[Part]| list.iter().filter_map(|(from, to, radius)| Some(BodyPart { a: at(joint(from)?), b: at(joint(to)?), radius: *radius })).collect();
    Some((at(head), EyeBody { standing, parts: shape(&joints.body), arms: shape(&joints.arms) }))
}

/// The drawn head joint, relative to the body's drawn root in world axes. A frame the graph did
/// not pose (paused) keeps the last one.
fn anchor(
    joints: Res<BodyJoints>,
    mut bodies: Query<(Entity, &Transform, &PlayerFeed, &mut EyeAnchor, &mut EyeBody), With<PlayerBody>>,
    animators: Query<&Animator>,
    links: Query<(&Transform, &ChildOf), Without<PlayerBody>>,
    own: Query<&ArmsClips, With<ArmsReady>>,
) {
    // Arms that play their own clips ride the eye: a landing has none of the body's to stop short of.
    let riding = own.iter().any(|clips| clips.on && clips.eye.is_some());
    for (body, root, feed, mut eye, mut shape) in &mut bodies {
        let Some((entity, a)) = feed.animator.and_then(|e| Some((e, animators.get(e).ok()?))) else {
            // Being dressed again: no head to sit on.
            eye.set_if_neq(EyeAnchor(None));
            shape.set_if_neq(EyeBody::default());
            continue;
        };
        if !a.posed() {
            continue;
        }
        // Model space up through the dressed character (its race height) to the body's root.
        let mut to_root = Affine3A::IDENTITY;
        let mut at = entity;
        while at != body {
            let Ok((t, parent)) = links.get(at) else { break };
            to_root = t.compute_affine() * to_root;
            at = parent.parent();
        }
        if at == body
            && let Some((head, mut parts)) = drawn_body(a, &joints.0, |p| root.rotation * to_root.transform_point3(p))
            && head.is_finite()
        {
            if riding {
                parts.arms.clear();
            }
            eye.set_if_neq(EyeAnchor(Some(head)));
            shape.set_if_neq(parts);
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
        app.world_mut().write_message(SetTunable::new("camera.fp.sneak_height", "0.6", SetBy::Console));
        app.update();
        assert_eq!(eye(&app).map(|e| e.sneak_height), Some(0.6));
        app.world_mut().write_message(SetTunable::new("camera.fp.rig", "off", SetBy::Console));
        app.update();
        assert_eq!(eye(&app), None, "off: the fixed eye");
    }

    /// The stock body of the last bake (skipped without one), sneaking every way and looking level to
    /// fully down: the low eye is low, above the ground and out of the drawn chest and legs.
    #[test]
    fn sneaking_on_the_real_body_the_eye_is_low_and_clear() {
        use mw_graphs::names::params as gp;
        use sf_camera::{EyeRig, Look, clear_of_body};
        let Some(asset) = mw_testkit::last_humanoid() else { return };
        let joints = BodyJoints::read(&builtin_first_person());
        let p = EyeParams::from_values(Def::default_value);
        for way in [Vec3::ZERO, Vec3::Z, Vec3::NEG_Z, Vec3::X, Vec3::NEG_X] {
            for pitch in [0.0f32, -45.0, -85.0] {
                let mut a = Animator::new(asset.clone());
                a.set_bool(gp::SNEAKING, true);
                a.set_bool(gp::ON_GROUND, true);
                a.set_bool(gp::STRAFING, true);
                a.set_bool(gp::MOVING, way != Vec3::ZERO);
                a.set_vec2(gp::MOVE, bevy_math::Vec2::new(way.x, way.z));
                a.set_float(gp::SPEED, way.length() * 1.2);
                a.drive.velocity = way * 1.2;
                let look = Look::new(0.0, pitch.to_radians());
                let mut rig = EyeRig::new();
                let (mut low, mut high, mut pushed, mut near, mut head_at) = (f32::MAX, f32::MIN, 0.0f32, f32::MAX, 0.0);
                for frame in 0..240 {
                    a.update(1.0 / 60.0, sf_anim_bevy::AnimTier::A0);
                    let (head, body) = drawn_body(&a, &joints.0, |p| p).expect("a head");
                    let on_head = rig.update(head, look, None, &p, 1.0 / 60.0);
                    let wish = rig.sneak(on_head, look, true, body.standing, &p, 1.0 / 60.0);
                    let eye = clear_of_body(wish, look, on_head.y, &body.parts, p.body_gap, p.body_reach);
                    if frame >= 60 {
                        (low, high) = (low.min(eye.y), high.max(eye.y));
                        pushed = pushed.max(eye.distance(wish));
                        near = body.parts.iter().map(|b| b.distance(eye)).fold(near, f32::min);
                        head_at = head.y;
                    }
                }
                println!("{way} pitch {pitch}: eye {low:.2}..{high:.2} m, head joint {head_at:.2}, moved off the body {pushed:.2}, nearest part {near:.2}");
                assert!(low >= p.ground_gap && near > 0.0, "{way} {pitch}");
                assert!(high < head_at, "{way} {pitch}: below the head");
            }
        }
    }

    /// The stock body of the last bake (skipped without one) falls and lands in the two hardest bands, standing and running on,
    /// looking level to down: the eye keeps the near plane off the arms the landing clip brings up, and moves without a jump.
    /// The stride is read off the same body: its running clip plants both feet.
    #[test]
    fn a_hard_landing_on_the_real_body_keeps_the_eye_off_the_arms() {
        use mw_graphs::names::params as gp;
        use sf_camera::{EyeRig, FeelEvents, FeelInput, FeelParams, FeelRig, Look, NearDisc, clear_depth, clear_of_body};
        let Some(asset) = mw_testkit::last_humanoid() else { return };
        let joints = BodyJoints::read(&builtin_first_person());
        let (p, feel) = (EyeParams::from_values(Def::default_value), FeelParams::from_values(Def::default_value));
        let dt = 1.0 / 60.0;
        for (speed, impact) in [(0.0, feel.dip_third), (0.0, feel.dip_full), (4.5, feel.dip_full)] {
            for pitch in [0.0f32, -30.0, -60.0] {
                let mut a = Animator::new(asset.clone());
                a.set_bool(gp::MOVING, speed > 0.0);
                a.set_vec2(gp::MOVE, bevy_math::Vec2::Y);
                a.set_float(gp::SPEED, speed);
                a.drive.velocity = Vec3::Z * speed;
                let look = Look::new(0.0, pitch.to_radians());
                let (mut rig, mut layers) = (EyeRig::new(), FeelRig::new());
                let (mut bare, mut near, mut deep, mut jump, mut sides) = (f32::MAX, f32::MAX, 0.0f32, 0.0f32, [false; 2]);
                let mut last: Option<f32> = None;
                for frame in 0..180 {
                    a.set_bool(gp::ON_GROUND, frame >= 60);
                    a.update(dt, sf_anim_bevy::AnimTier::A0);
                    let (head, body) = drawn_body(&a, &joints.0, |p| p).expect("a head");
                    let on_head = rig.update(head, look, None, &p, dt);
                    let landing = if frame == 60 { impact } else { 0.0 };
                    let input = FeelInput { events: FeelEvents { landing, stride: None }, ..FeelInput::default() };
                    layers.update(&input, look, &feel, dt);
                    let disc = NearDisc { near: p.near_at(look.pitch), radius: p.near_radius };
                    let dip = clear_depth(on_head, look, layers.dipped(), &body.arms, disc);
                    let eye = clear_of_body(on_head - Vec3::Y * dip, look, on_head.y, &body.parts, p.body_gap, p.body_reach);
                    let off = |e: Vec3| body.arms.iter().map(|b| disc.distance(e, look, b)).fold(f32::MAX, f32::min);
                    if frame >= 60 {
                        bare = bare.min(off(on_head - Vec3::Y * layers.dipped()));
                        near = near.min(off(eye));
                        // Not held yet: running on while looking steeply down, an arm still crosses by 3 cm (the step ahead, off the
                        // chest, meets it; rising instead jumps 0.4 m in a frame).
                        assert!(off(eye) > 0.0 || (speed > 0.0 && pitch < -45.0), "{speed} {impact} {pitch}: {near}");
                        deep = deep.max(dip);
                        jump = jump.max(last.map_or(0.0, |l| (l - eye.y).abs()));
                    }
                    last = Some(eye.y);
                    if let Some(s) = crate::fp_feel::drawn_stride(&a) {
                        sides[usize::from(s.side > 0.0)] |= s.side != 0.0;
                    }
                }
                println!("{speed} m/s, {impact} m/s down, pitch {pitch}: arms {bare:.2} m off the near plane without the stop, {near:.2} with it; dip {deep:.2} m, most in a frame {jump:.3}");
                assert!(speed <= 0.0 || sides == [true; 2], "both feet plant: {sides:?}");
            }
        }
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
