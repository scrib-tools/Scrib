//! How the menus scroll by stick (ui.md "Input").

use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

/// `ui.scroll.stick_speed`: a list, a text or the map moves this many times its own height a second at full tilt.
pub const STICK_SPEED: Def<f32> = def!(float "ui.scroll.stick_speed" = 1.5)
    .range(0.2, 6.0)
    .unit(Unit::Ratio)
    .help("How fast a stick scrolls a menu's list, text or map: times its own height per second at full tilt")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Every tunable of menu scrolling.
pub const SCROLL_TUNABLES: &[&dyn sf_tunables::AnyDef] = &[&STICK_SPEED];
