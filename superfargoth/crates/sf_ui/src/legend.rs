//! The button legend of the menus (ui.md "Input").

use sf_tunables::{Def, Lifetime, Net, Scope, Source, def};

/// `ui.legend.enabled`: an open menu names its keys, or the pad's buttons, in a line at the bottom.
pub const ENABLED: Def<bool> = def!(bool "ui.legend.enabled" = true)
    .help("An open menu shows a line at the bottom that names its keys or the pad's buttons; a click on one does the same")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Every tunable of the legend.
pub const LEGEND_TUNABLES: &[&dyn sf_tunables::AnyDef] = &[&ENABLED];
