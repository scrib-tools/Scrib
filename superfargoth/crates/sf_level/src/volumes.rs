//! Water in closed shapes at any height, and dry rooms in water (spec `docs/specs/water-volumes.md`): a pool on a roof, a chute, a
//! room on the sea's floor. The host gives them to its water; the level's objects are the walls and floors round them.

use glam::Vec3;
use serde::{Deserialize, Serialize};

/// One closed shape, metres.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelVolume {
    /// Unique among the level's `volumes` and `dry`.
    pub name: String,
    pub shape: VolumeForm,
    /// Where the shape's own origin is ([`VolumeForm`]).
    pub at: Vec3,
    /// Degrees about +y.
    #[serde(default)]
    pub yaw: f32,
    /// Degrees by which the end toward -z is raised, before `yaw`.
    #[serde(default)]
    pub pitch: f32,
    /// How the water runs along the shape's own axes, m/s. Nothing in a dry room.
    #[serde(default)]
    pub current: Vec3,
    /// Where a volume's surface lies under other water, the higher priority still answers.
    #[serde(default)]
    pub priority: i32,
}

/// The shapes a volume can have.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum VolumeForm {
    /// Width, height, depth; the origin is the middle of its bottom.
    Box { size: Vec3 },
    /// Water whose surface rises toward -z, as a `Ramp` does: `rise` over `run`, `depth` metres deep. The origin is the middle
    /// of its footprint at the height of the lower end's surface.
    Slope { width: f32, run: f32, rise: f32, depth: f32 },
    /// A round pipe that lies along z; the origin is its middle.
    Pipe { radius: f32, length: f32 },
    /// Any mesh about the origin: closed, or an open sheet (the surface) with a `depth`.
    Mesh {
        points: Vec<Vec3>,
        triangles: Vec<[u32; 3]>,
        #[serde(default)]
        depth: Option<f32>,
    },
}

impl LevelVolume {
    pub(crate) fn problem(&self) -> Option<&'static str> {
        let above_0 = |v: &[f32]| v.iter().all(|v| v.is_finite() && *v > 0.0);
        let sized = match &self.shape {
            VolumeForm::Box { size } => above_0(&size.to_array()),
            VolumeForm::Slope { width, run, rise, depth } => above_0(&[*width, *run, *depth]) && rise.is_finite(),
            VolumeForm::Pipe { radius, length } => above_0(&[*radius, *length]),
            VolumeForm::Mesh { points, triangles, depth } => !points.is_empty() && !triangles.is_empty() && depth.is_none_or(|d| above_0(&[d])),
        };
        if self.name.trim().is_empty() {
            Some("needs a name")
        } else if !sized {
            Some("needs a shape with every size > 0")
        } else if !(self.at.is_finite() && self.yaw.is_finite() && self.pitch.is_finite() && self.current.is_finite()) {
            Some("place, turn and current must be finite")
        } else {
            None
        }
    }
}
