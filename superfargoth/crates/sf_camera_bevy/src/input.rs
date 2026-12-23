//! The camera's `bevy_enhanced_input` actions, on the local player's [`PlayerControls`] context
//! (one context per local player, shared with the action layer's buttons). Bindings are the
//! host's (keybind settings); this module defines the actions and how a look binding is read
//! ([`LookDevice`], [`LookInput`]), so no key is hard-coded.

use bevy_ecs::prelude::*;
use bevy_enhanced_input::prelude::*;
use bevy_math::Vec2;
use sf_action_bevy::PlayerControls;
use sf_camera::LookSpeed;

/// Look input this frame, radians: `x` turns right, `y` looks up. The bindings carry the units:
/// a [`LookDevice`] on each brings its modifiers and follows [`LookInput`].
#[derive(InputAction)]
#[action_output(Vec2)]
pub struct CameraLook;

/// How the look is read now ([`LookSpeed`]: speeds and which way is up). The host writes it from the player's settings;
/// it reaches the bindings before the next frame's input is read.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct LookInput(pub LookSpeed);

/// What kind of device a [`CameraLook`] binding reads. Insert it on the binding after its own axis modifiers.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookDevice {
    /// Motion counts: a turn already, so no frame time in it.
    Mouse,
    /// A deflection: a rate, times the frame time, so a held stick turns the same at any frame rate.
    Stick,
}

impl LookDevice {
    /// Puts the device's modifiers on a look binding. The speed itself comes from [`LookInput`] before the next input.
    pub fn insert_on(self, binding: &mut EntityCommands<'_>) {
        match self {
            // The pointer counts down as positive.
            Self::Mouse => binding.insert((self, Scale::splat(0.0), Negate::y())),
            Self::Stick => binding.insert((self, DeltaScale::default(), Scale::splat(0.0))),
        };
    }
}

/// [`LookInput`] onto the bindings, and which way is up onto the action, so it is the same for every device.
pub(crate) fn apply_look_input(
    input: Res<LookInput>,
    mut bindings: Query<(&LookDevice, &mut Scale)>,
    mut looks: Query<&mut Negate, With<Action<CameraLook>>>,
) {
    for (device, mut scale) in &mut bindings {
        let speed = match device {
            LookDevice::Mouse => input.0.mouse,
            LookDevice::Stick => input.0.stick,
        };
        if scale.factor.x.to_bits() != speed.to_bits() {
            *scale = Scale::splat(speed);
        }
    }
    for mut negate in &mut looks {
        if negate.y != input.0.invert_y {
            negate.y = input.0.invert_y;
        }
    }
}

/// Zoom steps this frame, positive in (a wheel notch is 1).
#[derive(InputAction)]
#[action_output(f32)]
pub struct CameraZoom;

/// The zoom button of a pad: a tap switches first and third person when it is let go, held longer the
/// [`CameraZoomStick`] zooms and the look holds still ([`crate::ZoomParams`]).
#[derive(InputAction)]
#[action_output(bool)]
pub struct CameraZoomHold;

/// What zooms while [`CameraZoomHold`] is held, -1 (out) to 1 (in): the look stick's vertical axis. It never takes the
/// stick from the look.
#[derive(InputAction)]
#[action_output(f32)]
pub struct CameraZoomStick;

/// First/third-person switch (on press).
#[derive(InputAction)]
#[action_output(bool)]
pub struct CameraToggleView;

/// Shoulder side swap (on press).
#[derive(InputAction)]
#[action_output(bool)]
pub struct CameraSwapShoulder;

/// Tags each spawned camera action entity with what it feeds, so one query reads them all.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraAction {
    Look,
    Zoom,
    ZoomHold,
    ZoomStick,
    ToggleView,
    SwapShoulder,
}

impl CameraAction {
    /// In the order they are read: [`Self::ZoomStick`] before [`Self::Look`], which takes the stick for itself.
    pub const ALL: [Self; 6] = [Self::ZoomStick, Self::Look, Self::Zoom, Self::ZoomHold, Self::ToggleView, Self::SwapShoulder];
}

/// Spawns the camera's action entities on `context` (the player's entity with
/// [`PlayerControls`]), unbound. Returns them with their tags so the host can attach bindings.
pub fn spawn_camera_actions(commands: &mut Commands, context: Entity) -> Vec<(CameraAction, Entity)> {
    CameraAction::ALL
        .into_iter()
        .map(|tag| {
            let mut e = commands.spawn((ActionOf::<PlayerControls>::new(context), tag));
            match tag {
                CameraAction::Look => e.insert((Action::<CameraLook>::new(), Negate::none())),
                CameraAction::Zoom => e.insert(Action::<CameraZoom>::new()),
                CameraAction::ZoomHold => e.insert(Action::<CameraZoomHold>::new()),
                CameraAction::ZoomStick => {
                    e.insert((Action::<CameraZoomStick>::new(), ActionSettings { consume_input: false, ..Default::default() }))
                }
                CameraAction::ToggleView => e.insert(Action::<CameraToggleView>::new()),
                CameraAction::SwapShoulder => e.insert(Action::<CameraSwapShoulder>::new()),
            };
            (tag, e.id())
        })
        .collect()
}

/// One frame of camera input, gathered from a context's action entities.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct CameraInput {
    pub look: Vec2,
    pub zoom: f32,
    pub zoom_hold: bool,
    pub zoom_stick: f32,
    pub toggle_view: bool,
    pub swap_shoulder: bool,
}

impl CameraInput {
    pub(crate) fn read(&mut self, tag: CameraAction, value: ActionValue, events: ActionEvents) {
        match tag {
            CameraAction::Look => self.look += value.as_axis2d(),
            CameraAction::Zoom => self.zoom += value.as_axis1d(),
            CameraAction::ZoomHold => self.zoom_hold |= value.as_bool(),
            CameraAction::ZoomStick => self.zoom_stick += value.as_axis1d(),
            CameraAction::ToggleView => self.toggle_view |= events.contains(ActionEvents::START),
            CameraAction::SwapShoulder => self.swap_shoulder |= events.contains(ActionEvents::START),
        }
    }
}
