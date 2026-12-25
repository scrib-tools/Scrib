//! Bevy-free core of the game UI (ui.md).
//!
//! Everything here is plain data and logic, testable without an engine:
//!
//! - [`records`]: the UI record kinds mods define through `sf_records`
//!   (`ui.screen`, `ui.slot`, `ui.column`, `ui.theme`, `ui.preset`, `ui.setting`, `ui.setting_preset`).
//! - [`UiRegistry`]: those records resolved once per mod set, with owners,
//!   ordered slot contributions and columns, and a [`UiConflict`] report.
//! - [`ScreenStack`]: the Unreal Common UI layer model (screens stacked per [`Layer`]);
//!   it answers which screen receives input and whether the game pauses.
//!   `sf_ui_bevy` wraps it in a resource and feeds the input crate's contexts.
//! - [`ViewModel`] and [`ListModel`]: MVVM data that game systems write and
//!   screens read; list rows have stable keys, so sorting and filtering
//!   never rebuild rows; sorts chain keys (weight, then name) and filters combine
//!   word search, exact matches and value sets (tabs).
//! - [`VirtualList`]: scroll, keyed focus and a recycled row pool over a
//!   `ListModel`, so thousands of rows cost a few dozen widgets.
//! - [`SettingsStore`]: typed setting values over the registry's
//!   `ui.setting` records and the framework's built-ins (the audio page's
//!   volumes and mutes), read from and written to profile tables.
//! - [`Localizer`]: Fluent strings from every mod in load order, with a
//!   locale fallback chain, built from each mod's `l10n/<locale>/<mod id>.ftl`
//!   ([`l10n_sources`]); settings load from and save to the `sf_mods` profile.
//! - [`RichDoc`] and [`Pagination`]: books, scrolls and notes (ui-text.md): a
//!   rich-text document model that content packs' markup parsers build, cut
//!   into pages (a two-page spread, or one long scroll page) over a
//!   [`TextMeasure`] that the text engine implements.
//! - [`MessageBoxQueue`] and [`ToastQueue`]: notifications (ui-text.md):
//!   modal message boxes answered by button index, and timed toasts with
//!   reading-time durations, fades, a visible cap and repeat merging.
//! - [`Keymap`] and [`Rebinder`]: the keybinds screen (U6). Rebindable actions
//!   with per-device slots, conflicts per scope, swap/unbind resolution,
//!   resets, the profile's `[bindings.<context>]` tables; [`glyph`] labels
//!   input names per device and pad family.
//! - [`pick_backdrop`], [`cover_size`] and [`contain_size`]: the menu backdrop's candidate pick and its
//!   `cover` fit, and the intro videos' `contain` fit (menus.md "Backdrop and title").
//! - [`apply_level`], [`derived_level`] and [`sync_driver`]: `ui.setting_preset`
//!   levels behind a Choice driver that reads "custom" when no level matches
//!   (menus.md "Settings v2").
//! - [`hud_edit`]: the player's changes to the HUD's layout before they are kept, and their undo;
//! - [`hud_layout`]: the HUD's parts and arrangements as records, and where a part stands (ui.md "HUD layout");
//!   [`hud_file`]: the player's own on disk.
//! - [`setup`]: the steps of the first start as records, and the run through them; [`progress`]: how far long work is, and
//!   the time left.
//! - [`page`]: the tunables of a page lying in the world (`sf_ui_bevy::page`).
//! - [`display`]: the Display page's records and rules, and the plan from the player's choice to window changes (menus.md §6).

pub mod backdrop;
mod conditions;
pub mod display;
pub mod hud_file;
pub mod hud_edit;
pub mod hud_layout;
mod ids;
mod input;
mod keymap;
mod l10n;
mod list;
mod main_menu;
mod mods;
pub mod motion;
mod notify;
mod own_file;
pub mod page;
mod paginate;
mod presets;
pub mod progress;
mod rebind;
pub mod records;
mod registry;
mod rich_text;
pub mod legend;
pub mod scroll;
pub mod turn;
pub mod typing;
mod settings;
pub mod setup;
pub mod setup_folders;
pub mod setup_parts;
mod sizes;
mod stack;
pub mod talk_layout;
mod theme;
mod view_model;
mod virtual_list;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_backdrop;
#[cfg(test)]
mod tests_hud_edit;
#[cfg(test)]
mod tests_hud_layout;
#[cfg(test)]
mod tests_list;
#[cfg(test)]
mod tests_keymap;
#[cfg(test)]
mod tests_display;
#[cfg(test)]
mod tests_menu_entries;
#[cfg(test)]
mod tests_mods;
#[cfg(test)]
mod tests_notify;
#[cfg(test)]
mod tests_progress;
#[cfg(test)]
mod tests_setup;
#[cfg(test)]
mod tests_setup_parts;
#[cfg(test)]
mod tests_text;
#[cfg(test)]
mod tests_theme;
#[cfg(test)]
mod tests_settings_v2;
#[cfg(test)]
mod tests_presets;
#[cfg(test)]
mod tests_settings_store;
#[cfg(test)]
mod tests_settings_trial;

pub use conditions::{Condition, PHASE_FRONTEND, PHASE_IN_GAME, SettingValueMatch, evaluate};
pub use main_menu::{MAIN_MENU_LOOK, MAIN_MENU_TUNABLES, MAIN_MENU_WAIT_S, MainMenuLook};
pub use hud_edit::HudEdit;
pub use hud_file::{HudFileError, hud_layout_path, read_hud_layout, write_hud_layout};
pub use hud_layout::{HUD_LAYOUT_ACTIVE, HUD_LAYOUTS, HUD_TUNABLES, HudLayoutDef, HudPartDef, HudPlace, HudShown, HudShows, register_hud_kinds};
pub use backdrop::{
    BACKDROP_TUNABLES, BackdropDef, BackdropFile, BackdropKind, BackdropMode, backdrops, contain_size,
    cover_size, fit_backdrop, pick_backdrop, picture_size, shown_aspect,
};
pub use ids::{
    ColumnId, InputContextId, ListId, ModId, PresetId, ScreenId, SettingKey, SlotId, TemplateId,
    ThemeId,
};
pub use input::{Device, Glyph, Input, InputKind, KeyNames, Mods, Overlap, PadFamily, glyph, glyph_named, overlap};
pub use keymap::{
    ActionDef, ActionRef, ActionShape, Conflict, InputValidator, KeybindRow, Keymap, KeymapError,
    KeymapIssue, PressMode, Proposal, Resolution, SlotRef,
};
pub use l10n::{
    FluentArgs, FluentValue, L10nIssue, L10nSource, LanguageIdentifier, Localizer, negotiate,
};
pub use list::{ListFilter, ListModel, SortSpec};
pub use mods::{L10N_DIR, UiRecordKinds, available_locales, l10n_sources};
pub use notify::{
    MessageBox, MessageBoxChoice, MessageBoxId, MessageBoxQueue, Toast, ToastConfig, ToastId, ToastPhase,
    ToastQueue,
};
pub use paginate::{
    DocPos, Fragment, LineMetrics, Page, PageFormat, PageView, Pagination, Placed, Size,
    TextMeasure,
};
pub use presets::{CUSTOM_LEVEL, PresetError, apply_level, derived_level, sync_driver};
pub use rebind::{CAPTURE_TIMEOUT, CaptureFrame, RebindEvent, Rebinder};
pub use records::{Covers, Layer, register_kinds, register_look_kinds, register_screen_kind};
pub use registry::{Def, Severity, UiConflict, UiRegistry};
pub use rich_text::{
    Align, Block, ImageRef, Inline, OBJECT_REPLACEMENT, Paragraph, Rgba8, RichDoc, RunStyle,
};
pub use settings::{
    AUDIO_BUSES, AUDIO_VOLUME_STEP, MachineFileError, SettingChange, SettingError, SettingOption,
    SettingValue, INTRO_VIDEOS_KEY, IntroVideos, KEYBINDS_KEY, SettingsStore, audio_muted_key,
    audio_volume_key,
};
pub use stack::{OpenScreen, ScreenStack, StackError};
pub use sizes::{INTERFACE_MIN_HEIGHT, INTERFACE_MIN_WIDTH, INTERFACE_SIZE, SIZE_TUNABLES, TEXT_SIZE, interface_scale, window_growth};
pub use theme::{FRAME_SETS, FRAMES_ACTIVE, THEME_ACTIVE, THEME_TUNABLES, THEMES};
pub use view_model::{UiValue, ViewModel};
pub use virtual_list::{ListFrame, RowBinding, VirtualList};
