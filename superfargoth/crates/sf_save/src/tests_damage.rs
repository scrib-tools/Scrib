//! Broken saves (`sf_damage`): as they come from a disk, and with a table of contents that lies under a right hash.

use std::io::Cursor;

use sf_damage::Broken;

use super::*;

fn key(name: &str) -> SectionKey {
    SectionKey::new("x", name).unwrap()
}

fn good() -> Vec<u8> {
    let mut w = SaveWriter::new(FileKind::World, &SaveMeta::default());
    w.add(key("small"), 1, SectionFlags::NONE, &[1, 2, 3]).unwrap();
    w.add(key("packed"), 2, SectionFlags::OPTIONAL, &[7; 4000]).unwrap();
    w.finish()
}

/// Every way a save is read.
fn read(bytes: &[u8]) -> Result<(), String> {
    let limits = Limits::default();
    let mut file = Cursor::new(bytes);
    let parts = read_section(&mut file, &limits, &key("packed"), 1 << 20).map(drop).and(read_meta(&mut file, &limits).map(drop));
    let whole = SaveFile::open(bytes.to_vec()).and_then(|f| {
        f.meta()?;
        f.verify().into_iter().next().map_or(Ok(()), Err)
    });
    whole.and(parts).map_err(|e| e.to_string())
}

/// The file with `toc` for its table of contents, and hash and lengths that fit it.
fn sealed(good: &[u8], toc: &[u8]) -> Vec<u8> {
    let mut p = Preamble::decode(good, good.len() as u64, &Limits::default()).unwrap();
    let area = &good[to_usize(p.area_start())..];
    p.toc_len = toc.len() as u64;
    p.total_len = (PREAMBLE_LEN + toc.len() + area.len()) as u64;
    p.toc_hash = toc_hash(&p.encode(), toc);
    [&p.encode()[..], toc, area].concat()
}

fn run(cases: u64, seed: u64) {
    let good = good();
    let toc = PREAMBLE_LEN..to_usize(Preamble::decode(&good, good.len() as u64, &Limits::default()).unwrap().area_start());
    Broken::new("sf_save: file").seed(seed).cases(cases).bytes(&good, read);
    Broken::new("sf_save: table of contents").seed(seed).cases(cases).bytes(&good[toc], |toc| read(&sealed(&good, toc)));
}

#[test]
fn a_broken_save_is_an_error() {
    run(2000, 1);
}

#[test]
#[ignore = "measurement: the long run over broken saves, minutes"]
fn long_run() {
    run(200_000, 2);
}
