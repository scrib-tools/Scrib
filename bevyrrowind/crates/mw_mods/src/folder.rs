//! A mod's folder without a `mod.toml`, as nearly every Morrowind mod is: which part of it is its `Data Files`, and what lies there.

use std::fs;
use std::path::{Path, PathBuf};

use sf_mods::MANIFEST_FILE;

/// The folders Morrowind reads its files from.
const FOLDERS: [&str; 9] = ["bookart", "fonts", "icons", "meshes", "music", "sound", "splash", "textures", "video"];
/// Beside one of these a folder is where downloads lie, not a wrapping around the one folder in it.
const PACKED: [&str; 3] = ["7z", "rar", "zip"];
const DATA_FILES: &str = "Data Files";
/// Who has it is a game, not a mod.
const GAME_FILE: &str = "Morrowind.esm";

/// What [`ModFolder::find`] found.
pub(crate) struct ModFolder {
    /// The part that is laid over `Data Files`, seen from the mod's folder.
    pub data: PathBuf,
    /// Content files directly in it: masters first, then by name.
    pub plugins: Vec<String>,
}

impl ModFolder {
    /// The mod in `folder`: in itself, in a `Data Files` of it, or in the one folder it wraps. Links are not followed.
    pub fn find(folder: &Path) -> Option<Self> {
        let (files, folders) = entries(folder);
        if folder.join(MANIFEST_FILE).is_file() {
            return None;
        }
        if let Some(plugins) = usable(folder, &files, &folders) {
            return Self::of(PathBuf::from("."), plugins);
        }
        let below = |name: &String| {
            let (files, folders) = entries(&folder.join(name));
            usable(&folder.join(name), &files, &folders).map(|plugins| (PathBuf::from(name), plugins))
        };
        if let Some((data, plugins)) = folders.iter().filter(|f| f.eq_ignore_ascii_case(DATA_FILES)).find_map(below) {
            return Self::of(data, plugins);
        }
        let [only] = &folders[..] else { return None };
        if files.iter().any(|f| PACKED.iter().any(|e| has_extension(f, e))) || folder.join(only).join(MANIFEST_FILE).is_file() {
            return None;
        }
        let (data, plugins) = below(only).or_else(|| {
            let inner = entries(&folder.join(only)).1.into_iter().find(|f| f.eq_ignore_ascii_case(DATA_FILES))?;
            below(&format!("{only}/{inner}"))
        })?;
        Self::of(data, plugins)
    }

    fn of(data: PathBuf, plugins: Vec<String>) -> Option<Self> {
        (!plugins.iter().any(|p| p.eq_ignore_ascii_case(GAME_FILE))).then_some(Self { data, plugins })
    }
}

/// The archives directly in `dir`, by name.
pub(crate) fn archives(dir: &Path) -> Vec<String> {
    entries(dir).0.into_iter().filter(|f| has_extension(f, "bsa")).collect()
}

/// The content files, when the game would find anything in `dir`.
fn usable(dir: &Path, files: &[String], folders: &[String]) -> Option<Vec<String>> {
    let mut plugins: Vec<String> = files.iter().filter(|f| has_extension(f, "esm") || has_extension(f, "esp")).cloned().collect();
    plugins.sort_by_key(|p| !has_extension(p, "esm"));
    let filled = |f: &String| {
        FOLDERS.iter().any(|known| f.eq_ignore_ascii_case(known)) && fs::read_dir(dir.join(f)).is_ok_and(|mut d| d.next().is_some())
    };
    (!plugins.is_empty() || files.iter().any(|f| has_extension(f, "bsa")) || folders.iter().any(filled)).then_some(plugins)
}

/// The names of the files and of the folders in `dir`, sorted.
fn entries(dir: &Path) -> (Vec<String>, Vec<String>) {
    let (mut files, mut folders) = (Vec::new(), Vec::new());
    for entry in fs::read_dir(dir).into_iter().flatten().filter_map(Result::ok) {
        let (Ok(kind), Ok(name)) = (entry.file_type(), entry.file_name().into_string()) else { continue };
        if kind.is_file() {
            files.push(name);
        } else if kind.is_dir() {
            folders.push(name);
        }
    }
    files.sort_by_key(|n| n.to_ascii_lowercase());
    folders.sort_by_key(|n| n.to_ascii_lowercase());
    (files, folders)
}

fn has_extension(name: &str, extension: &str) -> bool {
    Path::new(name).extension().is_some_and(|e| e.eq_ignore_ascii_case(extension))
}
