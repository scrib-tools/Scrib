//! A mod's folder without a `mod.toml`, as nearly every Morrowind mod is: which part of it is its `Data Files`, and what lies there.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use sf_mods::{MANIFEST_FILE, is_numbered};

/// The folders Morrowind reads its files from.
const FOLDERS: [&str; 9] = ["bookart", "fonts", "icons", "meshes", "music", "sound", "splash", "textures", "video"];
/// Archives.
const PACKED: [&str; 3] = ["7z", "rar", "zip"];
const DATA_FILES: &str = "Data Files";
/// Who has it is a game, not a mod.
const GAME_FILE: &str = "Morrowind.esm";

/// Folders of a download that are no part of it, as Mod Organizer has them (`installerbain.cpp`); so is one that begins with `--`.
const BESIDE: [&str; 5] = ["docs", "fomod", "images", "omod conversion data", "screenshots"];
/// How many folders in each other a download may be wrapped in.
const DEEPEST: usize = 8; // tunables: const (search depth, folders)
/// Folders that something beside the game reads, what a player is told of them, and whether a mod may do little without them.
const OTHERS: [(&str, &str, bool); 3] = [
    ("mwse", "Not used: scripts for MWSE. What they add is missing", true),
    ("mge3", "Not used: files for MGE XE", false),
    ("distantland", "Not used: distant land for MGE XE", false),
];
/// The same for kinds of file.
const OTHER_FILES: [(&str, &str, bool); 1] = [("omwscripts", "Not used: scripts for OpenMW. What they add is missing", false)];

/// One part of a download, most often all of it.
pub(crate) struct ModPart {
    /// Its folder's name, when there are several to choose from; one deeper in has those above it before it (`02 Options/01 Snow`).
    pub name: Option<String>,
    /// The mod's folder, or the part's own.
    pub root: PathBuf,
    /// What of it is laid over `Data Files`, seen from `root`.
    pub data: PathBuf,
    /// Content files directly in it: masters first, `OpenMW`'s own last, then by name.
    pub plugins: Vec<String>,
}

/// The parts of the mod in `folder`: itself, its `Data Files`, or those of the one folder it wraps; else several folders that are each like
/// that, or numbered ones, and the choices deeper in ([`choices`]). By name; none: it is no mod. Links are not followed.
pub(crate) fn parts(folder: &Path) -> Vec<ModPart> {
    let mut within = PathBuf::new();
    for depth in 0..DEEPEST {
        let at = folder.join(&within);
        let (files, folders) = entries(&at);
        if at.join(MANIFEST_FILE).is_file() {
            return Vec::new();
        }
        if let Some((data, plugins)) = data_root(&at) {
            let data = if within.as_os_str().is_empty() { data } else { within.join(data).components().collect() };
            let inside = choices(&at, None, true, DEEPEST);
            return no_game(std::iter::once(ModPart { name: None, root: folder.to_path_buf(), data, plugins }).chain(inside).collect());
        }
        let inner: Vec<&String> = folders.iter().filter(|f| !is_beside(f)).collect();
        let found = choices(&at, None, false, DEEPEST);
        // What lies in one folder alone is that folder's: one step down, or a download beside other things.
        let folders_of: BTreeSet<&str> = found.iter().filter_map(|p| p.name.as_deref()?.split('/').next()).collect();
        if folders_of.len() > 1 || folders_of.iter().any(|f| is_numbered(f)) {
            return no_game(found);
        }
        match inner[..] {
            // Beside an archive a folder is where downloads lie, not a wrapping around the one folder in it.
            [only] if depth > 0 || !files.iter().any(|f| PACKED.iter().any(|e| has_extension(f, e))) => within.push(only),
            _ => return Vec::new(),
        }
    }
    Vec::new()
}

/// The parts in the folders of `dir`, whose own name is `above`: each that holds data; in a plain folder those in it, when they are a choice too
/// (several, or numbered). `numbered`: no others, for what lies beside data.
fn choices(dir: &Path, above: Option<&str>, numbered: bool, left: usize) -> Vec<ModPart> {
    if left == 0 {
        return Vec::new();
    }
    let mut found = Vec::new();
    for folder in entries(dir).1 {
        let root = dir.join(&folder);
        if FOLDERS.iter().any(|known| folder.eq_ignore_ascii_case(known)) || is_beside(&folder) || root.join(MANIFEST_FILE).is_file() {
            continue;
        }
        let name = above.map_or_else(|| folder.clone(), |above| format!("{above}/{folder}"));
        let data = data_root(&root).filter(|_| !numbered || is_numbered(&folder));
        let mut inside = choices(&root, Some(&name), numbered || data.is_some(), left - 1);
        if let Some((data, plugins)) = data {
            found.push(ModPart { name: Some(name), root, data, plugins });
        } else if inside.len() == 1 && !inside.iter().any(|p| p.name.as_deref().is_some_and(|n| n.split('/').any(is_numbered))) {
            // A plain folder around one plain folder: nobody named it as a choice.
            inside.clear();
        }
        found.append(&mut inside);
    }
    found
}

fn no_game(parts: Vec<ModPart>) -> Vec<ModPart> {
    if parts.iter().flat_map(|p| &p.plugins).any(|p| p.eq_ignore_ascii_case(GAME_FILE)) { Vec::new() } else { parts }
}

fn is_beside(folder: &str) -> bool {
    folder.starts_with("--") || BESIDE.iter().any(|b| folder.eq_ignore_ascii_case(b))
}

/// Where the data of `dir` lies: in itself or in a `Data Files` of it.
fn data_root(dir: &Path) -> Option<(PathBuf, Vec<String>)> {
    let (files, folders) = entries(dir);
    if let Some(plugins) = usable(dir, &files, &folders) {
        return Some((PathBuf::from("."), plugins));
    }
    folders.into_iter().filter(|f| f.eq_ignore_ascii_case(DATA_FILES)).find_map(|name| {
        let (files, folders) = entries(&dir.join(&name));
        usable(&dir.join(&name), &files, &folders).map(|plugins| (PathBuf::from(name), plugins))
    })
}

/// What in `dir` other programs than the game read, in words, with the number of files and the mark of [`OTHERS`]. `skip`: folders told apart.
pub(crate) fn unused(dir: &Path, skip: &[&Path]) -> Vec<(&'static str, usize, bool)> {
    fn look(dir: &Path, skip: &[&Path], left: usize, out: &mut BTreeMap<(&'static str, bool), usize>) {
        let (files, folders) = entries(dir);
        for (_, words, asks) in OTHER_FILES.iter().flat_map(|k| files.iter().filter(|f| has_extension(f, k.0)).map(move |_| k)) {
            *out.entry((*words, *asks)).or_default() += 1;
        }
        for folder in folders.iter().filter(|f| left > 0 && !skip.contains(&dir.join(f).as_path())) {
            let path = dir.join(folder);
            if let Some((_, words, asks)) = OTHERS.iter().find(|(name, ..)| folder.eq_ignore_ascii_case(name)) {
                *out.entry((*words, *asks)).or_default() += count(&path);
            } else if !FOLDERS.iter().any(|known| folder.eq_ignore_ascii_case(known)) {
                look(&path, skip, left - 1, out);
            }
        }
    }
    let mut out = BTreeMap::new();
    look(dir, skip, DEEPEST, &mut out);
    out.into_iter().filter(|(_, files)| *files > 0).map(|((words, asks), files)| (words, files, asks)).collect()
}

fn count(dir: &Path) -> usize {
    let (files, folders) = entries(dir);
    files.len() + folders.iter().map(|f| count(&dir.join(f))).sum::<usize>()
}

/// The archives directly in `dir`, by name.
pub(crate) fn archives(dir: &Path) -> Vec<String> {
    entries(dir).0.into_iter().filter(|f| has_extension(f, "bsa")).collect()
}

/// The content files, when the game would find anything in `dir`.
fn usable(dir: &Path, files: &[String], folders: &[String]) -> Option<Vec<String>> {
    let mut plugins: Vec<String> = files.iter().filter(|f| mw_records::is_content_file(f)).cloned().collect();
    plugins.sort_by_key(|p| (!has_extension(p, "esm"), is_addon(p)));
    let filled = |f: &String| {
        FOLDERS.iter().any(|known| f.eq_ignore_ascii_case(known)) && fs::read_dir(dir.join(f)).is_ok_and(|mut d| d.next().is_some())
    };
    (!plugins.is_empty() || files.iter().any(|f| has_extension(f, "bsa")) || folders.iter().any(filled)).then_some(plugins)
}

/// Whether a content file is one of `OpenMW`'s own. Beside others it is mostly the same mod once more, made for that engine.
pub(crate) fn is_addon(name: &str) -> bool {
    has_extension(name, "omwaddon")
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
