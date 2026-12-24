//! Container, atomic-write, slot and CLI tests (save.md "Tests"), on synthetic data.

use std::collections::BTreeMap;
use std::io::{self, Cursor};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::*;

fn key(text: &str) -> SectionKey {
    SectionKey::parse(text).unwrap()
}

fn meta(seq: u64, reason: SaveReason) -> SaveMeta {
    SaveMeta {
        world_id: 0x1234,
        save_id: 0x5600 + u128::from(seq),
        sequence: seq,
        reason,
        character_name: "Tester".into(),
        load_order: vec![ModRef { id: "base".into(), version: "1.0.0".into(), manifest_hash: [7; 32] }],
        party: vec![PartyMember { player_key: 9, name: "Host".into() }],
        grid_cell: 256.0,
        ..SaveMeta::default()
    }
}

/// A file with a raw section, a compressible one and an optional one.
fn sample(seq: u64) -> Vec<u8> {
    sample_of(seq, SaveReason::Manual)
}

fn sample_of(seq: u64, reason: SaveReason) -> Vec<u8> {
    let mut w = SaveWriter::new(FileKind::World, &meta(seq, reason));
    w.add(key("sf/rpg"), 1, SectionFlags::NONE, &encode(&(1u32, "quest".to_owned()))).unwrap();
    let big: Vec<u32> = (0..2000).map(|i| i % 17).collect();
    w.add(key("sf/overlay"), 2, SectionFlags::NONE, &encode(&big)).unwrap();
    w.add(key("sf/thumbnail"), 1, SectionFlags::OPTIONAL, &[1, 2, 3]).unwrap();
    w.finish()
}

/// `bytes` with one bit of `section` flipped.
fn flipped(bytes: &[u8], section: &str) -> Vec<u8> {
    let f = SaveFile::open(bytes.to_vec()).unwrap();
    let at = usize::try_from(f.preamble().area_start() + f.entry(&key(section)).unwrap().offset).unwrap();
    let mut bad = bytes.to_vec();
    bad[at] ^= 1;
    bad
}

#[test]
fn round_trip_orders_sections_and_compresses() {
    let bytes = sample(1);
    let f = SaveFile::open(bytes.clone()).unwrap();
    assert_eq!(f.kind(), FileKind::World);
    assert_eq!(f.meta().unwrap(), meta(1, SaveReason::Manual));
    let keys: Vec<String> = f.entries().iter().map(|e| e.key.to_string()).collect();
    assert_eq!(keys, ["sf/meta", "sf/overlay", "sf/rpg", "sf/thumbnail"]);
    let overlay = f.entry(&key("sf/overlay")).unwrap();
    assert_eq!((overlay.codec, overlay.version), (Codec::Lz4, 2));
    assert!(overlay.stored_len < overlay.raw_len / 4);
    let big: Vec<u32> = decode(&f.raw(&key("sf/overlay")).unwrap()).unwrap();
    assert_eq!(big.len(), 2000);
    assert_eq!(decode::<(u32, String)>(&f.raw(&key("sf/rpg")).unwrap()).unwrap(), (1, "quest".to_owned()));
    assert!(f.entry(&key("sf/thumbnail")).unwrap().flags.contains(SectionFlags::OPTIONAL));
    assert!(f.verify().is_empty());
    // Deterministic: equal input, equal bytes; insertion order doesn't matter.
    assert_eq!(sample(1), bytes);
    let mut w = SaveWriter::new(FileKind::World, &meta(1, SaveReason::Manual));
    w.add(key("sf/thumbnail"), 1, SectionFlags::OPTIONAL, &[1, 2, 3]).unwrap();
    w.add(key("sf/overlay"), 2, SectionFlags::NONE, &encode(&(0..2000).map(|i| i % 17).collect::<Vec<u32>>())).unwrap();
    w.add(key("sf/rpg"), 1, SectionFlags::NONE, &encode(&(1u32, "quest".to_owned()))).unwrap();
    assert_eq!(w.finish(), bytes);
}

#[test]
fn writer_refuses_duplicates_and_meta() {
    let mut w = SaveWriter::new(FileKind::World, &SaveMeta::default());
    w.add(key("sf/rpg"), 1, SectionFlags::NONE, &[]).unwrap();
    assert_eq!(w.add(key("sf/rpg"), 1, SectionFlags::NONE, &[]), Err(WriteError::Duplicate(key("sf/rpg"))));
    assert_eq!(w.add(meta_key(), 1, SectionFlags::NONE, &[]), Err(WriteError::Reserved));
}

#[test]
fn meta_only_read_needs_only_the_head_of_the_file() {
    let bytes = sample(3);
    let (kind, m) = read_meta(&mut Cursor::new(&bytes), &Limits::default()).unwrap();
    assert_eq!((kind, m), (FileKind::World, meta(3, SaveReason::Manual)));
    // Corrupting a later section doesn't stop the list from reading the meta.
    let f = SaveFile::open(bytes.clone()).unwrap();
    let rpg = f.entry(&key("sf/rpg")).unwrap();
    let mut bad = bytes;
    let at = usize::try_from(f.preamble().area_start() + rpg.offset).unwrap();
    bad[at] ^= 1;
    assert!(read_meta(&mut Cursor::new(&bad), &Limits::default()).is_ok());
    let f = SaveFile::open(bad).unwrap();
    assert_eq!(f.verify(), [ContainerError::SectionHash { key: key("sf/rpg") }]);
    assert!(f.raw(&key("sf/overlay")).is_ok());
}

/// What a save list reads of one section, however damaged the others are.
#[test]
fn one_section_is_read_without_the_others() {
    /// Counts the bytes read.
    struct Counted(Cursor<Vec<u8>>, usize);
    impl io::Read for Counted {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.0.read(buf)?;
            self.1 += n;
            Ok(n)
        }
    }
    impl io::Seek for Counted {
        fn seek(&mut self, pos: io::SeekFrom) -> io::Result<u64> {
            self.0.seek(pos)
        }
    }
    let (thumb, limits) = (key("sf/thumbnail"), Limits::default());
    let bytes = flipped(&sample(3), "sf/overlay");
    let mut r = Counted(Cursor::new(bytes.clone()), 0);
    assert_eq!(read_section(&mut r, &limits, &thumb, 3).unwrap(), (1, vec![1, 2, 3]));
    let head = SaveFile::open(bytes.clone()).unwrap().preamble().area_start();
    assert_eq!(r.1 as u64, head + 3, "the head and the section's own bytes");
    // Compressed, bad, too large, absent.
    let read = |bytes: &[u8], k: &str, max| read_section(&mut Cursor::new(bytes), &limits, &key(k), max);
    let f = SaveFile::open(sample(3)).unwrap();
    assert_eq!(read(&sample(3), "sf/overlay", 1 << 20).unwrap(), (2, f.raw(&key("sf/overlay")).unwrap()));
    assert_eq!(read(&bytes, "sf/overlay", 1 << 20), Err(ContainerError::SectionHash { key: key("sf/overlay") }));
    assert_eq!(read(&bytes, "sf/thumbnail", 2), Err(ContainerError::RawLength { key: thumb.clone(), raw_len: 3 }));
    assert_eq!(read(&bytes, "sf/none", 2), Err(ContainerError::Missing(key("sf/none"))));
}

#[test]
fn dormant_sections_copy_byte_for_byte() {
    let src = SaveFile::open(sample(1)).unwrap();
    let e = src.entry(&key("sf/overlay")).unwrap().clone();
    let stored = src.stored(&e.key).unwrap();
    let mut w = SaveWriter::new(FileKind::World, &meta(2, SaveReason::Auto));
    w.add_stored(&e, stored, e.flags.with(SectionFlags::DORMANT)).unwrap();
    assert_eq!(w.add_stored(&e, &stored[1..], SectionFlags::NONE), Err(WriteError::Duplicate(e.key.clone())));
    let out = SaveFile::open(w.finish()).unwrap();
    let copied = out.entry(&e.key).unwrap();
    assert_eq!((copied.hash, copied.version, copied.codec, copied.raw_len), (e.hash, e.version, e.codec, e.raw_len));
    assert!(copied.flags.contains(SectionFlags::DORMANT));
    assert_eq!(out.stored(&e.key).unwrap(), stored);
    let mut w = SaveWriter::new(FileKind::World, &meta(2, SaveReason::Auto));
    assert_eq!(w.add_stored(&e, &stored[1..], SectionFlags::NONE), Err(WriteError::CopyHash(e.key.clone())));
}

/// Opening and fully reading a file: every section decompressed and the meta decoded. Must
/// return, never panic.
fn read_all(bytes: &[u8]) -> Result<(), ContainerError> {
    let f = SaveFile::open(bytes.to_vec())?;
    f.meta()?;
    for e in f.entries() {
        f.raw(&e.key)?;
    }
    let _ = read_meta(&mut Cursor::new(bytes), &Limits::default())?;
    Ok(())
}

#[test]
fn truncation_at_every_offset_is_an_error() {
    let bytes = sample(1);
    for len in 0..bytes.len() {
        let r = read_all(&bytes[..len]);
        assert!(r.is_err(), "truncated to {len} bytes was accepted");
    }
    let mut longer = bytes.clone();
    longer.push(0);
    assert!(matches!(read_all(&longer), Err(ContainerError::Length { .. })));
}

#[test]
fn every_single_bit_flip_is_detected() {
    let bytes = sample(1);
    for i in 0..bytes.len() {
        for bit in 0..8 {
            let mut bad = bytes.clone();
            bad[i] ^= 1 << bit;
            assert!(read_all(&bad).is_err(), "flip of bit {bit} at byte {i} went unnoticed");
        }
    }
}

/// xorshift64*: a tiny deterministic generator for the mutation fuzz.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % n as u64).unwrap()
    }
}

/// Re-signs a mutated TOC (hash and lengths) so mutations reach the TOC decoder and the section
/// checks behind the hash, not just the hash check.
fn resign(bytes: &mut Vec<u8>, toc: &[u8]) {
    let mut out = bytes[..PREAMBLE_LEN].to_vec();
    let tail_start = usize::try_from(u64::from_le_bytes(bytes[8..16].try_into().unwrap()) + u64::from_le_bytes(bytes[16..24].try_into().unwrap()))
        .unwrap()
        .min(bytes.len());
    out.extend_from_slice(toc);
    out.extend_from_slice(&bytes[tail_start..]);
    out[16..24].copy_from_slice(&(toc.len() as u64).to_le_bytes());
    let total = out.len() as u64;
    out[56..64].copy_from_slice(&total.to_le_bytes());
    let mut h = blake3::Hasher::new();
    h.update(&out[..24]);
    h.update(&out[56..64]);
    h.update(toc);
    out[24..56].copy_from_slice(h.finalize().as_bytes());
    *bytes = out;
}

#[test]
fn mutation_fuzz_never_panics() {
    let base = sample(1);
    let f = SaveFile::open(base.clone()).unwrap();
    let toc_range = PREAMBLE_LEN..usize::try_from(f.preamble().area_start()).unwrap();
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for round in 0..20_000 {
        let mut bytes = base.clone();
        // Half the rounds mutate the TOC and re-sign it, so they get past the TOC hash.
        let mut toc = bytes[toc_range.clone()].to_vec();
        let target_toc = round % 2 == 0;
        for _ in 0..=rng.below(4) {
            let buf = if target_toc { &mut toc } else { &mut bytes };
            match rng.below(4) {
                0 if !buf.is_empty() => {
                    let i = rng.below(buf.len());
                    buf[i] = u8::try_from(rng.next() & 0xff).unwrap();
                }
                1 if !buf.is_empty() => {
                    let i = rng.below(buf.len());
                    buf.remove(i);
                }
                2 => {
                    let i = rng.below(buf.len() + 1);
                    buf.insert(i, u8::try_from(rng.next() & 0xff).unwrap());
                }
                _ => {
                    let n = rng.below(buf.len() + 1);
                    buf.truncate(n);
                }
            }
        }
        if target_toc && bytes.len() >= PREAMBLE_LEN {
            resign(&mut bytes, &toc);
        }
        let _ = read_all(&bytes);
    }
}

#[test]
fn limits_are_enforced() {
    let bytes = sample(1);
    let tight = Limits { max_sections: 2, ..Limits::default() };
    assert!(matches!(SaveFile::open_with(bytes.clone(), &tight), Err(ContainerError::TooManySections { count: 4, max: 2 })));
    let tight = Limits { max_toc_len: 8, ..Limits::default() };
    assert!(matches!(SaveFile::open_with(bytes.clone(), &tight), Err(ContainerError::TocBounds { .. })));
    let tight = Limits { max_raw_len: 100, ..Limits::default() };
    assert!(matches!(SaveFile::open_with(bytes, &tight), Err(ContainerError::RawLength { .. })));
}

#[test]
fn malformed_tocs_are_named() {
    let base = sample(1);
    let f = SaveFile::open(base.clone()).unwrap();
    let rebuild = |toc: &[TocEntry]| {
        let mut bytes = base.clone();
        resign(&mut bytes, &encode(&toc.to_vec()));
        read_all(&bytes).unwrap_err()
    };
    let mut toc = f.entries().to_vec();
    toc.swap(0, 1);
    assert_eq!(rebuild(&toc), ContainerError::MetaFirst);
    let mut toc = f.entries().to_vec();
    toc[2].key = toc[1].key.clone();
    assert!(matches!(rebuild(&toc), ContainerError::DuplicateKey(_)));
    let mut toc = f.entries().to_vec();
    toc[1].offset += 1;
    assert!(matches!(rebuild(&toc), ContainerError::Layout { .. }));
    let mut toc = f.entries().to_vec();
    toc[1].raw_len = toc[1].stored_len * 300;
    assert!(matches!(rebuild(&toc), ContainerError::RawLength { .. }));
    let mut toc = f.entries().to_vec();
    toc[1].raw_len += 1;
    assert!(matches!(rebuild(&toc), ContainerError::Decompress { .. } | ContainerError::RawLength { .. }));
    let mut bytes = base.clone();
    bytes[4] = 9;
    assert_eq!(SaveFile::open(bytes).unwrap_err(), ContainerError::UnsupportedVersion { found: 9 });
    let mut bytes = base.clone();
    bytes[0] = b'X';
    assert_eq!(SaveFile::open(bytes).unwrap_err(), ContainerError::BadMagic);
    let mut bytes = base;
    bytes[6] = 5;
    assert_eq!(SaveFile::open(bytes).unwrap_err(), ContainerError::UnknownKind(5));
}

// ---- atomic writes over a fault-injecting file system --------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    /// The data write fails after writing half the bytes (a crash mid-write).
    Write,
    /// The read-back returns a broken preamble (bad sector, lying cache).
    Corrupt,
    /// The read-back returns the last byte flipped: the last section's hash fails.
    CorruptSection,
    ReadBack,
    /// The nth rename fails (0: tmp → target).
    Rename(usize),
    /// The first n renames fail with a Windows sharing violation (error 32).
    #[cfg_attr(not(windows), allow(dead_code))]
    Sharing(usize),
    /// The next removal fails.
    Remove,
    /// Right after the next removal another thread lists the folder.
    Listed,
    /// Right after the next removal another save is written there, and the `.bak` is gone.
    Resaved,
    /// Copying the old file to `.bak` fails.
    Copy,
    SyncDir,
}

#[derive(Default)]
struct MemFs {
    files: Mutex<BTreeMap<PathBuf, Vec<u8>>>,
    fault: Mutex<Option<Fault>>,
    renames: Mutex<usize>,
    /// A path whose contents are recorded after every mutating call.
    watched: Mutex<Option<PathBuf>>,
    seen: Mutex<Vec<Option<Vec<u8>>>>,
    /// Another program holds this path: its next n reads fail.
    locked: Mutex<Option<(PathBuf, usize)>>,
}

impl MemFs {
    fn fail(&self, f: Option<Fault>) {
        *self.fault.lock().unwrap() = f;
        *self.renames.lock().unwrap() = 0;
    }
    fn fault(&self) -> Option<Fault> {
        *self.fault.lock().unwrap()
    }
    fn get(&self, p: &Path) -> Option<Vec<u8>> {
        self.files.lock().unwrap().get(p).cloned()
    }
    fn names(&self) -> Vec<String> {
        self.files.lock().unwrap().keys().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect()
    }
    fn watch(&self, p: &Path) {
        *self.watched.lock().unwrap() = Some(p.to_owned());
        self.seen.lock().unwrap().clear();
    }
    fn record(&self) {
        if let Some(p) = self.watched.lock().unwrap().clone() {
            let now = self.get(&p);
            self.seen.lock().unwrap().push(now);
        }
    }
}

fn injected() -> io::Error {
    io::Error::other("injected fault")
}

impl SaveFs for MemFs {
    fn write_synced(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        if self.fault() == Some(Fault::Write) {
            self.files.lock().unwrap().insert(path.to_owned(), bytes[..bytes.len() / 2].to_vec());
            self.record();
            return Err(injected());
        }
        self.files.lock().unwrap().insert(path.to_owned(), bytes.to_vec());
        self.record();
        Ok(())
    }
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        let mut b = self.get(path).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        if let Some((_, left)) = self.locked.lock().unwrap().as_mut().filter(|(p, left)| p == path && *left > 0) {
            *left -= 1;
            return Err(io::ErrorKind::ResourceBusy.into());
        }
        match self.fault() {
            Some(Fault::ReadBack) => return Err(injected()),
            Some(Fault::Corrupt) => b[0] ^= 1,
            Some(Fault::CorruptSection) => *b.last_mut().unwrap() ^= 1,
            _ => {}
        }
        Ok(b)
    }
    fn open(&self, path: &Path) -> io::Result<Box<dyn ReadSeek>> {
        Ok(Box::new(Cursor::new(self.get(path).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?)))
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        let n = {
            let mut r = self.renames.lock().unwrap();
            *r += 1;
            *r - 1
        };
        match self.fault() {
            Some(Fault::Rename(k)) if k == n => return Err(injected()),
            Some(Fault::Sharing(k)) if n < k => return Err(io::Error::from_raw_os_error(32)),
            _ => {}
        }
        {
            let mut files = self.files.lock().unwrap();
            let b = files.remove(from).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
            files.insert(to.to_owned(), b);
        }
        self.record();
        Ok(())
    }
    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        if self.fault() == Some(Fault::Copy) {
            return Err(injected());
        }
        let b = self.get(from).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        self.write_synced(to, &b)
    }
    fn sync_dir(&self, _dir: &Path) -> io::Result<()> {
        if self.fault() == Some(Fault::SyncDir) { Err(injected()) } else { Ok(()) }
    }
    fn remove(&self, path: &Path) -> io::Result<()> {
        if self.fault() == Some(Fault::Remove) {
            self.fail(None);
            return Err(injected());
        }
        let r = self.files.lock().unwrap().remove(path).map(|_| ()).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound));
        self.record();
        if self.fault() == Some(Fault::Listed) {
            self.fail(None);
            SlotDir::at(path.parent().unwrap().to_owned()).list(self);
        }
        if self.fault() == Some(Fault::Resaved) {
            self.fail(None);
            self.files.lock().unwrap().remove(&with_suffix(path, "bak"));
            self.write_synced(path, &sample(9))?;
        }
        r
    }
    fn exists(&self, path: &Path) -> bool {
        self.files.lock().unwrap().contains_key(path)
    }
    fn create_dir_all(&self, _dir: &Path) -> io::Result<()> {
        Ok(())
    }
    fn list(&self, dir: &Path) -> io::Result<Vec<PathBuf>> {
        Ok(self.files.lock().unwrap().keys().filter(|p| p.parent() == Some(dir)).cloned().collect())
    }
    fn list_dirs(&self, _dir: &Path) -> io::Result<Vec<PathBuf>> {
        Ok(Vec::new())
    }
}

/// Damaged is what a load cannot use, wherever it is broken; not a newer build's file, nor one nobody can read now.
#[test]
fn only_a_broken_file_is_damaged() {
    let path = Path::new("/saves/w/000001-manual.sfsave");
    let fs = MemFs::default();
    let damaged = |bytes: Vec<u8>| {
        fs.write_synced(path, &bytes).unwrap();
        is_damaged(&fs, path, &Limits::default()).unwrap()
    };
    let good = sample(1);
    let with = |at: usize, value: u8| {
        let mut bytes = good.clone();
        bytes[at] = value;
        bytes
    };
    let file = SaveFile::open(good.clone()).unwrap();
    let at = |section: usize| usize::try_from(file.preamble().area_start() + file.entries()[section].offset).unwrap();
    let (needed, optional) = (at(1), good.len() - 1);
    assert!(!damaged(good.clone()) && !damaged(with(optional, !good[optional])));
    assert!(damaged(with(0, !good[0])) && damaged(with(needed, !good[needed])) && damaged(good[..optional].to_vec()));
    assert!(!damaged(with(4, u8::MAX)), "a newer container");
    let read = |held: usize| {
        *fs.locked.lock().unwrap() = Some((path.to_owned(), held));
        is_damaged(&fs, path, &Limits::default()).map_err(|e| e.kind())
    };
    fs.write_synced(path, &with(needed, !good[needed])).unwrap();
    assert_eq!((read(2), read(100)), (Ok(true), Err(io::ErrorKind::ResourceBusy)));
    fs.remove(path).unwrap();
    assert_eq!(read(0), Err(io::ErrorKind::NotFound));
}

#[test]
fn atomic_write_survives_a_failure_at_every_step() {
    let path = Path::new("/saves/w/000001-manual.sfsave");
    let old = sample(1);
    let new = sample(2);
    for fault in [Fault::Write, Fault::Corrupt, Fault::CorruptSection, Fault::ReadBack, Fault::Copy, Fault::Rename(0)] {
        let fs = MemFs::default();
        fs.write_synced(path, &old).unwrap();
        fs.fail(Some(fault));
        let r = write_atomic(&fs, path, &new, true);
        assert!(r.is_err(), "{fault:?} reported success");
        fs.fail(None);
        assert_eq!(fs.get(path).as_deref(), Some(old.as_slice()), "{fault:?} lost the old save");
        assert!(!fs.exists(&with_suffix(path, "tmp")), "{fault:?} left the temp file");
    }
    // A failed directory sync still replaces the file but says it isn't durable.
    let fs = MemFs::default();
    fs.write_synced(path, &old).unwrap();
    fs.fail(Some(Fault::SyncDir));
    let w = write_atomic(&fs, path, &new, true).unwrap();
    assert!(!w.durable);
    assert_eq!(fs.get(path).as_deref(), Some(new.as_slice()));
    assert_eq!(fs.get(&with_suffix(path, "bak")).as_deref(), Some(old.as_slice()));
}

#[test]
fn atomic_write_keeps_one_backup() {
    let fs = MemFs::default();
    let path = Path::new("/s/x.sfsave");
    for (i, seq) in [1u64, 2, 3].into_iter().enumerate() {
        let w = write_atomic(&fs, path, &sample(seq), true).unwrap();
        assert!(w.durable);
        assert_eq!(w.backup.is_some(), i > 0);
    }
    assert_eq!(fs.get(path), Some(sample(3)));
    assert_eq!(fs.get(&with_suffix(path, "bak")), Some(sample(2)));
    assert_eq!(fs.names(), ["x.sfsave", "x.sfsave.bak"]);
}

/// Good, overwritten, damaged, overwritten again: the backup is still the good one, whatever the damage.
#[test]
fn overwriting_a_damaged_save_keeps_its_good_backup() {
    let path = Path::new("/s/000001-manual.sfsave");
    let bak = with_suffix(path, "bak");
    for damaged in [flipped(&sample(2), "sf/rpg"), sample(2)[..40].to_vec(), b"garbage".to_vec(), Vec::new()] {
        let fs = MemFs::default();
        write_atomic(&fs, path, &sample(1), true).unwrap();
        write_atomic(&fs, path, &sample(2), true).unwrap();
        fs.write_synced(path, &damaged).unwrap();
        assert_eq!(write_atomic(&fs, path, &sample(3), true).unwrap().backup, None);
        assert_eq!((fs.get(path), fs.get(&bak)), (Some(sample(3)), Some(sample(1))));
        // The next overwrite of a good save moves the backup on.
        assert_eq!(write_atomic(&fs, path, &sample(4), true).unwrap().backup, Some(bak.clone()));
        assert_eq!(fs.get(&bak), Some(sample(3)));
    }
}

/// Only the optional picture is bad: the save loads, so it is a good one; its overwrite backs it up unless the backup
/// there is whole.
#[test]
fn a_bad_optional_section_makes_no_damaged_save_but_replaces_no_whole_backup() {
    let path = Path::new("/s/000001-manual.sfsave");
    let bak = with_suffix(path, "bak");
    let scratched = flipped(&sample(2), "sf/thumbnail");
    let f = SaveFile::open(scratched.clone()).unwrap();
    assert_eq!(f.verify_needed().unwrap().iter().map(|(k, _)| k.to_string()).collect::<Vec<_>>(), ["sf/thumbnail"]);
    assert!(SaveFile::open(flipped(&scratched, "sf/rpg")).unwrap().verify_needed().is_err());

    let fs = MemFs::default();
    fs.write_synced(path, &scratched).unwrap();
    assert!(verifies(&fs, path));
    let mut newer = sample(1);
    newer[4] = 9;
    // No backup, a damaged one, one as scratched: it goes there. A whole one, one nobody can read now, a newer build's: it does not.
    for (old, locked, kept) in [
        (None, false, true),
        (Some(flipped(&sample(1), "sf/rpg")), false, true),
        (Some(flipped(&sample(1), "sf/thumbnail")), false, true),
        (Some(sample(1)), false, false),
        (Some(sample(1)), true, false),
        (Some(newer), false, false),
    ] {
        let fs = MemFs::default();
        fs.write_synced(path, &scratched).unwrap();
        if let Some(old) = &old {
            fs.write_synced(&bak, old).unwrap();
        }
        *fs.locked.lock().unwrap() = locked.then(|| (bak.clone(), usize::MAX));
        assert_eq!(write_atomic(&fs, path, &sample(3), true).unwrap().backup.is_some(), kept);
        assert_eq!(fs.get(&bak), if kept { Some(scratched.clone()) } else { old });
        assert_eq!(fs.get(path), Some(sample(3)));
    }

    // Rotation: it counts among the kept ones and goes in its turn.
    let quick = |n| sample_of(n, SaveReason::Quick);
    let slots = SlotDir::at(PathBuf::from("/w"));
    fs.write_synced(&slots.path_of(1, SaveReason::Quick), &quick(1)).unwrap();
    fs.write_synced(&slots.path_of(2, SaveReason::Quick), &flipped(&quick(2), "sf/thumbnail")).unwrap();
    assert_eq!(slots.write(&fs, 3, SaveReason::Quick, &quick(3)).unwrap().rotated, [slots.path_of(1, SaveReason::Quick)]);
    assert_eq!(slots.write(&fs, 4, SaveReason::Quick, &quick(4)).unwrap().rotated, [slots.path_of(2, SaveReason::Quick)]);
}

/// Another program holds the old save: for a moment it is waited for and backed up, for good the overwrite is refused.
#[test]
fn overwriting_a_locked_save_keeps_a_backup_or_refuses() {
    let path = Path::new("/s/000001-manual.sfsave");
    let bak = with_suffix(path, "bak");
    let fs = MemFs::default();
    write_atomic(&fs, path, &sample(1), true).unwrap();
    *fs.locked.lock().unwrap() = Some((path.to_owned(), 2));
    assert_eq!(write_atomic(&fs, path, &sample(2), true).unwrap().backup, Some(bak.clone()));
    assert_eq!((fs.get(path), fs.get(&bak)), (Some(sample(2)), Some(sample(1))));
    *fs.locked.lock().unwrap() = Some((path.to_owned(), usize::MAX));
    let refused = write_atomic(&fs, path, &sample(3), true);
    assert!(matches!(&refused, Err(WriteFileError::Backup(p, _)) if p == path), "{refused:?}");
    assert_eq!((fs.get(path), fs.get(&bak)), (Some(sample(2)), Some(sample(1))));
    assert_eq!(fs.names(), ["000001-manual.sfsave", "000001-manual.sfsave.bak"], "no temp file");
}

#[test]
fn std_fs_writes_atomically_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a").join("save.sfsave");
    write_atomic(&StdFs, &path, &sample(1), true).unwrap();
    let w = write_atomic(&StdFs, &path, &sample(2), true).unwrap();
    assert!(w.durable);
    assert_eq!(std::fs::read(&path).unwrap(), sample(2));
    assert_eq!(std::fs::read(with_suffix(&path, "bak")).unwrap(), sample(1));
    assert!(!with_suffix(&path, "tmp").exists());
}

#[test]
fn slots_rotate_automatic_saves_only() {
    let fs = MemFs::default();
    let slots = SlotDir::at(PathBuf::from("/saves/single/w"));
    let reasons = [
        SaveReason::Manual,
        SaveReason::Auto,
        SaveReason::Quick,
        SaveReason::Auto,
        SaveReason::Quick,
        SaveReason::GuestLeft,
        SaveReason::Quick,
        SaveReason::Auto,
        SaveReason::Exit,
        SaveReason::Exit,
        SaveReason::Manual,
    ];
    for reason in reasons {
        let seq = slots.next_sequence(&fs);
        let mut w = SaveWriter::new(FileKind::World, &meta(seq, reason));
        w.add(key("sf/rpg"), 1, SectionFlags::NONE, &[1]).unwrap();
        slots.write(&fs, seq, reason, &w.finish()).unwrap();
    }
    let left: Vec<String> = slots.list(&fs).iter().map(|e| e.path.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(
        left,
        [
            "000001-manual.sfsave",
            "000004-auto.sfsave",
            "000005-quick.sfsave",
            "000006-guestleft.sfsave",
            "000007-quick.sfsave",
            "000008-auto.sfsave",
            "000010-exit.sfsave",
            "000011-manual.sfsave",
        ]
    );
    let all = slots.list(&fs);
    assert!(all.iter().all(|e| e.meta.as_ref().is_ok_and(|m| m.sequence == e.sequence && m.reason == e.reason)));
    assert_eq!(slots.latest(&fs, Some(SaveReason::Quick)).unwrap().sequence, 7);
    assert_eq!(slots.latest(&fs, None).unwrap().sequence, 11);
    // A non-durable write never rotates.
    fs.fail(Some(Fault::SyncDir));
    let w = slots.write(&fs, 12, SaveReason::Quick, &sample_of(12, SaveReason::Quick)).unwrap();
    assert!(w.rotated.is_empty() && !w.written.durable);
    fs.fail(None);
    assert_eq!(slots.list(&fs).iter().filter(|e| e.reason == SaveReason::Quick).count(), 3);
}

/// Two damaged quicksaves on top of the last good one: the next ones never push it out, and nothing damaged is deleted.
#[test]
fn rotation_counts_only_saves_that_verify() {
    let quick = |n| sample_of(n, SaveReason::Quick);
    let fs = MemFs::default();
    let slots = SlotDir::at(PathBuf::from("/w"));
    fs.write_synced(&slots.path_of(1, SaveReason::Quick), &quick(1)).unwrap();
    fs.write_synced(&slots.path_of(2, SaveReason::Quick), &flipped(&quick(2), "sf/rpg")).unwrap();
    fs.write_synced(&slots.path_of(3, SaveReason::Quick), b"garbage").unwrap();
    assert!(slots.write(&fs, 4, SaveReason::Quick, &quick(4)).unwrap().rotated.is_empty(), "the good one of two kept");
    let w = slots.write(&fs, 5, SaveReason::Quick, &quick(5)).unwrap();
    assert_eq!(w.rotated, [slots.path_of(1, SaveReason::Quick)]);
    assert_eq!(slots.list(&fs).iter().map(|e| e.sequence).collect::<Vec<_>>(), [2, 3, 4, 5]);
}

/// A save file of number `seq` and `reason`, dated `wall_clock`.
fn dated(seq: u64, reason: SaveReason, wall_clock: i64) -> Vec<u8> {
    SaveWriter::new(FileKind::World, &SaveMeta { wall_clock, ..meta(seq, reason) }).finish()
}

/// A manual save written over an automatic save's row keeps that file name; the automatic saves after it leave it alone.
#[test]
fn rotation_never_deletes_a_manual_save_written_over_an_automatic_one() {
    let fs = MemFs::default();
    let slots = SlotDir::at(PathBuf::from("/w"));
    let row = slots.path_of(1, SaveReason::Auto);
    slots.write(&fs, 1, SaveReason::Auto, &dated(1, SaveReason::Auto, 1)).unwrap();
    write_atomic(&fs, &row, &dated(2, SaveReason::Manual, 2), true).unwrap();
    let mut rotated = Vec::new();
    for n in 3..=6 {
        rotated.extend(slots.write(&fs, n, SaveReason::Auto, &dated(n, SaveReason::Auto, 1)).unwrap().rotated);
    }
    assert_eq!(rotated, [slots.path_of(3, SaveReason::Auto)], "three automatic saves are kept");
    assert_eq!(fs.get(&row), Some(dated(2, SaveReason::Manual, 2)));
}

/// The kind is what the save says it is, not the row it was written over; the quicksave under it is still the last one.
#[test]
fn a_manual_save_over_a_quicksave_is_manual() {
    let fs = MemFs::default();
    let slots = SlotDir::at(PathBuf::from("/w"));
    let (quick, manual) = (SaveReason::Quick, SaveReason::Manual);
    let row = slots.path_of(2, quick);
    for n in 1..=2 {
        fs.write_synced(&slots.path_of(n, quick), &dated(n, quick, 1)).unwrap();
    }
    write_atomic(&fs, &row, &dated(3, manual, 1), true).unwrap();
    assert_eq!(slots.list(&fs).iter().map(|e| e.reason).collect::<Vec<_>>(), [quick, manual]);
    assert_eq!(slots.latest(&fs, Some(manual)).unwrap().path, row);
    let last_quick = |fs: &MemFs| slots.latest(fs, Some(quick)).unwrap().path;
    assert_eq!(last_quick(&fs), with_suffix(&row, "bak"));
    // Its backup gone, the one before; what does not read is what its name says.
    fs.remove(&with_suffix(&row, "bak")).unwrap();
    assert_eq!(last_quick(&fs), slots.path_of(1, quick));
    fs.write_synced(&row, b"garbage").unwrap();
    assert_eq!(slots.list(&fs)[1].reason, quick);
}

/// Deleting a row deletes that save: the quicksave a manual save was written over comes back as what it is, an older
/// state of the same save goes with it.
#[test]
fn deleting_a_save_leaves_another_kind_of_save_under_it() {
    let (quick, manual) = (SaveReason::Quick, SaveReason::Manual);
    let slots = SlotDir::at(PathBuf::from("/w"));
    let row = slots.path_of(2, quick);
    let bak = with_suffix(&row, "bak");
    // (what the row says, its backup's kind), what is left.
    let after = |save: Vec<u8>, backup: Vec<u8>| {
        let fs = MemFs::default();
        fs.write_synced(&row, &save).unwrap();
        fs.write_synced(&bak, &backup).unwrap();
        delete(&fs, &row).unwrap();
        fs
    };
    let fs = after(dated(3, manual, 1), dated(2, quick, 1));
    let left = slots.list(&fs);
    assert_eq!(left.iter().map(|e| (e.path.clone(), e.reason)).collect::<Vec<_>>(), [(row.clone(), quick)]);
    assert_eq!(slots.latest(&fs, Some(quick)).unwrap().meta.unwrap().sequence, 2, "quickload's");
    assert!(!fs.exists(&bak));
    // Saved over again, it is the backup again; deleted as the row it is, it is gone.
    slots.write(&fs, 2, quick, &dated(4, manual, 1)).unwrap();
    assert_eq!(fs.get(&bak), Some(dated(2, quick, 1)));
    delete(&fs, &row).unwrap();
    slots.list(&fs);
    delete(&fs, &row).unwrap();
    assert!(fs.names().is_empty());

    assert!(after(dated(3, manual, 1), dated(2, manual, 1)).names().is_empty(), "an older state of the same save");
    let damaged = flipped(&sample(2), "sf/rpg");
    assert_eq!(after(damaged.clone(), sample(1)).get(&bak), Some(sample(1)), "the good one of a damaged save");
    assert!(after(dated(3, quick, 1), damaged.clone()).names().is_empty(), "nothing of a damaged one is worth keeping");
    assert!(after(damaged.clone(), damaged).names().is_empty());
    let mut newer = sample(1);
    newer[4] = u8::MAX;
    assert_eq!(after(dated(3, manual, 1), newer.clone()).get(&bak), Some(newer), "nobody here can judge it");
}

/// A save that can't be deleted keeps its backup.
#[test]
fn a_failed_delete_deletes_nothing() {
    let fs = MemFs::default();
    let path = Path::new("/w/000001-manual.sfsave");
    fs.write_synced(path, &sample(2)).unwrap();
    fs.write_synced(&with_suffix(path, "bak"), &sample(1)).unwrap();
    fs.fail(Some(Fault::Remove));
    assert!(delete(&fs, path).is_err());
    assert_eq!(fs.names(), ["000001-manual.sfsave", "000001-manual.sfsave.bak"]);
}

/// BG-478: a background save lists the folder between the two removals, and the older state takes the deleted save's name.
#[test]
fn a_list_filled_in_the_middle_of_a_delete_does_not_bring_the_save_back() {
    let fs = MemFs::default();
    let path = Path::new("/w/000001-manual.sfsave");
    fs.write_synced(path, &sample(2)).unwrap();
    fs.write_synced(&with_suffix(path, "bak"), &sample(1)).unwrap();
    fs.fail(Some(Fault::Listed));
    delete(&fs, path).unwrap();
    assert_eq!(fs.fault(), None, "the folder was listed in between");
    assert!(fs.names().is_empty());

    // A backup nobody can read comes back the same way: the player hears that something is still there.
    fs.write_synced(path, &sample(2)).unwrap();
    fs.write_synced(&with_suffix(path, "bak"), b"broken").unwrap();
    fs.fail(Some(Fault::Listed));
    assert!(delete(&fs, path).is_err());
    assert_eq!(fs.names(), ["000001-manual.sfsave"]);
}

#[test]
fn a_save_written_in_the_middle_of_a_delete_stays() {
    let fs = MemFs::default();
    let path = Path::new("/w/000001-manual.sfsave");
    fs.write_synced(path, &sample(2)).unwrap();
    fs.write_synced(&with_suffix(path, "bak"), &sample(1)).unwrap();
    fs.fail(Some(Fault::Resaved));
    delete(&fs, path).unwrap();
    assert_eq!(fs.get(path), Some(sample(9)));
}

#[test]
fn a_backup_listed_by_its_own_name_belongs_to_its_save() {
    let slots = SlotDir::at(PathBuf::from("/w"));
    let save = slots.path_of(2, SaveReason::Quick);
    assert_eq!(save_of(with_suffix(&save, "bak")), save);
    assert_eq!(save_of(save.clone()), save);
    assert_eq!(save_of("/w/tool.bak".into()), Path::new("/w/tool.bak"), "no slot's");
}

/// A date no clock has reached.
const FUTURE: i64 = 1 << 40;

/// The clock was ahead and got set back: inside a world the save number says what is newest.
#[test]
fn a_clock_set_back_does_not_make_an_older_save_the_newest() {
    let fs = MemFs::default();
    let slots = SlotDir::at(PathBuf::from("/w"));
    let quick = SaveReason::Quick;
    let path = |n| slots.path_of(n, quick);
    fs.write_synced(&path(1), &dated(1, quick, FUTURE)).unwrap();
    fs.write_synced(&path(2), &dated(2, quick, 1000)).unwrap();
    assert_eq!(slots.latest(&fs, Some(quick)).unwrap().path, path(2));
    // The first is overwritten: the newest now, and its future-dated backup the oldest.
    write_atomic(&fs, &path(1), &dated(3, quick, 1001), true).unwrap();
    let order = || newest_first(&fs, [slots.clone()]).into_iter().map(|e| e.path).collect::<Vec<_>>();
    let bak = with_suffix(&path(1), "bak");
    assert_eq!(order(), [path(1), path(2), bak.clone()]);
    assert_eq!(slots.next_sequence(&fs), 4, "past the overwritten save's number, not only the file names'");
    // Even unreadable it comes before its own backup.
    fs.write_synced(&path(1), b"garbage").unwrap();
    assert_eq!(order(), [path(2), path(1), bak]);
}

/// Between worlds only dates tell; one that cannot be right does not decide.
#[test]
fn between_worlds_a_wrong_date_does_not_decide() {
    let newest = |a: &[i64], b: &[i64]| {
        let fs = MemFs::default();
        let dirs = [SlotDir::at(PathBuf::from("/a")), SlotDir::at(PathBuf::from("/b"))];
        for (dir, dates) in dirs.iter().zip([a, b]) {
            for (n, date) in (1..).zip(dates) {
                fs.write_synced(&dir.path_of(n, SaveReason::Quick), &dated(n, SaveReason::Quick, *date)).unwrap();
            }
        }
        let first = newest_first(&fs, dirs).remove(0);
        (first.path.parent().unwrap().to_string_lossy().into_owned(), first.sequence)
    };
    assert_eq!(newest(&[10, 20], &[15]), ("/a".into(), 2));
    assert_eq!(newest(&[10, 20], &[30]), ("/b".into(), 1));
    assert_eq!(newest(&[FUTURE, 20], &[30]), ("/b".into(), 1), "ahead for one save");
    assert_eq!(newest(&[20, 5], &[10]), ("/a".into(), 2), "fell back for one save");
    assert_eq!(newest(&[FUTURE, FUTURE + 2], &[FUTURE + 1]), ("/a".into(), 2), "every date is ahead of the clock now");
}

#[test]
fn slot_listing_reports_unreadable_files() {
    let fs = MemFs::default();
    let slots = SlotDir::at(PathBuf::from("/w"));
    fs.write_synced(&slots.path_of(1, SaveReason::Auto), b"garbage").unwrap();
    fs.write_synced(&slots.path_of(2, SaveReason::Auto), &sample(2)).unwrap();
    fs.write_synced(Path::new("/w/notes.txt"), b"x").unwrap();
    let list = slots.list(&fs);
    assert_eq!(list.len(), 2);
    assert!(list[0].meta.is_err());
    assert_eq!(slots.latest(&fs, None).unwrap().sequence, 2);
    assert_eq!(slots.next_sequence(&fs), 3);
}

#[test]
fn atomic_write_keeps_the_target_present_at_every_step() {
    let fs = MemFs::default();
    let path = Path::new("/s/000003-manual.sfsave");
    let (old, new) = (sample(1), sample(2));
    fs.write_synced(path, &old).unwrap();
    fs.watch(path);
    let w = write_atomic(&fs, path, &new, true).unwrap();
    assert_eq!(w.backup, Some(with_suffix(path, "bak")));
    let seen = fs.seen.lock().unwrap().clone();
    // tmp written, old copied to .bak, tmp renamed over the target: three mutations.
    assert_eq!(seen, [Some(old.clone()), Some(old.clone()), Some(new.clone())]);
    assert_eq!(fs.get(&with_suffix(path, "bak")), Some(old));
    assert_eq!(fs.names(), ["000003-manual.sfsave", "000003-manual.sfsave.bak"]);
}

#[test]
fn atomic_write_rejects_a_temp_file_with_a_bad_section_hash() {
    let fs = MemFs::default();
    let path = Path::new("/s/x.sfsave");
    fs.fail(Some(Fault::CorruptSection));
    let err = write_atomic(&fs, path, &sample(1), true).unwrap_err();
    match err {
        WriteFileError::Verify(p, e) => {
            assert_eq!(p, with_suffix(path, "tmp"));
            assert_eq!(e, ContainerError::SectionHash { key: key("sf/thumbnail") });
        }
        other => panic!("expected a verify error, got {other}"),
    }
    assert!(fs.names().is_empty());
    // Bytes that aren't a save file at all are refused too.
    fs.fail(None);
    assert!(matches!(write_atomic(&fs, path, b"not a save", true), Err(WriteFileError::Verify(_, ContainerError::TooShort { .. }))));
}

#[cfg(windows)]
#[test]
fn atomic_write_retries_a_sharing_violation() {
    let fs = MemFs::default();
    let path = Path::new("/s/x.sfsave");
    fs.fail(Some(Fault::Sharing(2)));
    write_atomic(&fs, path, &sample(1), true).unwrap();
    assert_eq!(fs.get(path), Some(sample(1)));
    fs.fail(Some(Fault::Sharing(10)));
    assert!(matches!(write_atomic(&fs, path, &sample(2), true), Err(WriteFileError::Rename(..))));
    fs.fail(None);
    assert_eq!(fs.get(path), Some(sample(1)));
    assert!(!fs.exists(&with_suffix(path, "tmp")));
}

#[test]
fn slot_listing_restores_an_orphaned_backup() {
    // The crash window of the old two-rename write: the save moved to .bak, the new file never landed.
    let fs = MemFs::default();
    let slots = SlotDir::at(PathBuf::from("/w"));
    let save = slots.path_of(4, SaveReason::Manual);
    fs.write_synced(&with_suffix(&save, "bak"), &sample(4)).unwrap();
    fs.write_synced(&with_suffix(&slots.path_of(5, SaveReason::Manual), "tmp"), b"partial").unwrap();
    let list = slots.list(&fs);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].path, save);
    assert_eq!((list[0].sequence, list[0].reason), (4, SaveReason::Manual));
    assert_eq!(list[0].meta.as_ref().unwrap().sequence, 4);
    assert_eq!(fs.get(&save), Some(sample(4)));
    assert!(!fs.exists(&with_suffix(&save, "bak")));
    assert_eq!(slots.latest(&fs, None).unwrap().path, save);
    // A backup beside its save stays a backup.
    fs.write_synced(&with_suffix(&save, "bak"), &sample(3)).unwrap();
    assert_eq!(slots.list(&fs).len(), 1);
    assert_eq!(fs.get(&with_suffix(&save, "bak")), Some(sample(3)));
}

#[test]
fn list_worlds_reads_hex_folders() {
    let dir = tempfile::tempdir().unwrap();
    let a = SlotDir::world(dir.path(), SaveMode::Single, 0xbeef);
    std::fs::create_dir_all(a.dir()).unwrap();
    std::fs::create_dir_all(saves_dir(dir.path(), SaveMode::Single).join("not-a-world")).unwrap();
    let worlds = list_worlds(&StdFs, dir.path(), SaveMode::Single);
    assert_eq!(worlds, [(0xbeef, a)]);
    assert!(list_worlds(&StdFs, dir.path(), SaveMode::Coop).is_empty());
}

#[test]
fn cli_info_verify_dump() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.sfsave");
    std::fs::write(&path, sample(5)).unwrap();
    let p = path.to_string_lossy().into_owned();
    let run = |args: &[&str], decoders: &[cli::Decoder]| {
        let mut out = Vec::new();
        let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        let code = cli::run(&args, &mut out, decoders);
        (code, String::from_utf8(out).unwrap())
    };
    let (code, text) = run(&["info", &p], &[]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("sf/overlay") && text.contains("lz4") && text.contains("optional"), "{text}");
    assert!(text.contains("sequence 5") && text.contains("\"Tester\""), "{text}");
    let (code, text) = run(&["verify", &p], &[]);
    assert_eq!((code, text.starts_with("ok: 4 sections")), (0, true), "{text}");
    let decoders = [cli::Decoder {
        family: Family { owner: Some("sf".into()), family: "rpg".into() },
        decode: |_, raw| decode::<(u32, String)>(raw).map(|v| format!("{v:?}")).map_err(|e| e.0),
    }];
    let (code, text) = run(&["dump", &p], &decoders);
    assert_eq!(code, 0);
    assert!(text.contains("(1, \"quest\")") && text.contains("== sf/meta") && text.contains("000000  "), "{text}");
    let raw_path = dir.path().join("rpg.bin");
    let (code, _) = run(&["dump", &p, "sf/rpg", "--out", &raw_path.to_string_lossy()], &[]);
    assert_eq!(code, 0);
    assert_eq!(std::fs::read(&raw_path).unwrap(), encode(&(1u32, "quest".to_owned())));
    assert_eq!(run(&["dump", &p, "sf/nope"], &[]).0, 1);
    assert_eq!(run(&["bogus"], &[]).0, 2);
    // A corrupt section fails verify with its name.
    let mut bad = sample(5);
    let len = bad.len();
    bad[len - 1] ^= 0xff;
    std::fs::write(&path, bad).unwrap();
    let (code, text) = run(&["verify", &p], &[]);
    assert_eq!(code, 1);
    assert!(text.contains("sf/thumbnail"), "{text}");
}
