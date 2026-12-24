//! "Nothing changed": what a finished bake leaves behind, so that the next one can end at once.
//!
//! Validating every trace costs a fingerprint per input of every product. A host that can name everything its bake reads in
//! one cheap digest ([`InputStamp`]) skips all of that: [`Store::save_finish`] keeps the digest at the very end of a run
//! without a failure, and [`Store::last_finish`] says whether the same bake would do nothing again.
//!
//! The host stamps its own executable ([`hash_file`]), not a table of step versions: plan parameters and the
//! lists of products live in code too and bump no [`crate::Step::version`], so a version table would skip a bake that is
//! needed. The price: a new build takes the full look once.
//!
//! The record names the manifest it belongs to by content, so whoever writes that manifest later (a partial or a hot
//! re-bake) ends it without knowing of it. Objects are looked for, not read: the same trust as a trace hit.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use crate::digest::KeyHasher;
use crate::store::write_atomic;
use crate::{BakeError, Baker, Digest, Manifest, Store};

/// Bumped when [`Record`] changes; an older record then counts as none.
const FINISH_FORMAT: u32 = 1;

/// Folders below folders followed by [`folder_files`]: ends a loop of links.
const MAX_DEPTH: usize = 32; // tunables: const (format: a guard against link loops, no real folder comes near)

/// One digest over everything a bake's result depends on, field by field.
pub struct InputStamp(KeyHasher);

impl InputStamp {
    /// `domain` names the host and the version of its list of fields.
    #[must_use]
    pub fn new(domain: &str) -> Self {
        Self(KeyHasher::new(domain))
    }

    pub fn text(&mut self, name: &str, value: &str) -> &mut Self {
        self.0.str(name).str(value);
        self
    }

    pub fn digest(&mut self, name: &str, value: &Digest) -> &mut Self {
        self.0.str(name).digest(value);
        self
    }

    /// A file by its path, size and date; a missing one is a value too.
    pub fn file(&mut self, name: &str, path: &Path) -> io::Result<&mut Self> {
        self.text(name, &path.to_string_lossy());
        match fs::metadata(path) {
            Ok(meta) => self.0.str("file").bytes(&meta.len().to_le_bytes()).bytes(&mtime_ns(&meta).to_le_bytes()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => self.0.str("missing"),
            Err(e) => return Err(e),
        };
        Ok(self)
    }

    /// Every file below a folder by path, size and date, and the folder's own path; a missing folder is a value too.
    pub fn folder(&mut self, name: &str, root: &Path) -> io::Result<&mut Self> {
        self.text(name, &root.to_string_lossy());
        let Some(files) = folder_files(root)? else {
            self.0.str("missing");
            return Ok(self);
        };
        self.0.str("folder").bytes(&(files.len() as u64).to_le_bytes());
        for f in &files {
            self.0.str(&f.path).bytes(&f.size.to_le_bytes()).bytes(&f.mtime_ns.to_le_bytes());
        }
        Ok(self)
    }

    #[must_use]
    pub fn finish(&self) -> Digest {
        self.0.finish()
    }
}

/// The hash of a file's bytes, read in pieces.
pub fn hash_file(path: &Path) -> io::Result<Digest> {
    let mut h = blake3::Hasher::new();
    h.update_reader(File::open(path)?)?;
    Ok(Digest(*h.finalize().as_bytes()))
}

/// A file below a folder: its path from there (`/` between names), size and date.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FolderFile {
    pub path: String,
    pub size: u64,
    pub mtime_ns: u128,
}

/// Every file below `root`, sorted, links followed; `None` when `root` is no folder.
pub fn folder_files(root: &Path) -> io::Result<Option<Vec<FolderFile>>> {
    fn walk(dir: &Path, prefix: &str, depth: usize, out: &mut Vec<FolderFile>) -> io::Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = format!("{prefix}{}", entry.file_name().to_string_lossy());
            let link = entry.file_type()?.is_symlink();
            // A link by what it names; one that names nothing is a file of its own size.
            let meta = if link { fs::metadata(entry.path()).or_else(|_| entry.metadata())? } else { entry.metadata()? };
            if !meta.is_dir() {
                out.push(FolderFile { path, size: meta.len(), mtime_ns: mtime_ns(&meta) });
            } else if depth < MAX_DEPTH {
                walk(&entry.path(), &format!("{path}/"), depth + 1, out)?;
            }
        }
        Ok(())
    }
    if !root.is_dir() {
        return Ok(None);
    }
    let mut out = Vec::new();
    walk(root, "", 0, &mut out)?;
    out.sort_unstable();
    Ok(Some(out))
}

fn mtime_ns(meta: &fs::Metadata) -> u128 {
    meta.modified().ok().and_then(|m| m.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos())
}

/// What went wrong in a bake without failing it, split by whether the same inputs give it again ([`BakeError::is_failure`]).
/// The lasting part is kept with the finish and told again by every skip, so it is never hidden; with a passing one (the
/// disk, a cycle) the run does not count as finished, and the next bake looks again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Leftovers {
    pub lasting: Vec<String>,
    pub passing: Vec<String>,
}

impl Leftovers {
    /// One line under the kind `error` is of.
    pub fn error(&mut self, what: &str, error: &BakeError) {
        let kind = if error.is_failure() { &mut self.lasting } else { &mut self.passing };
        kind.push(format!("{what}: {error}"));
    }

    /// Every product `baker` could not make: the lasting ones in one line per step, with the first as the example.
    pub fn products(&mut self, baker: &Baker) {
        let mut steps: Vec<(String, usize, String)> = Vec::new();
        for (key, error) in baker.failures() {
            if !error.is_failure() {
                self.passing.push(format!("{key}: {error}"));
                continue;
            }
            match steps.last_mut() {
                Some((step, n, _)) if *step == key.step => *n += 1,
                _ => steps.push((key.step.clone(), 1, format!("{key}: {error}"))),
            }
        }
        self.lasting.extend(steps.into_iter().map(|(step, n, first)| format!("{step}: {n} not made, e.g. {first}")));
    }
}

#[derive(Serialize, Deserialize)]
struct Record {
    format: u32,
    stamp: Digest,
    /// Hash of the profile's manifest file.
    manifest: Digest,
    /// Path and size of every file in the folders beside the objects.
    beside: Vec<(String, u64)>,
    notes: Vec<String>,
}

/// A finish that still holds: nothing to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finish {
    pub products: usize,
    /// [`Leftovers::lasting`] of that run, to be told again.
    pub notes: Vec<String>,
}

/// Why a bake has to look at every product.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Look {
    #[error("no finished bake is on record")]
    NeverFinished,
    #[error("something the bake reads changed")]
    Inputs,
    #[error("the list of products changed since")]
    Manifest,
    #[error("{0} products are gone from the store")]
    Products(usize),
    #[error("a file kept beside the products changed")]
    Beside,
    #[error("the store cannot be read")]
    Unreadable,
}

/// `beside` with every file's size; the folder's name leads the path.
fn sizes(store: &Store, beside: &[PathBuf]) -> io::Result<Vec<(String, u64)>> {
    let mut out = Vec::new();
    for folder in beside {
        let files = folder_files(&store.root().join(folder))?.unwrap_or_default();
        out.extend(files.into_iter().map(|f| (format!("{}/{}", folder.display(), f.path), f.size)));
    }
    Ok(out)
}

impl Store {
    fn finish_path(&self, profile: &str) -> PathBuf {
        self.manifest_path(profile).with_extension("finish")
    }

    /// Whether `profile`'s last bake ended without a failure and with nothing left to look at again; not whether it still holds
    /// ([`Self::last_finish`]).
    #[must_use]
    pub fn has_finish(&self, profile: &str) -> bool {
        self.finish_path(profile).is_file()
    }

    /// Whether a bake of `profile` under `stamp` would do nothing: the last one finished under the same stamp, the manifest is
    /// still its own, every product is in the store and the files in `beside` (folders under the store's root) are the same.
    /// Lists the object folders, one call per folder and no call per object.
    pub fn last_finish(&self, profile: &str, stamp: &Digest, beside: &[PathBuf]) -> Result<Finish, Look> {
        let record = fs::read(self.finish_path(profile)).ok().and_then(|b| postcard::from_bytes::<Record>(&b).ok());
        let record = record.filter(|r| r.format == FINISH_FORMAT).ok_or(Look::NeverFinished)?;
        if record.stamp != *stamp {
            return Err(Look::Inputs);
        }
        let bytes = fs::read(self.manifest_path(profile)).map_err(|_| Look::Manifest)?;
        if record.manifest != Digest::of(&bytes) {
            return Err(Look::Manifest);
        }
        if record.beside != sizes(self, beside).map_err(|_| Look::Unreadable)? {
            return Err(Look::Beside);
        }
        let manifest: Manifest = postcard::from_bytes(&bytes).map_err(|_| Look::Manifest)?;
        match manifest.products.values().filter(|d| !self.contains(d)).count() {
            0 => Ok(Finish { products: manifest.products.len(), notes: record.notes }),
            gone => Err(Look::Products(gone)),
        }
    }

    /// Ends the last finish: call before a bake writes anything, so one that is killed or fails leaves none.
    pub fn forget_finish(&self, profile: &str) -> io::Result<()> {
        match fs::remove_file(self.finish_path(profile)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// The very last act of a bake without a failure, after its manifest: `stamp` as it was before the bake read anything.
    pub fn save_finish(&self, profile: &str, stamp: &Digest, beside: &[PathBuf], notes: Vec<String>) -> io::Result<()> {
        let manifest = Digest::of(&fs::read(self.manifest_path(profile))?);
        let record = Record { format: FINISH_FORMAT, stamp: *stamp, manifest, beside: sizes(self, beside)?, notes };
        write_atomic(&self.finish_path(profile), &postcard::to_stdvec(&record).map_err(io::Error::other)?)
    }
}

#[cfg(test)]
#[path = "finish_tests.rs"]
mod tests;
