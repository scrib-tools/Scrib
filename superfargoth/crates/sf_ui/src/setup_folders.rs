//! Folders for the first start ([`crate::setup`]): whether one holds what a step looks for, and what is in one, read off the
//! frame ([`FolderBrowser`]).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread::{Builder, JoinHandle};

/// `path` (parts by `/` or `\`) under `folder`, whatever the case of its letters.
#[must_use]
pub fn find_in(folder: &Path, path: &str) -> Option<PathBuf> {
    path.split(['/', '\\']).filter(|part| !part.is_empty()).try_fold(folder.to_path_buf(), |at, part| {
        let exact = at.join(part);
        if exact.exists() {
            return Some(exact);
        }
        let wanted = part.to_lowercase();
        let entries = fs::read_dir(&at).ok()?;
        entries.flatten().find(|e| e.file_name().to_string_lossy().to_lowercase() == wanted).map(|e| e.path())
    })
}

/// The folder a typed or pasted text means: without blanks and quotes around it.
#[must_use]
pub fn typed_folder(text: &str) -> PathBuf {
    text.trim().trim_matches(['"', '\'']).trim().into()
}

/// What to list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FolderSpot {
    /// This folder.
    In(PathBuf),
    /// This folder, else the nearest one above it that is there, else the user's own.
    Near(PathBuf),
    /// The drives; without such a thing, the topmost folder.
    Drives,
}

/// What is in a folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FolderPage {
    /// None: the list of drives.
    pub at: Option<PathBuf>,
    /// Where one level up leads; none at the top.
    pub up: Option<FolderSpot>,
    /// The folders inside, by name.
    pub folders: Vec<PathBuf>,
    /// It could not be read: the system's words.
    pub failed: Option<String>,
}

/// Reads `spot`; may take long on a slow drive.
#[must_use]
pub fn list_folder(spot: FolderSpot) -> FolderPage {
    let at = match spot {
        FolderSpot::In(path) => path,
        FolderSpot::Near(path) => {
            let near = path.ancestors().find(|p| !p.as_os_str().is_empty() && p.is_dir()).map(Path::to_path_buf);
            match near.or_else(std::env::home_dir) {
                Some(path) => path,
                None => return drives(),
            }
        }
        FolderSpot::Drives => return drives(),
    };
    let up = match at.parent() {
        Some(parent) => Some(FolderSpot::In(parent.into())),
        None => cfg!(windows).then_some(FolderSpot::Drives),
    };
    let read = || -> io::Result<Vec<PathBuf>> {
        let entries = fs::read_dir(&at)?.flatten().map(|e| e.path());
        Ok(entries.filter(|path| path.is_dir()).collect())
    };
    let (mut folders, failed) = read().map_or_else(|e| (Vec::new(), Some(e.to_string())), |folders| (folders, None));
    folders.sort_by_cached_key(|path| path.file_name().map(|name| name.to_string_lossy().to_lowercase()));
    FolderPage { at: Some(at), up, folders, failed }
}

fn drives() -> FolderPage {
    if !cfg!(windows) {
        return list_folder(FolderSpot::In("/".into()));
    }
    let drives = ('A'..='Z').map(|letter| PathBuf::from(format!("{letter}:\\")));
    FolderPage { folders: drives.filter(|drive| drive.exists()).collect(), ..FolderPage::default() }
}

/// A folder list one walks through; each folder is read on a thread, the last page stays until then.
#[derive(Debug, Default)]
pub struct FolderBrowser {
    page: Option<FolderPage>,
    reading: Option<JoinHandle<FolderPage>>,
}

impl FolderBrowser {
    /// Reads `spot` next; a read under way is forgotten.
    pub fn open(&mut self, spot: FolderSpot) {
        match Builder::new().name("folder list".into()).spawn(move || list_folder(spot)) {
            Ok(reading) => self.reading = Some(reading),
            Err(e) => self.page = Some(FolderPage { failed: Some(e.to_string()), up: Some(FolderSpot::Drives), ..FolderPage::default() }),
        }
    }

    /// Takes a page that is ready; whether there was one.
    pub fn poll(&mut self) -> bool {
        let Some(reading) = self.reading.take_if(|r| r.is_finished()) else { return false };
        self.page = reading.join().ok().or(self.page.take());
        true
    }

    #[must_use]
    pub fn page(&self) -> Option<&FolderPage> {
        self.page.as_ref()
    }

    #[must_use]
    pub fn reading(&self) -> bool {
        self.reading.is_some()
    }
}
