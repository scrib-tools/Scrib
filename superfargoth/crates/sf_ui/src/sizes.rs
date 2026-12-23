//! How big the interface is drawn, plain data: the player's text size.

use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

/// `ui.size.text`: every text is drawn this many times its own size, and the boxes made for text grow with it.
pub const TEXT_SIZE: Def<f32> = def!(float "ui.size.text" = 1.0)
    .range(0.5, 2.0)
    .unit(Unit::Ratio)
    .help("How big every text of the menus and the HUD is drawn; 1 is the size the theme gives it")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Every tunable of the sizes.
pub const SIZE_TUNABLES: &[&dyn sf_tunables::AnyDef] = &[&TEXT_SIZE];
