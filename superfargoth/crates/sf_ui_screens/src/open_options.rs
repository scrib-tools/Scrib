//! Opening the options and the keys over whatever menu asks: `commands.run_system_cached_with(open_options, PHASE_IN_GAME)`,
//! from a pause menu, a main menu or a key. Their Back leads to what was below. What a change does stays the game's
//! ([`crate::OptionsEvent`]); [`crate::OptionsChange::OpenKeybinds`] is answered with [`open_keybinds`].

use bevy_ecs::prelude::*;
use bevy_log::error;
use sf_ui_bevy::{UiCommands, UiLocalizer, UiRegistryRes, UiScreenRoot, UiSettingsStore};

use crate::{KeybindsScreen, OptionsModel, OptionsScreen};

/// The options' screen record.
pub const OPTIONS_SCREEN: &str = "options";
/// The keys' screen record.
pub const KEYBINDS_SCREEN: &str = "keybinds";

/// Opens the options, unless they are open, with the rows of the registry at the store's values. `phase` is for the rows'
/// conditions: [`sf_ui::PHASE_FRONTEND`] or [`sf_ui::PHASE_IN_GAME`].
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn open_options(
    In(phase): In<&'static str>,
    commands: Commands,
    screens: UiCommands,
    registry: Res<UiRegistryRes>,
    store: Option<Res<UiSettingsStore>>,
    strings: Option<Res<UiLocalizer>>,
) {
    open(OPTIONS_SCREEN, commands, screens, || {
        let mut model = OptionsModel::from_settings(&registry.0, store.as_deref().map(|s| &s.0), strings.as_deref().map(|s| &s.0));
        model.set_condition_context(Some(phase), None);
        OptionsScreen::new(model)
    });
}

/// Opens the keys, unless they are open: those of the keymap context `context`, `None` all of them.
pub fn open_keybinds(In(context): In<Option<&'static str>>, commands: Commands, screens: UiCommands) {
    open(KEYBINDS_SCREEN, commands, screens, || KeybindsScreen::new(context));
}

/// A bare root: the screen sizes and places its own window.
fn open<S: Component>(id: &str, mut commands: Commands, mut screens: UiCommands, screen: impl FnOnce() -> S) {
    if screens.stack().is_open(id) {
        return;
    }
    match screens.push(id) {
        Ok(_) => _ = commands.spawn((UiScreenRoot(id.into()), screen())),
        Err(e) => error!("{id} cannot open: {e}"),
    }
}
