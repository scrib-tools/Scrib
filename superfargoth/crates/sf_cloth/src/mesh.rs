//! A made mesh for a kind with a size ([`ClothMesh`]), and how far a cloth reaches ([`reach`]).

use crate::{BendSettings, ClothKind, ClothParams, Hold};

/// A flat grid, front towards +Z, its corner (0, 0) at the origin: +X across, -Y down. Plain lists, one entry a vertex.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClothMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    /// Cloth space: `u`, `v`, metres off the sheet. What the bend is asked with.
    pub cloth: Vec<[f32; 3]>,
    /// Triangles, counter-clockwise from the front.
    pub indices: Vec<u32>,
    /// Cells across and down.
    pub cells: [u32; 2],
}

/// Fewest cells along a side.
const MIN_CELLS: f32 = 4.0; // tunables: const (a bent sheet needs a few)

/// Cells across and down that a cloth of `kind` and `size` needs for its shortest wave.
pub(crate) fn cells(kind: &ClothKind, size: (f32, f32), settings: &BendSettings) -> [u32; 2] {
    let cell = ClothParams::new(kind, size, settings).shortest_wave_m() / settings.cells_per_wave;
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, reason = "a few to a few hundred")]
    [size.0, size.1].map(|length| (length / cell).ceil().clamp(MIN_CELLS, (settings.max_cells as f32).max(MIN_CELLS)) as u32)
}

impl ClothMesh {
    /// The mesh of `kind`, fine enough for its shortest wave; none for a kind without a size.
    #[must_use]
    pub fn new(kind: &ClothKind, settings: &BendSettings) -> Option<Self> {
        let size = kind.size_m?;
        Some(Self::grid(size, cells(kind, size, settings)))
    }

    /// A grid of `cells` across and down.
    #[must_use]
    pub fn grid(size_m: (f32, f32), cells: [u32; 2]) -> Self {
        let mut mesh = Self { cells, ..Self::default() };
        #[expect(clippy::cast_precision_loss, reason = "a few hundred at most")]
        let share = |i: u32, n: u32| i as f32 / n as f32;
        for j in 0..=cells[1] {
            for i in 0..=cells[0] {
                let (u, v) = (share(i, cells[0]), share(j, cells[1]));
                mesh.positions.push([u * size_m.0, -v * size_m.1, 0.0]);
                mesh.normals.push([0.0, 0.0, 1.0]);
                mesh.uvs.push([u, v]);
                mesh.cloth.push([u, v, 0.0]);
            }
        }
        let row = cells[0] + 1;
        for j in 0..cells[1] {
            for i in 0..cells[0] {
                let (a, below) = (j * row + i, (j + 1) * row + i);
                mesh.indices.extend([a, below, a + 1, a + 1, below, below + 1]);
            }
        }
        mesh
    }
}

/// A ball no part of the cloth ever leaves, whatever the wind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    /// Its middle, in cloth space on the flat sheet: metres along the width and the drop from the corner (0, 0).
    pub center_m: (f32, f32),
    /// Metres. Vertices off the sheet need their offset on top.
    pub radius_m: f32,
}

/// How far a cloth of `kind` and `size_m` reaches.
#[must_use]
pub fn reach(kind: &ClothKind, size_m: (f32, f32), settings: &BendSettings) -> Reach {
    let (w, h) = size_m;
    match kind.held.hold().unwrap_or(Hold::Top) {
        Hold::Left => Reach { center_m: (0.0, 0.5 * h), radius_m: 0.5 * h + w },
        Hold::Right => Reach { center_m: (w, 0.5 * h), radius_m: 0.5 * h + w },
        Hold::Top => Reach { center_m: (0.5 * w, 0.0), radius_m: 0.5 * w + h },
        Hold::Tight => {
            let deep = ClothParams::new(kind, size_m, settings).deepest();
            Reach { center_m: (0.5 * w, 0.5 * h), radius_m: (0.25 * (w * w + h * h) + deep * deep).sqrt() }
        }
    }
}
