//! A garment that was made once, for one model, as a file (`.sfgarment`): eight letters, a version, then [`GarmentFile`] as postcard. Its
//! pictures stay files of their own.

use serde::{Deserialize, Serialize};

use super::{FitError, Garment, bind::check};
use crate::HumanModel;

pub const GARMENT_MAGIC: [u8; 8] = *b"SFGARMT\0";
/// One more on every change of [`GarmentFile`]'s layout; an older file is made again.
pub const GARMENT_VERSION: u32 = 1;

/// How far from the middle of the model a garment can reach, m.
// tunables: const (a limit of the format: beyond it a broken number, not a garment)
const FAR: f32 = 100.0;

/// A garment and the body it sits on.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GarmentFile {
    /// The name of the model, for whoever reads the error.
    pub model: String,
    body: String,
    pub garment: Garment,
}

#[derive(Debug, thiserror::Error)]
pub enum GarmentFileError {
    #[error("this is no garment file")]
    Magic,
    #[error("the garment file has version {found}, this build reads {GARMENT_VERSION}: make the garment again")]
    Version { found: u32 },
    #[error("the garment file is broken: {0}")]
    Body(#[from] postcard::Error),
    #[error("the garment file does not fit together: {0}")]
    Garment(#[from] FitError),
    #[error("the garment file does not fit together: {0}")]
    Number(&'static str),
}

/// Names what a garment sits on and hangs on: the body at rest. Shapes, sliders and groups may come and go.
fn template(model: &HumanModel) -> String {
    let joints: Vec<_> = model.joints.iter().map(|j| (&j.name, j.position)).collect();
    let bytes = postcard::to_stdvec(&(&model.positions, joints)).unwrap_or_default();
    blake3::hash(&bytes).to_hex().to_string()
}

impl GarmentFile {
    /// `garment` sits on `model`'s template.
    #[must_use]
    pub fn new(model: &HumanModel, garment: Garment) -> Self {
        Self { model: model.name.clone(), body: template(model), garment }
    }

    /// Whether it was made for this very body. On another it would sit beside the skin.
    #[must_use]
    pub fn fits(&self, model: &HumanModel) -> bool {
        self.body == template(model)
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, GarmentFileError> {
        let mut out = GARMENT_MAGIC.to_vec();
        out.extend(GARMENT_VERSION.to_le_bytes());
        Ok(postcard::to_extend(self, out)?)
    }

    /// Reads and checks a garment.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, GarmentFileError> {
        let rest = bytes.strip_prefix(&GARMENT_MAGIC).ok_or(GarmentFileError::Magic)?;
        let (version, body) = rest.split_first_chunk::<4>().ok_or(GarmentFileError::Magic)?;
        let found = u32::from_le_bytes(*version);
        if found != GARMENT_VERSION {
            return Err(GarmentFileError::Version { found });
        }
        let file: Self = postcard::from_bytes(body)?;
        check(&file.garment)?;
        if !file.garment.look.in_bounds() {
            return Err(GarmentFileError::Number("colour and roughness go from 0 to 1"));
        }
        if file.garment.positions.iter().flatten().any(|c| c.abs() > FAR) || file.garment.normals.iter().flatten().any(|c| c.abs() > 2.0) {
            return Err(GarmentFileError::Number("it reaches farther than any garment"));
        }
        Ok(file)
    }
}
