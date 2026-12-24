//! How a page lying in the world is drawn and pointed at (`sf_ui_bevy::page`).

use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

/// `ui.page.stick_speed`: a stick moves the pointer over a page this many page heights a second at full tilt.
pub const STICK_SPEED: Def<f32> = def!(float "ui.page.stick_speed" = 0.8)
    .range(0.1, 4.0)
    .unit(Unit::Ratio)
    .help("How fast a stick moves the pointer over a page held in the world: page heights per second at full tilt")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ui.page.settle_s`: how long a page that has just opened is drawn every frame.
pub const SETTLE_S: Def<f32> = def!(float "ui.page.settle_s" = 1.0)
    .range(0.0, 10.0)
    .unit(Unit::Seconds)
    .help("How long a page that has just opened is drawn every frame, for shaders, fonts and pictures that arrive late")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ui.page.redraw_frames`: how many frames a page is drawn after something on it changed.
pub const REDRAW_FRAMES: Def<u32> = def!(count "ui.page.redraw_frames" = 3)
    .range(1, 60)
    .unit(Unit::Count)
    .help("How many frames a page is drawn after something on it changed: a new picture reaches the GPU a frame later")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Every tunable of pages in the world.
pub const PAGE_TUNABLES: &[&dyn sf_tunables::AnyDef] = &[&STICK_SPEED, &SETTLE_S, &REDRAW_FRAMES];
