//! The player's pick of a theme, plain data: which `ui.theme` record is in force, and the list the options screen offers.

use sf_tunables::{Def, Lifetime, Net, Scope, Source, def};

/// `ui.theme.active`: the id of a `ui.theme` record. The default is the framework's own (`UiSettings`); a game's mod names
/// its theme with an `sf.tunable` record, which is also what an id nobody defines falls back to.
pub const THEME_ACTIVE: Def<&'static str> = def!(text "ui.theme.active" = "modern")
    .help("The theme the menus and the HUD are drawn with: the id of a ui.theme record; one nobody defines shows the game's own")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The list of themes a choice names in `options_from` ([`crate::SettingsStore::offer_options`]).
pub const THEMES: &str = "ui.themes";

/// `ui.frames.active`: the id of a `ui.frames` record; the default is no record's id, so the set the records prefer.
pub const FRAMES_ACTIVE: Def<&'static str> = def!(text "ui.frames.active" = "default")
    .help("The pictures around windows, boxes and buttons: the id of a ui.frames record; any other word takes the set the records prefer")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The list of frame sets a choice names in `options_from`.
pub const FRAME_SETS: &str = "ui.frame_sets";

/// Every tunable of the theme.
pub const THEME_TUNABLES: &[&dyn sf_tunables::AnyDef] = &[&THEME_ACTIVE, &FRAMES_ACTIVE];
