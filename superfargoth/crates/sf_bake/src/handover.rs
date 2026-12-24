//! Files a build read to hash them, kept for the same build to use: on a cold bake each source is read once, not once
//! for its hash and once for the step.
//!
//! One [`Handover`] lives as long as one product's build and is dropped with it, a hit included, so bytes hashed for a
//! plan never pile up over the products that name the same file. All of them together hold at most [`LIMIT_BYTES`];
//! past it a file is dropped after its hash and read again when used. Nothing waits: two builds that hash the same file at
//! the same time each read it (waiting for another build is ruled out, see `Slot`). An authored override is not handed
//! on: it is hashed while planning, for thousands of products at once.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::Digest;

/// What all handovers of a [`crate::Baker`] hold together at most: about the largest source on each of 8 threads.
// tunables: const (a memory bound of the build tool; a smaller one only costs second reads)
pub(crate) const LIMIT_BYTES: u64 = 256 * 1024 * 1024;

pub(crate) struct Handover<'a> {
    /// Bytes held by all handovers of the baker.
    held: &'a AtomicU64,
    files: HashMap<String, (Digest, Vec<u8>)>,
}

impl<'a> Handover<'a> {
    pub(crate) fn new(held: &'a AtomicU64) -> Self {
        Self { held, files: HashMap::new() }
    }

    /// Keeps `bytes`, whose hash is `fp`, unless the limit is reached. The first bytes of a file stay: the build's
    /// planned inputs were recorded with their hash.
    pub(crate) fn keep(&mut self, path: &str, fp: Digest, bytes: Vec<u8>) {
        let len = bytes.len() as u64;
        if self.files.contains_key(path) {
            return;
        }
        if self.held.fetch_add(len, Ordering::Relaxed) + len > LIMIT_BYTES {
            self.held.fetch_sub(len, Ordering::Relaxed);
            return;
        }
        self.files.insert(path.to_owned(), (fp, bytes));
    }

    /// The bytes kept for `path` and their hash; they are the caller's then and count no longer.
    pub(crate) fn take(&mut self, path: &str) -> Option<(Digest, Vec<u8>)> {
        let held = self.files.remove(path)?;
        self.held.fetch_sub(held.1.len() as u64, Ordering::Relaxed);
        Some(held)
    }
}

impl Drop for Handover<'_> {
    fn drop(&mut self) {
        let left: u64 = self.files.values().map(|(_, bytes)| bytes.len() as u64).sum();
        self.held.fetch_sub(left, Ordering::Relaxed);
    }
}
