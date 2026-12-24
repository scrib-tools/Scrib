//! The simulated shore, Bevy-free part (`superfargoth/docs/specs/shore-sim.md`).
//!
//! A port of [Swash](https://github.com/Zicore/swash) at commit `339d120` (ported from `3ff9796`, synced 2026-12-19; MIT, Copyright (c) 2026 Zicore;
//! `superfargoth/THIRD_PARTY_NOTICES.md` "Swash"): a shallow-water solver on a square of a beach with surf, foam carried by
//! the flow and the swell that drives its rim. This crate holds what the GPU side and the tests need on the CPU:
//!
//! - [`swell`]: the twelve swell components of `src/ocean/longwaves.ts` (`LongWaves.set`, `pack`, `elevation`), with the
//!   square's measured rim depth in place of Swash's `SHELF_DEPTH`;
//! - [`sea`]: the CPU twin of `sea_at` (`src/ocean/seaSample.ts`), the one function of the rim and the open sea;
//! - [`step`]: the solver's time step rule and drift clock (`src/sim/Water.ts:325-365`);
//! - [`frame`]: where the square lies on a level, its local frame (Swash's: open sea towards -Z) and the depths measured
//!   from the level's bed;
//! - [`tunables`]: the `shore.*` tunables and [`ShoreSettings`] read from them.
//!
//! Swash's world numbers that differ per level (`DOMAIN_SIZE`, `SHELF_DEPTH`, `FAR_DEPTH`, `src/app/contracts.ts:7-15`)
//! are fields of [`frame::ShorePlacement`] here; the shaders get them as uniforms.

// A verbatim port keeps Swash's one-letter names (k, q, z, ...) so each line can be checked against its source, and its
// small counts (grids of 64..720, 12 components) as floats; its literals (6.2831853, 19.7392088) stay as written; f64 to
// f32 is the GPU's precision by design; the drift clock compares whole floors; docs quote Swash's identifiers as written.
#![allow(
    clippy::many_single_char_names,
    clippy::cast_precision_loss,
    clippy::similar_names,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::float_cmp,
    clippy::approx_constant,
    clippy::excessive_precision,
    clippy::doc_markdown,
    clippy::manual_midpoint
)]

pub mod frame;
pub mod level;
pub mod params;
pub mod plan;
pub mod rim;
pub mod sand;
pub mod sea;
pub mod solids;
pub mod splash;
pub mod step;
pub mod strip;
pub mod surface;
pub mod swell;
pub mod tunables;
pub mod window;

pub use frame::{ShoreFrame, ShorePlacement};
pub use level::{ShoreSetup, solver_cells};
pub use params::{IMPULSES_SIZE, MAX_SUBSTEPS, SOURCES_SIZE, SWELL_PARAMS_SIZE, SwellParams, WATER_PARAMS_SIZE, WaterParams};
pub use plan::{FramePlan, PlanInput, ShorePlanner, swell_for, swell_from_sea};
pub use rim::{DRY, HELD, Outside, RimTargets, SEA, SHARE_TEXELS};
pub use sand::{SAND_PARAMS_SIZE, SAND_WORLD_LOCAL, SandParams, SandSettings};
pub use sea::{SeaSample, SeaShape};
pub use solids::{CLEAR, SolidMap};
pub use strip::{StripFill, strip_fill, strip_fill_objects, strip_fill_with};
pub use surface::{
    READBACK_FRAME_BYTES, SURFACE_MIPS, ShoreSurface, decode_readback_frame, encode_readback_frame, f16_to_f32, readback_bytes, readback_mip,
    readback_row_bytes, readback_side, readback_total_bytes,
};
pub use step::{DriftClock, TimeStep};
pub use swell::{LongWaves, RimSea, SeaDrive, SeaState, Swell};
/// The open sea's spectrum types the rim's swell is built from ([`LongWaves::from_spectrum`]).
pub use sf_water::{Cascades, SpectrumParams};
pub use tunables::{LookSettings, ShoreSettings, TUNABLES};
pub use window::{CoastProbe, LevelCoast, ShoreHost, ShoreWindow, Shift, TerrainCoast, WindowFrame, WindowState, entering_axis, entering_rects, shift_quantum};

/// Gravity, m/s^2 (Swash `GRAVITY`, `src/app/contracts.ts:8`). // tunables: const (a physical constant)
pub const GRAVITY: f64 = 9.81;

#[cfg(test)]
mod rim_tests;
#[cfg(test)]
mod splash_tests;
#[cfg(test)]
mod surface_tests;
#[cfg(test)]
mod swell_tests;

#[cfg(test)]
mod sea_join_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod window_tests;
