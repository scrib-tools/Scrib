//! The simulated shore, Bevy-free part (`superfargoth/docs/specs/shore-sim.md`).
//!
//! A port of [Swash](https://github.com/Zicore/swash) at commit `3ff9796` (MIT, Copyright (c) 2026 Zicore;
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
pub mod sea;
pub mod step;
pub mod swell;
pub mod tunables;

pub use frame::{ShoreFrame, ShorePlacement};
pub use sea::{SeaSample, SeaShape};
pub use step::{DriftClock, TimeStep};
pub use swell::{LongWaves, SeaState, Swell};
pub use tunables::{ShoreSettings, TUNABLES};

/// Gravity, m/s^2 (Swash `GRAVITY`, `src/app/contracts.ts:8`). // tunables: const (a physical constant)
pub const GRAVITY: f64 = 9.81;

#[cfg(test)]
mod tests;
