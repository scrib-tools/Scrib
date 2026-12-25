//! The player's view options (mouse and stick speed, up and down, field of view) from the shipped rows to the look and
//! the camera's projection, over the real options host, settings store, input and camera plugins; and once more after a restart.

use bevy::input::gamepad::Gamepad;
use bevy::input::mouse::MouseMotion;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use mw_controls_bevy::reload;
use sf_action_bevy::{ActionBody, ActionInputPlugin, PlayerControls, PlayerId, PlayerInput};
use sf_camera_bevy::{PlayerCamera, SfCameraPlugin};
use sf_controller::{Locomotion, MoverParams};
use sf_coords::WorldPos;
use sf_physics_bevy::Physics;
use sf_ui::SettingValue;
use sf_ui_bevy::{UiProfile, UiRegistryRes};
use sf_ui_screens::{OptionsChange, OptionsEvent, OptionsScreen, PauseChoice};

use crate::pause_menu::tests::{app_with, frames, pick_entry, tap};

const MOUSE: &str = "camera.look.mouse_sensitivity";
const STICK: &str = "camera.look.stick_sensitivity";
const INVERT: &str = "camera.look.invert_y";
const FOV: &str = "camera.fov_deg";

struct Game {
    app: App,
    camera: Entity,
    pad: Entity,
}

impl Game {
    /// A start with `profile`, the player on foot.
    fn start(profile: sf_mods::Profile, dir: &std::path::Path) -> Self {
        let mut app = app_with(|app| {
            // The store as the game builds it: the profile's values, the rows' own come with `PlayerOptionsPlugin`.
            let store = crate::pause_menu::settings_store(&app.world().resource::<UiRegistryRes>().0, Some(&profile));
            app.insert_resource(store)
                .insert_resource(UiProfile { profile, dir: Some(dir.to_owned()), dirty: false, last_error: None })
                .insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(10)))
                .add_plugins((sf_tunables_bevy::TunablesPlugin, ActionInputPlugin, SfCameraPlugin::<Physics>::default(), mw_rpg_bevy::player_options::PlayerOptionsPlugin));
            mw_player_bevy::player_view::add(app);
        });
        app.cleanup();
        let body = app.world_mut().spawn((ActionBody::new(Locomotion::new(WorldPos::ORIGIN, 0.0), MoverParams::default(), WorldPos::ORIGIN), PlayerControls, PlayerInput::new(PlayerId::new(0).unwrap()))).id();
        let camera = app.world_mut().spawn((PlayerCamera::new(body), Transform::default(), Projection::Perspective(PerspectiveProjection { fov: 1.0, ..default() }))).id();
        let pad = app.world_mut().spawn(Gamepad::default()).id();
        let keymap = app.world().resource::<sf_ui_bevy::UiKeymap>().0.clone();
        mw_player_bevy::spawn_controls(&mut app.world_mut().commands(), &keymap, body);
        frames(&mut app, 3);
        Self { app, camera, pad }
    }

    /// One frame's turn of the view, right and up, degrees.
    fn turn(&mut self) -> Vec2 {
        let look = |app: &App, camera| app.world().get::<PlayerCamera>(camera).unwrap().look();
        let before = look(&self.app, self.camera);
        self.app.update();
        let after = look(&self.app, self.camera);
        Vec2::new(sf_camera::wrap_angle(before.yaw - after.yaw), after.pitch - before.pitch) * 180.0 / std::f32::consts::PI
    }

    /// 20 counts right and 10 up (the pointer counts down as positive).
    fn mouse(&mut self) -> Vec2 {
        self.app.world_mut().write_message(MouseMotion { delta: Vec2::new(20.0, -10.0) });
        self.turn()
    }

    /// The stick held right, or up, for one frame of 10 ms.
    fn stick(&mut self, axis: GamepadAxis) -> Vec2 {
        self.app.world_mut().get_mut::<Gamepad>(self.pad).unwrap().analog_mut().set(axis, 1.0);
        let turned = self.turn();
        self.app.world_mut().get_mut::<Gamepad>(self.pad).unwrap().analog_mut().set(axis, 0.0);
        self.app.update();
        turned
    }

    fn fov(&self) -> f32 {
        let Some(Projection::Perspective(p)) = self.app.world().get::<Projection>(self.camera) else { panic!("a perspective") };
        p.fov.to_degrees()
    }

    /// Pause, Options, the row's page, the row's change, and back to the game.
    fn choose(&mut self, key: &str, value: SettingValue) {
        tap(&mut self.app, KeyCode::Escape);
        pick_entry(&mut self.app, PauseChoice::Options);
        let (screen, mut options) = self.app.world_mut().query::<(Entity, &mut OptionsScreen)>().single_mut(self.app.world_mut()).expect("the options");
        let page = options.model.pages.iter().position(|p| p.rows.iter().any(|r| r.key == key)).expect("a page with the row");
        let row = options.model.pages[page].rows.iter().find(|r| r.key == key).unwrap_or_else(|| panic!("{key} is on the page"));
        assert!(!row.label.is_empty() && !row.label.contains("set-") && row.description.is_some(), "{key} has its words");
        options.set_page(page);
        self.app.update();
        self.app.world_mut().write_message(OptionsEvent { screen, change: OptionsChange::Set(key.to_owned(), value) });
        frames(&mut self.app, 3);
        tap(&mut self.app, KeyCode::Escape);
        tap(&mut self.app, KeyCode::Escape);
    }
}

fn near(a: Vec2, b: Vec2, what: &str) {
    assert!((a - b).length() < 1e-2, "{what}: {a} is not {b}");
}

#[test]
fn the_view_options_reach_the_look_and_the_lens_and_survive_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut game = Game::start(sf_mods::Profile::new("test", []), dir.path());
    // As shipped: 0.0025 rad a count, 2.6 rad a second, 70 degrees.
    let mouse = Vec2::new(20.0, 10.0) * 0.0025f32.to_degrees();
    let stick = 0.026f32.to_degrees();
    near(game.mouse(), mouse, "mouse as shipped");
    near(game.stick(GamepadAxis::RightStickX), Vec2::new(stick, 0.0), "stick as shipped");
    near(game.stick(GamepadAxis::RightStickY), Vec2::new(0.0, stick), "stick up looks up");
    assert!((game.fov() - 70.0).abs() < 1e-3, "{}", game.fov());

    game.choose(MOUSE, SettingValue::Float(2.0));
    near(game.mouse(), mouse * 2.0, "mouse twice as fast");
    near(game.stick(GamepadAxis::RightStickX), Vec2::new(stick, 0.0), "the stick keeps its own");
    game.choose(STICK, SettingValue::Float(0.5));
    near(game.stick(GamepadAxis::RightStickX), Vec2::new(stick * 0.5, 0.0), "stick half as fast");
    game.choose(INVERT, SettingValue::Bool(true));
    let turned = Vec2::new(1.0, -1.0);
    near(game.mouse(), mouse * 2.0 * turned, "mouse up looks down");
    near(game.stick(GamepadAxis::RightStickY), Vec2::new(0.0, -stick * 0.5), "stick up looks down");
    game.choose(FOV, SettingValue::Float(90.0));
    assert!((game.fov() - 90.0).abs() < 1e-3, "{}", game.fov());

    let mut again = Game::start(reload(dir.path(), "test"), dir.path());
    assert!((again.fov() - 90.0).abs() < 1e-3, "after a restart: {}", again.fov());
    near(again.mouse(), mouse * 2.0 * turned, "mouse after a restart");
    near(again.stick(GamepadAxis::RightStickY), Vec2::new(0.0, -stick * 0.5), "stick after a restart");
    // The camera handed back keeps the setting.
    let camera = again.camera;
    again.app.world_mut().entity_mut(camera).remove::<PlayerCamera>();
    assert!((again.fov() - 90.0).abs() < 1e-3);
}
