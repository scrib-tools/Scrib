//! The reacting water's tunables and the settings they fill ([`crate::reactive`]).

use bevy_ecs::prelude::Resource;
use bevy_math::{Vec2, Vec3};
use sf_tunables::{def, Def, Group, Source, Unit};

/// `water.reactive`.
pub const WATER_REACTIVE: Def<bool> = def!(bool "water.reactive" = true)
    .help("Water reacts to who wades, swims and falls in, and to loose objects: ripples, wakes, currents parting round them")
    .source(Source::Industry("Crest (MIT) dynamic waves; water-river-flow.md RF-5"))
    .group(Group::Water);

/// `water.reactive.strength`.
pub const WATER_REACTIVE_STRENGTH: Def<f32> = def!(float "water.reactive.strength" = 1.0)
    .range(0.0, 4.0)
    .unit(Unit::Ratio)
    .help("Reacting water: how high its ripples and wakes are drawn")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.reactive.lasts_s`.
pub const WATER_REACTIVE_LASTS_S: Def<f32> = def!(float "water.reactive.lasts_s" = 3.0)
    .range(0.2, 20.0)
    .unit(Unit::Seconds)
    .help("Reacting water: seconds until a ripple is down to a third of its height")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.reactive.wave_m`.
pub const WATER_REACTIVE_WAVE_M: Def<f32> = def!(float "water.reactive.wave_m" = 2.0)
    .range(0.2, 20.0)
    .unit(Unit::Meters)
    .help("Reacting water: length of the waves whose speed all ripples have in deep water (longer = faster rings; 2 = 1.8 m/s)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.reactive.splash`.
pub const WATER_REACTIVE_SPLASH: Def<f32> = def!(float "water.reactive.splash" = 1.0)
    .range(0.0, 5.0)
    .unit(Unit::Ratio)
    .help("Reacting water: how hard something falling in pushes the water aside (1 = the pressure of its fall)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.reactive.max_height_m`.
pub const WATER_REACTIVE_MAX_HEIGHT_M: Def<f32> = def!(float "water.reactive.max_height_m" = 0.35)
    .range(0.02, 3.0)
    .unit(Unit::Meters)
    .help("Reacting water: ripples are never drawn higher than this")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.reactive.texel_m`.
pub const WATER_REACTIVE_TEXEL_M: Def<f32> = def!(float "water.reactive.texel_m" = 0.125)
    .range(0.05, 1.0)
    .unit(Unit::Meters)
    .help("Reacting water: grain of its grid (finer = sharper ripples in a smaller window; twice this on Medium)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.reactive.across`.
pub const WATER_REACTIVE_ACROSS: Def<i64> = def!(int "water.reactive.across" = 256)
    .range(32, 256)
    .unit(Unit::Count)
    .help("Reacting water: texels along a side of its window (256 of 0.125 m = 32 m; half of it on Medium, no window on Low)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.reactive.rim_m`.
pub const WATER_REACTIVE_RIM_M: Def<f32> = def!(float "water.reactive.rim_m" = 3.0)
    .range(0.1, 20.0)
    .unit(Unit::Meters)
    .help("Reacting water: width of the window's rim, where ripples run out instead of coming back")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.reactive.smooth`.
pub const WATER_REACTIVE_SMOOTH: Def<f32> = def!(float "water.reactive.smooth" = 0.01)
    .range(0.0, 0.1)
    .unit(Unit::Ratio)
    .help("Reacting water: how fast ripples as fine as the grid are smoothed off (0 = jagged, 0.1 = soft)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.reactive.bodies`.
pub const WATER_REACTIVE_BODIES: Def<i64> = def!(int "water.reactive.bodies" = 16)
    .range(1, 64)
    .unit(Unit::Count)
    .help("Reacting water: how many people and things disturb it at once (the nearest to the player)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.reactive.rest_mps`.
pub const WATER_REACTIVE_REST_MPS: Def<f32> = def!(float "water.reactive.rest_mps" = 0.08)
    .range(0.0, 1.0)
    .unit(Unit::None)
    .help("Reacting water: slower than this against the water, m/s, a body is at rest and leaves the simulation")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.reactive.settle_s`.
pub const WATER_REACTIVE_SETTLE_S: Def<f32> = def!(float "water.reactive.settle_s" = 0.5)
    .range(0.0, 10.0)
    .unit(Unit::Seconds)
    .help("Reacting water: how long a body must be at rest before it leaves the simulation")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.reactive.max_ticks`.
pub const WATER_REACTIVE_MAX_TICKS: Def<i64> = def!(int "water.reactive.max_ticks" = 4)
    .range(1, 8)
    .unit(Unit::Count)
    .help("Reacting water: most steps of a 60th of a second in one frame (4: under 15 fps ripples slow down)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.reactive.foam`.
pub const WATER_REACTIVE_FOAM: Def<f32> = def!(float "water.reactive.foam" = 2.0)
    .range(0.0, 20.0)
    .unit(Unit::None)
    .help("Reacting water: how fast a fast body or a hard splash makes foam (per second, into the carried foam)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.reactive.foam_start_mps`.
pub const WATER_REACTIVE_FOAM_START_MPS: Def<f32> = def!(float "water.reactive.foam_start_mps" = 1.2)
    .range(0.0, 10.0)
    .unit(Unit::None)
    .help("Reacting water: speed against the water from which a body makes foam, m/s")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.reactive.foam_full_mps`.
pub const WATER_REACTIVE_FOAM_FULL_MPS: Def<f32> = def!(float "water.reactive.foam_full_mps" = 4.0)
    .range(0.1, 20.0)
    .unit(Unit::None)
    .help("Reacting water: speed against the water at which a body makes all of its foam, m/s")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.reactive.foam_current`.
pub const WATER_REACTIVE_FOAM_CURRENT: Def<f32> = def!(float "water.reactive.foam_current" = 0.0)
    .range(0.0, 20.0)
    .unit(Unit::None)
    .help("Reacting water: how fast a strong current makes foam round who stands in it, per second (0 = no more than water.reactive.foam gives; 4 = as round a post)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.reactive.clear_m`.
pub const WATER_REACTIVE_CLEAR_M: Def<f32> = def!(float "water.reactive.clear_m" = 2.0)
    .range(0.1, 10.0)
    .unit(Unit::Meters)
    .help("Reacting water: nearer than this to the camera the sea shows ripples by light only, so the waterline on the lens stays exact")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.reactive.held_lift`.
pub const WATER_REACTIVE_HELD_LIFT: Def<f32> = def!(float "water.reactive.held_lift" = 0.0)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Reacting water: how far ripples raise a river or lake inside the shore square (0 = by light only, as outside it; 1 = like the sea)")
    .source(Source::Guess)
    .group(Group::Water);

/// The settings (bound from [`crate::TUNABLES`] by the host; live both ways).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct WaterReactiveSettings {
    pub on: bool,
    pub strength: f32,
    pub lasts_s: f32,
    pub wave_m: f32,
    pub splash: f32,
    pub max_height_m: f32,
    pub texel_m: f32,
    pub across: u32,
    pub rim_m: f32,
    pub smooth: f32,
    pub bodies: usize,
    pub rest_mps: f32,
    pub settle_s: f32,
    pub max_ticks: u32,
    pub foam: f32,
    pub foam_start_mps: f32,
    pub foam_full_mps: f32,
    pub foam_current: f32,
    pub clear_m: f32,
    pub held_lift: f32,
}

impl Default for WaterReactiveSettings {
    fn default() -> Self {
        Self {
            on: WATER_REACTIVE.default_value(),
            strength: WATER_REACTIVE_STRENGTH.default_value(),
            lasts_s: WATER_REACTIVE_LASTS_S.default_value(),
            wave_m: WATER_REACTIVE_WAVE_M.default_value(),
            splash: WATER_REACTIVE_SPLASH.default_value(),
            max_height_m: WATER_REACTIVE_MAX_HEIGHT_M.default_value(),
            texel_m: WATER_REACTIVE_TEXEL_M.default_value(),
            across: u32::try_from(WATER_REACTIVE_ACROSS.default_value()).unwrap_or(1),
            rim_m: WATER_REACTIVE_RIM_M.default_value(),
            smooth: WATER_REACTIVE_SMOOTH.default_value(),
            bodies: usize::try_from(WATER_REACTIVE_BODIES.default_value()).unwrap_or(1),
            rest_mps: WATER_REACTIVE_REST_MPS.default_value(),
            settle_s: WATER_REACTIVE_SETTLE_S.default_value(),
            max_ticks: u32::try_from(WATER_REACTIVE_MAX_TICKS.default_value()).unwrap_or(1),
            foam: WATER_REACTIVE_FOAM.default_value(),
            foam_start_mps: WATER_REACTIVE_FOAM_START_MPS.default_value(),
            foam_full_mps: WATER_REACTIVE_FOAM_FULL_MPS.default_value(),
            foam_current: WATER_REACTIVE_FOAM_CURRENT.default_value(),
            clear_m: WATER_REACTIVE_CLEAR_M.default_value(),
            held_lift: WATER_REACTIVE_HELD_LIFT.default_value(),
        }
    }
}

impl WaterReactiveSettings {
    /// How fast a body moving at `velocity` in water that runs at `current` makes foam, per second: by its speed against the water,
    /// or, where that is the current's work and not its own (it stands or goes upstream), by [`Self::foam_current`] if that is more.
    #[must_use]
    pub fn foam_rate(&self, velocity: Vec3, current: Vec2) -> f32 {
        let against = (Vec2::new(velocity.x, velocity.z) - current).length();
        let full = self.foam_full_mps.max(self.foam_start_mps + 1e-3);
        let share = |mps: f32| ((mps - self.foam_start_mps) / (full - self.foam_start_mps)).clamp(0.0, 1.0);
        (self.foam * share(against.max(-velocity.y))).max(self.foam_current * share(against.min(current.length())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_current_foams_round_who_stands_in_it_and_not_round_what_it_carries() {
        let (river, slow) = (Vec2::new(2.0, 0.0), Vec2::new(0.5, 0.0));
        let off = WaterReactiveSettings { foam_current: 0.0, ..WaterReactiveSettings::default() };
        let on = WaterReactiveSettings { foam_current: 4.0, ..off };
        let stands = Vec3::ZERO;
        assert!(on.foam_rate(stands, river) > 1.5 * off.foam_rate(stands, river) && off.foam_rate(stands, river) > 0.0);
        assert!(on.foam_rate(Vec3::new(-1.0, 0.0, 0.0), river) >= on.foam_rate(stands, river), "upstream: no less");
        for s in [on, off] {
            assert!(s.foam_rate(stands, slow).abs() < 1e-6, "a slow river");
            assert!(s.foam_rate(Vec3::new(2.0, 0.0, 0.0), river).abs() < 1e-6, "carried along");
        }
        // Still water: whoever runs through it foams as before.
        let runs = Vec3::new(4.0, 0.0, 0.0);
        assert!((on.foam_rate(runs, Vec2::ZERO) - off.foam_rate(runs, Vec2::ZERO)).abs() < 1e-6 && off.foam_rate(runs, Vec2::ZERO) > 0.0);
        // A fall straight down foams by its speed, in any water.
        assert!(off.foam_rate(Vec3::new(0.0, -5.0, 0.0), Vec2::ZERO) > 0.0);
    }
}
