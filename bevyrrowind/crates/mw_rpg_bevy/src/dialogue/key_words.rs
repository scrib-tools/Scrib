//! The keys a script's message or a book names (`Press ^ActionJournal to use your journal`): the player's own binding for the device in
//! hand, as the HUD prompt shows it. Morrowind's action words map to our actions here; a word without one (`ReadyMagic`
//! until the magic window) stays as the plain word.

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use mw_controls_bevy::{CONTEXT, Control};
use sf_ui::ActionRef;
use sf_ui_bevy::{GamepadFamily, InputMode, UiKeymap};

/// What an action word of the original stands for.
enum Bound {
    Action(Control),
    /// A key the keymap does not hold yet (`dialogue.rs` `JOURNAL_KEY`).
    Input(&'static str),
}

/// The original's action words (`OpenMW` `5ce1fd46` `components/interpreter/defines.cpp` `sActionBindings`), lower case
/// without `action`. Its `use` is the swing (`sUse`), ours the interaction.
// content: code (the text format's own words)
fn bound(word: &str) -> Option<Bound> {
    Some(match word {
        "activate" => Bound::Action(Control::Use),
        "forward" => Bound::Action(Control::MoveForward),
        "back" => Bound::Action(Control::MoveBack),
        "slideleft" => Bound::Action(Control::MoveLeft),
        "slideright" => Bound::Action(Control::MoveRight),
        "jump" => Bound::Action(Control::Jump),
        "crouch" => Bound::Action(Control::Sneak),
        "run" => Bound::Action(Control::Sprint),
        "use" => Bound::Action(Control::Attack),
        "readyitem" => Bound::Action(Control::ReadyWeapon),
        "readymagic" => Bound::Action(Control::Cast),
        "nextspell" => Bound::Action(Control::NextSpell),
        "menumode" => Bound::Action(Control::Inventory),
        "journal" => Bound::Input("key:KeyJ"),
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
            let glyph = match bound(word)? {
                Bound::Action(c) => keymap.glyph(&ActionRef::new(CONTEXT, c.name()), device, family),
                Bound::Input(name) => keymap.input_glyph(name, family),
            };
            glyph.map(|g| g.label)
        })
    }
}
