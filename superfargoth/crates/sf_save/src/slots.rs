//! Save folders, file names and rotation (save.md "Slots and files").
//!
//! ```text
//! <user data>/saves/single/<world id>/<sequence>-<reason>.sfsave
//! <user data>/saves/coop/<world id>/...
//! <user data>/characters/<world id>/<player key>.sfchar
//! ```
//!
//! A folder per world groups a playthrough. Every save is a new file named by its sequence
//! number; automatic saves rotate once a newer one is verified and durable. Overwriting a chosen
//! save keeps the old file as `.bak` until the next verified write; a `.bak` left without its
//! save is restored by [`SlotDir::list`]. [`delete`] leaves a `.bak` that is another save than the deleted one.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::container::{ContainerError, Limits, read_meta};
use crate::fs::{SaveFs, WriteFileError, Written, is_damaged, retrying, verifies, with_suffix, write_atomic};
use crate::meta::{SaveMeta, SaveReason};

/// World save extension.
pub const SAVE_EXT: &str = "sfsave";
/// Guest character file extension.
pub const CHARACTER_EXT: &str = "sfchar";

/// Single-player and co-op world saves live apart (net.md "Saves").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SaveMode {
    Single,
    Coop,
}

impl SaveMode {
    fn dir_name(self) -> &'static str {
        match self {
            Self::Single => "single",
            Self::Coop => "coop",
        }
    }
}

/// How many saves of each automatic kind to keep. Manual saves never rotate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RotationPolicy {
    /// `Auto` and `GuestLeft` saves (both automatic, one rotation).
    pub auto: usize,
    pub quick: usize,
    pub exit: usize,
}

impl Default for RotationPolicy {
    fn default() -> Self {
        Self { auto: 3, quick: 2, exit: 1 }
    }
}

impl RotationPolicy {
    /// The rotation group and its size; `None` for manual saves.
    fn group(&self, reason: SaveReason) -> Option<(&'static [SaveReason], usize)> {
        match reason {
            SaveReason::Manual => None,
            SaveReason::Quick => Some((&[SaveReason::Quick], self.quick)),
            SaveReason::Exit => Some((&[SaveReason::Exit], self.exit)),
            SaveReason::Auto | SaveReason::GuestLeft => Some((&[SaveReason::Auto, SaveReason::GuestLeft], self.auto)),
        }
    }
}

/// One file of a world's folder.
#[derive(Clone, Debug, PartialEq)]
pub struct SlotEntry {
    pub path: PathBuf,
    pub sequence: u64,
    /// What the save says it is; an unreadable one, what its file name says (a row written over keeps its name).
    pub reason: SaveReason,
    /// The meta-only read (preamble, TOC, `sf/meta`); an error for an unreadable file.
    pub meta: Result<SaveMeta, ContainerError>,
    /// When the clock says it was written, Unix seconds: its meta's, for an unreadable one the file's own date. A clock
    /// can be wrong: [`newest_first`] orders.
    pub written: i64,
}

fn unix_seconds(t: SystemTime) -> i64 {
    t.duration_since(UNIX_EPOCH).ok().and_then(|d| i64::try_from(d.as_secs()).ok()).unwrap_or(0)
}

/// What [`newest_first`] sorts by, newest highest: the world's date up to this save (one the clock has reached, then any),
/// the save's number, and a save before its own backup.
type Age = (i64, i64, u64, bool);

impl SlotEntry {
    fn read(fs: &dyn SaveFs, path: PathBuf, (sequence, named): (u64, SaveReason)) -> Self {
        let meta = fs.open(&path).map_err(ContainerError::from).and_then(|mut r| read_meta(&mut r, &Limits::default()).map(|(_, m)| m));
        let (reason, written) = match &meta {
            Ok(m) => (m.reason, m.wall_clock),
            Err(_) => (named, fs.modified(&path).map_or(0, unix_seconds)),
        };
        Self { path, sequence, reason, meta, written }
    }

    /// The save's number in its world: an overwritten one's is its meta's, an unreadable one's its file name's.
    fn number(&self) -> u64 {
        self.meta.as_ref().map_or(self.sequence, |m| m.sequence)
    }
}

/// Every file of `dirs` a load can fall back through, newest first: the saves, the unreadable ones too, and each
/// readable `.bak` kept beside its save. Inside a folder the save numbers order, whatever the clock said; dates only
/// compare one world with another.
pub fn newest_first(fs: &dyn SaveFs, dirs: impl IntoIterator<Item = SlotDir>) -> Vec<SlotEntry> {
    let now = unix_seconds(SystemTime::now());
    let mut out: Vec<(Age, SlotEntry)> = dirs.into_iter().flat_map(|d| d.by_age(fs, now)).collect();
    out.sort_by_key(|(age, _)| std::cmp::Reverse(*age));
    out.into_iter().map(|(_, e)| e).collect()
}

/// What [`SlotDir::write`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotWrite {
    pub written: Written,
    /// Older automatic saves deleted by rotation.
    pub rotated: Vec<PathBuf>,
}

/// One world's save folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotDir {
    dir: PathBuf,
    pub policy: RotationPolicy,
}

/// `<root>/saves/<mode>/`.
pub fn saves_dir(root: &Path, mode: SaveMode) -> PathBuf {
    root.join("saves").join(mode.dir_name())
}

/// World ids print as 32 lowercase hex digits.
pub fn id_hex(id: u128) -> String {
    format!("{id:032x}")
}

/// `<root>/characters/<world id>/<player key>.sfchar`.
pub fn character_path(root: &Path, world_id: u128, player_key: u128) -> PathBuf {
    root.join("characters").join(id_hex(world_id)).join(format!("{}.{CHARACTER_EXT}", id_hex(player_key)))
}

/// The worlds with a save folder under `<root>/saves/<mode>/`.
pub fn list_worlds(fs: &dyn SaveFs, root: &Path, mode: SaveMode) -> Vec<(u128, SlotDir)> {
    let mut out: Vec<(u128, SlotDir)> = fs
        .list_dirs(&saves_dir(root, mode))
        .unwrap_or_default()
        .into_iter()
        .filter_map(|d| {
            let name = d.file_name()?.to_str()?;
            let id = u128::from_str_radix(name, 16).ok().filter(|_| name.len() == 32)?;
            Some((id, SlotDir::at(d)))
        })
        .collect();
    out.sort_by_key(|(id, _)| *id);
    out
}

/// Parses `<sequence>-<reason>.sfsave`.
pub fn parse_file_name(path: &Path) -> Option<(u64, SaveReason)> {
    if path.extension()?.to_str()? != SAVE_EXT {
        return None;
    }
    let stem = path.file_stem()?.to_str()?;
    let (seq, reason) = stem.split_once('-')?;
    Some((seq.parse().ok()?, SaveReason::from_token(reason)?))
}

/// The save a file belongs to: a `.bak` listed under its own name (its rename back failed) is `<save>.bak`. Writing over
/// such a row writes `<save>`, so the backup stays one that is listed and loaded.
pub fn save_of(path: PathBuf) -> PathBuf {
    let main = path.with_extension("");
    if path.extension().is_some_and(|x| x == "bak") && parse_file_name(&main).is_some() { main } else { path }
}

/// Deletes the save at `path` and its `.bak`, an older state of it. A `.bak` that is a save of its own stays, and
/// [`SlotDir::list`] gives it the deleted one's place: one of another kind (the quicksave a manual save was written
/// over), the good one of a damaged save, or one nobody can judge now (a newer build's, a file another program holds).
/// Errors: `path` could not be deleted, and nothing was; or its older state could not, and takes its place.
pub fn delete(fs: &dyn SaveFs, path: &Path) -> io::Result<()> {
    let bak = with_suffix(path, "bak");
    if !fs.exists(&bak) || is_own_save(fs, path, &bak) {
        return fs.remove(path);
    }
    let id = |p: &Path| retrying(|| fs.open(p)).ok().and_then(|mut r| read_meta(&mut r, &Limits::default()).ok()).map(|(_, m)| m.save_id);
    let older = id(&bak);
    fs.remove(path)?;
    match fs.remove(&bak) {
        // A list filled on another thread just now took it for what a crash left, and gave it the deleted save's name.
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            match id(path) {
                now if now.is_some() && now == older => fs.remove(path),
                None if fs.exists(path) => Err(io::Error::other("an older state of the save took its place and cannot be read")),
                _ => Ok(()), // gone, or a save written there since
            }
        }
        done => done,
    }
}

/// The backup `bak` is worth more than an older state of the save at `path`.
fn is_own_save(fs: &dyn SaveFs, path: &Path, bak: &Path) -> bool {
    let kind = |p: &Path| retrying(|| fs.open(p)).ok().and_then(|mut r| read_meta(&mut r, &Limits::default()).ok()).map(|(_, m)| m.reason);
    let older_state = kind(bak).is_some_and(|k| kind(path) == Some(k)) && verifies(fs, path);
    !older_state && !is_damaged(fs, bak, &Limits::default()).unwrap_or(false)
}

impl SlotDir {
    /// The folder of `world_id` under `<root>/saves/<mode>/`.
    pub fn world(root: &Path, mode: SaveMode, world_id: u128) -> Self {
        Self::at(saves_dir(root, mode).join(id_hex(world_id)))
    }

    /// A folder at an explicit path.
    pub fn at(dir: PathBuf) -> Self {
        Self { dir, policy: RotationPolicy::default() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// `000042-quick.sfsave`.
    pub fn file_name(sequence: u64, reason: SaveReason) -> String {
        format!("{sequence:06}-{reason}.{SAVE_EXT}")
    }

    pub fn path_of(&self, sequence: u64, reason: SaveReason) -> PathBuf {
        self.dir.join(Self::file_name(sequence, reason))
    }

    /// The folder's saves by sequence, oldest first, each with its meta-only read. Temp files
    /// are not listed, nor backups whose save exists. An orphaned `<save>.bak` (a crash or a
    /// deleted save left only the backup) is restored to its save's name, or listed under the
    /// `.bak` name if the rename fails.
    pub fn list(&self, fs: &dyn SaveFs) -> Vec<SlotEntry> {
        let mut out: Vec<SlotEntry> = fs
            .list(&self.dir)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|path| {
                let (path, parsed) = match parse_file_name(&path) {
                    Some(parsed) => (path, parsed),
                    None => Self::orphaned_backup(fs, path)?,
                };
                Some(SlotEntry::read(fs, path, parsed))
            })
            .collect();
        out.sort_by(|a, b| (a.sequence, &a.path).cmp(&(b.sequence, &b.path)));
        out
    }

    /// The folder's saves and their readable backups, oldest first.
    fn by_age(&self, fs: &dyn SaveFs, now: i64) -> Vec<(Age, SlotEntry)> {
        let mut out: Vec<(Age, SlotEntry)> = Vec::new();
        for entry in self.list(fs) {
            let bak = with_suffix(&entry.path, "bak");
            let bak = fs.exists(&bak).then(|| SlotEntry::read(fs, bak, (entry.sequence, entry.reason))).filter(|b| b.meta.is_ok());
            // Written after its backup, whatever its own number says.
            let number = entry.number().max(bak.as_ref().map_or(0, SlotEntry::number));
            out.extend(bak.map(|b| ((0, 0, b.number(), false), b)));
            out.push(((0, 0, number, true), entry));
        }
        out.sort_by_key(|(age, _)| *age);
        // A save is no older than those before it. An unreadable file's date counts only on top of the readable ones.
        let last_read = out.iter().rposition(|(_, e)| e.meta.is_ok());
        let (mut reached, mut any) = (0, 0);
        for (i, (age, e)) in out.iter_mut().enumerate() {
            if e.meta.is_ok() || last_read.is_none_or(|last| i > last) {
                any = any.max(e.written);
                reached = if e.written <= now { reached.max(e.written) } else { reached };
            }
            (age.0, age.1) = (reached, any);
        }
        out
    }

    /// `<save>.bak` with no `<save>` beside it: renamed back to `<save>` (the path to list),
    /// else the `.bak` path itself. `None` for anything else.
    fn orphaned_backup(fs: &dyn SaveFs, bak: PathBuf) -> Option<(PathBuf, (u64, SaveReason))> {
        if bak.extension()? != "bak" {
            return None;
        }
        let main = bak.with_extension("");
        let parsed = parse_file_name(&main)?;
        if fs.exists(&main) {
            return None;
        }
        if fs.rename(&bak, &main).is_ok() {
            let _ = fs.sync_dir(main.parent().unwrap_or(Path::new(".")));
            Some((main, parsed))
        } else {
            Some((bak, parsed))
        }
    }

    /// The newest readable save, of `reason` if given; a `.bak` beside its save counts, as for a load.
    pub fn latest(&self, fs: &dyn SaveFs, reason: Option<SaveReason>) -> Option<SlotEntry> {
        newest_first(fs, [self.clone()]).into_iter().find(|e| e.meta.is_ok() && reason.is_none_or(|r| r == e.reason))
    }

    /// One past the highest save number on disk, the file names' and the saves' own (1 for an empty folder).
    pub fn next_sequence(&self, fs: &dyn SaveFs) -> u64 {
        self.by_age(fs, 0).iter().map(|((_, _, number, _), e)| e.sequence.max(*number)).max().map_or(1, |n| n + 1)
    }

    /// Writes a new save atomically, then rotates its automatic group if the write is durable. Only saves that verify
    /// count and go: a damaged one never pushes a good one out, and stays until the player deletes it. The kind is what
    /// the save says it is: a manual one written over an automatic row keeps that file name and never goes.
    pub fn write(&self, fs: &dyn SaveFs, sequence: u64, reason: SaveReason, bytes: &[u8]) -> Result<SlotWrite, WriteFileError> {
        let path = self.path_of(sequence, reason);
        let written = write_atomic(fs, &path, bytes, true)?;
        let mut rotated = Vec::new();
        if let (true, Some((group, keep))) = (written.durable, self.policy.group(reason)) {
            let kind = |e: &SlotEntry| match &e.meta {
                // Not read now: nobody knows, so it stays.
                Err(ContainerError::Io(_)) => None,
                _ => Some(e.reason),
            };
            let same: Vec<SlotEntry> = self.list(fs).into_iter().filter(|e| kind(e).is_some_and(|k| group.contains(&k)) && e.path != path).collect();
            // The new save is one of `keep`; with no more files than that there is nothing to check.
            let mut free = keep.max(1) - 1;
            if same.len() > free {
                for old in same.into_iter().rev().filter(|e| verifies(fs, &e.path)) {
                    if free > 0 {
                        free -= 1;
                    } else if fs.remove(&old.path).is_ok() {
                        rotated.push(old.path);
                    }
                }
            }
            rotated.reverse();
        }
        Ok(SlotWrite { written, rotated })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_round_trip() {
        for reason in SaveReason::ALL {
            let name = SlotDir::file_name(42, reason);
            assert_eq!(parse_file_name(Path::new(&name)), Some((42, reason)));
        }
        assert_eq!(SlotDir::file_name(7, SaveReason::Quick), "000007-quick.sfsave");
        assert_eq!(parse_file_name(Path::new("000007-quick.sfsave.bak")), None);
        assert_eq!(parse_file_name(Path::new("x-quick.sfsave")), None);
        assert_eq!(parse_file_name(Path::new("7-nope.sfsave")), None);
    }

    #[test]
    fn paths_follow_the_layout() {
        let root = Path::new("/u");
        assert_eq!(SlotDir::world(root, SaveMode::Coop, 0xab).dir(), Path::new("/u/saves/coop/000000000000000000000000000000ab"));
        assert_eq!(
            character_path(root, 1, 2),
            Path::new("/u/characters/00000000000000000000000000000001/00000000000000000000000000000002.sfchar")
        );
    }
}
