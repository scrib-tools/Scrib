//! Atomic file replacement (save.md "Corruption safety").
//!
//! A save is never written in place: write `<file>.tmp` beside the target, `fsync` it, read it
//! back and open it as a [`SaveFile`] (preamble, TOC, every section hash), optionally copy the
//! old file to `<file>.bak` if it is worth keeping (a damaged one never replaces a good backup, one with only an optional
//! section bad never a whole one), rename the temp file over the target in one step, then `fsync` the
//! directory (LWN 323076: `rename` is atomic for the name, not the data). The target name always
//! holds a complete save: the backup is a copy, never a move (as POSIX `link` + `rename` or Win32
//! `ReplaceFileW` do). On Windows `std::fs::rename` replaces atomically (`MoveFileExW` with
//! `MOVEFILE_REPLACE_EXISTING`), and directories aren't synced. A file another program holds for a
//! moment (antivirus, sync clients) is retried a few times with backoff, for the rename and for reading an old
//! save; one that stays unreadable is not overwritten. The file layer is a trait so tests can fail each step.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use thiserror::Error;

use crate::container::{ContainerError, Limits, SaveFile};

/// A readable, seekable file (meta-only reads).
pub trait ReadSeek: Read + Seek + Send {}
impl<T: Read + Seek + Send> ReadSeek for T {}

/// The file operations saving needs.
pub trait SaveFs: Send + Sync {
    /// Creates or truncates `path`, writes `bytes` and syncs the data to disk.
    fn write_synced(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;
    fn read(&self, path: &Path) -> io::Result<Vec<u8>>;
    fn open(&self, path: &Path) -> io::Result<Box<dyn ReadSeek>>;
    /// Renames, replacing an existing `to`.
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    /// Copies `from` over `to` (created or truncated) and syncs `to`; `from` is untouched.
    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        let bytes = self.read(from)?;
        self.write_synced(to, &bytes)
    }
    /// Makes renames in `dir` durable (no-op where directories can't be synced).
    fn sync_dir(&self, dir: &Path) -> io::Result<()>;
    fn remove(&self, path: &Path) -> io::Result<()>;
    fn exists(&self, path: &Path) -> bool;
    fn create_dir_all(&self, dir: &Path) -> io::Result<()>;
    /// When `path` was last written: the age of a save whose own date can't be read.
    fn modified(&self, _path: &Path) -> io::Result<SystemTime> {
        Err(io::ErrorKind::Unsupported.into())
    }
    /// Files (not directories) directly in `dir`; empty when `dir` doesn't exist.
    fn list(&self, dir: &Path) -> io::Result<Vec<PathBuf>>;
    /// Subdirectories directly in `dir`; empty when `dir` doesn't exist.
    fn list_dirs(&self, dir: &Path) -> io::Result<Vec<PathBuf>>;
}

/// The real file system.
#[derive(Clone, Copy, Debug, Default)]
pub struct StdFs;

fn entries(dir: &Path, want_dirs: bool) -> io::Result<Vec<PathBuf>> {
    let rd = match fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut out = Vec::new();
    for entry in rd {
        let entry = entry?;
        if entry.file_type()?.is_dir() == want_dirs {
            out.push(entry.path());
        }
    }
    out.sort();
    Ok(out)
}

impl SaveFs for StdFs {
    fn write_synced(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let mut f = OpenOptions::new().write(true).create(true).truncate(true).open(path)?;
        f.write_all(bytes)?;
        f.sync_all()
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        fs::read(path)
    }

    fn open(&self, path: &Path) -> io::Result<Box<dyn ReadSeek>> {
        Ok(Box::new(io::BufReader::new(File::open(path)?)))
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        fs::rename(from, to)
    }

    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        fs::copy(from, to)?;
        OpenOptions::new().write(true).open(to)?.sync_all()
    }

    #[cfg(unix)]
    fn sync_dir(&self, dir: &Path) -> io::Result<()> {
        File::open(dir)?.sync_all()
    }

    #[cfg(not(unix))]
    fn sync_dir(&self, _dir: &Path) -> io::Result<()> {
        Ok(())
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        fs::remove_file(path)
    }

    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn create_dir_all(&self, dir: &Path) -> io::Result<()> {
        fs::create_dir_all(dir)
    }

    fn modified(&self, path: &Path) -> io::Result<SystemTime> {
        fs::metadata(path)?.modified()
    }

    fn list(&self, dir: &Path) -> io::Result<Vec<PathBuf>> {
        entries(dir, false)
    }

    fn list_dirs(&self, dir: &Path) -> io::Result<Vec<PathBuf>> {
        entries(dir, true)
    }
}

/// Which step of [`write_atomic`] failed.
#[derive(Debug, Error)]
pub enum WriteFileError {
    #[error("creating {0}: {1}")]
    CreateDir(PathBuf, #[source] io::Error),
    #[error("writing {0}: {1}")]
    Write(PathBuf, #[source] io::Error),
    #[error("reading back {0}: {1}")]
    ReadBack(PathBuf, #[source] io::Error),
    #[error("{0} doesn't verify after writing: {1}")]
    Verify(PathBuf, #[source] ContainerError),
    #[error("keeping the previous {0} as .bak: {1}")]
    Backup(PathBuf, #[source] io::Error),
    #[error("replacing {0}: {1}")]
    Rename(PathBuf, #[source] io::Error),
}

/// What [`write_atomic`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    pub path: PathBuf,
    /// Where the previous file was copied (`keep_backup` and a previous file worth keeping existed).
    pub backup: Option<PathBuf>,
    /// The directory sync succeeded: the rename survives a power loss. When false the new file
    /// is in place but callers must not delete older saves on its strength.
    pub durable: bool,
}

/// `<path>.<suffix>` (`x.sfsave.tmp`).
pub fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".");
    s.push(suffix);
    PathBuf::from(s)
}

/// How often a file another program holds is tried.
const LOCK_ATTEMPTS: u32 = 5;
/// The first wait between attempts; it doubles (10 + 20 + 40 + 80 ms at most).
const LOCK_BACKOFF: Duration = Duration::from_millis(10);

/// Another program holds the file for a moment (an antivirus, a sync client): the system says busy, or on Windows
/// `ERROR_ACCESS_DENIED` 5 or `ERROR_SHARING_VIOLATION` 32.
fn is_locked(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::ResourceBusy || cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32))
}

/// `op`, retried with backoff while its file is locked.
pub(crate) fn retrying<T>(op: impl Fn() -> io::Result<T>) -> io::Result<T> {
    let mut wait = LOCK_BACKOFF;
    for _ in 1..LOCK_ATTEMPTS {
        match op() {
            Err(e) if is_locked(&e) => {
                std::thread::sleep(wait);
                wait *= 2;
            }
            r => return r,
        }
    }
    op()
}

/// `fs.read`, retried while another program holds the file.
pub fn read_retrying(fs: &dyn SaveFs, path: &Path) -> io::Result<Vec<u8>> {
    retrying(|| fs.read(path))
}

/// What is left of a save file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Health {
    /// Every section checks out.
    Whole,
    /// Only optional sections are bad: it loads.
    Loads,
}

/// Opens `bytes` as a save file and checks every section (hash and decompression).
fn health(bytes: Vec<u8>) -> Result<Health, ContainerError> {
    let lost = SaveFile::open(bytes)?.verify_needed()?;
    Ok(if lost.is_empty() { Health::Whole } else { Health::Loads })
}

/// The save file at `path` reads and every section a load needs checks out: a bad optional one (its picture) alone makes
/// no save a damaged one.
pub fn verifies(fs: &dyn SaveFs, path: &Path) -> bool {
    read_retrying(fs, path).is_ok_and(|bytes| health(bytes).is_ok())
}

/// Something a load needs of the save file at `path` does not check out. Reads it all and changes nothing; a newer build's
/// file is not damaged.
/// Errors: it cannot be read now (another program holds it, it is gone), so nobody knows.
pub fn is_damaged(fs: &dyn SaveFs, path: &Path, limits: &Limits) -> io::Result<bool> {
    let read = SaveFile::open_with(read_retrying(fs, path)?, limits).and_then(|file| file.verify_needed());
    Ok(read.is_err_and(|e| !e.is_newer()))
}

/// The file at `path` is worth a backup over what is at `bak`: it is whole, or it loads and the backup is not whole, or a
/// newer build wrote it and there is none.
/// Errors: it is there and cannot be read, so nobody knows.
fn worth_keeping(fs: &dyn SaveFs, path: &Path, bak: &Path) -> io::Result<bool> {
    match read_retrying(fs, path).map(health) {
        Ok(Ok(Health::Whole)) => Ok(true),
        // A backup that cannot be read now may be whole.
        Ok(Ok(Health::Loads)) => Ok(match read_retrying(fs, bak) {
            // A newer build's, which this one cannot judge, stays too.
            Ok(old) => health(old).map_or_else(|e| !e.is_newer(), |h| h == Health::Loads),
            Err(e) => e.kind() == io::ErrorKind::NotFound,
        }),
        Ok(Err(e)) => Ok(e.is_newer() && !fs.exists(bak)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// Replaces `path` with the save file `bytes` atomically (module docs). On any error the previous
/// file is untouched and no temp file remains; once `path` exists it is never missing.
pub fn write_atomic(fs: &dyn SaveFs, path: &Path, bytes: &[u8], keep_backup: bool) -> Result<Written, WriteFileError> {
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs.create_dir_all(dir).map_err(|e| WriteFileError::CreateDir(dir.to_owned(), e))?;
    let tmp = with_suffix(path, "tmp");
    let cleanup = |err: WriteFileError| {
        let _ = fs.remove(&tmp);
        err
    };
    fs.write_synced(&tmp, bytes).map_err(|e| cleanup(WriteFileError::Write(tmp.clone(), e)))?;
    let back = fs.read(&tmp).map_err(|e| cleanup(WriteFileError::ReadBack(tmp.clone(), e)))?;
    let whole = SaveFile::open(back).and_then(|f| f.verify().into_iter().next().map_or(Ok(()), Err));
    whole.map_err(|e| cleanup(WriteFileError::Verify(tmp.clone(), e)))?;
    let mut backup = None;
    let previous = with_suffix(path, "bak");
    let unkept = |e| cleanup(WriteFileError::Backup(path.to_owned(), e));
    if keep_backup && fs.exists(path) && worth_keeping(fs, path, &previous).map_err(unkept)? {
        retrying(|| fs.copy(path, &previous)).map_err(unkept)?;
        backup = Some(previous);
    }
    retrying(|| fs.rename(&tmp, path)).map_err(|e| cleanup(WriteFileError::Rename(path.to_owned(), e)))?;
    let durable = fs.sync_dir(dir).is_ok();
    Ok(Written { path: path.to_owned(), backup, durable })
}
