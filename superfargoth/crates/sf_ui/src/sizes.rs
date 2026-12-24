//! How big the interface is drawn, plain data: the player's text size and interface size, and how far a small window lets the second go.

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

/// `ui.size.interface`: everything of the menus and the HUD is drawn this many times its own size, text included; [`interface_scale`] keeps it
/// on a small window.
pub const INTERFACE_SIZE: Def<f32> = def!(float "ui.size.interface" = 1.0)
    .range(0.5, 2.0)
    .unit(Unit::Ratio)
    .help("How big the menus and the HUD are drawn, text included; 1 is the size the theme gives them. A small window limits it")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ui.size.min_height_px`: a larger interface leaves the window at least this high, in the interface's own pixels.
pub const INTERFACE_MIN_HEIGHT: Def<f32> = def!(float "ui.size.min_height_px" = 640.0)
    .range(240.0, 2160.0)
    .unit(Unit::Pixels)
    .help("A larger interface size grows only until the window is this many of its pixels high")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ui.size.min_width_px`: as [`INTERFACE_MIN_HEIGHT`], across.
pub const INTERFACE_MIN_WIDTH: Def<f32> = def!(float "ui.size.min_width_px" = 1200.0)
    .range(320.0, 3840.0)
    .unit(Unit::Pixels)
    .help("A larger interface size grows only until the window is this many of its pixels wide")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Every tunable of the sizes.
pub const SIZE_TUNABLES: &[&dyn sf_tunables::AnyDef] = &[&TEXT_SIZE, &INTERFACE_SIZE, &INTERFACE_MIN_HEIGHT, &INTERFACE_MIN_WIDTH];

/// The window every size of a theme is meant for, logical pixels.
const DESIGN_WINDOW: (f32, f32) = (1920.0, 1080.0); // tunables: const (the unit the sheets are written in)

/// How many times its own size the interface is drawn because the window is larger than the one the sheets are written for, so that a menu
/// takes the same share of it. A smaller window does not shrink it: the words would be too small to read.
#[must_use]
pub fn window_growth(window: (f32, f32)) -> f32 {
    (window.0 / DESIGN_WINDOW.0).min(window.1 / DESIGN_WINDOW.1).max(1.0)
}

/// The interface size drawn for the player's `choice` on a window of `window` logical pixels: the choice times [`window_growth`]. It stops where
/// fewer than `least` of the interface's pixels would be left, but the window never makes it smaller than 1, nor than a smaller choice.
#[must_use]
pub fn interface_scale(choice: f32, window: (f32, f32), least: (f32, f32)) -> f32 {
    (choice * window_growth(window)).min(window.0 / least.0).min(window.1 / least.1).max(choice.min(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_window_limits_a_larger_interface_and_a_large_one_draws_it_larger() {
        let least = (INTERFACE_MIN_WIDTH.default_value(), INTERFACE_MIN_HEIGHT.default_value());
        let cases = [
            (1.5, (1920.0, 1080.0), 1.5),
            (1.5, (1280.0, 720.0), 1280.0 / 1200.0),
            (1.5, (3440.0, 720.0), 720.0 / 640.0),
            (1.0, (1280.0, 720.0), 1.0),
            (1.0, (1920.0, 1080.0), 1.0),
            (1.0, (2560.0, 1440.0), 4.0 / 3.0),
            (0.75, (2560.0, 1440.0), 1.0),
            (1.5, (2560.0, 1440.0), 2.0),
            (1.0, (3440.0, 1440.0), 4.0 / 3.0),
            (1.0, (1920.0, 1440.0), 1.0),
            (2.0, (3840.0, 2160.0), 3.2),
            (1.5, (800.0, 600.0), 1.0),
            (1.0, (800.0, 600.0), 1.0),
            (0.75, (1920.0, 1080.0), 0.75),
            (0.75, (800.0, 600.0), 0.75),
        ];
        for (choice, window, want) in cases {
            let is = interface_scale(choice, window, least);
            assert!((is - want).abs() < 1e-6, "{choice} on {window:?}: {is}, not {want}");
        }
    }
}
