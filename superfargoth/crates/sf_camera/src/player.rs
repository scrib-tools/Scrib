//! What the player sets about their own view (camera.md "Player view settings"): how fast the look turns, per device, which
//! way up is, and the field of view. Live tunables ([`TUNABLES`]); an options row named after one sets it.

use sf_controller::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::eye::knob;

knob!(/// Mouse look at sensitivity 1, radians per mouse count.
    MOUSE_RAD_PER_COUNT, "camera.look.mouse_rad_per_count" = 0.0025, 0.0001..0.05, None, "Mouse look at sensitivity 1, radians per mouse count");
knob!(/// Stick look at full deflection and sensitivity 1, radians per second (~150 deg/s).
    STICK_RAD_PER_S, "camera.look.stick_rad_per_s" = 2.6, 0.1..20.0, None, "Stick look at full deflection and sensitivity 1, radians per second");

const OPENMW_WINDOW: Source = Source::Industry("OpenMW settings window (files/data/mygui/openmw_settings_window.layout, 5ce1fd46)");

/// The player's factor on [`MOUSE_RAD_PER_COUNT`].
pub const MOUSE_SENSITIVITY: Def<f32> = def!(float "camera.look.mouse_sensitivity" = 1.0)
    .range(0.1, 5.0)
    .unit(Unit::Ratio)
    .help("How fast the mouse turns the view, on top of its own speed (options menu)")
    .source(OPENMW_WINDOW)
    .scope(Scope::Player)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The player's factor on [`STICK_RAD_PER_S`].
pub const STICK_SENSITIVITY: Def<f32> = def!(float "camera.look.stick_sensitivity" = 1.0)
    .range(0.1, 5.0)
    .unit(Unit::Ratio)
    .help("How fast the look stick turns the view, on top of its own speed (options menu)")
    .source(OPENMW_WINDOW)
    .scope(Scope::Player)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Up and down swapped, for every look device.
pub const INVERT_Y: Def<bool> = def!(bool "camera.look.invert_y" = false)
    .help("Look up and down the other way round, on mouse and stick (options menu)")
    .source(OPENMW_WINDOW)
    .scope(Scope::Player)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The world camera's vertical field of view ([`crate::ComfortSettings::fov_world`]).
pub const FOV_DEG: Def<f32> = def!(float "camera.fov_deg" = 70.0)
    .range(30.0, 110.0)
    .unit(Unit::Degrees)
    .help("Vertical field of view of the player's camera (options menu)")
    .source(OPENMW_WINDOW)
    .scope(Scope::Player)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

knob!(/// Zoom by the look stick while the zoom button is held, at full deflection.
    ZOOM_STICK_RATE, "camera.zoom.stick_rate" = 8.0, 0.5..50.0, None, "Zoom steps (one wheel notch each) a second at full stick, while the zoom button is held");

/// Up to here a press of the zoom button is a tap.
pub const ZOOM_TAP_S: Def<f32> = def!(float "camera.zoom.tap_s" = 0.25)
    .range(0.0, 1.0)
    .unit(Unit::Seconds)
    .help("The zoom button let go within this time switches first and third person; held longer, the look stick zooms")
    .source(Source::Industry("OpenMW (files/data/scripts/omw/camera/camera.lua, 4e718b50)"))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The player's view settings (`camera.look.*`, `camera.fov_deg`) and the zoom button's (`camera.zoom.*`).
pub const TUNABLES: &[&dyn AnyDef] =
    &[&MOUSE_RAD_PER_COUNT, &STICK_RAD_PER_S, &MOUSE_SENSITIVITY, &STICK_SENSITIVITY, &INVERT_Y, &FOV_DEG, &ZOOM_STICK_RATE, &ZOOM_TAP_S];

/// How the look input is read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LookSpeed {
    /// Radians per mouse count.
    pub mouse: f32,
    /// Radians per second at full deflection.
    pub stick: f32,
    pub invert_y: bool,
}

impl LookSpeed {
    /// From the tunables' values.
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32, invert_y: bool) -> Self {
        Self { mouse: read(&MOUSE_RAD_PER_COUNT) * read(&MOUSE_SENSITIVITY), stick: read(&STICK_RAD_PER_S) * read(&STICK_SENSITIVITY), invert_y }
    }
}

impl Default for LookSpeed {
    fn default() -> Self {
        Self::from_values(Def::default_value, INVERT_Y.default_value())
    }
}
