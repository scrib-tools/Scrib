//! A picture that a slider turns (the character in a creation screen): its places and what they mean.
//!
//! Ported from `OpenMW` @ `00c983a732bc910914db6693f82f9d4a0664ba89` (GPL-3.0), `apps/openmw/mwgui/race.cpp`: a thousand places,
//! the angle (`onHeadRotate`), the step of a press and of the wheel (`onPreviewScroll`).

use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

/// The slider's last place; the first is 0.
pub const LAST: f32 = 999.0; // tunables: const (the range of a value)

/// How far the picture is turned at `place` (radians, against the clock seen from above): half a turn back at 0, half a turn on at [`LAST`].
#[must_use]
pub fn angle(place: f32) -> f32 {
    (place / LAST - 0.5) * std::f32::consts::TAU
}

/// `ui.turn.page`: what a press of left or right on the slider and a notch of the wheel move it.
pub const PAGE: Def<f32> = def!(float "ui.turn.page" = 50.0)
    .range(1.0, 250.0)
    .unit(Unit::Count)
    .help("How far a key press or a notch of the wheel turns a picture: places of 1000 for the whole turn")
    .source(Source::Reference("OpenMW race.cpp, setScrollPage and setScrollWheelPage"))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ui.turn.stick`: whole turns for the tilt that scrolls a list by its own height (`ui.scroll.stick_speed`).
pub const STICK: Def<f32> = def!(float "ui.turn.stick" = 0.3)
    .range(0.05, 2.0)
    .unit(Unit::Ratio)
    .help("How fast the scroll stick turns a picture: whole turns while a list would scroll by its own height")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Every tunable of turning a picture.
pub const TURN_TUNABLES: &[&dyn sf_tunables::AnyDef] = &[&PAGE, &STICK];

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use super::*;

    #[test]
    fn the_angle_at_the_ends_the_middle_and_where_it_opens() {
        // By hand: (place / 999 - 0.5) * 2 pi.
        for (place, wanted) in [(0.0, -PI), (500.0, 0.003_144_7), (600.0, 0.632_091), (LAST, PI)] {
            assert!((angle(place) - wanted).abs() < 1e-4, "{place}: {} is not {wanted}", angle(place));
        }
    }
}
