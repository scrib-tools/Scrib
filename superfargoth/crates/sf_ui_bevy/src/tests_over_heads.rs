//! Words over a head, headless: there, moving with the body, hidden behind the camera, gone with the component or the body.

use bevy::camera::{CameraProjection, ComputedCameraValues, RenderTargetInfo};
use bevy::prelude::*;

use crate::over_heads::{WordsNode, WordsOverHead, WordsOverHeadPlugin};
use crate::tests_text::ui_app_with;

/// The camera whose picture the player sees.
#[derive(Component)]
struct Eyes;

const VIEW: UVec2 = UVec2::new(1280, 720);

/// A camera at the origin looking down -Z, as if it had rendered.
fn app() -> App {
    let mut app = ui_app_with(1.0, |app| _ = app.add_plugins(WordsOverHeadPlugin::<Eyes>::default()));
    let lens = PerspectiveProjection { fov: 60f32.to_radians(), aspect_ratio: 16.0 / 9.0, ..default() };
    let computed = ComputedCameraValues { clip_from_view: lens.get_clip_from_view(), target_info: Some(RenderTargetInfo { physical_size: VIEW, scale_factor: 1.0 }), ..default() };
    app.world_mut().spawn((Eyes, Camera3d::default(), Projection::Perspective(lens), Camera { computed, order: 1, ..default() }, Transform::IDENTITY));
    app
}

fn body(app: &mut App, at: Vec3) -> Entity {
    app.world_mut().spawn((Transform::from_translation(at), WordsOverHead { text: "Hey!".into(), above_m: 2.0 })).id()
}

fn frames(app: &mut App) {
    app.update();
    app.update();
}

/// Each node: its words, where, whether shown.
fn nodes(app: &mut App) -> Vec<(String, f32, f32, bool)> {
    let px = |v: Val| if let Val::Px(px) = v { px } else { f32::NAN };
    let world = app.world_mut();
    world.query_filtered::<(&Text, &Node, &Visibility), With<WordsNode>>().iter(world).map(|(t, n, v)| (t.0.clone(), px(n.left), px(n.top), *v != Visibility::Hidden)).collect()
}

#[test]
fn words_stand_over_the_body_and_follow_it() {
    let mut app = app();
    frames(&mut app);
    assert!(nodes(&mut app).is_empty());
    let who = body(&mut app, Vec3::new(0.0, -2.0, -5.0));
    frames(&mut app);
    let all = nodes(&mut app);
    let [(text, x, y, true)] = &all[..] else { panic!("{all:?}") };
    assert!(text == "Hey!" && (x - 640.0).abs() < 0.1 && (y - 360.0).abs() < 0.1, "{all:?}");

    app.world_mut().get_mut::<Transform>(who).unwrap().translation.x = 1.0;
    app.world_mut().get_mut::<WordsOverHead>(who).unwrap().text = "There!".into();
    // In the same frame as the body.
    app.update();
    let all = nodes(&mut app);
    assert!(all.len() == 1 && all[0].0 == "There!" && all[0].1 > 700.0 && (all[0].2 - 360.0).abs() < 0.1, "{all:?}");
}

#[test]
fn the_interface_size_does_not_move_them_off_the_head() {
    let mut app = app();
    body(&mut app, Vec3::new(0.0, -2.0, -5.0));
    app.world_mut().resource_mut::<crate::UiSettings>().interface_scale = 1.5;
    app.update();
    app.update();
    let scale = app.world().resource::<UiScale>().0;
    assert!(scale > 1.0);
    let all = nodes(&mut app);
    assert!((all[0].1 * scale - 640.0).abs() < 0.1 && (all[0].2 * scale - 360.0).abs() < 0.1, "{all:?} at {scale}");
}

#[test]
fn behind_the_camera_they_are_hidden() {
    let mut app = app();
    let who = body(&mut app, Vec3::new(0.0, 0.0, 5.0));
    frames(&mut app);
    let all = nodes(&mut app);
    assert!(all.len() == 1 && !all[0].3, "{all:?}");
    app.world_mut().get_mut::<Transform>(who).unwrap().translation.z = -5.0;
    app.update();
    assert!(nodes(&mut app)[0].3);
}

#[test]
fn they_go_with_the_component_and_with_the_body() {
    let mut app = app();
    let (one, two) = (body(&mut app, Vec3::NEG_Z * 5.0), body(&mut app, Vec3::NEG_Z * 8.0));
    frames(&mut app);
    assert_eq!(nodes(&mut app).len(), 2);
    app.world_mut().entity_mut(one).remove::<WordsOverHead>();
    app.update();
    assert_eq!(nodes(&mut app).len(), 1);
    app.world_mut().despawn(two);
    app.update();
    assert!(nodes(&mut app).is_empty());
}
