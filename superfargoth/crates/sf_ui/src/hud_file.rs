//! The player's own HUD layout on disk (ui.md "HUD layout"): one [`HudLayoutDef`] beside the profile, in the words of the
//! record files, so its text in a `define` is a mod's layout.
//!
//! A file that cannot be read is never overwritten: a new layout moves it aside first.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use ron::extensions::Extensions;

use crate::hud_layout::HudLayoutDef;

/// What follows the profile's name in the file's.
const EXTENSION: &str = "hud.ron";

/// Why a layout was not read or written.
#[derive(Debug, thiserror::Error)]
pub enum HudFileError {
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("{path}: {source}")]
    Parse { path: PathBuf, source: Box<ron::error::SpannedError> },
    #[error("{path}: {source}")]
    Serialize { path: PathBuf, source: ron::Error },
}

/// The file of the profile called `profile`: `<profiles_dir>/<profile>.hud.ron`.
#[must_use]
pub fn hud_layout_path(profiles_dir: &Path, profile: &str) -> PathBuf {
    profiles_dir.join(format!("{profile}.{EXTENSION}"))
}

/// As the record files read RON: an optional field without `Some`.
fn dialect() -> ron::Options {
    ron::Options::default().with_default_extension(Extensions::IMPLICIT_SOME)
}

/// The layout in the file; `None` without a file.
pub fn read_hud_layout(path: &Path) -> Result<Option<HudLayoutDef>, HudFileError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(HudFileError::Io { path: path.into(), source }),
    };
    match dialect().from_str(&text) {
        Ok(layout) => Ok(Some(layout)),
        Err(e) => Err(HudFileError::Parse { path: path.into(), source: Box::new(e) }),
    }
}

/// Writes the layout: whole or not at all. A file there that does not read is moved aside first; returns where to.
pub fn write_hud_layout(path: &Path, layout: &HudLayoutDef) -> Result<Option<PathBuf>, HudFileError> {
    let text = dialect()
        .to_string_pretty(layout, ron::ser::PrettyConfig::default())
        .map_err(|source| HudFileError::Serialize { path: path.into(), source })?;
    let io = |source| HudFileError::Io { path: path.into(), source };
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(io)?;
    }
    let temporary = path.with_extension("ron.tmp");
    let write = || {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()
    };
    let replace = || {
        let aside = read_hud_layout(path).is_err().then(|| aside(path));
        if let Some(aside) = &aside {
            fs::rename(path, aside)?;
        }
        fs::rename(&temporary, path)?;
        Ok(aside)
    };
    write().and_then(|()| replace()).map_err(|source| {
        let _ = fs::remove_file(&temporary);
        io(source)
    })
}

/// A free name beside `path`: `<profile>.hud.broken.ron`, then `<profile>.hud.broken2.ron`.
fn aside(path: &Path) -> PathBuf {
    let names = std::iter::once(String::new()).chain((2_u32..).map(|n| n.to_string()));
    let mut files = names.map(|n| path.with_extension(format!("broken{n}.ron")));
    files.find(|file| !file.exists()).expect("a free number")
}
