//! The main menu's options, plain data: which of its two looks it has ([`MainMenuLook`]), and how long the modern one keeps
//! its entries back while it does not know them all yet (a front end still reading the saves): shown at once in the right
//! order and with the right focus, instead of moving when the answer comes.

use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

/// How the main menu presents its entries; the entries and what they do are the same.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MainMenuLook {
    /// Pictures of buttons where the game has them, each lit by the pointer over it or by a visible focus.
    #[default]
    Classic,
    /// Text with one lit entry whatever the device, a mark, a second line, a picture and a scrim.
    Modern,
}

impl MainMenuLook {
    /// The ids [`MAIN_MENU_LOOK`] takes.
    pub const IDS: &'static [&'static str] = &["classic", "modern"];

    /// The look of an id of [`Self::IDS`]; anything else is [`Self::Classic`].
    #[must_use]
    pub fn from_id(id: &str) -> Self {
        if id == "modern" { Self::Modern } else { Self::Classic }
    }

    /// Its id, also the class it puts on the menu's root.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Modern => "modern",
        }
    }
}

/// `ui.main_menu.look`: one of [`MainMenuLook`]'s ids.
pub const MAIN_MENU_LOOK: Def<&'static str> = def!(choice "ui.main_menu.look" = "classic")
    .choices(MainMenuLook::IDS)
    .help("How the main menu looks: classic (the game's button pictures) or modern (text with one lit entry over its own background)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ui.main_menu.wait_s`: past it the entries that are known show, and the late ones join them.
pub const MAIN_MENU_WAIT_S: Def<f32> = def!(float "ui.main_menu.wait_s" = 0.5)
    .range(0.0, 10.0)
    .unit(Unit::Seconds)
    .help("How long the main menu waits for the saves to be read before it shows its other entries; Continue then comes later")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Every tunable of the main menu.
pub const MAIN_MENU_TUNABLES: &[&dyn sf_tunables::AnyDef] = &[&MAIN_MENU_LOOK, &MAIN_MENU_WAIT_S];
