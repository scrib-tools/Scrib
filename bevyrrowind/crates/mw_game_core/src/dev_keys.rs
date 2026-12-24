//! The developer's keys that are plain letters and brackets (weather, clock, test ball, gizmos). A player's hand lands on
//! them, so they rest in the game: they work in a test scene, or with `mw.dev.letter_keys` on (BG-394).

use bevy_ecs::prelude::{Res, Resource, SystemSet};

/// Systems that read a developer's letter key and nothing else.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DevLetterKeys;

/// `mw.dev.letter_keys`, as it is now.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DevKeys {
    pub on: bool,
}

/// Run condition: this run is a test scene, or the switch is on.
#[must_use]
pub fn dev_keys_on(keys: Option<Res<DevKeys>>) -> bool {
    crate::scenes::active().is_some() || keys.is_some_and(|k| k.on)
}
