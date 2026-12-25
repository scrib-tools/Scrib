//! `SurfaceUniform`: the per-view surface weather parameters, uploaded as a flat array of
//! `vec4<u32>` slots (f32/i32 bit-cast, as the terrain's params), so Rust and WGSL can't drift on
//! padding. Slot order matches `struct SurfaceUniform` in `layer.wesl`.

use bevy_ecs::prelude::*;
use bevy_math::{IVec4, Mat4, Vec4};
use sf_surface::view::DebugView;

/// Slots: the shelter matrix (4 columns), window, cells, shelter, misc, time, canopy, cover (snow,
/// ash), cover UV at the origin, the trail ring's placement (W6a), the far shelter level (SW-5e:
/// its matrix, its `shelter` and `canopy`), sky visibility (gi.md O1), puddles (BG-296), the shaped prints' ring (foot-shapes.md).
pub const U_SHELTER_CLIP: usize = 0;
pub const U_WINDOW: usize = 4;
pub const U_CELLS: usize = 5;
pub const U_SHELTER: usize = 6;
pub const U_MISC: usize = 7;
pub const U_TIME: usize = 8;
pub const U_CANOPY: usize = 9;
pub const U_COVER: usize = 10;
pub const U_COVER_UV: usize = 12;
pub const U_TRAIL: usize = 13;
pub const U_TRAIL_CELLS: usize = 14;
pub const U_TRAIL_PREV: usize = 15;
pub const U_TRAIL_PREV_CELLS: usize = 16;
pub const U_FAR_CLIP: usize = 17; // tunables: const (layout: uniform slot index)
pub const U_FAR_SHELTER: usize = 21; // tunables: const (layout: uniform slot index)
pub const U_FAR_CANOPY: usize = 22; // tunables: const (layout: uniform slot index)
pub const U_SKY: usize = 23; // tunables: const (layout: uniform slot index)
pub const U_PUDDLE: usize = 24; // tunables: const (layout: uniform slot index)
pub const U_PRINT: usize = 25; // tunables: const (layout: uniform slot index)
pub const U_PRINT_CELLS: usize = 26; // tunables: const (layout: uniform slot index)
/// Moss (moss.md, `crate::moss`), five slots.
pub const U_MOSS: usize = 27; // tunables: const (layout: uniform slot index)
pub const U_SLOTS: usize = 32;

/// Layer flags (`misc.x`): which channels are non-zero anywhere in the cell window.
pub const FLAG_WET: u32 = 1;
pub const FLAG_PUDDLE: u32 = 2;
pub const FLAG_SNOW: u32 = 4;
pub const FLAG_ASH: u32 = 8;
/// SW-5c: the raised cover is on (with a snow or ash channel; [`crate::SurfaceSettings::flags`]).
pub const FLAG_RAISE: u32 = 16;
/// Moss is on, its look loaded and some of it in the window (moss.md).
pub const FLAG_MOSS: u32 = 32;

/// The CPU mirror of the uniform (main world), written by the plugin's systems and uploaded
/// when it changes.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct SurfaceUniform {
    /// Render space → shelter clip (reverse Z: 1 at the top plane).
    pub shelter_clip_from_world: Mat4,
    /// xy: render-space X, Z of the window's first cell's min corner; z: 1 / cell (1/m); w: 1
    /// when placed.
    pub window: Vec4,
    /// xy: the first cell's texel (cell mod 128); z: window edge (cells).
    pub cells: IVec4,
    /// x: 1 when the shelter map is valid; y: depth range (m); z: texel (m); w: half extent (m).
    pub shelter: Vec4,
    /// `FLAG_*`.
    pub flags: u32,
    pub debug: DebugView,
    /// The puddle water level's cap (`misc.z`; `surface.puddle.level_cap`, `crate::puddle`).
    pub puddle_level_cap: f32,
    /// x: animation seconds (wrapped at `sf_surface::layer::RIPPLE_TIME_WRAP_S`, still while no
    /// rings show), y: rain at the camera (0..1; puddle rings, W4).
    pub time: Vec4,
    /// x: 1 when the canopy map is valid; y: share of the rain a full leaf canopy lets through;
    /// z: depth below the map centre (m; the exposure pack holds heights over the centre, SW-5);
    /// w: the level's test, 0 the 6-texel tent (near), 1 bilinear (far, SW-5e).
    pub canopy: Vec4,
    /// Per cover channel (snow, ash; `crate::cover::cover_slots`): x 1 / tiling (1/m, 0 = no
    /// layer), y depth (m), z sparkle, w contrast.
    pub cover: [Vec4; 2],
    /// The cover's world-aligned UV at the render origin (W5b; `crate::cover::cover_uv`): xy snow,
    /// zw ash.
    pub cover_uv: Vec4,
    /// The trail ring (W6a; `crate::trail`): xy render X, Z of its first texel's min corner, z 1 /
    /// texel (1/m), w its depth (m; 0 = trails off: the shading ignores the ring).
    pub trail: Vec4,
    /// xy: the first texel's address (world texel mod the ring edge); z: the ring edge (texels).
    pub trail_cells: IVec4,
    /// Last frame's `trail` and `trail_cells` (W6b: the displaced terrain's motion vectors).
    pub trail_prev: Vec4,
    pub trail_prev_cells: IVec4,
    /// The far shelter level (SW-5e; mesh-view binding 49 holds its pack): render space → its
    /// clip, then its `shelter` and `canopy` as the near level's (x 0: no far level).
    pub far_clip_from_world: Mat4,
    pub far_shelter: Vec4,
    pub far_canopy: Vec4,
    /// Sky visibility (gi.md O1; `crate::sky_visibility`): x strength (0: off), y floor, z screen
    /// pixels per result pixel.
    pub sky: Vec4,
    /// Puddles and the ground's film (`crate::puddle`): x hollow depth where the tops start to flood (m),
    /// y pixel size where the relief's waterline is too fine to draw (m), z the film's share on terrain.
    pub puddle: Vec4,
    /// The fine ring of shaped prints (`crate::prints`), as `trail` and `trail_cells` (w unused); all 0: none
    /// near.
    pub print: Vec4,
    pub print_cells: IVec4,
    /// Moss (`crate::moss`; all 0: off): x 1 / tiling, y the ground's share, z contrast; the look's UV at the render
    /// origin (xyz); the patch noise's (xyz) and w 1 / its tile; amount, threshold, side share, leaf gain; x, y the
    /// X, Z of the shady side.
    pub moss: [Vec4; 5],
}

impl Default for SurfaceUniform {
    fn default() -> Self {
        Self {
            shelter_clip_from_world: Mat4::IDENTITY,
            window: Vec4::ZERO,
            cells: IVec4::ZERO,
            shelter: Vec4::ZERO,
            flags: 0,
            debug: DebugView::Off,
            puddle_level_cap: sf_surface::layer::PUDDLE_LEVEL_CAP,
            time: Vec4::ZERO,
            canopy: Vec4::ZERO,
            cover: [Vec4::ZERO; 2],
            cover_uv: Vec4::ZERO,
            trail: Vec4::ZERO,
            trail_cells: IVec4::ZERO,
            trail_prev: Vec4::ZERO,
            trail_prev_cells: IVec4::ZERO,
            far_clip_from_world: Mat4::IDENTITY,
            far_shelter: Vec4::ZERO,
            far_canopy: Vec4::ZERO,
            sky: Vec4::ZERO,
            puddle: crate::puddle::PuddleSettings::default().slot(),
            print: Vec4::ZERO,
            print_cells: IVec4::ZERO,
            moss: [Vec4::ZERO; 5],
        }
    }
}

impl SurfaceUniform {
    /// Layer flags from the window's per-channel maxima (R wet, G puddle, B snow, A ash).
    pub fn flags_of(max: [u8; 4]) -> u32 {
        [FLAG_WET, FLAG_PUDDLE, FLAG_SNOW, FLAG_ASH]
            .iter()
            .zip(max)
            .filter(|(_, m)| *m > 0)
            .fold(0, |f, (b, _)| f | b)
    }

    #[allow(clippy::cast_sign_loss)]
    pub fn slots(&self) -> [[u32; 4]; U_SLOTS] {
        let f = |v: Vec4| v.to_array().map(f32::to_bits);
        let m = self.shelter_clip_from_world;
        let mut s = [[0; 4]; U_SLOTS];
        for c in 0..4 {
            s[U_SHELTER_CLIP + c] = f(m.col(c));
        }
        s[U_WINDOW] = f(self.window);
        s[U_CELLS] = self.cells.to_array().map(|v| v as u32);
        s[U_SHELTER] = f(self.shelter);
        s[U_MISC] = [self.flags, self.debug as u32, self.puddle_level_cap.to_bits(), 0];
        s[U_TIME] = f(self.time);
        s[U_CANOPY] = f(self.canopy);
        s[U_COVER] = f(self.cover[0]);
        s[U_COVER + 1] = f(self.cover[1]);
        s[U_COVER_UV] = f(self.cover_uv);
        s[U_TRAIL] = f(self.trail);
        s[U_TRAIL_CELLS] = self.trail_cells.to_array().map(|v| v as u32);
        s[U_TRAIL_PREV] = f(self.trail_prev);
        s[U_TRAIL_PREV_CELLS] = self.trail_prev_cells.to_array().map(|v| v as u32);
        for c in 0..4 {
            s[U_FAR_CLIP + c] = f(self.far_clip_from_world.col(c));
        }
        s[U_FAR_SHELTER] = f(self.far_shelter);
        s[U_FAR_CANOPY] = f(self.far_canopy);
        s[U_SKY] = f(self.sky);
        s[U_PUDDLE] = f(self.puddle);
        s[U_PRINT] = f(self.print);
        s[U_PRINT_CELLS] = self.print_cells.to_array().map(|v| v as u32);
        for (i, v) in self.moss.iter().enumerate() {
            s[U_MOSS + i] = f(*v);
        }
        s
    }
}
