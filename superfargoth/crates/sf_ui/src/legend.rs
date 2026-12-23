//! The button legend of the menus (ui.md "Input").

use sf_tunables::{Def, Lifetime, Net, Scope, Source, def};

/// `ui.legend.enabled`: with a pad in use, an open menu names its buttons in a line at the bottom.
pub const ENABLED: Def<bool> = def!(bool "ui.legend.enabled" = false)
    .help("With a pad in use, an open menu shows a line at the bottom that names its buttons")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Every tunable of the legend.
pub const LEGEND_TUNABLES: &[&dyn sf_tunables::AnyDef] = &[&ENABLED];
