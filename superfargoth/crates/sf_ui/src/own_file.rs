//! A small file of the player's own, in the words of the record files (RON, an optional field without `Some`).
//!
//! It is written whole or not at all, and one that cannot be read is never overwritten: a new one moves it aside first.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use ron::extensions::Extensions;
use serde::Serialize;
use serde::de::DeserializeOwned;

/// Why such a file was not read or written.
#[derive(Debug, thiserror::Error)]
pub enum OwnFileError {
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("{path}: {source}")]
    Parse { path: PathBuf, source: Box<ron::error::SpannedError> },
    #[error("{path}: {source}")]
    Serialize { path: PathBuf, source: ron::Error },
}

fn dialect() -> ron::Options {
    ron::Options::default().with_default_extension(Extensions::IMPLICIT_SOME)
}

/// What is in the file; `None` without a file.
pub(crate) fn read<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, OwnFileError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(OwnFileError::Io { path: path.into(), source }),
    };
    match dialect().from_str(&text) {
        Ok(value) => Ok(Some(value)),
        Err(e) => Err(OwnFileError::Parse { path: path.into(), source: Box::new(e) }),
    }
}

/// Writes `value`: whole or not at all. A file there that does not read as one is moved aside first; returns where to.
pub(crate) fn write<T: Serialize + DeserializeOwned>(path: &Path, value: &T) -> Result<Option<PathBuf>, OwnFileError> {
    let text = dialect()
        .to_string_pretty(value, ron::ser::PrettyConfig::default())
        .map_err(|source| OwnFileError::Serialize { path: path.into(), source })?;
    let io = |source| OwnFileError::Io { path: path.into(), source };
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
        let aside = read::<T>(path).is_err().then(|| aside(path));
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

/// A free name beside `path`: `<name>.broken.ron`, then `<name>.broken2.ron`.
fn aside(path: &Path) -> PathBuf {
    let names = std::iter::once(String::new()).chain((2_u32..).map(|n| n.to_string()));
    let mut files = names.map(|n| path.with_extension(format!("broken{n}.ron")));
    files.find(|file| !file.exists()).expect("a free number")
}
