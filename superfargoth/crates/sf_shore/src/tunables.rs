//! The shore's tunables (`shore-sim.md` "Tunables"): Swash's settings and the constants of `src/sim/Water.ts`,
//! `World.ts`, `ocean/longwaves.ts` at `3ff9796` that trade quality, feel or cost. Kernel maths stays `const` in WESL.

use sf_tunables::{AnyDef, Def, Group, Source, Tunables, Unit, def};

use crate::swell::Swell;

macro_rules! shore_float {
    ($id:ident, $name:literal, $default:expr, $min:expr, $max:expr, $unit:expr, $src:literal, $help:literal) => {
        #[doc = $help]
        pub const $id: Def<f32> = def!(float $name = $default)
            .range($min, $max)
            .unit($unit)
            .help($help)
            .source(Source::Reference($src))
            .group(Group::Water);
    };
}

/// `shore.cells`: cells per side of the simulated square (Swash low/medium/high/ultra 768/1024/1536/2048).
pub const CELLS: Def<u32> = def!(count "shore.cells" = 1536)
    .range(256, 2048)
    .unit(Unit::Count)
    .help("Cells per side of the simulated shore: more = finer surf, more GPU time and memory")
    .source(Source::Reference("Swash 3ff9796 src/app/quality.ts:58-62"))
    .group(Group::Water);
shore_float!(SWELL_HEIGHT, "shore.swell.height", 0.42, 0.0, 1.0, Unit::Meters, "Swash 3ff9796 src/ocean/longwaves.ts:196", "Significant swell height on the shore's rim, m");
shore_float!(SWELL_PERIOD, "shore.swell.period", 7.7, 4.0, 16.0, Unit::Seconds, "Swash 3ff9796 src/ocean/longwaves.ts:196", "Peak period of the groundswell, s");
shore_float!(SWELL_ANGLE, "shore.swell.angle", -9.0, -40.0, 40.0, Unit::Degrees, "Swash 3ff9796 src/app/settings.ts:41", "Swell direction off the sea's own, degrees");
shore_float!(SWELL_SPREADING, "shore.swell.spreading", 25.0, 5.0, 75.0, Unit::None, "Swash 3ff9796 src/ocean/longwaves.ts:196", "Directional spreading s_max of the younger swell");
shore_float!(SWELL_PEAKEDNESS, "shore.swell.peakedness", 7.0, 1.0, 10.0, Unit::None, "Swash 3ff9796 src/ocean/longwaves.ts:196", "JONSWAP peak enhancement of the younger swell");
shore_float!(SWELL_REGULAR, "shore.swell.regular", 0.9, 0.0, 1.0, Unit::Ratio, "Swash 3ff9796 src/ocean/longwaves.ts:196", "Share of the swell's energy in the groundswell");
shore_float!(SWELL_CROSSING, "shore.swell.crossing", std::f32::consts::FRAC_PI_4, 0.0, 1.2, Unit::None, "Swash 3ff9796 src/ocean/longwaves.ts:196", "Angle between the two swell systems, radians");
shore_float!(SWELL_YOUNG_PEAK, "shore.swell.young_peak", 1.15, 1.0, 1.5, Unit::Ratio, "Swash 3ff9796 src/ocean/longwaves.ts:196", "Peak frequency of the younger swell over the groundswell's");
shore_float!(SWELL_RAMP, "shore.swell.ramp", 6.0, 0.0, 30.0, Unit::Seconds, "Swash 3ff9796 src/sim/World.ts:21", "Seconds over which the swell grows after a start");
shore_float!(RIM, "shore.rim", 6.0, 1.0, 12.0, Unit::Meters, "Swash 3ff9796 src/sim/Water.ts:113", "Width of the rim that follows the open sea, m");
shore_float!(MANNING, "shore.manning", 0.021, 0.01, 0.05, Unit::None, "Swash 3ff9796 src/sim/Water.ts:109", "Bed friction, Manning n, s/m^(1/3)");
shore_float!(CALM, "shore.calm", 0.01, 0.0, 0.05, Unit::None, "Swash 3ff9796 src/sim/Water.ts:111", "Viscosity against short jittering waves, m^2/s");
shore_float!(FOAM_GAIN, "shore.foam.gain", 1.0, 0.0, 3.0, Unit::Ratio, "Swash 3ff9796 src/sim/Water.ts:107", "How much foam breaking water makes");
shore_float!(FOAM_LIFE, "shore.foam.life", 5.5, 1.0, 20.0, Unit::Seconds, "Swash 3ff9796 src/sim/Water.ts:108", "How long foam lasts, s");
shore_float!(FRAME_DT_MAX, "shore.frame_dt_max", 0.05, 0.016, 0.1, Unit::Seconds, "Swash 3ff9796 src/app/App.ts:475", "Longest frame the solver follows, s");
shore_float!(WARMUP, "shore.warmup", 24.0, 0.0, 60.0, Unit::Seconds, "Swash 3ff9796 src/app/App.ts:71", "Seconds simulated before the shore is shown");
shore_float!(DRIFT_PERIOD, "shore.drift_period", 2.4, 1.0, 6.0, Unit::Seconds, "Swash 3ff9796 src/sim/Water.ts:30", "Period of the foam's two drift phases, s");
/// `shore.max_steps`: most solver substeps per frame (Swash `MAX_STEPS`).
pub const MAX_STEPS: Def<u32> = def!(count "shore.max_steps" = 20)
    .range(1, 40)
    .unit(Unit::Count)
    .help("Most solver substeps per frame; past it the shore runs slower than the clock for a moment")
    .source(Source::Reference("Swash 3ff9796 src/sim/Water.ts:19"))
    .group(Group::Water);

/// The crate's list (game CATALOG, plugin registration).
pub const TUNABLES: &[&dyn AnyDef] = &[
    &CELLS, &SWELL_HEIGHT, &SWELL_PERIOD, &SWELL_ANGLE, &SWELL_SPREADING, &SWELL_PEAKEDNESS, &SWELL_REGULAR, &SWELL_CROSSING,
    &SWELL_YOUNG_PEAK, &SWELL_RAMP, &RIM, &MANNING, &CALM, &FOAM_GAIN, &FOAM_LIFE, &FRAME_DT_MAX, &WARMUP, &DRIFT_PERIOD,
    &MAX_STEPS,
];

/// The shore's settings as one value, rebuilt from the [`Tunables`] store.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShoreSettings {
    pub cells: u32,
    /// Swell settings; `direction` is the offset added to the sea's own direction, radians.
    pub swell: Swell,
    pub ramp: f32,
    pub rim: f32,
    pub manning: f32,
    pub calm: f32,
    pub foam_gain: f32,
    pub foam_life: f32,
    pub frame_dt_max: f32,
    pub warmup: f32,
    pub drift_period: f32,
    pub max_steps: u32,
}

impl ShoreSettings {
    /// Reads every `shore.*` value, registering the list first if it is not yet.
    pub fn read(store: &mut Tunables) -> Result<Self, sf_tunables::RegisterError> {
        for d in TUNABLES {
            if store.id(d.name()).is_none() {
                store.register_any(*d)?;
            }
        }
        let f = |store: &Tunables, d: &Def<f32>| store.id_of(d).map(|id| store.read(id));
        let c = |store: &Tunables, d: &Def<u32>| store.id_of(d).map(|id| store.read(id));
        Ok(Self {
            cells: c(store, &CELLS)?,
            swell: Swell {
                height: f64::from(f(store, &SWELL_HEIGHT)?),
                period: f64::from(f(store, &SWELL_PERIOD)?),
                direction: f64::from(f(store, &SWELL_ANGLE)?).to_radians(),
                spreading: f64::from(f(store, &SWELL_SPREADING)?),
                peakedness: f64::from(f(store, &SWELL_PEAKEDNESS)?),
                regular: f64::from(f(store, &SWELL_REGULAR)?),
                crossing: f64::from(f(store, &SWELL_CROSSING)?),
                young_peak: f64::from(f(store, &SWELL_YOUNG_PEAK)?),
            },
            ramp: f(store, &SWELL_RAMP)?,
            rim: f(store, &RIM)?,
            manning: f(store, &MANNING)?,
            calm: f(store, &CALM)?,
            foam_gain: f(store, &FOAM_GAIN)?,
            foam_life: f(store, &FOAM_LIFE)?,
            frame_dt_max: f(store, &FRAME_DT_MAX)?,
            warmup: f(store, &WARMUP)?,
            drift_period: f(store, &DRIFT_PERIOD)?,
            max_steps: c(store, &MAX_STEPS)?,
        })
    }
}
