//! Dev builds read the builtin mod's embedded files from their source folders (ROADMAP AIX-2,
//! `superfargoth/docs/specs/mods.md` "Hot reload"), so editing `schedules.ron` or a dialogue pack
//! shows in a running game without a rebuild.
//!
//! [`ListedDir`] is a directory layer that serves only the files of one embedded table
//! ([`crate::BASE_RECORDS`], [`crate::BUILTIN_DATA`]) and sits right above that table's embedded
//! layer: a file missing on disk falls back to the embedded copy, and other files in the folder
//! (`bevyrrowind/data/` holds more than the table) stay invisible. It reports its folder as a
//! watch root, so the `sf_vfs` watcher of dev builds rescans it like any loose folder.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sf_vfs::{DirSource, FileStat, VfsPath, VfsReader, VfsSource};

/// The source folders of the builtin mod's embedded tables ([`crate::MwAdapter::with_builtin_from_disk`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuiltinFolders {
    /// The folder of [`crate::BASE_RECORDS`] (its paths relative to it).
    pub records: PathBuf,
    /// The folder of [`crate::BUILTIN_DATA`].
    pub data: PathBuf,
}

impl BuiltinFolders {
    /// The folders the embedded copies were compiled from (this checkout).
    pub fn source() -> Self {
        Self {
            records: PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/data")),
            data: PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data")),
        }
    }
}

/// A folder serving only the listed paths (module docs).
#[derive(Debug)]
pub(crate) struct ListedDir {
    inner: DirSource,
    listed: Vec<VfsPath>,
}

impl ListedDir {
    /// Indexes `root`; serves the paths of `table` found there.
    pub(crate) fn scan(label: &str, root: &Path, table: &[(&str, &str)]) -> io::Result<Self> {
        Self::scan_paths(label, root, table.iter().map(|(path, _)| *path))
    }

    fn scan_paths<'a>(label: &str, root: &Path, paths: impl IntoIterator<Item = &'a str>) -> io::Result<Self> {
        let listed = paths.into_iter().map(|path| VfsPath::new(path).expect("embedded table paths are valid")).collect();
        Ok(Self { inner: DirSource::scan(label, root)?, listed })
    }

    fn served(&self, path: &VfsPath) -> bool {
        self.listed.contains(path) && self.inner.stat(path).is_some()
    }

    fn not_found(&self, path: &VfsPath) -> io::Error {
        io::Error::new(io::ErrorKind::NotFound, format!("{path} not in {}", self.inner.label()))
    }
}

impl VfsSource for ListedDir {
    fn label(&self) -> &str {
        self.inner.label()
    }

    fn visit_files(&self, visit: &mut dyn FnMut(VfsPath)) {
        for path in self.listed.iter().filter(|p| self.served(p)) {
            visit(path.clone());
        }
    }

    fn read(&self, path: &VfsPath) -> io::Result<Vec<u8>> {
        if self.served(path) { self.inner.read(path) } else { Err(self.not_found(path)) }
    }

    fn open(&self, path: &VfsPath) -> io::Result<VfsReader> {
        if self.served(path) { self.inner.open(path) } else { Err(self.not_found(path)) }
    }

    fn real_path(&self, path: &VfsPath) -> Option<PathBuf> {
        self.served(path).then(|| self.inner.real_path(path)).flatten()
    }

    fn stat(&self, path: &VfsPath) -> Option<FileStat> {
        self.served(path).then(|| self.inner.stat(path)).flatten()
    }

    fn watch_root(&self) -> Option<&Path> {
        self.inner.watch_root()
    }

    fn rescan(&self) -> io::Result<Option<Arc<dyn VfsSource>>> {
        let inner = DirSource::scan(self.inner.label(), self.inner.root())?;
        Ok(Some(Arc::new(Self { inner, listed: self.listed.clone() })))
    }
}

/// Dev builds: another embedded table's source folder as a layer serving only `paths` (module docs),
/// watched like any loose folder; mount it right above the table's embedded layer. The host's own
/// embedded layers use it (`mw_graphs::builtin_files`: graphs, poses, the clip slot manifest, MQ21).
pub fn listed_dir<'a>(label: &str, root: &Path, paths: impl IntoIterator<Item = &'a str>) -> io::Result<Arc<dyn VfsSource>> {
    Ok(Arc::new(ListedDir::scan_paths(label, root, paths)?))
}
