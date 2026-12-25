//! CHAIN-6: first / third person and zoom on a pad, through the game's own bindings and a `Gamepad` entity.

use bevy::input::gamepad::{Gamepad, GamepadAxis, GamepadButton};
use bevy::prelude::*;
use sf_camera::{Look, ViewChoice};
use sf_camera_bevy::{LockOn, Lockable, PlayerCamera, SfCameraPlugin};
use sf_console_bevy::sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use crate::tests::{Statics, app_setup, hold_button, hold_key, spawn_pad};

struct Rig {
    app: App,
    player: Entity,
    pad: Entity,
    cam: Entity,
}

impl Rig {
    /// The player on flat ground with a camera behind them, 60 frames a second.
    fn new() -> Self {
        let (mut app, player) = app_setup(60, &mw_controls_bevy::keymap(), |app| {
            app.add_plugins((TunablesPlugin, SfCameraPlugin::<Statics>::default()));
            crate::player_view::add(app);
        });
        let cam = app.world_mut().spawn((PlayerCamera::new(player), Transform::default())).id();
        let pad = spawn_pad(&mut app);
        let mut rig = Self { app, player, pad, cam };
        rig.run(10);
        rig
    }

    fn run(&mut self, frames: usize) {
        for _ in 0..frames {
            self.app.update();
        }
    }

    /// The zoom button held for `frames`, then let go.
    fn press(&mut self, frames: usize) {
        hold_button(&mut self.app, self.pad, GamepadButton::DPadUp, true);
        self.run(frames);
        hold_button(&mut self.app, self.pad, GamepadButton::DPadUp, false);
        self.run(2);
    }

    /// The right stick.
    fn stick(&mut self, x: f32, y: f32) {
        let mut pad = self.app.world_mut().get_mut::<Gamepad>(self.pad).unwrap();
        pad.analog_mut().set(GamepadAxis::RightStickX, x);
        pad.analog_mut().set(GamepadAxis::RightStickY, y);
    }

    fn camera(&self) -> &PlayerCamera {
        self.app.world().get::<PlayerCamera>(self.cam).unwrap()
    }

    fn state(&self) -> (ViewChoice, f32, Look) {
        (self.camera().view(), self.camera().zoom(), self.camera().look())
    }
}

#[test]
fn a_tap_switches_the_view_a_hold_zooms() {
    let mut rig = Rig::new();
    hold_button(&mut rig.app, rig.pad, GamepadButton::DPadUp, true);
    rig.run(6);
    assert_eq!(rig.camera().view(), ViewChoice::ThirdPerson, "not on the press");
    hold_button(&mut rig.app, rig.pad, GamepadButton::DPadUp, false);
    rig.run(2);
    assert_eq!(rig.camera().view(), ViewChoice::FirstPerson, "on the release");
    rig.press(6);
    assert_eq!(rig.camera().view(), ViewChoice::ThirdPerson);
    // Held: stick up goes in, stick down out, and letting go switches nothing.
    rig.stick(0.0, 1.0);
    rig.press(30);
    let (view, near, _) = rig.state();
    assert!(view == ViewChoice::ThirdPerson && near < 0.95, "{view:?}, zoom {near}");
    rig.stick(0.0, -1.0);
    rig.press(45);
    let (view, far, _) = rig.state();
    assert!(view == ViewChoice::ThirdPerson && far > near + 0.1, "{view:?}, zoom {far} after {near}");
    // Held without the stick: nothing.
    rig.stick(0.0, 0.0);
    rig.press(45);
    assert_eq!((rig.camera().view(), rig.camera().zoom()), (ViewChoice::ThirdPerson, far));
    // First person has no zoom, as with the wheel; a tap brings third person back.
    rig.press(6);
    rig.stick(0.0, 1.0);
    rig.press(45);
    assert_eq!((rig.camera().view(), rig.camera().zoom()), (ViewChoice::FirstPerson, far));
}

#[test]
fn the_look_holds_still_while_zooming() {
    let mut rig = Rig::new();
    let start = rig.camera().look();
    rig.stick(1.0, 1.0);
    rig.run(10);
    let turned = rig.camera().look();
    assert!(start != turned, "the stick turns the look");
    assert!((rig.camera().zoom() - 1.0).abs() < 1e-6, "and zooms nothing");
    hold_button(&mut rig.app, rig.pad, GamepadButton::DPadUp, true);
    rig.run(1);
    let held = rig.camera().look();
    rig.run(30);
    assert_eq!(rig.camera().look(), held);
    assert!(rig.camera().zoom() < 0.95);
    hold_button(&mut rig.app, rig.pad, GamepadButton::DPadUp, false);
    rig.run(3);
    assert!(rig.camera().look() != held, "let go, the stick turns it again");
}

#[test]
fn it_zooms_while_locked_on() {
    let mut rig = Rig::new();
    let feet = crate::tests::root(&rig.app, rig.player);
    let target = rig.app.world_mut().spawn((Lockable::default(), Transform::from_translation(feet + Vec3::new(0.0, 0.0, 6.0)))).id();
    rig.app.world_mut().entity_mut(rig.player).insert(LockOn(target));
    rig.run(30);
    assert_eq!(rig.camera().pose().and_then(|p| p.locked), Some(target));
    rig.stick(0.0, -1.0);
    rig.press(40);
    assert!(rig.camera().zoom() > 1.05, "{}", rig.camera().zoom());
    assert_eq!(rig.camera().pose().and_then(|p| p.locked), Some(target), "still locked");
}

#[test]
fn tab_switches_on_press() {
    let mut rig = Rig::new();
    hold_key(&mut rig.app, KeyCode::Tab, true);
    rig.run(2);
    assert_eq!(rig.camera().view(), ViewChoice::FirstPerson, "still held");
    rig.run(30);
    hold_key(&mut rig.app, KeyCode::Tab, false);
    rig.run(2);
    assert_eq!(rig.camera().view(), ViewChoice::FirstPerson, "the release does nothing");
}

/// The store's `camera.zoom.tap_s` and `camera.zoom.stick_rate`.
#[test]
fn a_changed_tap_time_changes_the_split() {
    let mut rig = Rig::new();
    rig.press(30);
    assert_eq!(rig.camera().view(), ViewChoice::ThirdPerson, "half a second is a hold");
    let zoomed = |rig: &mut Rig| {
        let before = rig.camera().zoom();
        rig.stick(0.0, 1.0);
        rig.press(75);
        rig.stick(0.0, 0.0);
        before - rig.camera().zoom()
    };
    rig.app.world_mut().write_message(SetTunable::new("camera.zoom.stick_rate", "1", SetBy::Console));
    rig.app.world_mut().write_message(SetTunable::new("camera.zoom.tap_s", "0.8", SetBy::Console));
    rig.run(2);
    let slow = zoomed(&mut rig);
    assert!((0.02..0.08).contains(&slow), "0.45 s at one step a second: {slow}");
    rig.press(30);
    assert_eq!(rig.camera().view(), ViewChoice::FirstPerson, "half a second is a tap now");
}

/// The store's `camera.talk.*`: how far the camera stands from who one talks to, and whether it goes there at all.
#[test]
fn an_override_moves_the_talk_camera() {
    let mut rig = Rig::new();
    let away = |rig: &mut Rig, name: &str, value: &str| {
        rig.app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
        let body = rig.app.world().get::<sf_action_bevy::ActionBody>(rig.player).unwrap().loco.position;
        let mine = body.offset(Vec3::Y * 1.6);
        let theirs = mine.offset(Vec3::Z * 3.0);
        rig.app.world_mut().entity_mut(rig.cam).insert(sf_camera_bevy::CameraTalk { mine, theirs, facing: None, at: 0.0 });
        rig.run(90);
        theirs.delta_f32(rig.camera().pose().unwrap().eye).length()
    };
    let near = away(&mut rig, "camera.talk.distance_m", "1.2");
    assert!((near - 1.2).abs() < 0.01, "{near}");
    let far = away(&mut rig, "camera.talk.distance_m", "2");
    assert!((far - 2.0).abs() < 0.01, "{far}");
    let off = away(&mut rig, "camera.talk.on", "false");
    assert!(off > 3.0, "back behind the player: {off}");
}
