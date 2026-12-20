//! The shore's tunables (`shore-sim.md` "Tunables"): Swash's settings and the constants of `src/sim/Water.ts`,
//! `World.ts`, `ocean/longwaves.ts` at `3ff9796` that trade quality, feel or cost. Kernel maths stays `const` in WESL.

use sf_tunables::{AnyDef, Def, Group, Source, Tunables, Unit, def};

use crate::sand::SandSettings;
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

/// `shore.enabled`: the simulated shore on (the scene's panel toggle: off = the old sea only).
pub const ENABLED: Def<bool> = def!(bool "shore.enabled" = true)
    .help("The simulated shore (Swash port): off = the old sea only, the panel's A/B switch")
    .source(Source::Guess)
    .group(Group::Water);
/// `shore.audio`: the surf sound (Swash's live synth, S9) on (the panel's switch to hear it off).
pub const AUDIO: Def<bool> = def!(bool "shore.audio" = true)
    .help("Surf sound from the simulation (Swash's live synth): off fades it out in 1.5 s")
    .source(Source::Guess)
    .group(Group::Water);
/// `shore.sand`: the sand solver (Swash's `sim/sand/*`, S4a) on (the panel's A/B switch).
pub const SAND: Def<bool> = def!(bool "shore.sand" = true)
    .help("Sand under the water (Swash's solver): off leaves the water on the static bed, no seepage")
    .source(Source::Guess)
    .group(Group::Water);
/// `shore.cells`: cells per side of the simulated square (Swash low/medium/high/ultra 768/1024/1536/2048).
pub const CELLS: Def<u32> = def!(count "shore.cells" = 1536)
    .range(256, 2048)
    .unit(Unit::Count)
    .help("Cells per side of the simulated shore: more = finer surf, more GPU time and memory")
    .source(Source::Reference("Swash 3ff9796 src/app/quality.ts:58-62"))
    .group(Group::Water);
/// `shore.readback_texels`: texels per side of the coarse `surface` mip read back to the CPU for `WaterQuery` (S3c):
/// more = finer CPU water, less = less traffic from the GPU.
pub const READBACK_TEXELS: Def<u32> = def!(count "shore.readback_texels" = 128)
    .range(32, 256)
    .unit(Unit::Texels)
    .help("Texels per side of the surface mip read back for the CPU water query: more = finer, more readback traffic")
    .source(Source::Guess)
    .group(Group::Water);
shore_float!(SWELL_HEIGHT, "shore.swell.height", 0.42, 0.0, 1.0, Unit::Meters, "Swash 3ff9796 src/ocean/longwaves.ts:196", "Significant swell height on the shore's rim with the sea's own swell off (shore.swell.from_sea), m");
shore_float!(SWELL_PERIOD, "shore.swell.period", 7.7, 4.0, 16.0, Unit::Seconds, "Swash 3ff9796 src/ocean/longwaves.ts:196", "Peak period of the groundswell, s");
shore_float!(SWELL_ANGLE, "shore.swell.angle", -9.0, -40.0, 40.0, Unit::Degrees, "Swash 3ff9796 src/app/settings.ts:41", "Swell direction off the sea's own, degrees");
shore_float!(SWELL_SPREADING, "shore.swell.spreading", 25.0, 5.0, 75.0, Unit::None, "Swash 3ff9796 src/ocean/longwaves.ts:196", "Directional spreading s_max of the younger swell");
shore_float!(SWELL_PEAKEDNESS, "shore.swell.peakedness", 7.0, 1.0, 10.0, Unit::None, "Swash 3ff9796 src/ocean/longwaves.ts:196", "JONSWAP peak enhancement of the younger swell");
shore_float!(SWELL_REGULAR, "shore.swell.regular", 0.9, 0.0, 1.0, Unit::Ratio, "Swash 3ff9796 src/ocean/longwaves.ts:196", "Share of the swell's energy in the groundswell");
shore_float!(SWELL_CROSSING, "shore.swell.crossing", std::f32::consts::FRAC_PI_4, 0.0, 1.2, Unit::None, "Swash 3ff9796 src/ocean/longwaves.ts:196", "Angle between the two swell systems, radians");
shore_float!(SWELL_YOUNG_PEAK, "shore.swell.young_peak", 1.15, 1.0, 1.5, Unit::Ratio, "Swash 3ff9796 src/ocean/longwaves.ts:196", "Peak frequency of the younger swell over the groundswell's");
/// `shore.swell.from_sea`: the rim's swell comes from the open sea's spectrum (wind, fetch), shoaled to the rim and
/// capped by breaking (`shore-sim.md` "Sea state at the rim"); off = Swash's fixed swell (`shore.swell.height` and its
/// siblings), the panel's A/B arm.
pub const SWELL_FROM_SEA: Def<bool> = def!(bool "shore.swell.from_sea" = true)
    .help("The shore's swell follows the open sea's wind (off: Swash's fixed swell from shore.swell.height)")
    .source(Source::Reference("DECISIONS.md 2026-12-20 big waves at the shore square, option A"))
    .group(Group::Water);
shore_float!(SWELL_BREAKING, "shore.swell.breaking", 0.68, 0.3, 1.0, Unit::Ratio, "Swash 339d120 docs/notes/sea-field.md:28 (crests break at 0.78 h) and ocean-scales.md:109 (highest wave 1.1-1.2 Hs)", "Highest significant swell height over depth at the rim before the sea breaks");
shore_float!(SWELL_RAMP, "shore.swell.ramp", 6.0, 0.0, 30.0, Unit::Seconds, "Swash 3ff9796 src/sim/World.ts:21", "Seconds over which the swell grows after a start");
shore_float!(RIM, "shore.rim", 6.0, 1.0, 12.0, Unit::Meters, "Swash 3ff9796 src/sim/Water.ts:113", "Width of the rim that follows the open sea, m");
shore_float!(MANNING, "shore.manning", 0.021, 0.01, 0.05, Unit::None, "Swash 3ff9796 src/sim/Water.ts:109", "Bed friction, Manning n, s/m^(1/3)");
shore_float!(CALM, "shore.calm", 0.01, 0.0, 0.05, Unit::None, "Swash 3ff9796 src/sim/Water.ts:111", "Viscosity against short jittering waves, m^2/s");
shore_float!(FOAM_GAIN, "shore.foam.gain", 1.0, 0.0, 3.0, Unit::Ratio, "Swash 3ff9796 src/sim/Water.ts:107", "How much foam breaking water makes");
shore_float!(FOAM_LIFE, "shore.foam.life", 5.5, 1.0, 20.0, Unit::Seconds, "Swash 3ff9796 src/sim/Water.ts:108", "How long foam lasts, s");
shore_float!(FRAME_DT_MAX, "shore.frame_dt_max", 0.05, 0.016, 0.1, Unit::Seconds, "Swash 3ff9796 src/app/App.ts:475", "Longest frame the solver follows, s");
shore_float!(WARMUP, "shore.warmup", 24.0, 0.0, 60.0, Unit::Seconds, "Swash 3ff9796 src/app/App.ts:71", "Seconds simulated before the shore is shown");
shore_float!(DRIFT_PERIOD, "shore.drift_period", 2.4, 1.0, 6.0, Unit::Seconds, "Swash 3ff9796 src/sim/Water.ts:30", "Period of the foam's two drift phases, s");
shore_float!(WIND, "shore.wind", 3.2, 0.0, 14.0, Unit::Meters, "Swash 3ff9796 src/app/settings.ts:42", "Wind speed at 10 m for the spray, m/s");
shore_float!(WIND_ANGLE, "shore.wind.angle", 60.0, 0.0, 360.0, Unit::Degrees, "Swash 3ff9796 src/app/settings.ts:43", "Wind direction in the shore's local frame (+X along shore, +Z towards the beach), degrees");
shore_float!(SAND_TRANSPORT, "shore.sand.transport", 1.0, 0.0, 3.0, Unit::Ratio, "Swash 3ff9796 src/sim/sand/SandNext.ts:48", "Scales the sand moved by running water");
shore_float!(SAND_LEVELLING, "shore.sand.levelling", 0.3, 0.0, 2.0, Unit::Ratio, "Swash 3ff9796 src/sim/sand/SandNext.ts:52", "How strongly moving grains level the bed, relative to the bed load");
shore_float!(SAND_SCOUR, "shore.sand.scour", 1.0, 0.0, 3.0, Unit::Ratio, "Swash 3ff9796 src/sim/sand/SandNext.ts:50", "Strength of the vortex that digs around solids");
shore_float!(SAND_RECOVERY, "shore.sand.recovery", 900.0, 60.0, 7200.0, Unit::Seconds, "Swash 3ff9796 src/sim/sand/SandNext.ts:54", "Seconds of running water after which single marks return to the original profile");
shore_float!(SAND_FILM_TIME, "shore.sand.film_time", 6.0, 0.5, 30.0, Unit::Seconds, "Swash 3ff9796 src/sim/sand/SandNext.ts:46", "How long the wet film lasts on dry sand");
/// `shore.max_steps`: most solver substeps per frame (Swash `MAX_STEPS`).
pub const MAX_STEPS: Def<u32> = def!(count "shore.max_steps" = 20)
    .range(1, 40)
    .unit(Unit::Count)
    .help("Most solver substeps per frame; past it the shore runs slower than the clock for a moment")
    .source(Source::Reference("Swash 3ff9796 src/sim/Water.ts:19"))
    .group(Group::Water);

// The window that follows the eye near a coast (`shore-sim.md` "The window", D1).
shore_float!(WINDOW_SIZE, "shore.window.size", 72.0, 48.0, 160.0, Unit::Meters, "Swash 339d120 src/app/contracts.ts:7", "Side of the simulated shore window that follows the eye near a coast, m");

macro_rules! shore_guess {
    ($id:ident, $name:literal, $default:expr, $min:expr, $max:expr, $unit:expr, $help:literal) => {
        #[doc = $help]
        pub const $id: Def<f32> = def!(float $name = $default)
            .range($min, $max)
            .unit($unit)
            .help($help)
            .source(Source::Guess)
            .group(Group::Water);
    };
}
shore_guess!(WINDOW_ENGAGE_M, "shore.window.engage_m", 60.0, 20.0, 200.0, Unit::Meters, "Distance from the eye to the coast at which the shore window engages, m");
shore_guess!(WINDOW_RELEASE_M, "shore.window.release_m", 20.0, 5.0, 80.0, Unit::Meters, "Hysteresis beyond engage distance: the window releases past engage_m + release_m, m");
shore_guess!(WINDOW_MIN_DEPTH, "shore.window.min_depth", 0.5, 0.1, 3.0, Unit::Meters, "Depth of water the coast probe needs beside dry land to call it a coast, m");
shore_guess!(WINDOW_RECENTRE_M, "shore.window.recentre_m", 9.0, 2.0, 30.0, Unit::Meters, "Distance the eye may pass from the grid centre before the window moves, m");
shore_guess!(WINDOW_FADE_S, "shore.window.fade_s", 2.0, 0.2, 10.0, Unit::Seconds, "Seconds the window's map weight takes to fade in or out, s");
// The square's joins with the water outside it (`water-seams.md` "Design 3", J2).
shore_guess!(JOIN_RIVER_RIM, "shore.join.river_rim", 12.0, 4.0, 30.0, Unit::Meters, "Width of the rim that relaxes toward held water (a river or lake) outside the square, m");
shore_guess!(JOIN_MIN_DEPTH, "shore.join.min_depth", 0.02, 0.005, 0.2, Unit::Meters, "Depth below which a network cell counts as dry for the rim, m");
shore_guess!(JOIN_REACH_WIDTHS, "shore.join.reach_widths", 3.0, 1.0, 10.0, Unit::Ratio, "Distance the sea's share S falls away from the river rim, in river widths at the rim");
/// `shore.window.follow`: a level's pinned shore square follows the eye as the moving window (`shore-sim.md` "The
/// window"; the panel's "pinned / follows you" switch). Levels without a `shore` line always use the moving window.
pub const WINDOW_FOLLOW: Def<bool> = def!(bool "shore.window.follow" = false)
    .help("The level's shore square follows the camera along its coast (off: pinned where the level puts it)")
    .source(Source::Guess)
    .group(Group::Water);
/// `shore.window.warmup_per_frame`: simulated seconds the warm-up advances each frame (Swash's 2 s chunks, `App.ts:211,224`).
pub const WINDOW_WARMUP_PER_FRAME: Def<f32> = def!(float "shore.window.warmup_per_frame" = 2.0)
    .range(0.25, 6.0)
    .unit(Unit::Seconds)
    .help("Simulated seconds of warm-up per frame before the shore fades in, s")
    .source(Source::Reference("Swash 339d120 src/app/App.ts:223"))
    .group(Group::Water);

/// The crate's list (game CATALOG, plugin registration).
pub const TUNABLES: &[&dyn AnyDef] = &[
    &ENABLED, &AUDIO, &CELLS, &READBACK_TEXELS, &SWELL_HEIGHT, &SWELL_PERIOD, &SWELL_ANGLE, &SWELL_SPREADING, &SWELL_PEAKEDNESS, &SWELL_REGULAR, &SWELL_CROSSING,
    &SWELL_YOUNG_PEAK, &SWELL_FROM_SEA, &SWELL_BREAKING, &SWELL_RAMP, &RIM, &MANNING, &CALM, &FOAM_GAIN, &FOAM_LIFE, &FRAME_DT_MAX, &WARMUP, &DRIFT_PERIOD,
    &WIND, &WIND_ANGLE, &SAND, &SAND_TRANSPORT, &SAND_LEVELLING, &SAND_SCOUR, &SAND_RECOVERY, &SAND_FILM_TIME, &MAX_STEPS,
    &WINDOW_SIZE, &WINDOW_ENGAGE_M, &WINDOW_RELEASE_M, &WINDOW_MIN_DEPTH, &WINDOW_RECENTRE_M, &WINDOW_FADE_S, &WINDOW_WARMUP_PER_FRAME, &WINDOW_FOLLOW,
    &JOIN_RIVER_RIM, &JOIN_MIN_DEPTH, &JOIN_REACH_WIDTHS,
];

/// The shore window's settings (`shore.window.*`), rebuilt from the [`Tunables`] store.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowSettings {
    /// Side of the window, m (`shore.window.size`).
    pub size: f32,
    /// Distance from the eye to the coast at which the window engages, m.
    pub engage_m: f32,
    /// Hysteresis beyond `engage_m` before the window releases, m.
    pub release_m: f32,
    /// Water depth the coast probe needs beside dry land, m.
    pub min_depth: f32,
    /// Distance the eye may pass from the grid centre before the grid moves, m.
    pub recentre_m: f32,
    /// Seconds the map weight takes to fade in or out, s.
    pub fade_s: f32,
    /// Simulated seconds the warm-up advances per frame, s.
    pub warmup_per_frame: f32,
}

/// The square's join settings (`shore.join.*`, `water-seams.md` "Design 3").
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JoinSettings {
    /// Width of the rim that relaxes toward held water outside the square, m (`shore.join.river_rim`).
    pub river_rim: f32,
    /// Depth below which a network cell counts as dry for the rim, m (`shore.join.min_depth`).
    pub min_depth: f32,
    /// Distance the sea's share `S` falls away from the river rim, in river widths at the rim
    /// (`shore.join.reach_widths`).
    pub reach_widths: f32,
}

/// The shore's settings as one value, rebuilt from the [`Tunables`] store.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShoreSettings {
    pub enabled: bool,
    /// Surf sound from the simulation (`shore.audio`).
    pub audio: bool,
    pub cells: u32,
    /// Texels per side of the surface mip read back for the CPU water query (`shore.readback_texels`).
    pub readback_texels: u32,
    /// Swell settings; `direction` is the offset added to the sea's own direction, radians.
    pub swell: Swell,
    /// The rim's swell from the open sea's spectrum (`shore.swell.from_sea`); off = `swell`.
    pub from_sea: bool,
    /// Highest Hs over depth at the rim before breaking (`shore.swell.breaking`).
    pub breaking: f32,
    pub ramp: f32,
    pub rim: f32,
    pub manning: f32,
    pub calm: f32,
    pub foam_gain: f32,
    pub foam_life: f32,
    pub frame_dt_max: f32,
    pub warmup: f32,
    pub drift_period: f32,
    pub wind: f32,
    pub wind_angle: f32,
    /// The sand solver's settings (`shore.sand.*`).
    pub sand: SandSettings,
    pub max_steps: u32,
    /// The following window's settings (`shore.window.*`).
    pub window: WindowSettings,
    /// The joins with the water outside the square (`shore.join.*`).
    pub join: JoinSettings,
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
        let b = |store: &Tunables, d: &Def<bool>| store.id_of(d).map(|id| store.read(id));
        Ok(Self {
            enabled: b(store, &ENABLED)?,
            audio: b(store, &AUDIO)?,
            cells: c(store, &CELLS)?,
            readback_texels: c(store, &READBACK_TEXELS)?,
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
            from_sea: b(store, &SWELL_FROM_SEA)?,
            breaking: f(store, &SWELL_BREAKING)?,
            ramp: f(store, &SWELL_RAMP)?,
            rim: f(store, &RIM)?,
            manning: f(store, &MANNING)?,
            calm: f(store, &CALM)?,
            foam_gain: f(store, &FOAM_GAIN)?,
            foam_life: f(store, &FOAM_LIFE)?,
            frame_dt_max: f(store, &FRAME_DT_MAX)?,
            warmup: f(store, &WARMUP)?,
            drift_period: f(store, &DRIFT_PERIOD)?,
            wind: f(store, &WIND)?,
            wind_angle: f(store, &WIND_ANGLE)?,
            sand: SandSettings {
                enabled: b(store, &SAND)?,
                transport: f(store, &SAND_TRANSPORT)?,
                levelling: f(store, &SAND_LEVELLING)?,
                scour: f(store, &SAND_SCOUR)?,
                recovery: f(store, &SAND_RECOVERY)?,
                film_time: f(store, &SAND_FILM_TIME)?,
            },
            max_steps: c(store, &MAX_STEPS)?,
            window: WindowSettings {
                size: f(store, &WINDOW_SIZE)?,
                engage_m: f(store, &WINDOW_ENGAGE_M)?,
                release_m: f(store, &WINDOW_RELEASE_M)?,
                min_depth: f(store, &WINDOW_MIN_DEPTH)?,
                recentre_m: f(store, &WINDOW_RECENTRE_M)?,
                fade_s: f(store, &WINDOW_FADE_S)?,
                warmup_per_frame: f(store, &WINDOW_WARMUP_PER_FRAME)?,
            },
            join: JoinSettings {
                river_rim: f(store, &JOIN_RIVER_RIM)?,
                min_depth: f(store, &JOIN_MIN_DEPTH)?,
                reach_widths: f(store, &JOIN_REACH_WIDTHS)?,
            },
        })
    }
}
