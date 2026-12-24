//! A temporal upscaler for every GPU: AMD FSR 3.1.4 as WGSL compute shaders on wgpu, no vendor library
//! (`docs/specs/upscaler.md`). Knows wgpu only; the Bevy side is a crate of its own.
//!
//! - [`FsrUpscaler`]: one view at one pair of resolutions. The shaders and AMD's host code are the crate `sp-fidelity`,
//!   `backend.rs` runs them on wgpu.
//! - [`size`]: which resolution, jitter and mip bias belong to an output size and a quality.

mod backend;
mod fsr;
pub mod size;

pub use fsr::{ExposureSource, FsrUpscaler, UpscaleError, UpscaleInputs, required_features};
