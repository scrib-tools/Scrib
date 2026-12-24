//! A game with names of its own for everything, headless, with real keys and a pad.

use std::time::Duration;

use bevy_app::{App, Update};
use bevy_input::ButtonInput;
use bevy_input::gamepad::{Gamepad, GamepadAxis};
use bevy_input::keyboard::KeyCode;
use bevy_math::Vec2;
use bevy_time::TimeUpdateStrategy;
use bevy_transform::components::Transform;
use sf_action::{ActionClass, ActionState, CharacterId, CharacterParams, RuleKey};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionInputPlugin, PlayerId, PlayerInput, SfActionPlugin};
use sf_camera_bevy::SfCameraPlugin;
use sf_controller::{GroundHit, GroundProbe, Locomotion, MoverParams, ProbeQuery};
use sf_coords::WorldPos;
use sf_ui::{ActionDef, Device, PressMode};

use super::*;

const CONTEXT: &str = "boat";

fn id(name: &str) -> ActionRef {
    ActionRef::new(CONTEXT, name)
}

/// The body stands still: only its command is looked at.
#[derive(Resource)]
struct NoGround;

impl GroundProbe for NoGround {
    fn probe(&self, _: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        out.fill(None);
    }
}

/// The game's own action.
#[derive(InputAction)]
#[action_output(bool)]
struct Whistle;

#[derive(Component)]
struct Sailor;

fn keymap() -> Keymap {
    let mut keymap = Keymap::new();
    let button = |name, input: &str| ActionDef::button(CONTEXT, name, [input]);
    for def in [
        button("ahead", "key:KeyI"),
        button("astern", "key:KeyK"),
        button("port", "key:KeyJ"),
        button("starboard", "key:KeyL"),
        ActionDef::stick(CONTEXT, "tiller", ["stick:Left"]).slots(1, 1),
        ActionDef::stick(CONTEXT, "gaze", ["mouse_motion", "stick:Right"]).slots(1, 1),
        button("hop", "key:KeyU"),
        button("duck", "key:KeyO").press(PressMode::Hold),
        button("whistle", "key:KeyP"),
    ] {
        keymap.register(def).expect("sound defaults");
    }
    keymap
}

fn controls(commands: &mut Commands, keymap: &Keymap, body: Entity) {
    let moves = MoveInputs { right: id("starboard"), left: id("port"), forward: id("ahead"), back: id("astern"), stick: id("tiller") };
    spawn_player_controls(commands, keymap, body, &moves, |tag| match tag {
        PlayerAction::Button(ActionClass::Jump) => Some(id("hop")),
        PlayerAction::Button(ActionClass::Sneak) => Some(id("duck")),
        _ => None,
    });
    let whistle = commands.spawn((ActionOf::<PlayerControls>::new(body), Action::<Whistle>::new())).id();
    bind_action(commands, keymap, &id("whistle"), whistle, |_, _| {});
    spawn_camera_controls(commands, keymap, body, |tag| match tag {
        CameraAction::Look | CameraAction::ZoomStick => Some(id("gaze")),
        _ => None,
    });
}

struct Run {
    app: App,
    body: Entity,
    pad: Entity,
}

impl Run {
    fn new() -> Self {
        let mut app = App::new();
        app.add_plugins((bevy_app::TaskPoolPlugin::default(), bevy_time::TimePlugin, bevy_input::InputPlugin, EnhancedInputPlugin))
            .add_plugins((SfActionPlugin::<NoGround>::default(), ActionInputPlugin, SfCameraPlugin::<NoGround>::default()))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
            .insert_resource(UiKeymap(keymap()))
            .add_systems(Update, |mut rebind: Rebind, sailor: Query<Entity, With<Sailor>>| rebind.on_change(sailor.single().ok(), controls));
        // `EnhancedInputPlugin` creates its context registry in `finish` (`App::run` calls it).
        app.finish();
        app.cleanup();
        let pad = app.world_mut().spawn(Gamepad::default()).id();
        let body = app
            .world_mut()
            .spawn((
                Sailor,
                ActionCharacter::new(CharacterId(1), ActionState::new(RuleKey::of("loco")), CharacterParams::default()),
                ActionBody::new(Locomotion::new(WorldPos::ORIGIN, 0.0), MoverParams::default(), WorldPos::ORIGIN),
                PlayerInput::new(PlayerId::new(0).expect("a player")),
                PlayerControls,
                Transform::default(),
            ))
            .id();
        controls(&mut app.world_mut().commands(), &keymap(), body);
        let mut run = Self { app, body, pad };
        run.frames(3);
        run
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.app.update();
        }
    }

    fn key(&mut self, key: KeyCode, down: bool) {
        let mut keys = self.app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        if down { keys.press(key) } else { keys.release(key) }
        self.frames(3);
    }

    fn axis(&mut self, axis: GamepadAxis, value: f32) {
        self.app.world_mut().get_mut::<Gamepad>(self.pad).expect("the pad").analog_mut().set(axis, value);
        self.frames(3);
    }

    fn stick(&self) -> Vec2 {
        self.app.world().get::<ActionCharacter>(self.body).expect("the body").command.stick
    }

    fn holds(&self, class: ActionClass) -> bool {
        self.app.world().get::<ActionCharacter>(self.body).expect("the body").command.held(class)
    }

    fn actions(&self) -> Vec<Entity> {
        self.app.world().get::<Actions<PlayerControls>>(self.body).expect("the body has actions").iter().collect()
    }

    /// The one action with `component` as `wanted` has it.
    fn action<C: Component>(&self, wanted: impl Fn(&C) -> bool) -> Entity {
        let found: Vec<_> = self.actions().into_iter().filter(|e| self.app.world().get::<C>(*e).is_some_and(&wanted)).collect();
        assert_eq!(found.len(), 1, "one such action");
        found[0]
    }

    fn whistles(&self) -> bool {
        let action = self.action::<Action<Whistle>>(|_| true);
        self.app.world().get::<ActionValue>(action).expect("a value").as_bool()
    }

    fn camera(&self, tag: CameraAction) -> ActionValue {
        *self.app.world().get::<ActionValue>(self.action(|t: &CameraAction| *t == tag)).expect("a value")
    }

    fn keymap(&mut self) -> Mut<'_, UiKeymap> {
        self.app.world_mut().resource_mut::<UiKeymap>()
    }
}

#[test]
fn keys_and_a_stick_reach_the_command() {
    let mut run = Run::new();
    // Without a camera the command has the stick as it is: x right, y forward.
    for (key, want) in [(KeyCode::KeyL, Vec2::X), (KeyCode::KeyJ, Vec2::NEG_X), (KeyCode::KeyI, Vec2::Y), (KeyCode::KeyK, Vec2::NEG_Y)] {
        run.key(key, true);
        assert!(run.stick().distance(want) < 1e-5, "{key:?} gives {}", run.stick());
        run.key(key, false);
        assert_eq!(run.stick(), Vec2::ZERO);
    }
    for (axis, want) in [(GamepadAxis::LeftStickX, Vec2::X), (GamepadAxis::LeftStickY, Vec2::Y)] {
        run.axis(axis, 1.0);
        assert!(run.stick().distance(want) < 1e-5, "{axis:?} gives {}", run.stick());
        // A stick that doesn't quite come back to rest.
        run.axis(axis, 0.1);
        assert_eq!(run.stick(), Vec2::ZERO, "{axis:?}");
        run.axis(axis, 0.0);
    }
    run.key(KeyCode::KeyU, true);
    assert!(run.holds(ActionClass::Jump) && !run.whistles());
}

#[test]
fn an_action_the_game_names_nothing_for_has_no_binding() {
    let run = Run::new();
    let world = run.app.world();
    let bound = |e: Entity| world.get::<Bindings>(e).is_some_and(|b| b.iter().next().is_some());
    for action in run.actions() {
        if let Some(tag) = world.get::<PlayerAction>(action) {
            let named = matches!(tag, PlayerAction::Stick | PlayerAction::Button(ActionClass::Jump | ActionClass::Sneak));
            assert_eq!(bound(action), named, "{tag:?}");
        } else if let Some(tag) = world.get::<CameraAction>(action) {
            assert_eq!(bound(action), matches!(tag, CameraAction::Look | CameraAction::ZoomStick), "{tag:?}");
        }
    }
}

/// The two share the stick: the zoom takes its vertical axis alone and leaves the look its share.
#[test]
fn the_look_stick_turns_and_zooms() {
    let mut run = Run::new();
    run.axis(GamepadAxis::RightStickY, 1.0);
    assert!((run.camera(CameraAction::ZoomStick).as_axis1d() - 1.0).abs() < 1e-5);
    let look = run.camera(CameraAction::Look).as_axis2d();
    assert!(look.y > 0.0 && look.x == 0.0, "{look}");
    run.axis(GamepadAxis::RightStickY, 0.0);
    run.axis(GamepadAxis::RightStickX, 1.0);
    assert!(run.camera(CameraAction::ZoomStick).as_axis1d().abs() < 1e-5);
    let look = run.camera(CameraAction::Look).as_axis2d();
    assert!(look.x > 0.0 && look.y == 0.0, "{look}");
}

#[test]
fn a_changed_keymap_rebinds_the_games_own_actions_too() {
    let mut run = Run::new();
    let before = run.actions();
    run.frames(5);
    assert_eq!(run.actions(), before, "nothing changed, yet the actions are others");
    for (name, key) in [("hop", "key:KeyH"), ("whistle", "key:KeyT"), ("ahead", "key:KeyG")] {
        run.keymap().0.set(&id(name), Device::Kbm, &[key]).expect("a sound key");
    }
    run.frames(3);
    let after = run.actions();
    assert_eq!(after.len(), before.len());
    assert!(after.iter().all(|a| !before.contains(a)), "an old action is left");
    for old in [KeyCode::KeyU, KeyCode::KeyP, KeyCode::KeyI] {
        run.key(old, true);
    }
    assert!(!run.holds(ActionClass::Jump) && !run.whistles() && run.stick() == Vec2::ZERO, "an old key still works");
    for new in [KeyCode::KeyH, KeyCode::KeyT, KeyCode::KeyG] {
        run.key(new, true);
    }
    assert!(run.holds(ActionClass::Jump) && run.whistles() && run.stick().distance(Vec2::Y) < 1e-5, "a new key does nothing");

    // Hold or toggle is a change of the keymap too.
    run.keymap().0.set_press_mode(&id("duck"), PressMode::Toggle).expect("it offers the choice");
    run.frames(3);
    run.key(KeyCode::KeyO, true);
    run.key(KeyCode::KeyO, false);
    assert!(run.holds(ActionClass::Sneak), "a toggled button came up with its key");
}
