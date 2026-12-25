//! What a file says about drawing a human: which expressions stay live, and each surface's colour and roughness.

use serde::{Deserialize, Serialize};

/// The framework's own is [`HumanLook::PATH`]; a mod's file of that path takes its place.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HumanLook {
    /// Expressions (shapes, or mixes of them) that can move while the person is shown. The others are summed once.
    pub live: Vec<String>,
    /// By the name of the model's surface.
    pub surfaces: Vec<(String, SurfaceLook)>,
    /// Any surface that is not named.
    pub other: SurfaceLook,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfaceLook {
    /// Linear red, green, blue.
    pub color: [f32; 3],
    /// 0 a mirror, 1 dull.
    pub roughness: f32,
    /// How it answers to light: a name of the host's looks for skin, eyes and hair; none: as any other thing.
    #[serde(default)]
    pub light: Option<String>,
    /// Not drawn: it lies behind another surface.
    #[serde(default)]
    pub hidden: bool,
    /// Skin: a person of a people has their own colour here instead of `color`.
    #[serde(default)]
    pub toned: bool,
}

impl SurfaceLook {
    /// Colour and roughness go from 0 to 1.
    pub(crate) fn in_bounds(&self) -> bool {
        self.color.iter().chain([&self.roughness]).all(|v| (0.0..=1.0).contains(v))
    }
}

impl Default for SurfaceLook {
    /// A plain grey, for when there is no file.
    fn default() -> Self {
        Self { color: [0.5; 3], roughness: 0.5, light: None, hidden: false, toned: false } // tunables: const (stand-in for a missing file; the values are in the file)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LookError {
    #[error(transparent)]
    Missing(#[from] std::io::Error),
    #[error("framework/human/human.ron: {0}")]
    Text(#[from] ron::error::SpannedError),
    #[error("framework/human/human.ron: colour and roughness of {0:?} go from 0 to 1")]
    Number(String),
}

impl HumanLook {
    /// In the VFS and in [`sf_base::FRAMEWORK`].
    pub const PATH: &str = "framework/human/human.ron";

    pub fn parse(text: &str) -> Result<Self, LookError> {
        let look: Self = ron::from_str(text)?;
        let named = look.surfaces.iter().map(|(name, s)| (name.as_str(), s));
        for (name, s) in named.chain([("other", &look.other)]) {
            if !s.in_bounds() {
                return Err(LookError::Number(name.to_owned()));
            }
        }
        Ok(look)
    }

    /// The framework's own file from disk. A game reads [`Self::PATH`] through its VFS, where a mod's wins.
    pub fn framework() -> Result<Self, LookError> {
        Self::parse(&sf_base::FRAMEWORK.read(Self::PATH)?)
    }

    #[must_use]
    pub fn surface(&self, name: &str) -> SurfaceLook {
        self.surfaces.iter().find(|(n, _)| n == name).map_or_else(|| self.other.clone(), |(_, s)| s.clone())
    }
}
