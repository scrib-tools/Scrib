//! The soft light on somebody the picture is about ([`sf_sky::face_light`]; `docs/specs/talk-layout.md` "The light on the person").
//!
//! A host puts a [`FaceLight`] on the camera and keeps it current; a spot light comes, hangs on the camera (which has the picture's own
//! place in any grid) and goes again. It takes the exposure of the moment it came, so that its own light cannot drive the eye that
//! measures it. It casts no shadow, and the probes do not see it: it belongs to the picture, not to the room.

use bevy_app::{App, PostUpdate};
use bevy_camera::visibility::RenderLayers;
use bevy_color::Color;
use bevy_ecs::prelude::*;
use bevy_light::SpotLight;
use bevy_math::Vec3;
use bevy_time::{Real, Time};
use bevy_transform::TransformSystems;
use bevy_transform::components::Transform;
use sf_sky::face_light::{BRIGHT, CONE, DARK, DISTANCE, ENABLED, FADE, FaceLightSettings, LEVEL, SIDE, SWITCH, UP};
use sf_tunables_bevy::TunablesAppExt;

use crate::ExposureReadout;

/// A warm white, near a lamp's.
// tunables: const (part of the look the owner sees first; a tunable once somebody wants another)
const COLOR: Color = Color::srgb(1.0, 0.9, 0.78);
/// The size of what shines, metres: soft highlights.
const RADIUS: f32 = 0.25; // tunables: const (as COLOR)

/// On a camera: whose face is lit. Both from the camera's own place, along the world's axes, metres.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct FaceLight {
    /// The face.
    pub face: Vec3,
    /// Whom they look at: the light stands on that side.
    pub partner: Vec3,
}

/// A light of this module.
#[derive(Component, Clone, Copy, Debug)]
pub struct FaceKey {
    camera: Entity,
    ev100: f32,
    /// How much of it shines, 0 to 1.
    shown: f32,
}

/// Where the lights are placed: a host writes [`FaceLight`] before.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FaceLightSystems;

/// [`FaceLightSettings`], live.
#[derive(Resource, Clone, Copy, Debug, Default)]
struct Settings(FaceLightSettings);

pub(crate) fn build(app: &mut App) {
    type S = Settings;
    app.init_resource::<S>();
    let _enabled = app.add_tunable(&ENABLED).bind_resource(|s: &mut S, v| s.0.enabled = v);
    let _level = app.add_tunable(&LEVEL).bind_resource(|s: &mut S, v| s.0.level = v);
    let _side = app.add_tunable(&SIDE).bind_resource(|s: &mut S, v| s.0.side_deg = v);
    let _up = app.add_tunable(&UP).bind_resource(|s: &mut S, v| s.0.up_deg = v);
    let _distance = app.add_tunable(&DISTANCE).bind_resource(|s: &mut S, v| s.0.distance_m = v);
    let _cone = app.add_tunable(&CONE).bind_resource(|s: &mut S, v| s.0.cone_deg = v);
    let _dark = app.add_tunable(&DARK).bind_resource(|s: &mut S, v| s.0.dark_ev100 = v);
    let _bright = app.add_tunable(&BRIGHT).bind_resource(|s: &mut S, v| s.0.bright_ev100 = v);
    let _fade = app.add_tunable(&FADE).bind_resource(|s: &mut S, v| s.0.fade_s = v);
    app.add_feature_switch(&SWITCH);
    let wanted = |s: Res<S>, faces: Query<(), With<FaceLight>>| s.0.enabled && !faces.is_empty();
    app.add_systems(
        PostUpdate,
        (come.run_if(wanted), shine.run_if(any_with_component::<FaceKey>)).chain().in_set(FaceLightSystems).before(TransformSystems::Propagate),
    );
}

/// A light for each camera that asks for one and has none, where it is dark enough.
fn come(
    mut commands: Commands,
    settings: Res<Settings>,
    // cameras: all (a camera opts in with FaceLight)
    cameras: Query<(Entity, &ExposureReadout, Option<&RenderLayers>), With<FaceLight>>,
    keys: Query<&FaceKey>,
) {
    for (camera, exposure, layers) in &cameras {
        if settings.0.share(exposure.anchor.reference_ev100) <= 0.0 || keys.iter().any(|k| k.camera == camera) {
            continue;
        }
        let light = SpotLight { color: COLOR, intensity: 0.0, radius: RADIUS, shadow_maps_enabled: false, ..SpotLight::default() };
        let key = FaceKey { camera, ev100: exposure.camera_ev100, shown: 0.0 };
        let mut spawned = commands.spawn((light, key, Transform::default(), ChildOf(camera)));
        if let Some(layers) = layers {
            spawned.insert(layers.clone());
        }
    }
}

/// Places and dims each light; one that has gone out is taken away.
fn shine(
    mut commands: Commands,
    settings: Res<Settings>,
    time: Res<Time<Real>>,
    // cameras: all (a camera opts in with FaceLight)
    cameras: Query<(&Transform, &ExposureReadout, Option<&FaceLight>), Without<FaceKey>>,
    mut keys: Query<(Entity, &mut FaceKey, &mut SpotLight, &mut Transform)>,
) {
    let s = &settings.0;
    let step = if s.fade_s > 0.0 { time.delta_secs() / s.fade_s } else { 1.0 };
    for (entity, mut key, mut light, mut at) in &mut keys {
        let Ok((camera, exposure, face)) = cameras.get(key.camera) else {
            commands.entity(entity).despawn();
            continue;
        };
        let face = face.filter(|_| s.enabled);
        let goal = if face.is_some() { s.share(exposure.anchor.reference_ev100) } else { 0.0 };
        key.shown += (goal - key.shown).clamp(-step, step);
        if goal <= 0.0 && key.shown <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        light.intensity = key.shown * s.lumens(key.ev100);
        light.range = s.range();
        light.outer_angle = s.cone_deg.to_radians();
        light.inner_angle = 0.0;
        // Nobody to light any more: it goes out where it is.
        if let Some(face) = face {
            let stand = s.stand(-face.face, face.partner - face.face);
            let into = camera.rotation.inverse();
            *at = Transform::from_translation(into * (face.face + stand)).looking_to(into * -stand, into * Vec3::Y);
        }
    }
}

#[cfg(test)]
#[path = "face_light_tests.rs"]
mod tests;
