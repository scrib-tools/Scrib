//! What one file per product costs, against the same bytes appended to pack files (bake.md "Store layout").
//!
//! The rule, written down before the first run (2026-12-23). A product costs its step's work, about 4 ms of one thread
//! (`bake-adapter.md`: 106 s of steps for 26,208 products; a navmesh tile 4-9 ms), plus the store's. Packs risk a store
//! that works, so they are built when they take 10 % off that sum: at least [`WORTH_US`] of thread time a product. A
//! cheaper cure (same files, same names, same guarantees) is built when it takes 20 % off the store's own time.
//!
//! Sizes: four products of five are navmesh tiles, 2.9 KB each on average (`docs/ledger/nav.md` 2026-11-18: 110,783 tiles
//! in 304.5 MiB); the rest 30 KB on average (`bake-adapter.md`: 793 MB for 26,208 products) with a long tail. The two
//! averages are real, the spread around them (log-normal) and the bytes are made up.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "sizes and averages of made-up products"
)]

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rayon::prelude::*;

use crate::store::write_atomic;
use crate::{Digest, Store};

const PRODUCTS: usize = 50_000;
const ROUNDS: usize = 5;
/// Thread time a product that packs must save to be built.
const WORTH_US: f64 = 400.0;
const PACK_BYTES: u64 = 256 << 20;

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn log_normal(&mut self, median: f64, sigma: f64) -> f64 {
        let normal = (-2.0 * self.unit().max(1e-300).ln()).sqrt() * (std::f64::consts::TAU * self.unit()).cos();
        median * (sigma * normal).exp()
    }
}

/// Products of the sizes above; half of every 16 bytes repeats, so LZ4 finds something.
fn products(count: usize) -> Vec<Vec<u8>> {
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    let pool: Vec<u8> = (0..1 << 20).flat_map(|i| if i % 2 == 0 { random.next().to_le_bytes() } else { [7; 8] }).collect();
    (0..count)
        .map(|i| {
            let size = if i % 5 < 4 { random.log_normal(2000.0, 0.9) } else { random.log_normal(8500.0, 1.6) };
            let size = (size as usize).clamp(64, 4 << 20);
            let from = random.next() as usize % (pool.len() - size);
            let mut bytes = pool[from..from + size].to_vec();
            bytes[..8].copy_from_slice(&(i as u64).to_le_bytes());
            bytes
        })
        .collect()
}

fn encode(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() / 2 + 1);
    out.push(1);
    out.extend_from_slice(&lz4_flex::compress_prepend_size(bytes));
    out
}

fn us(time: Duration, count: usize) -> f64 {
    time.as_secs_f64() * 1e6 / count as f64
}

/// `median (least-most)` of the rounds.
fn spread(mut values: Vec<f64>) -> String {
    values.sort_by(f64::total_cmp);
    format!("{:8.1} ({:.1}-{:.1})", values[values.len() / 2], values[0], values[values.len() - 1])
}

#[derive(Default)]
struct Table(Vec<(&'static str, Vec<f64>)>);

impl Table {
    fn add(&mut self, name: &'static str, value: f64) {
        match self.0.iter_mut().find(|(n, _)| *n == name) {
            Some((_, values)) => values.push(value),
            None => self.0.push((name, vec![value])),
        }
    }

    fn median(&self, name: &str) -> f64 {
        let mut values = self.0.iter().find(|(n, _)| *n == name).expect("measured").1.clone();
        values.sort_by(f64::total_cmp);
        values[values.len() / 2]
    }

    fn print(self) {
        for (name, values) in self.0 {
            println!("  {name:<58} {}", spread(values));
        }
    }
}

/// One thread, today's write taken apart, in µs a product.
fn taken_apart(dir: &Path, products: &[Vec<u8>], table: &mut Table) {
    let mut parts = [Duration::ZERO; 8];
    for bytes in products {
        let mut at = Instant::now();
        let mut lap = |part: usize| parts[part] += std::mem::replace(&mut at, Instant::now()).elapsed();
        let digest = Digest::of(bytes);
        lap(0);
        let encoded = encode(bytes);
        lap(1);
        let hex = digest.hex();
        let folder = dir.join("objects").join(&hex[..2]);
        let path = folder.join(&hex[2..]);
        assert!(!path.is_file());
        lap(2);
        fs::create_dir_all(&folder).unwrap();
        lap(3);
        let tmp = folder.join(format!("{}.1-1.tmp", &hex[2..]));
        let mut file = File::create(&tmp).unwrap();
        lap(4);
        file.write_all(&encoded).unwrap();
        lap(5);
        drop(file);
        lap(6);
        fs::rename(&tmp, &path).unwrap();
        lap(7);
    }
    let names = ["hash", "compress", "look whether it is there", "folder", "create", "write", "close", "rename"];
    for (name, part) in names.into_iter().zip(parts) {
        table.add(name, us(part, products.len()));
    }
}

/// A stand-in for a pack: records of `length, digest, check, bytes`, one write each, a new file every [`PACK_BYTES`].
struct Packs<'a> {
    dir: &'a Path,
    /// The open pack, its number and its length.
    open: Mutex<(File, u32, u64)>,
}

const HEADER: usize = 4 + 32 + 8;

impl<'a> Packs<'a> {
    fn new(dir: &'a Path) -> Self {
        Self { dir, open: Mutex::new((File::create(dir.join("0.pack")).unwrap(), 0, 0)) }
    }

    fn put(&self, bytes: &[u8]) -> Digest {
        let digest = Digest::of(bytes);
        let encoded = encode(bytes);
        let mut record = Vec::with_capacity(HEADER + encoded.len());
        record.extend_from_slice(&(encoded.len() as u32).to_le_bytes());
        record.extend_from_slice(&digest.0);
        record.extend_from_slice(&blake3::hash(&encoded).as_bytes()[..8]);
        record.extend_from_slice(&encoded);
        let mut open = self.open.lock().unwrap();
        if open.2 > PACK_BYTES {
            let number = open.1 + 1;
            *open = (File::create(self.dir.join(format!("{number}.pack"))).unwrap(), number, 0);
        }
        open.0.write_all(&record).unwrap();
        open.2 += record.len() as u64;
        digest
    }

    /// Where every product is, from the headers alone.
    fn index(dir: &Path) -> HashMap<Digest, (u32, u64, usize)> {
        let mut index = HashMap::new();
        for number in 0.. {
            let Ok(mut file) = File::open(dir.join(format!("{number}.pack"))) else {
                return index;
            };
            let (mut at, mut header) = (0, [0; HEADER]);
            while file.read_exact(&mut header).is_ok() {
                let len = u32::from_le_bytes(header[..4].try_into().unwrap()) as usize;
                index.insert(Digest(header[4..36].try_into().unwrap()), (number, at + HEADER as u64, len));
                at += (HEADER + len) as u64;
                file.seek(SeekFrom::Start(at)).unwrap();
            }
        }
        unreachable!()
    }
}

fn pool(threads: usize) -> rayon::ThreadPool {
    rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap()
}

fn timed<T>(run: impl FnOnce() -> T) -> (T, Duration) {
    let start = Instant::now();
    let out = run();
    (out, start.elapsed())
}

#[test]
#[ignore = "measurement: one file per product against pack files, where the time of a stored product goes"]
fn measure_one_file_per_product_against_packs() {
    let count = std::env::var("STORE_LAYOUT_PRODUCTS").ok().and_then(|n| n.parse().ok()).unwrap_or(PRODUCTS);
    let threads = std::thread::available_parallelism().unwrap().get();
    let products = products(count);
    let bytes: usize = products.iter().map(Vec::len).sum();
    println!("{count} made-up products, {:.0} MB, {threads} threads, median (least-most) of {ROUNDS} rounds", bytes as f64 / 1e6);
    let (mut parts, mut wide, mut seconds) = (Table::default(), Table::default(), Table::default());
    let mut order: Vec<usize> = (0..count).collect();
    let mut random = Random(3);
    for i in (1..count).rev() {
        order.swap(i, random.next() as usize % (i + 1));
    }
    let asked = &order[..count / 5];
    let pool = pool(threads);
    // Thread time a product: the wall time of all threads.
    let each = |wall: Duration, of: usize| us(wall, of) * threads as f64;
    for _ in 0..ROUNDS {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("objects")).unwrap();
        taken_apart(dir.path(), &products[..count / 5], &mut parts);
        // A flush each, as a store that survives a power cut would need: few, they are slow.
        let flushed = &products[..200];
        let ((), wall) = timed(|| {
            for (i, bytes) in flushed.iter().enumerate() {
                let mut file = File::create(dir.path().join(format!("{i}.flushed"))).unwrap();
                file.write_all(bytes).unwrap();
                file.sync_data().unwrap();
            }
        });
        parts.add("create, write, flush to the disk (not done today)", us(wall, flushed.len()));

        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let (digests, wall) =
            timed(|| pool.install(|| products.par_iter().map(|b| store.put(b, true).unwrap()).collect::<Vec<_>>()));
        wide.add("write: Store::put", each(wall, count));
        drop(store);
        let store = Store::open(dir.path()).unwrap();
        let (found, wall) = timed(|| pool.install(|| digests.iter().filter(|d| store.contains(d)).count()));
        assert_eq!(found, count);
        seconds.add("full look, files: list the folders, find each", wall.as_secs_f64() * 1e3);
        let (read, wall) =
            timed(|| pool.install(|| asked.par_iter().map(|&i| store.get(&digests[i]).unwrap().len()).sum::<usize>()));
        assert_eq!(read, asked.iter().map(|&i| products[i].len()).sum::<usize>());
        wide.add("read in a random order: Store::get", each(wall, asked.len()));
        let ((), wall) = timed(|| dir.close().unwrap());
        seconds.add("delete the store, files", wall.as_secs_f64() * 1e3);

        // The same files without the look and the folder call of each write.
        let dir = tempfile::tempdir().unwrap();
        for shard in 0..=255u8 {
            fs::create_dir_all(dir.path().join("objects").join(format!("{shard:02x}"))).unwrap();
        }
        let ((), wall) = timed(|| {
            pool.install(|| {
                products.par_iter().enumerate().for_each(|(i, bytes)| {
                    let hex = Digest::of(bytes).hex();
                    let path = dir.path().join("objects").join(&hex[..2]).join(&hex[2..]);
                    let tmp = path.with_extension(format!("{i}.tmp"));
                    fs::write(&tmp, encode(bytes)).unwrap();
                    fs::rename(&tmp, &path).unwrap();
                });
            });
        });
        wide.add("write: files, no look first, no folder call", each(wall, count));

        // Hash and compression alone: what no layout saves.
        let (_, wall) =
            timed(|| pool.install(|| products.par_iter().map(|b| (Digest::of(b), encode(b).len())).collect::<Vec<_>>()));
        wide.add("write: hash and compression alone", each(wall, count));

        let dir = tempfile::tempdir().unwrap();
        let packs = Packs::new(dir.path());
        let (_, wall) = timed(|| pool.install(|| products.par_iter().map(|b| packs.put(b)).collect::<Vec<_>>()));
        wide.add("write: appended to packs", each(wall, count));
        let ((), wall) = timed(|| packs.open.lock().unwrap().0.sync_data().unwrap());
        seconds.add("one flush of the open pack to the disk", wall.as_secs_f64() * 1e3);
        let (index, wall) = timed(|| Packs::index(dir.path()));
        assert_eq!(index.len(), count);
        seconds.add("full look, packs: read the headers", wall.as_secs_f64() * 1e3);
        let (read, wall) = timed(|| {
            pool.install(|| {
                asked
                    .par_iter()
                    .map_init(HashMap::<u32, File>::new, |files, &i| {
                        let (number, at, len) = index[&digests[i]];
                        let file =
                            files.entry(number).or_insert_with(|| File::open(dir.path().join(format!("{number}.pack"))).unwrap());
                        let mut encoded = vec![0; len];
                        file.seek(SeekFrom::Start(at)).unwrap();
                        file.read_exact(&mut encoded).unwrap();
                        lz4_flex::decompress_size_prepended(&encoded[1..]).unwrap().len()
                    })
                    .sum::<usize>()
            })
        });
        assert_eq!(read, asked.iter().map(|&i| products[i].len()).sum::<usize>());
        wide.add("read in a random order: packs, files held open", each(wall, asked.len()));
        let ((), wall) = timed(|| dir.close().unwrap());
        seconds.add("delete the store, packs", wall.as_secs_f64() * 1e3);
    }
    let saved = wide.median("write: Store::put") - wide.median("write: appended to packs");
    println!("one thread, a product's write taken apart, µs a product:");
    parts.print();
    println!("{threads} threads, µs of one thread a product:");
    wide.print();
    println!("the whole store, ms:");
    seconds.print();
    println!("packs save {saved:.0} µs a product of the {WORTH_US} that make them worth it");
}

/// The write the measurement takes apart is the store's: same file, same bytes.
#[test]
fn the_measured_write_is_the_stores() {
    let dir = tempfile::tempdir().unwrap();
    let made = products(20);
    let store = Store::open(dir.path()).unwrap();
    for bytes in &made {
        let hex = store.put(bytes, true).unwrap().hex();
        let path = dir.path().join("objects").join(&hex[..2]).join(&hex[2..]);
        assert_eq!(fs::read(&path).unwrap(), encode(bytes));
        write_atomic(&path, &encode(bytes)).unwrap();
        assert_eq!(store.get(&Digest::of(bytes)).unwrap(), *bytes);
    }
}
