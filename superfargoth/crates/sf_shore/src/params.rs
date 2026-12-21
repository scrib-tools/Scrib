//! The solver's uniform layouts as the GPU expects them (`src/gpu/struct.ts` at `3ff9796`, `src/sim/Water.ts:71-76`,
//! `src/ocean/longwaves.ts:184-196`, and the `world` field of `shore-sim.md` "S1b design" decision 2).
//!
//! `WaterParams` is Swash's 64 B struct: sixteen 4-byte fields in `Water.ts:71-76` order (no vectors, so the WGSL
//! uniform layout is plain sequential). `SwellParams` is `LongWaves.pack`'s `wave[12]` + `amp[12]` + `heading` (400 B)
//! followed by our `origin` vec2f (the grid's centre in the window's anchored local frame, D2) and `world` vec4f
//! (domain, shelf, far, 0): heading at 384, origin at 392, world at 400, 416 B. `Impulses` (784 B) and `Sources`
//! (528 B) are bound zero with count 0 (decision 3).

use crate::sea::SeaShape;
use crate::swell::{SWELL_COUNT, SeaState};
use crate::GRAVITY;

/// `WaterParams` size, bytes (`Water.ts:71-76`, plus our `riverRim` field (J3) and the stones' wetting and the fronts' reach,
/// padded to 96).
pub const WATER_PARAMS_SIZE: usize = 96; // tunables: const (layout: uniform size in bytes)
/// `SwellParams` size, bytes (decision 2).
pub const SWELL_PARAMS_SIZE: usize = 416; // tunables: const (layout: uniform size in bytes)
/// `Impulses` size, bytes: `array<vec4f, 24 * 2>` + count, 16-aligned (`Water.ts:22`).
pub const IMPULSES_SIZE: usize = 784; // tunables: const (layout: uniform size in bytes)
/// `Sources` size, bytes: `array<vec4f, 16 * 2>` + count, 16-aligned (`Water.ts:51`).
pub const SOURCES_SIZE: usize = 528; // tunables: const (layout: uniform size in bytes)
/// Most substeps a frame's buffers hold (the upper end of `shore.max_steps`, range 1..40).
pub const MAX_SUBSTEPS: u32 = 40; // tunables: const (capacity: the frame buffers hold this many substeps)

/// One substep's `WaterParams` (`Water.ts:71-76`, `Water.ts:368-371`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterParams {
    pub dt: f32,
    pub dx: f32,
    pub time: f32,
    pub frame_dt: f32,
    pub sea_level: f32,
    pub g: f32,
    pub manning: f32,
    pub calm: f32,
    pub rim: f32,
    pub swell_gain: f32,
    pub foam_gain: f32,
    pub foam_life: f32,
    pub drift_reset: u32,
    pub reset: u32,
    pub drift_cycle: f32,
    pub seep: f32,
    /// Width of the held-water rim (`shore.join.river_rim`, J3), m: Swash's 64 B struct plus our field, padded to
    /// 80 B (WGSL uniform layout).
    pub river_rim: f32,
    /// Water depth in a stone's cell that wets it, m (`shore.stone.wet_depth`, `damp` in `shore_surf.wesl`).
    pub damp_wet: f32,
    /// Wetness above 1 while water runs over a stone (`shore.stone.film`).
    pub damp_film: f32,
    /// Wetness a stone's cell hands to its neighbours less this much (`shore.stone.spread`).
    pub damp_spread: f32,
    /// Seconds the film of running water takes to leave a stone (`shore.stone.film_time`).
    pub damp_film_time: f32,
    /// Seconds a soaked stone takes to dry (`shore.stone.dry_time`).
    pub damp_dry: f32,
    /// The widest face of a front, m (`shore.front.reach`).
    pub front_reach: f32,
}

fn put_f32(out: &mut [u8], at: usize, x: f32) {
    out[at..at + 4].copy_from_slice(&x.to_le_bytes());
}

impl WaterParams {
    /// Bytes in `WaterParams` WGSL order (uniform layout: sequential 4-byte fields).
    #[must_use]
    pub fn to_bytes(&self) -> [u8; WATER_PARAMS_SIZE] {
        let mut out = [0u8; WATER_PARAMS_SIZE];
        put_f32(&mut out, 0, self.dt);
        put_f32(&mut out, 4, self.dx);
        put_f32(&mut out, 8, self.time);
        put_f32(&mut out, 12, self.frame_dt);
        put_f32(&mut out, 16, self.sea_level);
        put_f32(&mut out, 20, self.g);
        put_f32(&mut out, 24, self.manning);
        put_f32(&mut out, 28, self.calm);
        put_f32(&mut out, 32, self.rim);
        put_f32(&mut out, 36, self.swell_gain);
        put_f32(&mut out, 40, self.foam_gain);
        put_f32(&mut out, 44, self.foam_life);
        out[48..52].copy_from_slice(&self.drift_reset.to_le_bytes());
        out[52..56].copy_from_slice(&self.reset.to_le_bytes());
        put_f32(&mut out, 56, self.drift_cycle);
        put_f32(&mut out, 60, self.seep);
        // J3: the held-water rim's sponge width, the stones' wetting and the fronts' reach, then one pad float to the 96 B
        // uniform struct size.
        put_f32(&mut out, 64, self.river_rim);
        put_f32(&mut out, 68, self.damp_wet);
        put_f32(&mut out, 72, self.damp_film);
        put_f32(&mut out, 76, self.damp_spread);
        put_f32(&mut out, 80, self.damp_film_time);
        put_f32(&mut out, 84, self.damp_dry);
        put_f32(&mut out, 88, self.front_reach);
        out
    }
}

/// One substep's `SwellParams`: `LongWaves.pack` plus our world numbers (`SwellParams` in `shore-sim.md` decision 2).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SwellParams {
    /// Per component kx, kz, omega, phase.
    pub wave: [[f32; 4]; SWELL_COUNT],
    /// Per component amplitude times gain, velocity factor c/h, direction x and z.
    pub amp: [[f32; 4]; SWELL_COUNT],
    /// Travel direction x, z.
    pub heading: [f32; 2],
    /// The grid's centre in the window's anchored local frame, metres (`shore-sim.md` "The window"): the swell
    /// phases and `sea_at` stay anchored while the grid moves under them (D2; zero for a square at its anchor).
    pub origin: [f32; 2],
    /// Domain size, shelf depth, far depth (our addition; Swash's `WORLD_WGSL`), the components' breaking reach
    /// (`SeaState::reach`).
    pub world: [f32; 4],
}

impl SwellParams {
    /// The uniform for `state` on a square of `shape`.
    #[must_use]
    pub fn new(state: &SeaState, shape: SeaShape) -> Self {
        Self { wave: state.wave, amp: state.amp, heading: state.heading, origin: [0.0, 0.0], world: [shape.domain, shape.shelf, shape.far, state.reach] }
    }

    /// The same with the grid's centre at `origin` metres in the window's anchored local frame.
    #[must_use]
    pub fn with_origin(mut self, origin: [f32; 2]) -> Self {
        self.origin = origin;
        self
    }

    /// Bytes in `struct SwellParams` WGSL layout: wave 0..192, amp 192..384, heading 384..392, origin 392..400,
    /// world 400..416.
    #[must_use]
    pub fn to_bytes(&self) -> [u8; SWELL_PARAMS_SIZE] {
        let mut out = [0u8; SWELL_PARAMS_SIZE];
        for (i, v) in self.wave.iter().enumerate() {
            for (j, x) in v.iter().enumerate() {
                let at = i * 16 + j * 4;
                out[at..at + 4].copy_from_slice(&x.to_le_bytes());
            }
        }
        for (i, v) in self.amp.iter().enumerate() {
            for (j, x) in v.iter().enumerate() {
                let at = 192 + i * 16 + j * 4;
                out[at..at + 4].copy_from_slice(&x.to_le_bytes());
            }
        }
        for (j, x) in self.heading.iter().enumerate() {
            let at = 384 + j * 4;
            out[at..at + 4].copy_from_slice(&x.to_le_bytes());
        }
        for (j, x) in self.origin.iter().enumerate() {
            let at = 392 + j * 4;
            out[at..at + 4].copy_from_slice(&x.to_le_bytes());
        }
        for (j, x) in self.world.iter().enumerate() {
            let at = 400 + j * 4;
            out[at..at + 4].copy_from_slice(&x.to_le_bytes());
        }
        out
    }
}

/// Gravity as `WaterParams.g` carries it (`GRAVITY`, `contracts.ts:8`).
#[must_use]
pub fn gravity() -> f32 {
    GRAVITY as f32
}
