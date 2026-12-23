//! The keys the test player presses, as the devices' own messages: the player's keymap, the contexts and the router above them all
//! have their say.

use bevy_ecs::prelude::*;
use bevy_enhanced_input::prelude::Binding;
use bevy_input::ButtonState;
use bevy_input::keyboard::{Key as Logical, KeyCode, KeyboardInput, NativeKey};
use bevy_input::mouse::{MouseButton, MouseButtonInput};
use log::error;
use sf_playtest::{Key, Way};
use sf_ui::ActionRef;
use sf_ui_bevy::{UiAction, UiKeymap, keymap_bindings};

use crate::Playtest;

/// The keys between two frames.
#[derive(Default)]
pub(crate) struct Keys {
    /// What the ticks since the last frame held; `None`: there was none, and what is down stays down.
    pub asked: Option<Vec<Key>>,
    down: Vec<Device>,
    /// A key was asked for that is not up yet, or that no screen has been read after ([`sf_playtest::Sight::typing`]).
    pub typing: bool,
}

impl Keys {
    /// The screens have been read: whether that was after all keys had come up.
    pub fn screen_read(&mut self) {
        self.typing &= !self.down.is_empty() || self.asked.as_ref().is_some_and(|keys| !keys.is_empty());
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Device {
    Key(KeyCode),
    Mouse(MouseButton),
}

fn action(key: &Key) -> Option<ActionRef> {
    Some(match key {
        Key::Action(name) => name.split_once('.').map(|(context, action)| ActionRef::new(context, action))?,
        Key::Confirm => UiAction::Confirm.id(),
        Key::To(Way::Up) => UiAction::NavUp.id(),
        Key::To(Way::Down) => UiAction::NavDown.id(),
        Key::To(Way::Left) => UiAction::NavLeft.id(),
        Key::To(Way::Right) => UiAction::NavRight.id(),
    })
}

/// The first key or mouse button it is bound to, without another one held.
fn device(keymap: &UiKeymap, key: &Key) -> Option<Device> {
    keymap_bindings(&keymap.0, &action(key)?).into_iter().find_map(|binding| match binding {
        Binding::Keyboard { key, mod_keys } if mod_keys.is_empty() => Some(Device::Key(key)),
        Binding::MouseButton { button, mod_keys } if mod_keys.is_empty() => Some(Device::Mouse(button)),
        _ => None,
    })
}

/// Whether this action of the keymap has a key.
pub(crate) fn known(world: &World, name: &str) -> Result<(), String> {
    let keymap = world.get_resource::<UiKeymap>().ok_or("the game has no keymap")?;
    device(keymap, &Key::Action(name.to_owned())).map(drop).ok_or_else(|| format!("no action `{name}` with a key in the keymap"))
}

/// Before the devices are read: what the hands hold goes down, the rest comes up. A tap within one frame still goes down for one.
pub(crate) fn type_keys(keymap: Option<Res<UiKeymap>>, mut test: ResMut<Playtest>, mut keys: MessageWriter<KeyboardInput>, mut mouse: MessageWriter<MouseButtonInput>) {
    let (Some(keymap), Some(asked)) = (keymap, test.keys.asked.take()) else { return };
    let wanted: Vec<Device> = asked.iter().filter_map(|k| device(&keymap, k).or_else(|| { error!("playtest: no key for {k:?}"); None })).collect();
    let was = std::mem::replace(&mut test.keys.down, wanted.clone());
    let ups = was.iter().filter(|k| !wanted.contains(k)).map(|k| (*k, ButtonState::Released));
    let downs = wanted.iter().filter(|k| !was.contains(k)).map(|k| (*k, ButtonState::Pressed));
    for (device, state) in ups.chain(downs) {
        let window = Entity::PLACEHOLDER;
        match device {
            Device::Key(key_code) => _ = keys.write(KeyboardInput { key_code, logical_key: Logical::Unidentified(NativeKey::Unidentified), state, text: None, repeat: false, window }),
            Device::Mouse(button) => _ = mouse.write(MouseButtonInput { button, state, window }),
        }
    }
}
