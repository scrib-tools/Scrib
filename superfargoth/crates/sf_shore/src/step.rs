//! The solver's time step rule and the foam drift clock: a port of Swash `src/sim/Water.ts:325-365` at `3ff9796` (MIT).
//!
//! As engines do, the step follows the fastest gravity wave (the deepest water) and the fastest deep flow; there it takes
//! more and shorter substeps, and past `max_steps` simulated time runs slower than the frame for a moment
//! (`Water.ts:345-349`). `measured` and `fastest` are the GPU's ledger words 4 and 5, read back a few frames late.

use crate::GRAVITY;

/// Courant number of the deep flow the step allows (`FLOW_COURANT_DEEP`, `Water.ts:24`; `water.wgsl:22`).
/// // tunables: const (the scheme's stability bound)
pub const FLOW_COURANT_DEEP: f64 = 0.3;
/// Share of a cell a gravity wave may cross per substep (`Water.ts:348`). // tunables: const (the scheme's stability
/// bound, below WAVE_COURANT 0.66 of water.wgsl)
pub const WAVE_SHARE: f64 = 0.62;

/// One frame's substeps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimeStep {
    /// The deepest water the step makes room for, m (`deepestAhead`).
    pub deepest: f64,
    /// The longest substep that is stable, s.
    pub dt_max: f64,
    /// Substeps this frame.
    pub steps: u32,
    /// Length of each, s.
    pub dt: f64,
}

/// What the step rule reads (`Water.ts:325-356`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepInput {
    /// The frame's time, s (already capped, `App.ts:475`).
    pub frame_dt: f64,
    /// Cell size, m.
    pub dx: f64,
    /// Depth at the square's rim, m (Swash `SHELF_DEPTH`).
    pub shelf: f64,
    /// The sea level relative to the level's still sea, m (Swash's tide).
    pub sea_level: f64,
    /// Significant swell height, m.
    pub swell_height: f64,
    /// Deepest water the GPU measured, m (ledger word 4); 0 before the first readback.
    pub measured: f64,
    /// Fastest deep flow the GPU measured, m/s (ledger word 5).
    pub fastest: f64,
    /// Depth sources poured since that measure, m (Swash's pour ring; 0 without sources).
    pub rise: f64,
    /// Most substeps per frame (Swash `MAX_STEPS` 20).
    pub max_steps: u32,
}

impl TimeStep {
    /// The substeps of one frame (`Water.ts:325-356`).
    pub fn plan(i: StepInput) -> Self {
        // deepestAhead: room for the highest crests of the peaked swell at the rim, and for any deeper water.
        let sea = i.shelf + i.sea_level + 0.9 * i.swell_height + 0.3;
        let deepest = sea.max(1.08 * i.measured + i.rise);
        let dt_max = (WAVE_SHARE * i.dx / ((GRAVITY * deepest).sqrt() + 1.6))
            .min(FLOW_COURANT_DEEP * i.dx / (1.1 * i.fastest).max(1e-3));
        let steps = ((i.frame_dt / dt_max).ceil().max(1.0) as u32).min(i.max_steps.max(1));
        let dt = (i.frame_dt / f64::from(steps)).min(dt_max);
        Self { deepest, dt_max, steps, dt }
    }
}

/// The two-phase drift clock of the foam's material coordinates (`Water.ts:358-365`): phase A resets at even half
/// periods, B at odd ones, each where its blend weight is zero.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DriftClock {
    /// Seconds since start.
    pub clock: f64,
}

/// One frame of the drift clock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DriftTick {
    /// 0 none, 1 phase A, 2 phase B, 3 both (reset) (`WaterParams.driftReset`).
    pub reset: u32,
    /// `floor(now / 2)` (`WaterParams.driftCycle`; Swash's shader ignores it, kept for the layout).
    pub cycle: f32,
    /// Blend weight of phase B, `|1 - 2 phase|` (a render input, `View.ts:285`).
    pub mix: f32,
}

impl DriftClock {
    /// Advances by `frame_dt` with a drift `period` (Swash `DRIFT_PERIOD` 2.4 s); `reset` on the solver's first step.
    pub fn tick(&mut self, frame_dt: f64, period: f64, reset: bool) -> DriftTick {
        self.clock += frame_dt;
        let half = period / 2.0;
        let before = ((self.clock - frame_dt) / half).floor();
        let now = (self.clock / half).floor();
        let code = if reset {
            3
        } else if now != before {
            if now.rem_euclid(2.0) == 0.0 { 1 } else { 2 }
        } else {
            0
        };
        let phase = self.clock.rem_euclid(period) / period;
        DriftTick { reset: code, cycle: (now / 2.0).floor() as f32, mix: (1.0 - 2.0 * phase).abs() as f32 }
    }
}
