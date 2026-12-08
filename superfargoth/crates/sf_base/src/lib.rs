//! Base content folders (`superfargoth/docs/specs/mods.md` "Base content folders"): the text files a game ships,
//! read from disk at run time, so editing one compiles nothing.
//!
//! A [`BaseFolder`] is found once per process: `base/<name>` beside the exe (a shipped build), else the folder of the
//! checkout the exe was built from. There is no compiled-in copy: it would go stale and hide a broken package.
//!
//! **Game code reads these files through the VFS**, where the folder is a layer and a mod wins. [`BaseFolder::text`] is
//! for tests and viewers; a fallback in the game takes [`BaseFolder::read`]: a file can be gone while it runs.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The framework's own defaults (`superfargoth/base/`), below every game's base content. Its files sit under
/// `framework/`, so their VFS paths never meet a game's.
pub static FRAMEWORK: BaseFolder = BaseFolder::new("framework", concat!(env!("CARGO_MANIFEST_DIR"), "/../../base"));

/// A folder of base content (module docs).
#[derive(Debug)]
pub struct BaseFolder {
    name: &'static str,
    checkout: &'static str,
    found: OnceLock<Option<PathBuf>>,
}

/// Neither place has the folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingBase {
    pub name: &'static str,
    /// Where it was looked for, in order.
    pub tried: Vec<PathBuf>,
}

impl fmt::Display for MissingBase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the base content folder `{}` is missing; looked in", self.name)?;
        for (i, path) in self.tried.iter().enumerate() {
            write!(f, "{} {}", if i == 0 { "" } else { " and" }, path.display())?;
        }
        Ok(())
    }
}

impl std::error::Error for MissingBase {}

impl BaseFolder {
    /// `checkout`: the folder in the source tree (`concat!(env!("CARGO_MANIFEST_DIR"), ...)`).
    pub const fn new(name: &'static str, checkout: &'static str) -> Self {
        Self { name, checkout, found: OnceLock::new() }
    }

    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// The folder on disk.
    ///
    /// # Errors
    /// It is neither beside the exe nor in the checkout.
    pub fn dir(&self) -> Result<&Path, MissingBase> {
        let places = || {
            let exe = std::env::current_exe().ok();
            candidates(self.name, exe.as_deref().and_then(Path::parent), self.checkout)
        };
        let found = self.found.get_or_init(|| places().into_iter().find(|p| p.is_dir()));
        found.as_deref().ok_or_else(|| MissingBase { name: self.name, tried: places() })
    }

    /// The text of one file, `/`-separated below the folder, without a byte order mark.
    ///
    /// # Errors
    /// The folder or the file is missing or not UTF-8; the message names the file.
    pub fn read(&self, path: &str) -> io::Result<String> {
        let file = self.dir().map_err(|e| io::Error::new(io::ErrorKind::NotFound, e))?.join(path);
        let text = fs::read_to_string(&file).map_err(|e| io::Error::new(e.kind(), format!("base content {}: {e}", file.display())))?;
        Ok(text.strip_prefix('\u{feff}').map(str::to_owned).unwrap_or(text))
    }

    /// [`Self::read`] for tests and viewers.
    ///
    /// # Panics
    /// Where [`Self::read`] gives an error: a broken package, or a wrong path in a test.
    pub fn text(&self, path: &str) -> String {
        self.read(path).unwrap_or_else(|e| panic!("{e}"))
    }

    /// Every file below the subfolder `prefix` whose name ends in `.<extension>`, as `/`-separated paths below this
    /// folder, sorted.
    ///
    /// # Panics
    /// The folder is missing or unreadable.
    pub fn files(&self, prefix: &str, extension: &str) -> Vec<String> {
        let root = self.dir().unwrap_or_else(|e| panic!("{e}"));
        let mut out = Vec::new();
        visit(&root.join(prefix), prefix.trim_end_matches('/'), &format!(".{extension}"), &mut out);
        out.sort_unstable();
        out
    }
}

fn candidates(name: &str, exe_dir: Option<&Path>, checkout: &str) -> Vec<PathBuf> {
    exe_dir.map(|d| d.join("base").join(name)).into_iter().chain([PathBuf::from(checkout)]).collect()
}

fn visit(dir: &Path, path: &str, suffix: &str, out: &mut Vec<String>) {
    let entries = fs::read_dir(dir).unwrap_or_else(|e| panic!("base content {}: {e}", dir.display()));
    for entry in entries {
        let entry = entry.unwrap_or_else(|e| panic!("base content {}: {e}", dir.display()));
        let name = entry.file_name().to_string_lossy().into_owned();
        let below = if path.is_empty() { name.clone() } else { format!("{path}/{name}") };
        if entry.path().is_dir() {
            visit(&entry.path(), &below, suffix, out);
        } else if name.ends_with(suffix) {
            out.push(below);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beside_the_exe_wins_over_the_checkout_and_a_missing_folder_names_both() {
        let tmp = tempfile::tempdir().unwrap();
        let (exe, checkout) = (tmp.path().join("bin"), tmp.path().join("src"));
        let find = || candidates("game", Some(&exe), checkout.to_str().unwrap()).into_iter().find(|p| p.is_dir());
        assert_eq!(find(), None);
        fs::create_dir_all(&checkout).unwrap();
        assert_eq!(find(), Some(checkout.clone()));
        fs::create_dir_all(exe.join("base/game")).unwrap();
        assert_eq!(find(), Some(exe.join("base").join("game")));

        let gone = BaseFolder::new("gone", "no/such/folder");
        let error = gone.dir().unwrap_err();
        assert_eq!(error.tried.len(), 2);
        assert_eq!(gone.read("a.ron").unwrap_err().kind(), io::ErrorKind::NotFound);
        let text = error.to_string();
        assert!(text.contains("`gone`") && text.contains("no/such/folder") && text.contains(" and "), "{text}");
    }

    #[test]
    fn the_framework_folder_lists_and_reads() {
        let files = FRAMEWORK.files("framework/records", "ron");
        assert!(!files.is_empty() && files.is_sorted());
        for file in files {
            assert!(file.starts_with("framework/records/"), "{file}");
            assert!(!FRAMEWORK.text(&file).is_empty(), "{file}");
        }
        let missing = FRAMEWORK.read("framework/no_such.ron").unwrap_err();
        assert!(missing.kind() == io::ErrorKind::NotFound && missing.to_string().contains("no_such.ron"), "{missing}");
    }
}
