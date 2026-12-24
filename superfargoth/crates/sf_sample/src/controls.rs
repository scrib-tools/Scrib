//! `controls.toml` onto the engine's player and camera actions.

use std::collections::BTreeMap;

use bevy::prelude::*;
use bevy_enhanced_input::prelude::*;
use sf_action::ActionClass;
use sf_action_bevy::{PlayerAction, spawn_player_actions};
use sf_camera_bevy::{CameraAction, spawn_camera_actions};
use sf_ui::{ActionDef, ActionRef};
use sf_ui_bevy::{UiKeymap, is_vertical_axis, keymap_bindings};

use crate::Feel;

const CONTEXT: &str = "gameplay";
/// What a key can be bound to (the verbs); which key is `controls.toml`'s.
const BUTTONS: [&str; 14] = ["move_forward", "move_back", "move_left", "move_right", "zoom", "jump", "dive", "sprint", "walk", USE, ITEMS, ATTACK, QUICKSAVE, QUICKLOAD];
const STICKS: [&str; 2] = ["move", "look"];

/// The action that uses the focused object.
const USE: &str = "use";
/// The action that swings.
const ATTACK: &str = "attack";
/// The action that opens and closes the list of what one has.
pub(crate) const ITEMS: &str = "items";
pub(crate) const QUICKSAVE: &str = "quicksave";
pub(crate) const QUICKLOAD: &str = "quickload";

pub(crate) fn use_action() -> ActionRef {
    ActionRef::new(CONTEXT, USE)
}

/// The engine's keymap with the sample's actions as `tables` bind them.
///
/// # Errors
/// An action the sample doesn't know, or an input name that isn't one.
pub(crate) fn keymap(tables: &BTreeMap<String, toml::Table>) -> Result<UiKeymap, String> {
    let UiKeymap(mut keymap) = UiKeymap::default();
    let defs = BUTTONS.map(|n| ActionDef::button(CONTEXT, n, [])).into_iter().chain(STICKS.map(|n| ActionDef::stick(CONTEXT, n, []).slots(1, 1)));
    for def in defs {
        keymap.register(def).map_err(|e| e.to_string())?;
    }
    for (context, table) in tables {
        if let Some(name) = table.keys().find(|n| keymap.def(&ActionRef::new(context.as_str(), n.as_str())).is_none()) {
            return Err(format!("controls.toml: no action `{context}.{name}`"));
        }
    }
    let issues = keymap.load_tables(tables);
    if issues.is_empty() { Ok(UiKeymap(keymap)) } else { Err(format!("controls.toml: {issues:?}")) }
}

pub(crate) fn inputs(controls: &UiKeymap, name: &str) -> Vec<Binding> {
    keymap_bindings(&controls.0, &ActionRef::new(CONTEXT, name))
}

/// Spawns `body`'s actions with their bindings.
pub(crate) fn bind(commands: &mut Commands, controls: &UiKeymap, feel: &Feel, body: Entity) {
    let inputs = |name: &str| inputs(controls, name);
    for (tag, action) in spawn_player_actions(commands, body) {
        let name = match tag {
            PlayerAction::Stick => {
                for (name, turn, back) in [("move_forward", true, false), ("move_back", true, true), ("move_left", false, true), ("move_right", false, false)] {
                    for binding in inputs(name) {
                        let mut e = commands.spawn((BindingOf(action), binding));
                        // A key is +x: the vertical ones move to y, back and left turn round.
                        match (turn, back) {
                            (true, true) => e.insert((Negate::all(), SwizzleAxis::YXZ)),
                            (true, false) => e.insert(SwizzleAxis::YXZ),
                            (false, true) => e.insert(Negate::all()),
                            (false, false) => &mut e,
                        };
                    }
                }
                for binding in inputs("move") {
                    let mut e = commands.spawn((BindingOf(action), binding));
                    stick_axis(&binding, &mut e);
                }
                continue;
            }
            PlayerAction::Button(ActionClass::Jump) => "jump",
            // In water down; on land it sneaks.
            PlayerAction::Button(ActionClass::Sneak) => "dive",
            PlayerAction::Button(ActionClass::Sprint) => "sprint",
            PlayerAction::Button(ActionClass::Interact) => USE,
            PlayerAction::Button(ActionClass::Light) => ATTACK,
            PlayerAction::Walk => "walk",
            PlayerAction::Button(_) | PlayerAction::DodgeSprint => continue,
        };
        for binding in inputs(name) {
            commands.spawn((BindingOf(action), binding));
        }
    }
    for (tag, action) in spawn_camera_actions(commands, body) {
        let name = match tag {
            CameraAction::Look => "look",
            CameraAction::Zoom => "zoom",
            CameraAction::ZoomHold | CameraAction::ZoomStick | CameraAction::ToggleView | CameraAction::SwapShoulder => continue,
        };
        for binding in inputs(name) {
            let mut e = commands.spawn((BindingOf(action), binding));
            match (tag, binding) {
                (CameraAction::Zoom, _) => {
                    e.insert(SwizzleAxis::YXZ);
                }
                // Mouse counts are a step already; a stick is a rate.
                (_, Binding::MouseMotion { .. }) => {
                    e.insert((LookScale::Mouse, Scale::splat(feel.mouse), Negate::y()));
                }
                _ => {
                    stick_axis(&binding, &mut e);
                    e.insert((LookScale::Stick, DeltaScale::default(), Scale::splat(feel.stick)));
                }
            }
        }
    }
}

fn stick_axis(binding: &Binding, e: &mut EntityCommands<'_>) {
    if is_vertical_axis(binding) {
        e.insert(SwizzleAxis::YXZ);
    }
}

/// Which look speed a binding follows.
#[derive(Component, Clone, Copy)]
pub(crate) enum LookScale {
    Mouse,
    Stick,
}

pub(crate) fn look_speed(feel: Res<Feel>, mut bindings: Query<(&LookScale, &mut Scale)>) {
    for (kind, mut scale) in &mut bindings {
        *scale = Scale::splat(match kind {
            LookScale::Mouse => feel.mouse,
            LookScale::Stick => feel.stick,
        });
    }
}
