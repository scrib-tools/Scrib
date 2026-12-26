//! Clothes, armour and hair on a person of any shape (`docs/specs/human-dress.md`): [`bind`] ties a garment to the model's template
//! once, [`wear`] puts bound garments on one person. One made for another body is first laid onto the template ([`lay`](lay())). Off the frame, both.

mod bind;
mod file;
mod lay;
mod plates;
mod shell;
mod surface;
mod wardrobe;
mod wear;

#[cfg(test)]
mod edge_tests;
#[cfg(test)]
mod file_tests;
#[cfg(test)]
mod tests;

pub use bind::{BoundGarment, bind};
pub use file::{GARMENT_MAGIC, GARMENT_VERSION, GarmentFile, GarmentFileError};
pub use lay::{LaySettings, OldPiece, lay};
pub use shell::Shell;
pub use wardrobe::{GarmentRow, Wardrobe, WardrobeError};
pub use wear::{Worn, WornGarment, wear};

use serde::{Deserialize, Serialize};
use sf_model::AlphaMode;

use crate::SurfaceLook;

/// A garment as it sits on the model's template (every weight at 0), in the model's space.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Garment {
    pub name: String,
    pub positions: Vec<[f32; 3]>,
    /// One for each position.
    pub normals: Vec<[f32; 3]>,
    /// One for each position.
    pub uvs: Vec<[f32; 2]>,
    /// Counter-clockwise seen from outside.
    pub triangles: Vec<[u32; 3]>,
    pub look: SurfaceLook,
    /// Groups of the model it lies on; empty: any of them.
    pub over: Vec<String>,
    /// What is worn over what: the higher lies outside.
    pub layer: u8,
    /// What sort of thing it is, for the `flattens` of others.
    pub kind: String,
    /// Sorts of things under it that give way instead of lifting it, and are seen only where it does not cover them.
    pub flattens: Vec<String>,
    /// Pieces that stay stiff, each a list of vertices.
    pub plates: Vec<Vec<u32>>,
    /// Its pictures. Where one lies, the colour of `look` is laid over it.
    pub paints: Vec<Paint>,
    /// For each triangle the number of its paint, none for one of plain colour. Empty: all are plain.
    pub painted: Vec<Option<u16>>,
}

/// A picture on a garment, as a model's [`Material`](sf_model::Material) names it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Paint {
    /// VFS path: a mod's picture of that path takes its place.
    pub picture: String,
    pub alpha: AlphaMode,
    pub double_sided: bool,
}

/// Lengths in metres. The values are in the wardrobe's file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FitSettings {
    /// How far from the skin, or from the garment under it, everything stays at least.
    pub gap: f32,
    /// A point that was farther off than this may come as near as this.
    pub keep: f32,
    /// Skin farther than this under a garment is not cut away: one may see it from below.
    pub cover: f32,
    /// Skin is kept this far inside every open edge.
    pub margin: f32,
    /// How deep something may poke through and still be found.
    pub reach: f32,
    /// From here a point begins to follow its neighbours, and there it does as far as it ever does.
    pub loose: (f32, f32),
    /// The share of its neighbours' movement that the loosest point takes, 0 to 1.
    pub follow: f32,
    /// How often neighbours are asked.
    pub rounds: u32,
    /// How often the guard looks again after it lifted something.
    pub lifts: u32,
}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum FitError {
    #[error("garment {0:?} has nothing to wear")]
    Empty(String),
    #[error("garment {garment:?}: {what} do not belong to its {vertices} vertices")]
    Broken { garment: String, what: &'static str, vertices: usize },
    #[error("garment {garment:?} lies over {group:?}, which this human model does not have")]
    Group { garment: String, group: String },
    #[error("garment {garment:?}, made for another body: {what}")]
    Old { garment: String, what: String },
    #[error("garment {0:?} was bound to another human model")]
    Model(String),
}
