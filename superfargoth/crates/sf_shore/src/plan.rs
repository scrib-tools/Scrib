//! One frame's plan for the solver, in the main world and Bevy-free (`shore-sim.md` "S1b design" decision 7): the
//! swell's ramp (`World.ts:35`), the time step (`Water.ts:325-356`), the drift clock (`Water.ts:358-365`), and per
//! substep one `WaterParams` and one `SwellParams` at `time + dt * (s + 1)` (`Water.ts:368-378`). The render world
//! only encodes it.

use glam::Vec2;

use crate::frame::ShoreFrame;
use crate::params::{SwellParams, WaterParams};
use crate::sand::{SandParams, sand_cells_for, transit_side};
use crate::sea::SeaShape;
use crate::step::{DriftClock, DriftTick, StepInput, TimeStep};
use crate::swell::{LongWaves, SeaDrive, Swell};
use crate::tunables::ShoreSettings;
use crate::{GRAVITY, SeaState};

/// The swell a level's sea drives: its `toward` in the square's local frame plus `shore.swell.angle`
/// (`shore-sim.md` "Swell from the level's sea"). `settings.swell.direction` is that offset (radians, as read by
/// `ShoreSettings::read`), never an absolute direction: a sea running onto the beach heads `PI / 2` locally, so the
/// result is Swash's `PI / 2 + swellAngle` (`src/app/App.ts:273` at 339d120).
#[must_use]
pub fn swell_for(settings: &ShoreSettings, frame: &ShoreFrame, toward: Vec2) -> Swell {
    let local = frame.dir_to_local(toward);
    let direction = f64::from(local.y.atan2(local.x)) + settings.swell.direction;
    Swell { direction, ..settings.swell }
}

/// The rim's swell from the open sea's own spectrum (`shore-sim.md` "Sea state at the rim"): `sea`'s wind direction
/// in the square's local frame (no `shore.swell.angle` offset: the rim and the FFT are one sea), shoaled from `far` to
/// the rim `shelf` and capped at `shore.swell.breaking`.
#[must_use]
pub fn swell_from_sea(settings: &ShoreSettings, frame: &ShoreFrame, sea: &sf_water::SpectrumParams, cascades: &sf_water::Cascades, shelf: f64, far: f64) -> LongWaves {
    let local = frame.dir_to_local(sea.wind.toward);
    let drive = SeaDrive { sea, cascades, direction: f64::from(local.y.atan2(local.x)), shelf, far: far.max(shelf), breaking: f64::from(settings.breaking) };
    LongWaves::from_spectrum(settings.swell, &drive)
}

/// What one frame's plan reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanInput<'a> {
    /// Frame seconds, capped here at `settings.frame_dt_max` (`App.ts:475`).
    pub frame_dt: f64,
    /// The world numbers for the sea.
    pub shape: SeaShape,
    /// The sea level relative to the still sea, m (Swash's tide; 0).
    pub sea_level: f32,
    /// Cells per side (multiple of 8) and cell size from the setup.
    pub cells: u32,
    pub dx: f32,
    /// The grid's centre in the window's anchored local frame, metres (`shore-sim.md` "The window", D2): the grid
    /// moves under the anchored swell and `sea_at`; zero while the grid sits at its anchor.
    pub grid_origin: [f32; 2],
    pub settings: &'a ShoreSettings,
}

/// One frame's substeps as the GPU runs them.
#[derive(Clone, Debug, PartialEq)]
pub struct FramePlan {
    pub dx: f32,
    pub steps: u32,
    pub dt: f32,
    pub time_step: TimeStep,
    pub drift: DriftTick,
    /// The swell gain this frame ran with (`World.ts:35`).
    pub swell_gain: f32,
    /// `true` on the first frame after a reset (`WaterParams.reset`; the render world forces it the first frame its
    /// textures run, decision 7).
    pub reset: bool,
    /// One per substep.
    pub params: Vec<WaterParams>,
    /// One per substep, the swell at the end of it.
    pub swells: Vec<SwellParams>,
    /// This frame's sand step (`SandNext.ts:171-180`), one per frame and after the water substeps.
    pub sand: SandParams,
}

/// The main world's shore state: swell components, clock, simulated time and the GPU's last ledger readback.
#[derive(Clone, Debug, PartialEq)]
pub struct ShorePlanner {
    pub waves: LongWaves,
    pub clock: DriftClock,
    pub swell_gain: f64,
    pub time: f64,
    /// Deepest water the GPU measured, m (ledger word 4); 0 before the first readback.
    pub measured: f64,
    /// Fastest deep flow the GPU measured, m/s (ledger word 5).
    pub fastest: f64,
    pub needs_reset: bool,
    /// The sand's step counter (`SandNext.ts:70,191`: one more every step, starting at 1).
    pub sand_frame: u32,
    /// The sand's next step wakes every tile (`SandNext.ts:71,143,167`: after a reset and on settle).
    pub sand_wake: bool,
    /// The sand's next step settles placed bodies (`SandNext.ts:72,143,168`).
    pub sand_settle: bool,
}

impl ShorePlanner {
    /// A planner for `swell` on a rim `shelf` metres deep; starts with gain 0 and a reset pending, as Swash.
    #[must_use]
    pub fn new(swell: Swell, shelf: f64) -> Self {
        Self {
            waves: LongWaves::new(swell, shelf),
            clock: DriftClock::default(),
            swell_gain: 0.0,
            time: 0.0,
            measured: 0.0,
            fastest: 0.0,
            needs_reset: true,
            sand_frame: 0,
            sand_wake: true,
            sand_settle: true,
        }
    }

    /// Rebuilds the swell components for a new swell setting (keeping the gain, clock and time).
    pub fn set_swell(&mut self, swell: Swell) {
        self.waves.set(swell);
    }

    /// Takes new components (a new sea state), each keeping its phase at the planner's time (`LongWaves::follow`).
    pub fn follow_waves(&mut self, waves: LongWaves) {
        self.waves.follow(waves, self.time);
    }

    /// Plans one frame (`World.step` + `Water.step`, `Water.ts:341-452`).
    #[allow(clippy::cast_possible_truncation)]
    pub fn plan(&mut self, i: &PlanInput<'_>) -> FramePlan {
        let s = i.settings;
        let frame_dt = i.frame_dt.min(f64::from(s.frame_dt_max)).max(0.0);
        self.swell_gain = if s.ramp > 0.0 { (self.swell_gain + frame_dt / f64::from(s.ramp)).min(1.0) } else { 1.0 };
        let dx = f64::from(i.dx);
        let step = TimeStep::plan(StepInput {
            frame_dt,
            dx,
            shelf: f64::from(i.shape.shelf),
            sea_level: f64::from(i.sea_level),
            swell_height: self.waves.swell.height,
            measured: self.measured,
            fastest: self.fastest,
            rise: 0.0,
            max_steps: s.max_steps,
        });
        let drift = self.clock.tick(frame_dt, f64::from(s.drift_period), self.needs_reset);
        let reset = self.needs_reset;
        let steps = step.steps;
        let mut params = Vec::with_capacity(steps as usize);
        let mut swells = Vec::with_capacity(steps as usize);
        for k in 0..steps {
            let t = self.time + step.dt * f64::from(k + 1);
            params.push(WaterParams {
                dt: step.dt as f32,
                dx: dx as f32,
                time: t as f32,
                frame_dt: frame_dt as f32,
                sea_level: i.sea_level,
                g: GRAVITY as f32,
                manning: s.manning,
                calm: s.calm,
                rim: s.rim,
                swell_gain: self.swell_gain as f32,
                foam_gain: s.foam_gain,
                foam_life: s.foam_life,
                drift_reset: drift.reset,
                reset: u32::from(reset),
                drift_cycle: drift.cycle,
                seep: 1.0,
                river_rim: s.join.river_rim,
                damp_wet: s.look.wet_depth,
                damp_film: s.look.film,
                damp_spread: s.look.spread,
                damp_film_time: s.look.film_time,
                damp_dry: s.look.dry_time,
                front_reach: s.look.front_reach,
            });
            let state: SeaState = self.waves.pack(t, self.swell_gain);
            swells.push(SwellParams::new(&state, i.shape).with_origin(i.grid_origin));
        }
        self.time += step.dt * f64::from(steps);
        self.needs_reset = false;
        // The sand's step (`SandNext.ts:171-180`): one per frame with the frame's own dt, `pace` rescales the slides to
        // 60 Hz, `reach` and `wake` are the stone's scour and lee reach.
        let size = sand_cells_for(i.cells);
        let sdx = f64::from(i.shape.domain) / f64::from(size);
        self.sand_frame = self.sand_frame.wrapping_add(1);
        let sand = SandParams {
            domain: i.shape.domain,
            size: size as f32,
            dx: sdx as f32,
            dt: frame_dt as f32,
            sea_level: i.sea_level,
            film_time: s.sand.film_time,
            transport: s.sand.transport,
            levelling: s.sand.levelling,
            scour: s.sand.scour,
            recovery: s.sand.recovery,
            pace: (frame_dt * 60.0).min(1.2) as f32,
            reach: (12.0 * sdx).min(0.28) as f32,
            wake: (26.0 * sdx).min(0.9) as f32,
            frame: self.sand_frame,
            wake_all: u32::from(std::mem::replace(&mut self.sand_wake, false)),
            map_x: 0.0,
            map_z: 0.0,
            map_half: 0.0,
            bodies: 1,
            mover_count: 0,
            excess_wide: transit_side(size) as i32,
            settle: u32::from(std::mem::replace(&mut self.sand_settle, false)),
            // The render world places the grid (`SandGpu::world`).
            world: crate::sand::SAND_WORLD_LOCAL,
        };
        FramePlan { dx: dx as f32, steps, dt: step.dt as f32, time_step: step, drift, swell_gain: self.swell_gain as f32, reset, params, swells, sand }
    }
}
