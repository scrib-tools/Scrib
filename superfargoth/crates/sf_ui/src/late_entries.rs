//! How long a menu keeps its entries back while it does not know them all yet (a front end still reading the saves):
//! shown at once in the right order and with the right focus, instead of moving when the answer comes.

use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

/// `ui.main_menu.wait_s`: past it the entries that are known show, and the late ones join them.
pub const MAIN_MENU_WAIT_S: Def<f32> = def!(float "ui.main_menu.wait_s" = 0.5)
    .range(0.0, 10.0)
    .unit(Unit::Seconds)
    .help("How long the main menu waits for the saves to be read before it shows its other entries; Continue then comes later")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Every tunable of the main menu's entries.
pub const MAIN_MENU_TUNABLES: &[&dyn sf_tunables::AnyDef] = &[&MAIN_MENU_WAIT_S];
