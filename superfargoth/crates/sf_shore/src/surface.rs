//! The CPU surface and flow read back from the solver for [`sf_water::WaterQuery`] (`shore-sim.md` S3c, B1; water-look
//! doc §1, §5): adapted from Swash `src/render/underwater/Medium.ts` (`probe` + `measure`, `:57-64`) and
//! `medium.wgsl:76-101` at `339d120` (MIT), whose readback carries the level, the depth (`water`) and the tilt at the
//! eye; here every texel of a coarse `surface` mip (`rg32float`: level, depth; `Water.ts:172-199`) and of a coarse
//! `flow` mip (`rgba16float`: depth-averaged velocity xy, `sim/surf.wgsl:204`) comes back as a bilinear field in the
//! square's local frame. The mip's height follows the wet cells through Swash's `front_coarse` (`sim/surf.wgsl:756-760`),
//! the same reduced surface the mesh samples far away.
//!
//! The readback buffer carries its own window frame in its last 32 bytes ([`encode_readback_frame`]): the copies and
//! the frame words are written in one solve, so a move between readback and use is exact (B1).

use glam::{DVec2, Vec2, Vec3};
use sf_water::SimSample;

use crate::frame::ShoreFrame;

/// The solver's `surface` and `flow` textures have six mips (`sf_shore_bevy::gpu::SolverGpu::new`; `Water.ts:172-199`).
pub const SURFACE_MIPS: u32 = 6;

/// Size of the window frame trailer of the readback buffer, bytes: 8 little-endian f32 words.
pub const READBACK_FRAME_BYTES: usize = 32;

/// Mip of the solver's `surface` read back for `texels` per side: the finest mip whose side is at most `texels`,
/// capped at the last mip (`SURFACE_MIPS - 1`).
#[must_use]
pub fn readback_mip(cells: u32, texels: u32) -> u32 {
    let mut mip = 0;
    while mip + 1 < SURFACE_MIPS && (cells >> mip) > texels.max(1) {
        mip += 1;
    }
    mip
}

/// Texels per side of the readback mip.
#[must_use]
pub fn readback_side(cells: u32, mip: u32) -> u32 {
    (cells >> mip).max(1)
}

/// Row stride of the readback buffer, bytes: wgpu's `copy_texture_to_buffer` wants rows a multiple of 256
/// (`COPY_BYTES_PER_ROW_ALIGNMENT`), and both an `rg32float` texel and an `rgba16float` texel are 8 bytes.
#[must_use]
pub fn readback_row_bytes(side: u32) -> u32 {
    (side * 8).next_multiple_of(256)
}

/// Bytes of one map (the `surface` map or the `flow` map) in the readback buffer for a `side` x `side` mip at that
/// stride.
#[must_use]
pub fn readback_bytes(side: u32) -> u64 {
    u64::from(readback_row_bytes(side)) * u64::from(side)
}

/// Bytes of the whole readback buffer: the `surface` map, then the `flow` map at that same offset, then the window
/// frame trailer (B1).
#[must_use]
pub fn readback_total_bytes(side: u32) -> u64 {
    readback_bytes(side) * 2 + READBACK_FRAME_BYTES as u64
}

/// The window frame trailer the render world writes beside the two map copies (B1): `at.x, at.z, size, ex.x, ex.z,
/// ez.x, ez.z`, one reserved word.
#[must_use]
pub fn encode_readback_frame(frame: &ShoreFrame) -> [u8; READBACK_FRAME_BYTES] {
    let words = [
        frame.at.x,
        frame.at.y,
        frame.size,
        frame.ex.x,
        frame.ex.y,
        frame.ez.x,
        frame.ez.y,
        0.0,
    ];
    let mut out = [0u8; READBACK_FRAME_BYTES];
    for (i, w) in words.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }
    out
}

/// Decodes the window frame trailer; `None` when any word is non-finite or the side is not positive.
#[must_use]
pub fn decode_readback_frame(bytes: &[u8]) -> Option<ShoreFrame> {
    let words = bytes.get(..READBACK_FRAME_BYTES)?;
    let word = |k: usize| {
        let v = f32::from_le_bytes(words[k * 4..k * 4 + 4].try_into().ok()?);
        v.is_finite().then_some(v)
    };
    let frame = ShoreFrame {
        at: Vec2::new(word(0)?, word(1)?),
        size: word(2)?,
        ex: Vec2::new(word(3)?, word(4)?),
        ez: Vec2::new(word(5)?, word(6)?),
    };
    (frame.size > 0.0 && frame.ex.length_squared() > 0.25 && frame.ez.length_squared() > 0.25).then_some(frame)
}

/// IEEE half to f32 (`rgba16float` texels of the flow map); a NaN or infinity keeps its non-finite value so the
/// decoder's guard reads it as 0.
#[must_use]
pub fn f16_to_f32(bits: u16) -> f32 {
    let sign = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = i32::from((bits >> 10) & 0x1f);
    let frac = f32::from(bits & 0x3ff);
    match exp {
        0 => sign * frac * 2.0_f32.powi(-24),
        31 => {
            if frac == 0.0 {
                sign * f32::INFINITY
            } else {
                f32::NAN
            }
        }
        _ => sign * (1.0 + frac / 1024.0) * 2.0_f32.powi(exp - 15),
    }
}

/// The simulated surface at one square, as the CPU query reads it: a coarse `surface` mip and the matching `flow`
/// mip decoded from one GPU readback. Build with [`ShoreSurface::from_readback`]; [`sf_water::SimSurface`] samples it
/// in world XZ.
#[derive(Clone, Debug, PartialEq)]
pub struct ShoreSurface {
    /// The square's frame, carried in the readback itself (B1).
    pub frame: ShoreFrame,
    /// World Y of the still sea (`ShoreSetup::sea_level`).
    pub sea_level: f32,
    /// The window's fade 0..1 in the map and the query (1 for a pinned square; the moving window ramps it,
    /// `ShoreWindow::weight`). The readback itself does not carry it; the render world sets it from the frame's
    /// weight when the readback arrives.
    pub fade: f32,
    /// The mip read.
    pub mip: u32,
    /// Texels per side.
    pub side: u32,
    /// Per texel, row-major (j then i): level relative to the still sea, m, and depth, m.
    pub texels: Vec<[f32; 2]>,
    /// Per texel, row-major: depth-averaged flow in the square's local axes (local x, local z), m/s (`flow` xy).
    pub flow: Vec<[f32; 2]>,
}

impl ShoreSurface {
    /// Decodes the readback buffer of mip `mip` (`cells` cells per side): the `surface` map (rows at
    /// [`readback_row_bytes`] stride, each texel `(level, depth)` little-endian f32), the `flow` map at offset
    /// [`readback_bytes`] (each texel four little-endian f16, xy = local flow), and the window frame trailer. A
    /// non-finite word reads as 0, as Swash's ledger guard does (`Water.ts:322-323`). `None` when `bytes` is shorter
    /// than the whole buffer or its frame trailer is invalid.
    #[must_use]
    pub fn from_readback(sea_level: f32, mip: u32, cells: u32, bytes: &[u8]) -> Option<Self> {
        let side = readback_side(cells, mip);
        let row = readback_row_bytes(side) as usize;
        let map = row.checked_mul(side as usize)?;
        let total = map.checked_mul(2)?.checked_add(READBACK_FRAME_BYTES)?;
        if bytes.len() < total {
            return None;
        }
        let frame = decode_readback_frame(&bytes[2 * map..total])?;
        let finite = |v: f32| if v.is_finite() { v } else { 0.0 };
        let word = |base: usize, off: usize| -> Option<f32> {
            Some(f32::from_le_bytes(bytes.get(base + off..base + off + 4)?.try_into().ok()?))
        };
        let half = |base: usize, off: usize| -> Option<f32> {
            Some(f16_to_f32(u16::from_le_bytes(bytes.get(base + off..base + off + 2)?.try_into().ok()?)))
        };
        let mut texels = Vec::with_capacity((side * side) as usize);
        let mut flow = Vec::with_capacity((side * side) as usize);
        for j in 0..side as usize {
            for i in 0..side as usize {
                let off = j * row + i * 8;
                texels.push([finite(word(0, off)?), finite(word(0, off + 4)?)]);
                flow.push([finite(half(map, off)?), finite(half(map, off + 2)?)]);
            }
        }
        Some(Self { frame, sea_level, fade: 1.0, mip, side, texels, flow })
    }

    fn texel(&self, i: u32, j: u32) -> [f32; 2] {
        self.texels[(j * self.side + i) as usize]
    }

    fn flow_texel(&self, i: u32, j: u32) -> [f32; 2] {
        self.flow[(j * self.side + i) as usize]
    }

    /// Bilinear over the texel centres of one map (clamped at the rim), at a point of the square's local frame.
    fn bilinear(&self, local: DVec2, at: impl Fn(u32, u32) -> [f32; 2]) -> [f32; 2] {
        let side = f64::from(self.side);
        let texel = f64::from(self.frame.size) / side;
        let half = f64::from(self.frame.size) * 0.5;
        let fx = ((local.x + half) / texel - 0.5).clamp(0.0, side - 1.0);
        let fz = ((local.y + half) / texel - 0.5).clamp(0.0, side - 1.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (i0, j0) = (fx.floor() as u32, fz.floor() as u32);
        let (i1, j1) = ((i0 + 1).min(self.side - 1), (j0 + 1).min(self.side - 1));
        #[allow(clippy::cast_possible_truncation)]
        let (tx, tz) = ((fx - f64::from(i0)) as f32, (fz - f64::from(j0)) as f32);
        let (a, b, c, d) = (at(i0, j0), at(i1, j0), at(i0, j1), at(i1, j1));
        let mix = |k: usize| (a[k] * (1.0 - tx) + b[k] * tx) * (1.0 - tz) + (c[k] * (1.0 - tx) + d[k] * tx) * tz;
        [mix(0), mix(1)]
    }

    /// `[level, depth]` at a point of the square's local frame.
    fn lookup(&self, local: DVec2) -> [f32; 2] {
        self.bilinear(local, |i, j| self.texel(i, j))
    }

    /// Depth-averaged flow `[local x, local z]` at a point of the square's local frame.
    fn flow_lookup(&self, local: DVec2) -> [f32; 2] {
        self.bilinear(local, |i, j| self.flow_texel(i, j))
    }

    fn level_at(&self, local: DVec2) -> f32 {
        self.lookup(local)[0]
    }

    fn world_of(frame: &ShoreFrame, world_xz: DVec2) -> DVec2 {
        let d = world_xz - DVec2::new(f64::from(frame.at.x), f64::from(frame.at.y));
        let ex = DVec2::new(f64::from(frame.ex.x), f64::from(frame.ex.y));
        let ez = DVec2::new(f64::from(frame.ez.x), f64::from(frame.ez.y));
        DVec2::new(d.dot(ex), d.dot(ez))
    }

    /// The simulated surface at world XZ `world_xz`, `None` outside the square. Height is world Y, depth the water
    /// column (clamped at 0); the normal is the tilt of the bilinear level, a forward difference over 0.02 m as
    /// Swash's `measure` reads it (`medium.wgsl:100`), in the world frame; velocity is the bilinear flow turned from
    /// the square's local axes to world XZ (B1).
    #[must_use]
    pub fn at(&self, world_xz: DVec2) -> Option<SimSample> {
        let half = f64::from(self.frame.size) * 0.5;
        let local = Self::world_of(&self.frame, world_xz);
        if local.x.abs() > half || local.y.abs() > half {
            return None;
        }
        let ex = DVec2::new(f64::from(self.frame.ex.x), f64::from(self.frame.ex.y));
        let ez = DVec2::new(f64::from(self.frame.ez.x), f64::from(self.frame.ez.y));
        let [level, depth] = self.lookup(local);
        let clamp = |p: DVec2| DVec2::new(p.x.clamp(-half, half), p.y.clamp(-half, half));
        let d_l = 0.02_f64;
        let h0 = f64::from(level);
        let tx = (f64::from(self.level_at(clamp(local + DVec2::new(d_l, 0.0)))) - h0) / d_l;
        let tz = (f64::from(self.level_at(clamp(local + DVec2::new(0.0, d_l)))) - h0) / d_l;
        let sx = tx * ex.x + tz * ez.x;
        let sz = tx * ex.y + tz * ez.y;
        #[allow(clippy::cast_possible_truncation)]
        let normal = Vec3::new(-sx as f32, 1.0, -sz as f32).normalize_or(Vec3::Y);
        let [vx, vz] = self.flow_lookup(local);
        #[allow(clippy::cast_possible_truncation)]
        let velocity = Vec3::new(
            (f64::from(vx) * ex.x + f64::from(vz) * ez.x) as f32,
            0.0,
            (f64::from(vx) * ex.y + f64::from(vz) * ez.y) as f32,
        );
        Some(SimSample { height: f64::from(self.sea_level) + h0, depth: depth.max(0.0), normal, velocity })
    }
}

impl sf_water::SimSurface for ShoreSurface {
    fn sample(&self, p: DVec2) -> Option<SimSample> {
        self.at(p)
    }

    /// Swash's `domain_mask` (`src/render/common.wgsl:7-10`) on the square's edge distance `e`: `smoothstep(0.1,
    /// 3.0, e)`, times the window's [`Self::fade`] — the weight the water level map's shore input writes, so the
    /// query blends the readback into the water outside over the same last 3 m of the square.
    fn weight(&self, p: DVec2) -> f32 {
        let half = f64::from(self.frame.size) * 0.5;
        let local = Self::world_of(&self.frame, p);
        let e = half - local.x.abs().max(local.y.abs());
        let t = ((e - 0.1) / 2.9).clamp(0.0, 1.0);
        #[allow(clippy::cast_possible_truncation)]
        {
            (t * t * (3.0 - 2.0 * t) * f64::from(self.fade.max(0.0))) as f32
        }
    }
}
