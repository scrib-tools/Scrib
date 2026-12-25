//! Names over heads: whose name is seen, where it stands, how it comes and goes.

use std::time::Duration;

use bevy_camera::{CameraProjection, ComputedCameraValues, PerspectiveProjection, RenderTargetInfo};
use bevy_math::{Quat, UVec2};
use sf_tunables_bevy::Tunables;
use sf_tunables_bevy::sf_tunables::{SetBy, Value};

use super::*;

const VIEW: UVec2 = UVec2::new(1280, 720);
const FRAME_S: f32 = 0.05;

#[derive(Component)]
struct Eye;

struct Scene {
    app: App,
    eye: Entity,
    ann: Entity,
}

impl Scene {
    /// The eye 1.6 m above the ground looking along -Z, and Ann, 1.8 m tall.
    fn new(ann: Vec3) -> Self {
        let mut app = App::new();
        app.init_resource::<Time>().add_plugins(NameTagsPlugin::<Eye>::default());
        let clip_from_view = PerspectiveProjection { aspect_ratio: 1280.0 / 720.0, ..PerspectiveProjection::default() }.get_clip_from_view();
        let target_info = Some(RenderTargetInfo { physical_size: VIEW, scale_factor: 1.0 });
        let camera = Camera { computed: ComputedCameraValues { clip_from_view, target_info, ..ComputedCameraValues::default() }, ..Camera::default() };
        let eye = app.world_mut().spawn((Eye, camera, GlobalTransform::from_xyz(0.0, 1.6, 0.0))).id();
        let ann = app.world_mut().spawn((NameTag { text: "Ann".into(), height: 1.8 }, GlobalTransform::from_translation(ann))).id();
        app.finish();
        Self { app, eye, ann }
    }

    fn seconds(&mut self, s: f32) {
        let mut left = s;
        while left > FRAME_S / 2.0 {
            left -= FRAME_S;
            self.app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs_f32(FRAME_S));
            self.app.update();
        }
    }

    /// Turns the eye to the left by `deg`.
    fn turn(&mut self, deg: f32) {
        let to = GlobalTransform::from_translation(Vec3::Y * 1.6) * bevy_transform::components::Transform::from_rotation(Quat::from_rotation_y(deg.to_radians()));
        *self.app.world_mut().get_mut::<GlobalTransform>(self.eye).unwrap() = to;
    }

    fn set(&mut self, name: &str, value: f64) {
        let mut tunables = self.app.world_mut().resource_mut::<Tunables>();
        let id = tunables.id(name).expect("registered");
        tunables.set_noted(id, Value::Float(value), SetBy::User, None).unwrap();
    }

    /// Text, how much of it is there, its place.
    fn names(&mut self) -> Vec<(String, f32, Vec2)> {
        let mut q = self.app.world_mut().query::<(&Text, &TextColor, &TextShadow, &NameTagNode, &Node)>();
        q.iter(self.app.world())
            .map(|(text, color, shadow, tag, node)| {
                assert!((color.alpha() - tag.alpha).abs() < 1e-4 && (shadow.color.alpha() - tag.alpha).abs() < 1e-4);
                let (Val::Px(x), Val::Px(y)) = (node.left, node.top) else { panic!("{node:?}") };
                (text.0.clone(), tag.alpha, Vec2::new(x, y))
            })
            .collect()
    }
}

#[test]
fn a_near_name_comes_with_the_look_and_goes_a_moment_after_it() {
    let mut scene = Scene::new(Vec3::new(0.0, 0.0, -8.0));
    scene.turn(20.0);
    scene.seconds(1.0);
    assert!(scene.names().is_empty(), "nobody looks at them");

    scene.turn(0.0);
    scene.seconds(0.15);
    let early = scene.names()[0].1;
    assert!(early > 0.0 && early < 1.0, "it fades in: {early}");
    scene.seconds(1.0);
    let names = scene.names();
    assert_eq!((names.len(), names[0].0.as_str(), names[0].1), (1, "Ann", 1.0));
    let at = names[0].2;
    assert!((at.x - 640.0).abs() < 0.5 && at.y < 360.0 && at.y > 0.0, "over the head, which is just above the eye: {at}");

    scene.turn(20.0);
    scene.seconds(0.4);
    assert!(scene.names()[0].1 >= 1.0, "it stays a moment");
    scene.seconds(1.0);
    assert!(scene.names().is_empty(), "no node is left");
}

#[test]
fn a_far_name_is_always_there_but_never_behind_one() {
    let mut scene = Scene::new(Vec3::new(0.0, 0.0, -60.0));
    scene.turn(20.0);
    scene.seconds(1.0);
    assert!(scene.names()[0].1 >= 1.0);
    assert!(scene.names()[0].2.x > 640.0, "one looks to the left of them");
    scene.turn(180.0);
    scene.seconds(0.1);
    assert!(scene.names().is_empty());
}

#[test]
fn the_players_settings_decide_what_is_near_far_and_looked_at() {
    let mut scene = Scene::new(Vec3::new(0.0, 0.0, -8.0));
    scene.turn(20.0);
    scene.set("ui.names.look_deg", 25.0);
    scene.seconds(1.0);
    assert_eq!(scene.names().len(), 1, "20 degrees off is looked at now");
    let y = scene.names()[0].2.y;
    scene.set("ui.names.above_m", 1.0);
    scene.seconds(0.1);
    assert!(scene.names()[0].2.y < y - 10.0, "it stands higher");
    scene.set("ui.names.look_deg", 4.0);
    scene.set("ui.names.hold_s", 0.0);
    scene.set("ui.names.fade_s", 0.0);
    scene.seconds(0.1);
    assert!(scene.names().is_empty(), "gone at once");
    scene.set("ui.names.far_m", 5.0);
    scene.seconds(0.1);
    assert_eq!(scene.names().len(), 1, "8 m is far now");
}

#[test]
fn a_new_name_is_shown_and_who_leaves_takes_it_along() {
    let mut scene = Scene::new(Vec3::new(0.0, 0.0, -8.0));
    scene.seconds(1.0);
    let ann = scene.ann;
    scene.app.world_mut().get_mut::<NameTag>(ann).unwrap().text = "Anna".into();
    scene.seconds(0.1);
    assert_eq!(scene.names()[0].0, "Anna");
    scene.app.world_mut().despawn(ann);
    scene.seconds(0.1);
    assert!(scene.names().is_empty());
}

/// A theme's colour is kept, and fades like the stock one.
#[test]
fn a_themes_colour_fades_too() {
    let mut scene = Scene::new(Vec3::new(0.0, 0.0, -8.0));
    scene.seconds(1.0);
    let red = Color::srgb(1.0, 0.0, 0.0);
    let mut q = scene.app.world_mut().query_filtered::<&mut TextColor, With<NameTagNode>>();
    q.single_mut(scene.app.world_mut()).unwrap().0 = red;
    scene.turn(20.0);
    scene.seconds(0.75);
    let alpha = scene.names()[0].1;
    let color = q.single(scene.app.world()).unwrap().0;
    assert!(alpha > 0.0 && alpha < 1.0, "{alpha}");
    assert_eq!(color.with_alpha(1.0), red);
}

#[test]
fn the_look_is_measured_to_the_nearest_part_of_the_body() {
    let feet = Vec3::new(0.0, 0.0, -5.0);
    let off = |eye: Vec3, at: Vec3| off_look(eye, (at - eye).normalize(), feet, 2.0);
    let eye = Vec3::Y * 1.6;
    for on_it in [feet, feet + Vec3::Y, feet + Vec3::Y * 2.0] {
        assert!(off(eye, on_it) < 0.1, "{on_it}: {}", off(eye, on_it));
    }
    let beside = off(eye, Vec3::new(1.0, 1.6, -5.0));
    assert!((beside - (1.0_f32 / 5.0).atan().to_degrees()).abs() < 0.1, "{beside}");
    let over = off(eye, feet + Vec3::Y * 4.0);
    let want = (2.4_f32 / 5.0).atan().to_degrees() - (0.4_f32 / 5.0).atan().to_degrees();
    assert!((over - want).abs() < 0.1, "{over} {want}");
    assert!(off(eye, Vec3::new(0.0, 1.6, 5.0)) > 90.0, "behind one's back");
}
