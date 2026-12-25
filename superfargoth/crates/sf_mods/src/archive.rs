//! Downloaded archives (`mod-install.md`): zip and 7z are read, others are known by name so that a page can say what to do with them.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// Endings of the archives [`unpack`] reads.
const READ: [&str; 2] = ["zip", "7z"];
/// Endings of those it does not.
const KNOWN: [&str; 1] = ["rar"];
/// More than any mod unpacks to: beyond it an archive is broken, or made to fill the disk.
const MOST_BYTES: u64 = 200 << 30; // tunables: const (safety capacity, bytes)

fn ends_in(path: &Path, endings: &[&str]) -> bool {
    path.extension().is_some_and(|e| endings.iter().any(|known| e.eq_ignore_ascii_case(known)))
}

/// Whether [`unpack`] reads files of this name.
#[must_use]
pub fn is_archive(path: &Path) -> bool {
    ends_in(path, &READ)
}

/// Whether this is an archive by name, also of a kind that is not read.
#[must_use]
pub fn is_any_archive(path: &Path) -> bool {
    is_archive(path) || ends_in(path, &KNOWN)
}

/// Unpacks `archive` into the folder `into`, which it makes. Links are left out.
///
/// # Errors
/// It is of another kind, broken, locked with a password, has a file that would land outside `into`, or something could not be written.
/// What was unpacked until then stays in `into`: the caller takes it away.
pub fn unpack(archive: &Path, into: &Path) -> io::Result<()> {
    unpack_up_to(archive, into, MOST_BYTES)
}

/// [`unpack`] that stops once it has written `room` bytes and more would follow.
pub(crate) fn unpack_up_to(archive: &Path, into: &Path, mut room: u64) -> io::Result<()> {
    fs::create_dir_all(into)?;
    if ends_in(archive, &["zip"]) {
        unzip(archive, into, &mut room)
    } else if ends_in(archive, &["7z"]) {
        un7z(archive, into, &mut room)
    } else {
        Err(broken("this kind of archive cannot be opened here: unpack it yourself and add the folder"))
    }
}

fn broken(words: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, words.into())
}

fn locked() -> io::Error {
    broken("the archive is locked with a password: unpack it yourself and add the folder")
}

fn unzip(archive: &Path, into: &Path, room: &mut u64) -> io::Result<()> {
    let bad = |e: zip::result::ZipError| match e {
        zip::result::ZipError::Io(e) => e,
        e => broken(e.to_string()),
    };
    let mut zip = zip::ZipArchive::new(io::BufReader::new(File::open(archive)?)).map_err(bad)?;
    for i in 0..zip.len() {
        // Without its data: an encrypted entry does not open.
        let raw = zip.by_index_raw(i).map_err(bad)?;
        if raw.encrypted() {
            return Err(locked());
        }
        drop(raw);
        let mut entry = zip.by_index(i).map_err(bad)?;
        if entry.is_symlink() {
            continue;
        }
        let name = entry.name().map_err(bad)?.into_owned();
        let folder = entry.is_dir() || name.ends_with(['/', '\\']);
        write_entry(&name, folder, &mut entry, into, room)?;
    }
    Ok(())
}

fn un7z(archive: &Path, into: &Path, room: &mut u64) -> io::Result<()> {
    use sevenz_rust2::{ArchiveReader, Error, Password};
    // Of a link its attributes tell: Unix' file type in the upper half.
    const LINK: u32 = 0o120_000;
    let bad = |e: Error| match e {
        Error::Io(e, _) | Error::FileOpen(e, _) => e,
        Error::PasswordRequired | Error::MaybeBadPassword(_) => locked(),
        e => broken(e.to_string()),
    };
    let mut reader = ArchiveReader::open(archive, Password::empty()).map_err(bad)?;
    let mut failed = None;
    let read = reader.for_each_entries(|entry, data| {
        let done = if entry.windows_attributes() >> 16 & 0o170_000 == LINK || entry.is_anti_item() {
            io::copy(data, &mut io::sink()).map(drop)
        } else {
            write_entry(entry.name(), entry.is_directory(), data, into, room)
        };
        failed = done.err();
        Ok(failed.is_none())
    });
    match failed {
        // The first failure is the cause; the reader's own may only follow from it.
        Some(e) => Err(e),
        None => read.map_err(bad),
    }
}

/// Where the entry `name` lies in the folder it is unpacked into; none: outside of it, or no name for a file.
fn inside(name: &str) -> Option<PathBuf> {
    let mut path = PathBuf::new();
    for part in name.split(['/', '\\']).filter(|p| !p.is_empty() && *p != ".") {
        if part == ".." || part.contains([':', '\0']) {
            return None;
        }
        path.push(part);
    }
    (!name.starts_with(['/', '\\'])).then_some(path)
}

fn write_entry(name: &str, folder: bool, data: &mut dyn Read, into: &Path, room: &mut u64) -> io::Result<()> {
    let path = into.join(inside(name).ok_or_else(|| broken(format!("the archive has a file outside its folder: {name}")))?);
    if folder {
        return fs::create_dir_all(path);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    // One byte more than there is room for tells that it is too much.
    let written = io::copy(&mut data.take(*room + 1), &mut File::create(path)?)?;
    *room = room.checked_sub(written).ok_or_else(|| broken("the archive unpacks to more than 200 GB"))?;
    Ok(())
}
