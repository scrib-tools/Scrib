//! The cooked model file (`.sfhuman`): eight letters, a version, then the model as postcard.

use crate::{HumanModel, ModelError};

pub const MAGIC: [u8; 8] = *b"SFHUMAN\0";
/// One more on every change of [`HumanModel`]'s layout; an older file is converted again.
pub const VERSION: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum FileError {
    #[error("this is no human model file")]
    Magic,
    #[error("the human model file has version {found}, this build reads {VERSION}: convert the model again")]
    Version { found: u32 },
    #[error("the human model file is broken: {0}")]
    Body(#[from] postcard::Error),
    #[error("the human model file does not fit together: {0}")]
    Model(#[from] ModelError),
}

impl HumanModel {
    pub fn to_bytes(&self) -> Result<Vec<u8>, FileError> {
        let mut out = MAGIC.to_vec();
        out.extend(VERSION.to_le_bytes());
        Ok(postcard::to_extend(self, out)?)
    }

    /// Reads and [checks](HumanModel::check) a model.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, FileError> {
        let rest = bytes.strip_prefix(&MAGIC).ok_or(FileError::Magic)?;
        let (version, body) = rest.split_first_chunk::<4>().ok_or(FileError::Magic)?;
        let found = u32::from_le_bytes(*version);
        if found != VERSION {
            return Err(FileError::Version { found });
        }
        let model: Self = postcard::from_bytes(body)?;
        model.check()?;
        Ok(model)
    }
}
