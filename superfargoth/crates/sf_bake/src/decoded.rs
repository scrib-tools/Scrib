//! Decoded products shared by the products that read them: a model placed in a hundred cells is read and decoded once,
//! not once per cell.
//!
//! A [`Decoded`] is keyed by product digest, so a shared copy is exactly that product's bytes decoded. Every read still
//! asks for the digest first ([`ProductSource::product_digest`], which in a running step records the dependency), so a
//! step's trace is the same whether the copy was there or not; only reading and decoding are skipped. Nothing waits: two
//! threads that miss the same product at once each decode it.

use std::any::Any;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::{BakeError, Baker, Digest, ProductKey, RunCx};

/// Where products are read: a running step ([`RunCx`], which records them) or the baker itself (`&Baker`, for work
/// between steps).
pub trait ProductSource {
    /// The product's digest, baking it first if needed.
    fn product_digest(&mut self, step: &str, subject: &str) -> Result<Digest, BakeError>;
    /// The bytes of a product whose digest came from [`Self::product_digest`], from the store that holds it (a pinned bake's, [`Baker::pin`]).
    fn product_bytes(&mut self, step: &str, subject: &str, digest: &Digest) -> Result<Vec<u8>, BakeError>;
    /// [`Baker::shared`].
    fn shared<T: Default + Send + Sync + 'static>(&self) -> Arc<T>;
}

impl ProductSource for RunCx<'_> {
    fn product_digest(&mut self, step: &str, subject: &str) -> Result<Digest, BakeError> {
        RunCx::product_digest(self, step, subject)
    }
    fn product_bytes(&mut self, step: &str, subject: &str, digest: &Digest) -> Result<Vec<u8>, BakeError> {
        self.baker.read(step, subject, digest)
    }
    fn shared<T: Default + Send + Sync + 'static>(&self) -> Arc<T> {
        self.baker.shared()
    }
}

impl ProductSource for &Baker {
    fn product_digest(&mut self, step: &str, subject: &str) -> Result<Digest, BakeError> {
        self.product(&ProductKey::new(step, subject))
    }
    fn product_bytes(&mut self, step: &str, subject: &str, digest: &Digest) -> Result<Vec<u8>, BakeError> {
        self.read(step, subject, digest)
    }
    fn shared<T: Default + Send + Sync + 'static>(&self) -> Arc<T> {
        Baker::shared(self)
    }
}

/// What a [`Decoded`] did, cumulative since it was made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DecodeStats {
    /// Product reads (in a step each one a recorded dependency).
    pub reads: u64,
    /// Reads that decoded the product; the rest shared a decoded copy.
    pub decoded: u64,
    /// Time resolving the products read (the first read of one may bake it).
    pub resolve: Duration,
    /// Time reading product bytes from the store (decoded reads only).
    pub read: Duration,
    /// Time decoding (decoded reads only).
    pub decode: Duration,
}

impl std::ops::Add for DecodeStats {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self {
            reads: self.reads + o.reads,
            decoded: self.decoded + o.decoded,
            resolve: self.resolve + o.resolve,
            read: self.read + o.read,
            decode: self.decode + o.decode,
        }
    }
}

impl std::ops::Sub for DecodeStats {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self {
            reads: self.reads - o.reads,
            decoded: self.decoded - o.decoded,
            resolve: self.resolve.saturating_sub(o.resolve),
            read: self.read.saturating_sub(o.read),
            decode: self.decode.saturating_sub(o.decode),
        }
    }
}

#[derive(Default)]
struct Counters {
    reads: AtomicU64,
    decoded: AtomicU64,
    resolve: AtomicU64,
    read: AtomicU64,
    decode: AtomicU64,
}

fn add_nanos(a: &AtomicU64, d: Duration) {
    a.fetch_add(
        u64::try_from(d.as_nanos()).unwrap_or(u64::MAX),
        Ordering::Relaxed,
    );
}

/// Decoded products keyed by their digest, least recently used evicted past a byte budget.
pub struct Decoded<T> {
    budget: usize,
    inner: Mutex<Inner<T>>,
    counters: Counters,
}

struct Entry<T> {
    value: Arc<T>,
    size: usize,
    used: u64,
}

struct Inner<T> {
    map: HashMap<Digest, Entry<T>>,
    /// Which entry was used when, oldest first.
    order: BTreeMap<u64, Digest>,
    bytes: usize,
    clock: u64,
}

impl<T> Decoded<T> {
    /// Holds at most `budget` bytes, or one entry when that alone is larger.
    pub fn new(budget: usize) -> Self {
        let inner = Inner {
            map: HashMap::new(),
            order: BTreeMap::new(),
            bytes: 0,
            clock: 0,
        };
        Self {
            budget,
            inner: Mutex::new(inner),
            counters: Counters::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner<T>> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Product `step`/`subject` decoded, shared when its digest was decoded before. `decode` also says how many bytes the
    /// value holds; what it refuses is not kept.
    pub fn read(
        &self,
        from: &mut impl ProductSource,
        (step, subject): (&str, &str),
        decode: impl FnOnce(&[u8]) -> Result<(T, usize), String>,
    ) -> Result<Arc<T>, BakeError> {
        let c = &self.counters;
        c.reads.fetch_add(1, Ordering::Relaxed);
        let t = Instant::now();
        let digest = from.product_digest(step, subject)?;
        add_nanos(&c.resolve, t.elapsed());
        if let Some(v) = self.get(&digest) {
            return Ok(v);
        }
        let t = Instant::now();
        let bytes = from.product_bytes(step, subject, &digest)?;
        add_nanos(&c.read, t.elapsed());
        let t = Instant::now();
        let (v, size) =
            decode(&bytes).map_err(|e| BakeError::step(&ProductKey::new(step, subject), e))?;
        add_nanos(&c.decode, t.elapsed());
        c.decoded.fetch_add(1, Ordering::Relaxed);
        let v = Arc::new(v);
        self.insert(digest, v.clone(), size);
        Ok(v)
    }

    pub fn get(&self, d: &Digest) -> Option<Arc<T>> {
        let mut g = self.lock();
        let g = &mut *g;
        g.clock += 1;
        let e = g.map.get_mut(d)?;
        g.order.remove(&e.used);
        e.used = g.clock;
        g.order.insert(g.clock, *d);
        Some(e.value.clone())
    }

    pub fn insert(&self, d: Digest, value: Arc<T>, size: usize) {
        let mut g = self.lock();
        g.clock += 1;
        let used = g.clock;
        if let Some(old) = g.map.insert(d, Entry { value, size, used }) {
            g.order.remove(&old.used);
            g.bytes -= old.size;
        }
        g.order.insert(used, d);
        g.bytes += size;
        while g.bytes > self.budget && g.map.len() > 1 {
            let Some(old) = g.order.pop_first().and_then(|(_, k)| g.map.remove(&k)) else {
                break;
            };
            g.bytes -= old.size;
        }
    }

    pub fn contains(&self, d: &Digest) -> bool {
        self.lock().map.contains_key(d)
    }

    /// Bytes held now, as told by who decoded.
    pub fn bytes(&self) -> usize {
        self.lock().bytes
    }

    /// Drops everything held; the counters go on.
    pub fn clear(&self) {
        let mut g = self.lock();
        g.map = HashMap::new();
        g.order.clear();
        g.bytes = 0;
    }

    pub fn stats(&self) -> DecodeStats {
        let c = &self.counters;
        let d = |a: &AtomicU64| Duration::from_nanos(a.load(Ordering::Relaxed));
        DecodeStats {
            reads: c.reads.load(Ordering::Relaxed),
            decoded: c.decoded.load(Ordering::Relaxed),
            resolve: d(&c.resolve),
            read: d(&c.read),
            decode: d(&c.decode),
        }
    }
}

/// What the steps of one [`Baker`] share beside its products, one value per type.
#[derive(Default)]
pub(crate) struct Shared(Mutex<Vec<Arc<dyn Any + Send + Sync>>>);

impl Baker {
    /// The one `T` all steps of this baker share (a cache of [`Decoded`] products), made on first use. It must never change
    /// what a step makes, only how fast.
    pub fn shared<T: Default + Send + Sync + 'static>(&self) -> Arc<T> {
        let mut all = self.shared.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = all.iter().find_map(|v| v.clone().downcast::<T>().ok()) {
            return found;
        }
        let made = Arc::new(T::default());
        all.push(made.clone());
        made
    }

    /// Forgets every [`Self::shared`] value, once no later step reads what they hold. A step that still asks makes a new one.
    pub fn drop_shared(&self) {
        self.shared
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}

#[cfg(test)]
#[path = "decoded_tests.rs"]
mod tests;
