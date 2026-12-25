//! The file of garments that are cut from the body, and how all garments are fitted.

use serde::{Deserialize, Serialize};

use super::{FitError, LaySettings, FitSettings, Garment, Shell, shell::shell};
use crate::{HumanModel, SurfaceLook};

/// [`FitSettings::rounds`] and [`FitSettings::lifts`] of a file.
// tunables: const (a limit of the format: a file that asks for billions would never end)
const MAX_ROUNDS: u32 = 256;

/// The framework's own is [`Wardrobe::PATH`]; a mod's file of that path takes its place.
/// The default, for when there is no file, has no garment.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wardrobe {
    pub fit: FitSettings,
    /// How garments made for another body are laid onto the model.
    pub lay: LaySettings,
    pub garments: Vec<GarmentRow>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GarmentRow {
    pub name: String,
    /// The one model it is cut for; none: any that has the parts it lies over.
    #[serde(default)]
    pub model: Option<String>,
    pub layer: u8,
    /// [`Garment::kind`].
    #[serde(default)]
    pub kind: String,
    /// [`Garment::flattens`].
    #[serde(default)]
    pub flattens: Vec<String>,
    pub look: SurfaceLook,
    pub shell: Shell,
}

#[derive(Debug, thiserror::Error)]
pub enum WardrobeError {
    #[error(transparent)]
    Missing(#[from] std::io::Error),
    #[error("framework/human/wardrobe.ron: {0}")]
    Text(#[from] ron::error::SpannedError),
    #[error("framework/human/wardrobe.ron: {0}")]
    Number(&'static str),
    #[error("framework/human/wardrobe.ron: colour and roughness of {0:?} go from 0 to 1")]
    Look(String),
}

impl Wardrobe {
    /// In the VFS and in [`sf_base::FRAMEWORK`].
    pub const PATH: &str = "framework/human/wardrobe.ron";

    pub fn parse(text: &str) -> Result<Self, WardrobeError> {
        let out: Self = ron::from_str(text)?;
        let f = &out.fit;
        let lengths = [f.gap, f.keep, f.cover, f.margin, f.reach, f.loose.0, f.loose.1, f.follow];
        if lengths.iter().any(|l| !l.is_finite() || *l < 0.0) || f.reach == 0.0 {
            return Err(WardrobeError::Number("the lengths of `fit` are numbers from 0, and `reach` is more than 0"));
        }
        if f.rounds > MAX_ROUNDS || f.lifts > MAX_ROUNDS {
            return Err(WardrobeError::Number("`rounds` and `lifts` go to 256 at most"));
        }
        if let Some(row) = out.garments.iter().find(|g| !g.look.in_bounds()) {
            return Err(WardrobeError::Look(row.name.clone()));
        }
        let l = &out.lay;
        if ![l.size.0, l.size.1, l.short, l.crease].iter().all(|n| n.is_finite() && *n > 0.0) || l.size.0 > l.size.1 {
            return Err(WardrobeError::Number("the numbers of `lay` are more than 0, and `size` goes from small to large"));
        }
        Ok(out)
    }

    /// The framework's own file from disk. A game reads [`Self::PATH`] through its VFS.
    pub fn framework() -> Result<Self, WardrobeError> {
        Self::parse(&sf_base::FRAMEWORK.read(Self::PATH)?)
    }

    /// The garments called `name` for this model, made. None: there is no such row.
    #[must_use]
    pub fn garment(&self, model: &HumanModel, name: &str) -> Option<Result<Garment, FitError>> {
        let row = self.garments.iter().find(|g| g.name == name && g.model.as_ref().is_none_or(|m| *m == model.name))?;
        Some(shell(model, row))
    }
}
