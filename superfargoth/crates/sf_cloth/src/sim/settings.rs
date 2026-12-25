//! The tunables of the simulation ([`SIM_TUNABLES`]) and their read-out [`SimSettings`].

use sf_tunables::{AnyDef, Def, Group, Source, Tunables, Unit, def};

use super::MAX_PARTICLES;

/// `cloth.sim.step_hz`.
pub const STEP_HZ: Def<f32> = def!(float "cloth.sim.step_hz" = 240.0)
    .range(120.0, 960.0)
    .help("Near cloth: steps a second (more = less stretch, more work)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.sim.max_steps`.
pub const MAX_STEPS: Def<i64> = def!(int "cloth.sim.max_steps" = 16)
    .range(1, 64)
    .unit(Unit::Count)
    .help("Near cloth: the most steps in one frame; a longer frame drops the rest of its time")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.sim.max_particles`.
pub const SIM_PARTICLES: Def<i64> = def!(int "cloth.sim.max_particles" = 256)
    .range(25, 256)
    .unit(Unit::Count)
    .help("Near cloth: the most points one cloth is simulated with")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.sim.spacing_m`.
pub const SPACING_M: Def<f32> = def!(float "cloth.sim.spacing_m" = 0.1)
    .range(0.03, 0.5)
    .unit(Unit::Meters)
    .help("Near cloth: distance of its points where their number allows it")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.sim.stretch`.
pub const STRETCH: Def<f32> = def!(float "cloth.sim.stretch" = 0.01)
    .range(0.0, 0.1)
    .unit(Unit::Ratio)
    .help("Near cloth: how much longer than made it may hang from what holds it")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.sim.shear_soft`.
pub const SHEAR_SOFT: Def<f32> = def!(float "cloth.sim.shear_soft" = 0.01)
    .range(0.001, 100.0)
    .help("Near cloth: how it resists being pulled aslant at stiffness 0 (N/m)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.sim.shear_stiff`.
pub const SHEAR_STIFF: Def<f32> = def!(float "cloth.sim.shear_stiff" = 1000.0)
    .range(1.0, 100_000.0)
    .help("Near cloth: how it resists being pulled aslant at stiffness 1 (N/m)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.sim.bend_soft`.
pub const BEND_SOFT: Def<f32> = def!(float "cloth.sim.bend_soft" = 1e-5)
    .range(1e-7, 1.0)
    .help("Near cloth: how it resists being bent at stiffness 0 (N m)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.sim.bend_stiff`.
pub const BEND_STIFF: Def<f32> = def!(float "cloth.sim.bend_stiff" = 10.0)
    .range(0.01, 1000.0)
    .help("Near cloth: how it resists being bent at stiffness 1 (N m)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.sim.broadside_grip`.
pub const BROADSIDE_GRIP: Def<f32> = def!(float "cloth.sim.broadside_grip" = 0.4)
    .range(0.0, 3.0)
    .help("Near cloth held at its side: how the air grips it broadside on (drag coefficient; the kind's own is for flying along the wind)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.sim.flutter`.
pub const FLUTTER: Def<f32> = def!(float "cloth.sim.flutter" = 0.4)
    .range(0.0, 3.0)
    .unit(Unit::Ratio)
    .help(
        "Near cloth: how strongly the air's eddies press it from side to side (0 = none, 1 = as far as the waves of the far shape turn it)",
    )
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.sim.eddy_mps`.
pub const EDDY_MPS: Def<f32> = def!(float "cloth.sim.eddy_mps" = 3.0)
    .range(0.0, 30.0)
    .help("Near cloth: an eddy presses as hard as if it blew with this much speed (m/s); set so that the free end sways as far as the far shape's")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.sim.damping`.
pub const DAMPING: Def<f32> = def!(float "cloth.sim.damping" = 0.5)
    .range(0.0, 10.0)
    .help("Near cloth: share of its speed it loses by itself, per second")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.sim.inner_friction`.
pub const INNER_FRICTION: Def<f32> = def!(float "cloth.sim.inner_friction" = 400.0)
    .range(0.0, 1000.0)
    .help("Near cloth: how fast its points take on their neighbours' speed (a share per second; less = it crumples in a storm)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.sim.gap_m`.
pub const GAP_M: Def<f32> = def!(float "cloth.sim.gap_m" = 0.02)
    .range(0.0, 0.2)
    .unit(Unit::Meters)
    .help("Near cloth: how far it keeps off a body that pushes it (hides that it is flat between its points)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.sim.thin_push`.
pub const THIN_PUSH: Def<f32> = def!(float "cloth.sim.thin_push" = 0.4)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Near cloth: share of a thin thing's speed it takes where that flies through")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.sim.snap_deg`.
pub const SNAP_DEG: Def<f32> = def!(float "cloth.sim.snap_deg" = 60.0)
    .range(5.0, 180.0)
    .unit(Unit::Degrees)
    .help("Near cloth: what holds it turning further than this in one frame takes it along as it is, without a swing")
    .source(Source::Guess)
    .group(Group::Effects);

/// The tunables of the simulation. The host of [`super::ClothSim`] registers them.
pub const SIM_TUNABLES: &[&dyn AnyDef] = &[
    &STEP_HZ,
    &MAX_STEPS,
    &SIM_PARTICLES,
    &SPACING_M,
    &STRETCH,
    &SHEAR_SOFT,
    &SHEAR_STIFF,
    &BEND_SOFT,
    &BEND_STIFF,
    &BROADSIDE_GRIP,
    &FLUTTER,
    &EDDY_MPS,
    &DAMPING,
    &INNER_FRICTION,
    &GAP_M,
    &THIN_PUSH,
    &SNAP_DEG,
];

/// The tunables' values, as [`super::ClothSim::new`] takes them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SimSettings {
    pub step_hz: f32,
    pub max_steps: i64,
    pub max_particles: i64,
    pub spacing_m: f32,
    pub stretch: f32,
    pub shear_soft: f32,
    pub shear_stiff: f32,
    pub bend_soft: f32,
    pub bend_stiff: f32,
    pub broadside_grip: f32,
    pub flutter: f32,
    pub eddy_mps: f32,
    pub damping: f32,
    pub inner_friction: f32,
    pub gap_m: f32,
    pub thin_push: f32,
    pub snap_deg: f32,
}

impl SimSettings {
    /// The values `store` holds now; the default of what isn't registered there.
    #[must_use]
    pub fn read(store: &Tunables) -> Self {
        let float = |def: &Def<f32>| store.id_of(def).map_or(def.default_value(), |id| store.read(id));
        let int = |def: &Def<i64>| store.id_of(def).map_or(def.default_value(), |id| store.read(id));
        Self {
            step_hz: float(&STEP_HZ),
            max_steps: int(&MAX_STEPS),
            max_particles: int(&SIM_PARTICLES),
            spacing_m: float(&SPACING_M),
            stretch: float(&STRETCH),
            shear_soft: float(&SHEAR_SOFT),
            shear_stiff: float(&SHEAR_STIFF),
            bend_soft: float(&BEND_SOFT),
            bend_stiff: float(&BEND_STIFF),
            broadside_grip: float(&BROADSIDE_GRIP),
            flutter: float(&FLUTTER),
            eddy_mps: float(&EDDY_MPS),
            damping: float(&DAMPING),
            inner_friction: float(&INNER_FRICTION),
            gap_m: float(&GAP_M),
            thin_push: float(&THIN_PUSH),
            snap_deg: float(&SNAP_DEG),
        }
    }

    /// [`Self::max_particles`] as a count within the capacity.
    pub(super) fn particles(&self) -> usize {
        usize::try_from(self.max_particles).unwrap_or(0).clamp(25, MAX_PARTICLES)
    }
}

impl Default for SimSettings {
    fn default() -> Self {
        Self::read(&Tunables::default())
    }
}
