//! A person's own tunables as a mod folder the game writes for them (spec tunables.md "The generated
//! folder"): a `mod.toml` and one `tunables/my/<system>.toml` per system of a registry, holding every
//! tunable commented out ([`sf_tunables::place::render`]). They uncomment a line and change it.
//!
//! The host names the folder, the id and its namespaces, and loads the mod as the profile's
//! [`personal`](crate::Profile::personal) one. The systems come from the registry.

use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use sf_tunables::Tunables;
use sf_tunables::place::{render, system_of};

use crate::native::TUNABLES_FOLDER;
use crate::{MANIFEST_FILE, ModId};

/// The files' folder in [`TUNABLES_FOLDER`]: its own, since of two mods with a file at one path only
/// the later one's edits are noticed live.
const OWN_FOLDER: &str = "my";

/// Where the folder is and how its files are named.
#[derive(Clone, Debug)]
pub struct TunablesFolder {
    /// The mod's folder (holds `mod.toml`).
    pub root: PathBuf,
    pub id: ModId,
    /// First name parts that are no system by themselves ([`system_of`]).
    pub namespaces: &'static [&'static str],
}

/// What [`TunablesFolder::refresh`] did.
#[derive(Debug, Default)]
pub struct Refreshed {
    /// Files that are new or whose content changed.
    pub written: Vec<PathBuf>,
    /// Files left as they are: not readable as text, or not writable.
    pub failed: Vec<(PathBuf, io::Error)>,
}

impl TunablesFolder {
    /// The folder of the tunables files.
    pub fn files(&self) -> PathBuf {
        self.root.join(TUNABLES_FOLDER).join(OWN_FOLDER)
    }

    /// Makes the folder a mod, if it isn't one yet. Before the mods are scanned: files that
    /// [`Self::refresh`] adds later are then noticed like any other.
    pub fn create(&self) -> io::Result<()> {
        fs::create_dir_all(self.files())?;
        let manifest = self.root.join(MANIFEST_FILE);
        if manifest.try_exists()? {
            return Ok(());
        }
        write_whole(&manifest, &format!(
            "# Written by the game: your own tunables. It loads after every other mod, in the runs you play;\n\
             # benchmarks and screenshots leave it out. The values are in {TUNABLES_FOLDER}{OWN_FOLDER}/.\n\
             # Only tunables belong here: put other files in a mod of their own, a bake doesn't look at this one.\n\
             id = \"{}\"\n\
             name = \"My tunables\"\n\
             version = \"1.0.0\"\n\
             description = \"Your own values, over every other mod's\"\n\n\
             [content]\n\
             assets = [\".\"]\n",
            self.id
        ))
    }

    /// Brings every system's file up to date with `store`, whose values are the ones in effect. A
    /// person's lines stay as they are, and a file with nothing new isn't written. The file of a system
    /// that is gone is left alone.
    pub fn refresh(&self, store: &Tunables) -> Refreshed {
        let systems: BTreeSet<&str> = store.iter().map(|(_, t)| system_of(t.name(), self.namespaces)).collect();
        let mut done = Refreshed::default();
        for system in systems {
            let path = self.files().join(format!("{system}.toml"));
            match refresh_file(&path, |existing| render(store, system, self.namespaces, existing)) {
                Ok(true) => done.written.push(path),
                Ok(false) => {}
                Err(e) => done.failed.push((path, e)),
            }
        }
        done
    }
}

/// Whether the file changed.
fn refresh_file(path: &Path, render: impl Fn(&str) -> String) -> io::Result<bool> {
    let existing = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    // An editor's byte order mark would end up in the middle of the file, below a new first line.
    let text = render(existing.strip_prefix('\u{feff}').unwrap_or(&existing));
    if text == existing {
        return Ok(false);
    }
    write_whole(path, &text)?;
    Ok(true)
}

/// Writes beside `path`, then renames over it: a crash leaves the old file or the new one, whole.
///
/// # Errors
/// The disk's; the old file is then still there.
pub fn write_whole(path: &Path, text: &str) -> io::Result<()> {
    // A linked file is replaced where it is, not by a file in the link's place.
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let mut temp = path.as_os_str().to_owned();
    temp.push(".new");
    let write = || {
        let mut file = fs::File::create(&temp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, &path)
    };
    write().inspect_err(|_| {
        let _ = fs::remove_file(&temp);
    })
}
