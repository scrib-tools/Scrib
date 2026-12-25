//! The content-pack side of the pipeline: synthesized mods, archive layers,
//! and record formats (mods.md "Interfaces").

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sf_records::{RecordDb, SourceId};
use sf_vfs::{SourceIndex, Vfs, VfsPath, VfsSource};

use crate::native::{TUNABLES_FOLDER, is_tunables_file};
use crate::{IssueKind, ModId, ModIssue, ModManifest};

/// Implemented by content packs (and by the framework's native record loader)
/// to plug game-specific content into the mod pipeline. Every method has a
/// default, so an adapter implements only what it provides.
pub trait ContentAdapter {
    /// Unique name; synthesized manifests carry it in [`ModManifest::adapter`].
    fn name(&self) -> &str;

    /// Synthesized mods for content the adapter finds by itself (legacy plugins
    /// and their archives, loose legacy data, the content pack's builtin mod).
    /// Problems go to `issues`.
    fn discover(&self, issues: &mut Vec<ModIssue>) -> Vec<ModManifest> {
        let _ = issues;
        Vec::new()
    }

    /// The mods in `folder`, one the player put among the mods that has no `mod.toml`; none: the folder is not of a kind this
    /// adapter knows. Their `root` lies in `folder` and their asset roots are indexed as those of any mod; [`Self::mount`] and
    /// [`Self::stamp`] answer for their archives. One that needs another of the same folder is a choice in it, and new it is off
    /// ([`ModList`](crate::ModList)). An error in `issues` that names one of them keeps that one from loading.
    /// Reads only; also asked of folders that are not installed ([`add_mods`](crate::add_mods)).
    fn folder_mods(&self, folder: &Path, issues: &mut Vec<ModIssue>) -> Vec<ModManifest> {
        let _ = (folder, issues);
        Vec::new()
    }

    /// VFS layers (archives, generated sources) for a mod this adapter
    /// synthesized, lowest priority first. They are mounted below the
    /// manifest's own asset roots, if it has any.
    fn mount(&self, manifest: &ModManifest) -> Result<Vec<Arc<dyn VfsSource>>, String> {
        let _ = manifest;
        Ok(Vec::new())
    }

    /// Record file extensions this adapter applies (lowercase, no dot).
    fn record_extensions(&self) -> &[&str] {
        &[]
    }

    /// Registers the adapter's record kinds before any record file is applied.
    fn register_kinds(&self, db: &mut RecordDb) {
        let _ = db;
    }

    /// Applies one record file (an extension from [`Self::record_extensions`])
    /// into `cx.source`. Non-fatal findings go to [`RecordCx::warn`].
    fn apply_records(&self, cx: &mut RecordCx<'_>, file: &VfsPath) -> Result<(), RecordFileError> {
        let _ = cx;
        Err(RecordFileError::new(format!("{} does not apply record files ({file})", self.name())))
    }

    /// Runs once after every mod's records are applied (adapter-derived sources).
    fn finish_records(&self, db: &mut RecordDb) {
        let _ = db;
    }

    /// Bytes that change whenever a synthesized mod's content may have
    /// changed in a way the pipeline can't stat: the adapter's version, its
    /// archives' sizes and modification times, a hash of generated layers.
    /// Feeds [`LoadedProfile::fingerprint`](crate::LoadedProfile::fingerprint);
    /// files on disk (asset roots) are stat-ed by the pipeline itself.
    fn stamp(&self, manifest: &ModManifest) -> Vec<u8> {
        let _ = manifest;
        Vec::new()
    }

    /// Modern file formats that take a legacy file's slot
    /// (`Vfs::resolve_preferring`), as `(modern extension, legacy extensions
    /// it replaces)`. The report warns when a mod's modern file is shadowed
    /// by a later mod's legacy file.
    fn modern_alternates(&self) -> &[(&str, &[&str])] {
        &[]
    }
}

/// A record file that failed to apply, with a position when the format has one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordFileError {
    pub message: String,
    pub line: Option<u32>,
    pub column: Option<u32>,
    /// [`ModIssue::unread`].
    pub unread: bool,
}

impl RecordFileError {
    pub fn new(message: impl Into<String>) -> Self {
        Self { message: message.into(), line: None, column: None, unread: false }
    }

    /// The file's bytes could not be had.
    pub fn read(error: &io::Error) -> Self {
        Self { unread: crate::could_not_read(error), ..Self::new(format!("read failed: {error}")) }
    }

    /// The issue of record file `path` of `mod_id`.
    pub(crate) fn issue(self, mod_id: &ModId, path: String) -> ModIssue {
        let kind = IssueKind::RecordFile { path, line: self.line, column: self.column, message: self.message };
        ModIssue { unread: self.unread, ..ModIssue::new(Some(mod_id), kind) }
    }

    #[must_use]
    pub fn at(mut self, line: u32, column: u32) -> Self {
        self.line = Some(line);
        self.column = Some(column);
        self
    }
}

impl fmt::Display for RecordFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

/// A mod's own view of the VFS: the layers mounted for it.
///
/// A record file is read from the mod's own layers, never from a later mod
/// that ships the same path. Synthesized mods may also read from the whole
/// VFS (a legacy plugin lives in the shared data folder, not in its archive).
#[derive(Clone, Copy)]
pub struct ModFiles<'a> {
    pub vfs: &'a Vfs,
    pub layers: &'a Range<u16>,
    /// Fall back to the whole VFS when the mod's layers lack a path.
    pub shared: bool,
}

impl ModFiles<'_> {
    /// The layer that provides `path` for this mod (its own highest first).
    pub fn find(&self, path: &VfsPath) -> Option<SourceIndex> {
        let own = self.vfs.providers(path).iter().rev().find(|s| self.layers.contains(&s.0)).copied();
        own.or_else(|| if self.shared { self.vfs.resolve(path) } else { None })
    }

    pub fn contains(&self, path: &VfsPath) -> bool {
        self.find(path).is_some()
    }

    pub fn read(&self, path: &VfsPath) -> io::Result<Vec<u8>> {
        match self.find(path) {
            Some(source) => self.vfs.source(source).read(path),
            None => Err(io::Error::new(io::ErrorKind::NotFound, format!("{path} not found in the mod's files"))),
        }
    }

    /// The record files `entries` (`content.records`) name, in the order they apply. Folder entries
    /// are looked up in the mod's own layers now, so a file added since the last call is found.
    /// A listed file is returned whether it exists or not.
    pub(crate) fn record_files(&self, entries: &[String]) -> Vec<RecordFile> {
        let mut seen: HashSet<VfsPath> = HashSet::new();
        let mut out = Vec::new();
        for entry in entries {
            if let Some(folder) = record_folder(entry) {
                let mut found: BTreeSet<VfsPath> = BTreeSet::new();
                for layer in self.layers.clone() {
                    self.vfs.source(SourceIndex(layer)).visit_files(&mut |p| {
                        if p.as_str().starts_with(&folder) {
                            found.insert(p);
                        }
                    });
                }
                let new = found.into_iter().filter(|p| seen.insert(p.clone()));
                out.extend(new.map(|path| RecordFile { name: path.to_string(), path, listed: false }));
            } else if let Ok(path) = VfsPath::new(entry)
                && seen.insert(path.clone())
            {
                out.push(RecordFile { path, name: entry.clone(), listed: true });
            }
        }
        out
    }

    /// [`Self::record_files`], then the mod's tunables files (`tunables/*.toml`), which no manifest
    /// has to name.
    pub(crate) fn all_record_files(&self, entries: &[String]) -> Vec<RecordFile> {
        let mut out = self.record_files(entries);
        let tunables = self.record_files(&[TUNABLES_FOLDER.to_owned()]);
        let new = tunables.into_iter().filter(|f| is_tunables_file(&f.path) && !out.iter().any(|o| o.path == f.path));
        let new: Vec<RecordFile> = new.collect();
        out.extend(new);
        out
    }

    /// The file on disk, for loaders that map or stream large files.
    pub fn real_path(&self, path: &VfsPath) -> Option<PathBuf> {
        self.find(path).and_then(|source| self.vfs.source(source).real_path(path))
    }
}

/// One record file of a mod ([`ModFiles::record_files`]).
pub(crate) struct RecordFile {
    pub path: VfsPath,
    /// As the manifest spells it, for reports.
    pub name: String,
    /// Named by the manifest itself, not found in a folder entry.
    pub listed: bool,
}

/// The path prefix (`records/`) of a `content.records` entry that is a folder.
pub(crate) fn record_folder(entry: &str) -> Option<String> {
    let folder = entry.ends_with(['/', '\\']).then(|| VfsPath::new(entry).ok()).flatten()?;
    Some(format!("{folder}/"))
}

/// What a record loader gets for one mod.
pub struct RecordCx<'a> {
    pub manifest: &'a ModManifest,
    /// The record source of this mod (named by its id; depends on its dependencies' sources).
    pub source: SourceId,
    pub db: &'a mut RecordDb,
    pub files: ModFiles<'a>,
    pub(crate) sources: &'a HashMap<ModId, SourceId>,
    /// Tunables this mod's files cannot set ([`PersonalMod::baked`](crate::PersonalMod::baked)).
    pub(crate) not_applied: Option<&'a BTreeSet<String>>,
    pub(crate) issues: &'a mut Vec<ModIssue>,
}

impl RecordCx<'_> {
    /// The record source of an earlier loaded mod (masters, dependencies).
    pub fn source_of(&self, id: &ModId) -> Option<SourceId> {
        self.sources.get(id).copied()
    }

    /// Reports an error in `file` and keeps applying it (for formats whose
    /// operations apply independently; return `Err` to reject the whole file).
    pub fn error(&mut self, file: &VfsPath, error: RecordFileError) {
        self.issues.push(error.issue(&self.manifest.id, file.to_string()));
    }

    /// Reports a line of `file` that was skipped while the rest applies. A warning: consumers of a
    /// reload that keep what they had on an error need not, nothing of theirs is missing.
    pub fn skipped_line(&mut self, file: &VfsPath, line: u32, message: impl Into<String>) {
        let kind = IssueKind::SkippedLine { path: file.to_string(), line, message: message.into() };
        self.issues.push(ModIssue::new(Some(&self.manifest.id), kind));
    }

    /// Reports a non-fatal finding in `file`.
    pub fn warn(&mut self, file: &VfsPath, message: impl Into<String>) {
        let kind = IssueKind::RecordWarning { path: file.to_string(), message: message.into() };
        self.issues.push(ModIssue::new(Some(&self.manifest.id), kind));
    }
}
