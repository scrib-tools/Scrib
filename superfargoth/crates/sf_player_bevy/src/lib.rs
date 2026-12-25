//! The player's host: what ties a playable character to its player. First its controls: the keymap's actions
//! ([`sf_ui::Keymap`], what the player can rebind) onto the actions the engine reads ([`PlayerAction`], [`CameraAction`]).
//!
//! The game says which keymap action feeds which of them, under names of its own; one it names nothing for stays
//! unbound. It writes one function that spawns a body's controls, [`spawn_player_controls`] and [`spawn_camera_controls`]
//! and whatever it adds between or after them ([`sf_ui_bevy::bind_action`]), calls it for a new body and hands it to
//! [`Rebind`], so a key bound anew works at once, the additions included.
//!
//! Its body and the view of it: [`PlayerSpawn`], [`view_of`]; on a floating origin, [`regrid`].
//!
//! The keys that use things, with the list of verbs: [`add_interact_controls`], [`InteractLatch`].
//!
//! Where it puts things down, out of its bag: [`drop`].
//!
//! And what a screen does to the game under it: [`Standstill`], [`Hearing`], [`CursorHold`], [`MenuCursor`].

use bevy_ecs::prelude::*;
use bevy_ecs::system::{EntityCommands, SystemParam};
use bevy_enhanced_input::prelude::*;
use sf_action_bevy::{PlayerAction, PlayerControls, spawn_player_actions};
use sf_camera_bevy::{CameraAction, LookDevice, spawn_camera_actions};
use sf_ui::{ActionRef, Keymap};
use sf_ui_bevy::{UiKeymap, bind_action, is_vertical_axis};

mod body;
pub mod drop;
mod interact;
mod pause;
mod stand;
#[cfg(test)]
mod tests;

pub use body::{PlayerSpawn, regrid, view_of};
pub use drop::{DropSettings, DropSpots, add_drop_places, drop_place, drop_place_beside, put_down};
pub use interact::{
    ButtonEdges, InteractButtons, InteractKeys, InteractLatch, InteractListControls, InteractListOpen, LIST_CONTEXT, ListControl, RebindInteract, UseAction, UseControls, UseSecondaryAction,
    add_interact_controls, spawn_interact_controls,
};
pub use stand::{StandRoom, stand_place};
pub use pause::{CursorHold, GAMEPLAY_GRAB, Hearing, MenuCursor, Standstill};

/// The keymap actions that feed [`PlayerAction::Stick`]: four keys and a stick. One the keymap doesn't have binds nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveInputs {
    pub right: ActionRef,
    pub left: ActionRef,
    pub forward: ActionRef,
    pub back: ActionRef,
    pub stick: ActionRef,
}

/// A stick axis binding: a dead zone, and the vertical axis feeds Y.
fn stick_axis(binding: &Binding, entity: &mut EntityCommands<'_>) {
    entity.insert(DeadZone::default());
    if is_vertical_axis(binding) {
        entity.insert(SwizzleAxis::YXZ);
    }
}

/// Spawns the player's actions on `body` (its [`PlayerControls`] context), bound from `keymap`: the stick from `moves`, every
/// other one from the keymap action that `input` names for it (`None`: unbound; it isn't asked for the stick).
pub fn spawn_player_controls(
    commands: &mut Commands,
    keymap: &Keymap,
    body: Entity,
    moves: &MoveInputs,
    input: impl Fn(PlayerAction) -> Option<ActionRef>,
) {
    for (tag, action) in spawn_player_actions(commands, body) {
        if tag == PlayerAction::Stick {
            // `Cardinal` keys: x right, y forward; the pad stick with a dead zone.
            bind_action(commands, keymap, &moves.right, action, |_, _| {});
            bind_action(commands, keymap, &moves.left, action, |_, e| {
                e.insert(Negate::all());
            });
            bind_action(commands, keymap, &moves.forward, action, |_, e| {
                e.insert(SwizzleAxis::YXZ);
            });
            bind_action(commands, keymap, &moves.back, action, |_, e| {
                e.insert((Negate::all(), SwizzleAxis::YXZ));
            });
            bind_action(commands, keymap, &moves.stick, action, stick_axis);
        } else if let Some(id) = input(tag) {
            bind_action(commands, keymap, &id, action, |_, _| {});
        }
    }
}

/// Spawns the camera's actions on `body` (its [`PlayerControls`] context), bound from `keymap` by the keymap action that
/// `input` names for each (`None`: unbound). The look follows [`sf_camera_bevy::LookInput`].
pub fn spawn_camera_controls(
    commands: &mut Commands,
    keymap: &Keymap,
    body: Entity,
    input: impl Fn(CameraAction) -> Option<ActionRef>,
) {
    for (tag, action) in spawn_camera_actions(commands, body) {
        let Some(id) = input(tag) else { continue };
        bind_action(commands, keymap, &id, action, |b, e| match tag {
            // Mouse counts are a per-frame delta already; a stick is a rate (times delta time).
            CameraAction::Look if matches!(b, Binding::MouseMotion { .. }) => LookDevice::Mouse.insert_on(e),
            CameraAction::Look => {
                stick_axis(b, e);
                LookDevice::Stick.insert_on(e);
            }
            CameraAction::Zoom => {
                e.insert(SwizzleAxis::YXZ);
            }
            // The look stick's vertical axis; the sideways one goes to Y, which a single number drops.
            CameraAction::ZoomStick => {
                e.insert(DeadZone::default());
                if matches!(b, Binding::MouseMotion { .. }) {
                    e.insert(Scale::splat(0.0));
                } else if !is_vertical_axis(b) {
                    e.insert(SwizzleAxis::YXZ);
                }
            }
            CameraAction::ZoomHold | CameraAction::ToggleView | CameraAction::SwapShoulder => {}
        });
    }
}

/// Respawns a body's actions when the keymap changed (a rebind, hold / toggle): for a system of the host, which knows its
/// player's body and how it spawns the controls.
#[derive(SystemParam)]
pub struct Rebind<'w, 's> {
    commands: Commands<'w, 's>,
    keymap: Res<'w, UiKeymap>,
    seen: Local<'s, Option<u64>>,
    actions: Query<'w, 's, &'static Actions<PlayerControls>>,
}

impl Rebind<'_, '_> {
    /// Call it every frame. On a keymap that changed since the last call, every action of `body` goes and `spawn` brings
    /// them back: the function a new body gets its controls from.
    pub fn on_change(&mut self, body: Option<Entity>, spawn: impl FnOnce(&mut Commands, &Keymap, Entity)) {
        let version = self.keymap.0.version();
        if self.seen.replace(version).is_none_or(|v| v == version) {
            return;
        }
        let Some(body) = body else { return };
        let Ok(existing) = self.actions.get(body) else { return };
        for action in existing {
            self.commands.entity(action).despawn();
        }
        spawn(&mut self.commands, &self.keymap.0, body);
    }
}
