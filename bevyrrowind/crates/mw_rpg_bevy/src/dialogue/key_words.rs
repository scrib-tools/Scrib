//! The keys a script's message or a book names (`Press ^ActionJournal to use your journal`): the player's own binding for the device in
//! hand, as the HUD prompt shows it. Morrowind's action words map to our actions here; a word without one, or whose
//! action has no input on that device (the journal on a pad), stays as the plain word.

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use mw_controls_bevy::Control;
use sf_ui_bevy::{GamepadFamily, InputMode, UiKeymap};

/// The original's action words (`OpenMW` `5ce1fd46` `components/interpreter/defines.cpp` `sActionBindings`), lower case
/// without `action`. Its `use` is the swing (`sUse`), ours the interaction.
// content: code (the text format's own words)
fn bound(word: &str) -> Option<Control> {
    Some(match word {
        "activate" => Control::Use,
        "forward" => Control::MoveForward,
        "back" => Control::MoveBack,
        "slideleft" => Control::MoveLeft,
        "slideright" => Control::MoveRight,
        "jump" => Control::Jump,
        "crouch" => Control::Sneak,
        "run" => Control::Sprint,
        "use" => Control::Attack,
        "readyitem" => Control::ReadyWeapon,
        "readymagic" => Control::Cast,
        "nextspell" => Control::NextSpell,
        "menumode" => Control::Inventory,
        "journal" => Control::Journal,
        _ => return None,
    })
}

#[derive(SystemParam)]
pub(crate) struct KeyWords<'w> {
    keymap: Option<Res<'w, UiKeymap>>,
    mode: Option<Res<'w, InputMode>>,
    family: Option<Res<'w, GamepadFamily>>,
}

impl KeyWords<'_> {
    pub fn expand(&self, text: &str) -> String {
        let device = self.mode.as_ref().map(|m| m.0).unwrap_or_default();
        let family = self.family.as_ref().map(|f| f.0).unwrap_or_default();
        mw_ui::message::expand_actions(text, &|word| {
            let keymap = &self.keymap.as_ref()?.0;
            keymap.glyph(&bound(word)?.id(), device, family).map(|g| g.label)
        })
    }
}
