//! How a page in the hands is read (`ui.held_page.*`; `docs/specs/map-in-hand.md`).

use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};

/// `ui.held_page.lean_s`: the camera's way onto the page.
pub const LEAN_S: Def<f32> = def!(float "ui.held_page.lean_s" = 0.4)
    .range(0.0, 3.0)
    .unit(Unit::Seconds)
    .help("How long the camera takes to lean in to a page held in the hands")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ui.held_page.lean_back_s`: the camera's way back.
pub const LEAN_BACK_S: Def<f32> = def!(float "ui.held_page.lean_back_s" = 0.35)
    .range(0.0, 3.0)
    .unit(Unit::Seconds)
    .help("How long the camera takes to go back once the page is put away")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ui.held_page.near_m`: from here on the camera is the reader's own eyes.
pub const NEAR_M: Def<f32> = def!(float "ui.held_page.near_m" = 0.5)
    .range(0.0, 3.0)
    .unit(Unit::Meters)
    .help("Closer than this to its place before the page the camera counts as the reader's own eyes: the own head is not drawn")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ui.held_page.image_px_max`: the most rows a page's image has.
pub const IMAGE_PX_MAX: Def<u32> = def!(count "ui.held_page.image_px_max" = 4096)
    .range(256, 8192)
    .unit(Unit::Count)
    .help("The most rows of pixels a page in the hands is drawn with; below it, as many as it covers on the screen")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ui.held_page.min_page_luminance`: the page's own light.
pub const MIN_PAGE_LUMINANCE: Def<f32> = def!(float "ui.held_page.min_page_luminance" = 0.12)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("The light of its own a page in the hands has, so that it can be read in the dark: the share of the screen's white that white paper keeps, whatever the exposure")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ui.held_page.close_on_damage`: a hit puts the page away.
// cost: none (a rule of play, read when a hit lands)
pub const CLOSE_ON_DAMAGE: Def<bool> = def!(bool "ui.held_page.close_on_damage" = true)
    .help("A hit puts the page in the hands away. Falling to the ground does so whatever this says")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ui.held_page.start_wait_s`: how long the hands may take to have the sheet.
pub const START_WAIT_S: Def<f32> = def!(float "ui.held_page.start_wait_s" = 1.0)
    .range(0.1, 10.0)
    .unit(Unit::Seconds)
    .help("A page whose holder has not begun to hold it after this long is put away again")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Every tunable of pages in the hands.
pub const TUNABLES: &[&dyn AnyDef] = &[&LEAN_S, &LEAN_BACK_S, &NEAR_M, &IMAGE_PX_MAX, &MIN_PAGE_LUMINANCE, &CLOSE_ON_DAMAGE, &START_WAIT_S];
