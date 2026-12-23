use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::{FileStat, VfsPath, VfsSource};

/// A directory of loose files, indexed once at construction.
#[derive(Debug)]
pub struct DirSource {
    label: String,
    root: PathBuf,
    files: HashMap<VfsPath, (PathBuf, FileStat)>,
    skipped: usize,
    unreadable: Vec<String>,
}

impl DirSource {
    /// Recursively indexes `root`. Files whose names are not valid UTF-8 are
    /// skipped and counted in [`DirSource::skipped`]; an entry below `root` that cannot be read is
    /// left out and named in [`DirSource::unreadable`]. Only an unreadable `root` is an error.
    pub fn scan(label: impl Into<String>, root: impl Into<PathBuf>) -> io::Result<Self> {
        let root = root.into();
        let mut source = Self { label: label.into(), root: root.clone(), files: HashMap::new(), skipped: 0, unreadable: Vec::new() };
        source.walk(&root, std::fs::read_dir(&root)?);
        Ok(source)
    }

    fn walk(&mut self, root: &Path, dir: std::fs::ReadDir) {
        for entry in dir {
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => {
                    self.unreadable.push(e.to_string());
                    continue;
                }
            };
            let path = entry.path();
            let mut unreadable = |e: io::Error| self.unreadable.push(format!("{}: {e}", path.display()));
            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(e) => {
                    unreadable(e);
                    continue;
                }
            };
            if file_type.is_dir() {
                match std::fs::read_dir(&path) {
                    Ok(below) => self.walk(root, below),
                    Err(e) => unreadable(e),
                }
            } else if file_type.is_file() {
                let relative = path.strip_prefix(root).expect("walked paths stay under root");
                match relative.to_str().map(VfsPath::new) {
                    // Two files differing only in case on a case-sensitive
                    // filesystem: the first one found wins, deterministically
                    // enough for a malformed mod.
                    Some(Ok(vpath)) => {
                        // From the directory listing: no extra system call on Windows.
                        let stat = entry.metadata().map_or(FileStat { size: u64::MAX, mtime_ns: 0 }, |m| FileStat::of(&m));
                        self.files.entry(vpath).or_insert((path, stat));
                    }
                    _ => self.skipped += 1,
                }
            }
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Files skipped because their names could not be represented.
    pub fn skipped(&self) -> usize {
        self.skipped
    }

    /// Folders and files left out because they could not be read, each with the reason.
    pub fn unreadable(&self) -> &[String] {
        &self.unreadable
    }
}

impl VfsSource for DirSource {
    fn label(&self) -> &str {
        &self.label
    }

    fn visit_files(&self, visit: &mut dyn FnMut(VfsPath)) {
        for path in self.files.keys() {
            visit(path.clone());
        }
    }

    fn read(&self, path: &VfsPath) -> io::Result<Vec<u8>> {
        match self.files.get(path) {
            Some((real, _)) => std::fs::read(real),
            None => Err(io::Error::new(io::ErrorKind::NotFound, format!("{path} not in {}", self.label))),
        }
    }

    fn open(&self, path: &VfsPath) -> io::Result<crate::VfsReader> {
        match self.files.get(path) {
            Some((real, _)) => Ok(Box::new(crate::FileWindow::whole(std::fs::File::open(real)?)?)),
            None => Err(io::Error::new(io::ErrorKind::NotFound, format!("{path} not in {}", self.label))),
        }
    }

    fn real_path(&self, path: &VfsPath) -> Option<PathBuf> {
        self.files.get(path).map(|(real, _)| real.clone())
    }

    fn stat(&self, path: &VfsPath) -> Option<FileStat> {
        self.files.get(path).map(|(_, stat)| *stat)
    }

    fn watch_root(&self) -> Option<&Path> {
        Some(&self.root)
    }

    fn rescan(&self) -> io::Result<Option<Arc<dyn VfsSource>>> {
        Ok(Some(Arc::new(Self::scan(self.label.clone(), self.root.clone())?)))
    }
}
