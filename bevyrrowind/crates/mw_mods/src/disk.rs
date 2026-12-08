//! Dev builds read the embedded animation data from its source folder (MQ21) until it moves to the base folder
//! (`bevyrrowind/docs/specs/base-content.md`, slice 3, which deletes this file): [`ListedDir`] serves only the listed
//! files of a folder, right above their embedded layer, and is watched like any loose folder.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sf_vfs::{DirSource, FileStat, VfsPath, VfsReader, VfsSource};

/// A folder serving only the listed paths (module docs).
#[derive(Debug)]
pub(crate) struct ListedDir {
    inner: DirSource,
    listed: Vec<VfsPath>,
}

impl ListedDir {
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
