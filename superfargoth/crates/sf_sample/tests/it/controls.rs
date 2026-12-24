//! What is the sample's in the controls: a key bound anew, and how far the mouse turns the view.

use bevy::input::mouse::MouseMotion;
use sf_camera_bevy::PlayerCamera;
use sf_tunables::SetBy;
use sf_tunables_bevy::SetTunable;
use sf_ui::{ActionRef, Device};
use sf_ui_bevy::UiKeymap;

use super::*;

impl Run {
    fn bind(&mut self, action: &str, key: &str) {
        let mut keymap = self.app.world_mut().resource_mut::<UiKeymap>();
        keymap.0.set(&ActionRef::new("gameplay", action), Device::Kbm, &[key]).expect("a sound key");
    }

    /// Radians the view turns right in the one frame the mouse moves `counts` to the right.
    fn turned(&mut self, counts: f32) -> f32 {
        let yaw = |run: &mut Self| run.app.world_mut().query::<&PlayerCamera>().single(run.app.world()).expect("one camera").look().yaw;
        let before = yaw(self);
        self.app.world_mut().write_message(MouseMotion { delta: Vec2::new(counts, 0.0) });
        self.frames(1);
        sf_camera::wrap_angle(before - yaw(self))
    }
}

#[test]
fn a_key_bound_anew_works_at_once() {
    let mut run = Run::start();
    let from = run.feet();
    run.bind("move_forward", "key:KeyT");
    run.frames(1);
    run.key(KeyCode::KeyW, true);
    run.frames(60);
    assert!((run.feet() - from).length() < 0.01, "the old key still moves it");
    run.key(KeyCode::KeyW, false);
    run.key(KeyCode::KeyT, true);
    run.frames(60);
    assert!((run.feet() - from).length() > 1.0, "the new key moves it by {} m", (run.feet() - from).length());
}

#[test]
fn the_mouse_turns_the_view_by_the_tunable() {
    let mut run = Run::start();
    let near = |turned: f32, want: f32| assert!((turned - want).abs() < 1e-4, "turned {turned}, not {want}");
    near(run.turned(100.0), 0.25);
    // In the frame it changes.
    run.app.world_mut().write_message(SetTunable::new("sample.camera.mouse_rad", "0.01", SetBy::Console));
    near(run.turned(100.0), 1.0);
    // In the first frame of bindings that are new.
    run.bind("jump", "key:KeyT");
    run.frames(1);
    near(run.turned(100.0), 1.0);
}
