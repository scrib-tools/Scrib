//! Which mounts stand in a place built by hand: a text file, one more needs one more `[[stands]]` there.

use serde::Deserialize;

use crate::kinds::MountFile;

/// A file of mounts that stand somewhere.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlacesFile {
    pub stands: Vec<Stands>,
}

/// One mount.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stands {
    /// Its name in the file of kinds.
    pub kind: String,
    /// On the ground at (x, z), m.
    pub at: [f64; 2],
    /// Which way it looks, degrees: 0 along +z.
    #[serde(default)]
    pub yaw: f32,
    /// The colours of its stand-in, sRGB.
    pub coat: [f32; 3],
    pub saddle: [f32; 3],
}

impl PlacesFile {
    /// # Errors
    /// The text is no such file, or names a mount that is not among `kinds`.
    pub fn parse(text: &str, kinds: &MountFile) -> Result<Self, String> {
        let file: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        match file.stands.iter().find(|s| kinds.get(&s.kind).is_none()) {
            Some(s) => Err(format!("no mount \"{}\"", s.kind)),
            None => Ok(file),
        }
    }
}
