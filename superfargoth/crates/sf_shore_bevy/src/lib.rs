//! The simulated shore on the GPU (`superfargoth/docs/specs/shore-sim.md`): a port of [Swash](https://github.com/Zicore/swash)
//! at commit `339d120` (ported from `3ff9796`, synced 2026-12-19; MIT, Copyright (c) 2026 Zicore; `superfargoth/THIRD_PARTY_NOTICES.md` "Swash"). The shallow-water
//! solver (`src/sim/water.wgsl`, `src/ocean/seaSample.ts`), the sand solver (`src/sim/sand/*`) and the spray
//! (`src/render/spray/*`) in WESL, their render-world compute passes and the ledger readback; the drawn water, sand
//! material and the rest come with the following slices.
//!
//! - [`gpu`]: the water solver's raw-`wgpu` resources and encode, shared by the render world and the headless GPU tests;
//! - [`sand`]: the sand solver's raw-`wgpu` resources and encode (S4a);
//! - [`spray`]: the spray's pools, landing map and draw passes (S5);
//! - [`ShorePlugin`]: registers the `shore.*` tunables and shaders, plans each frame in the main world (`sf_shore`),
//!   encodes the passes in the render world (`RenderGraph`, after `Begin`), and reads the ledger's words 4 and 5 back
//!   through `bevy_render::gpu_readback`.

// A verbatim port of Swash's WGSL and its porting rules: f32 counts and casts, single-letter names, exact literals.
#![allow(
    clippy::many_single_char_names,
    clippy::similar_names,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::float_cmp,
    clippy::excessive_precision,
    clippy::doc_markdown
)]

pub mod gpu;
mod audio;
mod bed;
mod ground_window;
mod level_map;
mod render;
pub mod sand;
pub mod spray;
mod window;
mod window_work;

pub use render::{ShoreCoast, ShoreHeldWater, ShoreLevel, ShoreMeasured, ShorePlugin, ShoreRim, ShoreSectors, ShoreSpray, ShoreSprayLight, ShoreSquare};

#[cfg(test)]
mod bed_tests;
#[cfg(test)]
mod gpu_tests;
#[cfg(test)]
mod join_tests;
#[cfg(test)]
mod level_map_tests;
#[cfg(test)]
mod motion_tests;
#[cfg(test)]
mod sea_drive_tests;
#[cfg(test)]
mod render_tests;
#[cfg(test)]
mod sand_tests;
#[cfg(test)]
mod seam_probe_tests;
#[cfg(test)]
mod shader_tests;
#[cfg(test)]
mod spray_tests;
#[cfg(test)]
mod walk_tests;
#[cfg(test)]
mod window_work_tests;
