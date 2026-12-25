//! `controls.toml` onto the engine's player and camera actions.

use std::collections::BTreeMap;

use bevy::prelude::*;
use sf_action::ActionClass;
use sf_action_bevy::PlayerAction;
use sf_camera::LookSpeed;
use sf_camera_bevy::{CameraAction, LookInput};
use sf_player_bevy::{InteractKeys, ListControl, MoveInputs, Rebind, RebindInteract, add_interact_controls, spawn_camera_controls, spawn_interact_controls, spawn_player_controls};
use sf_ui::{ActionDef, ActionRef, Keymap};
use sf_ui_bevy::{HUD_SCOPE, UiKeymap};

use crate::{Feel, Player};

pub(crate) const CONTEXT: &str = "gameplay";
/// What a key can be bound to (the verbs); which key is `controls.toml`'s.
const BUTTONS: [&str; 15] = ["move_forward", "move_back", "move_left", "move_right", "zoom", "jump", "dive", "sprint", "walk", USE, SECOND, ITEMS, ATTACK, QUICKSAVE, QUICKLOAD];
const STICKS: [&str; 2] = ["move", "look"];

/// The action that uses the focused object.
const USE: &str = "use";
/// The action that does the second thing the focused object offers.
const SECOND: &str = "use_second";
/// The action that swings.
const ATTACK: &str = "attack";
/// The action that opens and closes the list of what one has.
pub(crate) const ITEMS: &str = "items";
pub(crate) const QUICKSAVE: &str = "quicksave";
pub(crate) const QUICKLOAD: &str = "quickload";

pub(crate) fn action(name: &str) -> ActionRef {
    ActionRef::new(CONTEXT, name)
}

pub(crate) fn use_action() -> ActionRef {
    action(USE)
}

pub(crate) fn second_action() -> ActionRef {
    action(SECOND)
}

fn interact_keys() -> InteractKeys {
    InteractKeys { use_key: use_action(), secondary: second_action() }
}

/// The keys that use things and choose in the list of verbs.
pub(crate) fn add(app: &mut App) {
    add_interact_controls(app, interact_keys());
    app.add_systems(Startup, |mut commands: Commands, keymap: Res<UiKeymap>| spawn_use(&mut commands, &keymap.0))
        .add_systems(Update, |mut controls: RebindInteract| controls.on_change(spawn_use));
}

fn spawn_use(commands: &mut Commands, keymap: &Keymap) {
    spawn_interact_controls(commands, keymap, &interact_keys());
}

/// The engine's keymap with the sample's actions as `tables` bind them, which are the defaults a reset brings back.
///
/// # Errors
/// An action the sample doesn't know, or an input name that isn't one.
pub(crate) fn keymap(tables: &BTreeMap<String, toml::Table>) -> Result<UiKeymap, String> {
    let UiKeymap(mut keymap) = UiKeymap::default();
    let defs = BUTTONS.map(|n| ActionDef::button(CONTEXT, n, [])).into_iter().chain(STICKS.map(|n| ActionDef::stick(CONTEXT, n, []).slots(1, 1))).chain(ListControl::ALL.map(ListControl::def));
    for def in defs {
        keymap.register(def).map_err(|e| e.to_string())?;
    }
    for (context, table) in tables {
        if let Some(name) = table.keys().find(|n| keymap.def(&ActionRef::new(context.as_str(), n.as_str())).is_none()) {
            return Err(format!("controls.toml: no action `{context}.{name}`"));
        }
    }
    let issues = keymap.load_tables(tables);
    if !issues.is_empty() {
        return Err(format!("controls.toml: {issues:?}"));
    }
    // The key that opens the menu is heard in the game too: taking it for something else asks first.
    keymap.link_scopes(CONTEXT, HUD_SCOPE);
    keymap.make_defaults();
    Ok(UiKeymap(keymap))
}

/// Spawns `body`'s actions with their bindings.
pub(crate) fn spawn(commands: &mut Commands, keymap: &Keymap, body: Entity) {
    let moves = MoveInputs { right: action("move_right"), left: action("move_left"), forward: action("move_forward"), back: action("move_back"), stick: action("move") };
    spawn_player_controls(commands, keymap, body, &moves, |tag| {
        let name = match tag {
            PlayerAction::Button(ActionClass::Jump) => "jump",
            // In water down; on land it sneaks.
            PlayerAction::Button(ActionClass::Sneak) => "dive",
            PlayerAction::Button(ActionClass::Sprint) => "sprint",
            PlayerAction::Button(ActionClass::Interact) => USE,
            PlayerAction::Button(ActionClass::Light) => ATTACK,
            PlayerAction::Walk => "walk",
            PlayerAction::Button(_) | PlayerAction::DodgeSprint | PlayerAction::Stick => return None,
        };
        Some(action(name))
    });
    spawn_camera_controls(commands, keymap, body, |tag| match tag {
        CameraAction::Look => Some(action("look")),
        CameraAction::Zoom => Some(action("zoom")),
        CameraAction::ZoomHold | CameraAction::ZoomStick | CameraAction::ToggleView | CameraAction::SwapShoulder => None,
    });
}

/// A key bound anew works at once.
pub(crate) fn rebind(mut controls: Rebind, players: Query<Entity, With<Player>>) {
    controls.on_change(players.single().ok(), spawn);
}

/// The sample's look speeds, for the camera's bindings.
pub(crate) fn look_speed(feel: Res<Feel>, mut look: ResMut<LookInput>) {
    look.set_if_neq(LookInput(LookSpeed { mouse: feel.mouse, stick: feel.stick, invert_y: false }));
}
