//! The player's own HUD layout on disk (ui.md "HUD layout"): one [`HudLayoutDef`] beside the profile, in the words of the
//! record files, so its text in a `define` is a mod's layout. Written and kept safe as [`crate::own_file`] says.

use std::path::{Path, PathBuf};

use crate::hud_layout::HudLayoutDef;
use crate::own_file;

/// What follows the profile's name in the file's.
const EXTENSION: &str = "hud.ron";

/// Why a layout was not read or written.
pub type HudFileError = own_file::OwnFileError;

/// The file of the profile called `profile`: `<profiles_dir>/<profile>.hud.ron`.
#[must_use]
pub fn hud_layout_path(profiles_dir: &Path, profile: &str) -> PathBuf {
    profiles_dir.join(format!("{profile}.{EXTENSION}"))
}

/// The layout in the file; `None` without a file.
pub fn read_hud_layout(path: &Path) -> Result<Option<HudLayoutDef>, HudFileError> {
    own_file::read(path)
}

/// Writes the layout: whole or not at all. A file there that does not read is moved aside first; returns where to.
pub fn write_hud_layout(path: &Path, layout: &HudLayoutDef) -> Result<Option<PathBuf>, HudFileError> {
    own_file::write(path, layout)
}
