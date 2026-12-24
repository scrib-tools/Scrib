//! The bake pipeline: every expensive derived asset (cooked meshes, LODs,
//! terrain tiles, the world index, …) is a *product* made by a *step*,
//! cached by the content of everything it read.
//!
//! The model is a build system with constructive traces and dynamic
//! dependencies (Mokhov, Mitchell, Peyton Jones, *Build Systems à la Carte*,
//! 2018) over a content-addressed store:
//!
//! - A step's `plan` names the inputs it knows up front; `run` may read more
//!   through its [`RunCx`], and those reads are recorded.
//! - A product is reused when the hash of its planned inputs matches the
//!   last trace and every input read during that run still has the same
//!   fingerprint. Otherwise the step runs again.
//! - Outputs are stored by content hash and shared across mod sets; each
//!   profile keeps a [`Manifest`] of the products it uses.
//!
//! A finished bake can feed more steps later, off its own store
//! ([`Baker::pin`]): a game that runs one real step while it plays reads the
//! bake's products and keeps what it makes in a store of its own.
//!
//! The crate is engine-agnostic: hosts supply file and record fingerprints
//! through [`Inputs`], and steps hold whatever handles they need to read
//! domain data. Spec: `docs/specs/bake.md`.

mod chains;
mod decoded;
mod digest;
mod early;
mod finish;
mod handover;
mod look_over;
mod memo;
mod pin;
mod store;

pub use chains::{CHAINS_AT_ONCE, Chain, ChainTime, ChainTimes, TUNABLES, run_chains};
pub use decoded::{DecodeStats, Decoded, ProductSource};
pub use digest::Digest;
pub use finish::{Finish, FolderFile, InputStamp, Leftovers, Look, folder_files, hash_file};
pub use look_over::LookedOver;
pub use memo::{FileHashMemo, StatKey};
pub use pin::NoInputs;
pub use store::{GcReport, Manifest, ObjectTail, StepSize, Store};

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};
use std::time::{Duration, Instant};

use digest::KeyHasher;
use handover::Handover;
use pin::Pin;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use store::Trace;

/// Names one product: which step makes it, from which subject.
///
/// Subjects are step-defined strings (a model path, `"ws/0/3/-2"` for a
/// terrain tile), which keeps steps object-safe and traces readable.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ProductKey {
    pub step: String,
    pub subject: String,
}

impl ProductKey {
    pub fn new(step: impl Into<String>, subject: impl Into<String>) -> Self {
        Self { step: step.into(), subject: subject.into() }
    }
}

impl fmt::Debug for ProductKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}({})", self.step, self.subject)
    }
}

impl fmt::Display for ProductKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

/// Something a product depends on.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Input {
    /// A file as the host resolves it (for example, the winning VFS file).
    File(String),
    /// A record, fingerprinted by the host's per-kind fingerprint function.
    Record { kind: String, id: String },
    /// Another product.
    Product(ProductKey),
}

/// A file's fingerprint, and its bytes when they were read for it ([`Inputs::hash_file`]).
pub type HashedFile = (Digest, Option<Vec<u8>>);

/// Host-provided access to source data and its fingerprints.
///
/// Fingerprints must change whenever the content changes. Hosts usually
/// memoize file hashes by stat ([`FileHashMemo`]) so warm starts hash nothing.
pub trait Inputs: Send + Sync {
    /// The file's fingerprint, or `None` if it doesn't exist.
    fn file_fingerprint(&self, path: &str) -> Result<Option<Digest>, BakeError>;
    /// [`Inputs::file_fingerprint`], and the file's bytes when the host had to read them all to hash them: the build
    /// that asked uses those instead of reading the file a second time. The bytes must be the ones the fingerprint is
    /// of. Never blocks on another caller. The default hands nothing on.
    fn hash_file(&self, path: &str) -> Result<Option<HashedFile>, BakeError> {
        Ok(self.file_fingerprint(path)?.map(|fp| (fp, None)))
    }
    fn read_file(&self, path: &str) -> Result<Vec<u8>, BakeError>;
    /// The record's fingerprint, or `None` if it doesn't exist.
    fn record_fingerprint(&self, kind: &str, id: &str) -> Result<Option<Digest>, BakeError>;
}

/// A kind of product. Implementations must be deterministic: the same
/// inputs give bit-identical output, whatever the thread count.
pub trait Step: Send + Sync + 'static {
    /// Stable identifier, e.g. `"mesh.cook"`.
    fn id(&self) -> &'static str;
    /// Bump to invalidate every product of this step.
    fn version(&self) -> u32;
    /// Declares the inputs and parameters known before running. Cheap.
    fn plan(&self, _subject: &str, _cx: &mut PlanCx) -> Result<(), BakeError> {
        Ok(())
    }
    /// Produces the output. Reads go through `cx` so they are tracked.
    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError>;
    /// An authored file that, when present, *is* the product (mods can ship
    /// hand-made LODs). Authored beats derived.
    fn override_path(&self, _subject: &str) -> Option<String> {
        None
    }
    /// Whether the store should LZ4 the output (no for already-compressed data).
    fn compress(&self) -> bool {
        true
    }
}

/// Collects a step's planned inputs and parameters.
#[derive(Default)]
pub struct PlanCx {
    inputs: BTreeSet<Input>,
    params: BTreeMap<String, Vec<u8>>,
}

impl PlanCx {
    pub fn input(&mut self, input: Input) -> &mut Self {
        self.inputs.insert(input);
        self
    }

    pub fn file(&mut self, path: impl Into<String>) -> &mut Self {
        self.input(Input::File(path.into()))
    }

    pub fn record(&mut self, kind: impl Into<String>, id: impl Into<String>) -> &mut Self {
        self.input(Input::Record { kind: kind.into(), id: id.into() })
    }

    pub fn product(&mut self, step: impl Into<String>, subject: impl Into<String>) -> &mut Self {
        self.input(Input::Product(ProductKey::new(step, subject)))
    }

    /// A setting that changes the output (quality tier, target error, …).
    pub fn param(&mut self, name: impl Into<String>, value: impl Into<Vec<u8>>) -> &mut Self {
        self.params.insert(name.into(), value.into());
        self
    }
}

/// A running step's window onto its inputs. Every read is recorded.
pub struct RunCx<'a> {
    baker: &'a Baker,
    chain: &'a [ProductKey],
    planned: &'a BTreeSet<Input>,
    dynamic: BTreeMap<Input, Digest>,
    handover: Handover<'a>,
}

/// Reads products by digest, from any thread ([`RunCx::product_reader`]). It records nothing: ask only for
/// digests this run got from [`RunCx::product_digest`], or the product has a dependency no trace knows.
#[derive(Clone, Debug)]
pub struct ProductReader<'a> {
    store: &'a Store,
    pins: Vec<Arc<Pin>>,
}

impl ProductReader<'_> {
    pub fn get(&self, digest: &Digest) -> Result<Vec<u8>, BakeError> {
        // A digest names the bytes, so any store that has them will do: a pinned product is in its pin's alone.
        let has = |s: &&Store| s.contains(digest);
        let pinned = || self.pins.iter().map(|pin| pin.store()).find(has);
        let own = self.pins.is_empty() || has(&self.store);
        Ok(if own { self.store } else { pinned().unwrap_or(self.store) }.get(digest)?)
    }
}

impl<'a> RunCx<'a> {
    /// For a step over many products: record each with [`RunCx::product_digest`], then read them in parallel
    /// here. Both together record what [`RunCx::product`] does.
    pub fn product_reader(&self) -> ProductReader<'a> {
        ProductReader { store: &self.baker.store, pins: self.baker.pins() }
    }

    /// A file's bytes. When this build had to read the file to hash it (a cold bake), these are the bytes it hashed,
    /// so the file is read once, and one that changes between hash and use still gives a product recorded under the
    /// hash of what it was made from. When the hash was known already the file is read here and not hashed again.
    pub fn read_file(&mut self, path: &str) -> Result<Vec<u8>, BakeError> {
        let input = Input::File(path.to_owned());
        let (fp, bytes) = match self.handover.take(path) {
            Some(held) => held,
            None => match self.fingerprint(&input)? {
                Digest::MISSING => return Err(BakeError::MissingInput(input)),
                // Hashed just now, or its hash was known.
                fp => match self.handover.take(path) {
                    Some(held) => held,
                    None => (fp, self.baker.inputs.read_file(path)?),
                },
            },
        };
        self.note(input, fp);
        Ok(bytes)
    }

    /// Whether a file exists, recorded as a dependency (so a file appearing
    /// later invalidates this product).
    pub fn file_exists(&mut self, path: &str) -> Result<bool, BakeError> {
        let input = Input::File(path.to_owned());
        let fp = self.fingerprint(&input)?;
        self.note(input, fp);
        Ok(fp != Digest::MISSING)
    }

    /// Records a dependency on a record; the step reads its value through
    /// its own handle. Returns the fingerprint.
    pub fn record(&mut self, kind: &str, id: &str) -> Result<Digest, BakeError> {
        let input = Input::Record { kind: kind.to_owned(), id: id.to_owned() };
        let fp = self.fingerprint(&input)?;
        self.note(input, fp);
        Ok(fp)
    }

    /// A file's fingerprint ([`Digest::MISSING`] if absent), recorded as a
    /// dependency without reading the file: for index products that name
    /// the exact source version their entries came from.
    pub fn file_fingerprint(&mut self, path: &str) -> Result<Digest, BakeError> {
        let input = Input::File(path.to_owned());
        let fp = self.fingerprint(&input)?;
        self.note(input, fp);
        Ok(fp)
    }

    /// Another product's digest (its store object), baking it first if
    /// needed, without reading its bytes: for index products over many
    /// large products.
    pub fn product_digest(&mut self, step: &str, subject: &str) -> Result<Digest, BakeError> {
        let input = Input::Product(ProductKey::new(step, subject));
        let digest = self.fingerprint(&input)?;
        self.note(input, digest);
        Ok(digest)
    }

    /// Whether another product builds (baking it first if needed), recorded
    /// as a dependency either way: a product that fails to build is an answer
    /// ([`BakeError::is_failure`]; fingerprint [`Digest::FAILED`]), so a
    /// product that reads only those that build (a graph falling back past a
    /// rejected clip) is rebuilt when one starts or stops building. I/O
    /// errors and cycles are returned.
    pub fn product_builds(&mut self, step: &str, subject: &str) -> Result<bool, BakeError> {
        let input = Input::Product(ProductKey::new(step, subject));
        match self.fingerprint(&input) {
            Ok(digest) => {
                self.note(input, digest);
                Ok(true)
            }
            Err(e) if e.is_failure() => {
                self.note(input, Digest::FAILED);
                Ok(false)
            }
            Err(e) => Err(e),
        }
    }

    /// Another product's bytes, baking it first if needed.
    pub fn product(&mut self, step: &str, subject: &str) -> Result<Vec<u8>, BakeError> {
        let input = Input::Product(ProductKey::new(step, subject));
        let digest = self.fingerprint(&input)?;
        self.note(input, digest);
        self.baker.read(step, subject, &digest)
    }

    /// The end of another product (baking it first if needed), read in place: for a few bytes behind a large
    /// product. An object the store compressed is read whole.
    pub fn product_tail(&mut self, step: &str, subject: &str) -> Result<ObjectTail, BakeError> {
        let digest = self.product_digest(step, subject)?;
        self.baker.tail(step, subject, &digest)
    }

    fn fingerprint(&mut self, input: &Input) -> Result<Digest, BakeError> {
        self.baker.fingerprint(input, self.chain, &mut self.handover)
    }

    fn note(&mut self, input: Input, fp: Digest) {
        if !self.planned.contains(&input) {
            self.dynamic.insert(input, fp);
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum BakeError {
    #[error("bake store I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("no step named {0:?} is registered")]
    UnknownStep(String),
    #[error("missing input {0:?}")]
    MissingInput(Input),
    /// A product of a pinned step ([`Baker::pin`]) that the finished bake did
    /// not make.
    #[error("{0}, which is not in the finished bake")]
    NotInBake(ProductKey),
    #[error("dependency cycle: {0:?}")]
    Cycle(Vec<ProductKey>),
    #[error("{key}: {message}")]
    Step { key: ProductKey, message: String },
    #[error("{key} needs {source}")]
    Dependency { key: ProductKey, source: Arc<BakeError> },
    #[error("{0}")]
    Other(String),
}

impl BakeError {
    /// Convenience for step implementations.
    pub fn step(key: &ProductKey, message: impl fmt::Display) -> Self {
        Self::Step { key: key.clone(), message: message.to_string() }
    }

    /// The store or a file failed ([`Self::Io`]), here or in a product this one needs: the same bake may pass the next time.
    pub fn is_io(&self) -> bool {
        match self {
            Self::Io(_) => true,
            Self::Dependency { source, .. } => source.is_io(),
            _ => false,
        }
    }

    /// A product's own failure (its step, or a step it needs, refused the
    /// inputs), as opposed to the bake failing around it (store I/O, a
    /// dependency cycle): the same inputs fail the same way again.
    pub fn is_failure(&self) -> bool {
        match self {
            Self::Io(_) | Self::Cycle(_) => false,
            Self::Dependency { source, .. } => source.is_failure(),
            Self::UnknownStep(_)
            | Self::MissingInput(_)
            | Self::NotInBake(_)
            | Self::Step { .. }
            | Self::Other(_) => true,
        }
    }
}

/// How a product was obtained this session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The trace matched; nothing ran.
    Hit,
    /// The step ran.
    Built,
    /// An authored override file was used.
    Override,
}

/// Per-step counters for one session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StepStats {
    pub hits: u32,
    pub built: u32,
    pub overrides: u32,
    pub failed: u32,
    /// Products this step resolved while another thread had the same product
    /// in flight (also counted above). The bake never waits on an in-flight
    /// product (bake.md "Concurrency"); it resolves it again, with the same
    /// result. Nonzero means a dependency was not scheduled ahead of its
    /// dependents (usually a dynamic read the host could bake first).
    pub duplicates: u32,
    /// Time spent running the step itself (not waiting for dependencies).
    pub run_time: Duration,
    pub bytes_written: u64,
}

/// The result of [`Baker::bake`].
#[derive(Debug)]
pub struct BakeReport {
    pub products: Vec<(ProductKey, Result<Digest, Arc<BakeError>>)>,
    pub steps: BTreeMap<&'static str, StepStats>,
    pub elapsed: Duration,
}

impl BakeReport {
    pub fn failures(&self) -> impl Iterator<Item = (&ProductKey, &Arc<BakeError>)> {
        self.products.iter().filter_map(|(k, r)| r.as_ref().err().map(|e| (k, e)))
    }
}

type SlotResult = Result<(Digest, Outcome), Arc<BakeError>>;

/// One product's result for the session.
///
/// Never waited on (bake.md "Concurrency"): a thread that needs a product
/// that is claimed but not finished resolves it itself instead of blocking,
/// because inside rayon the claim holder may be suspended under the waiter
/// (work stealing) and a blocking wait could never end. Steps are
/// deterministic, so whichever result is published first is the result.
#[derive(Default)]
struct Slot {
    claimed: AtomicBool,
    done: OnceLock<SlotResult>,
}

/// What a product needs before its cache check, decided once per product.
enum Prep {
    /// An authored override file and its fingerprint.
    Override(String, Digest),
    Plan(PlanCx),
}

impl Prep {
    fn planned_products(&self) -> impl Iterator<Item = &ProductKey> {
        let inputs = match self {
            Self::Override(..) => None,
            Self::Plan(plan) => Some(&plan.inputs),
        };
        inputs.into_iter().flatten().filter_map(|input| match input {
            Input::Product(key) => Some(key),
            _ => None,
        })
    }
}

/// The planned dependency graph of one [`Baker::bake`] call.
struct Graph {
    keys: Vec<ProductKey>,
    slots: Vec<Arc<Slot>>,
    preps: Vec<Mutex<Option<Result<Prep, BakeError>>>>,
    /// Planned dependencies not yet finished, per product.
    pending: Vec<AtomicUsize>,
    dependents: Vec<Vec<usize>>,
}

/// Runs steps against a store. One `Baker` per bake session (per profile);
/// it remembers what it resolved, so each product is planned once.
///
/// A clone is another handle on the same session (steps, results, counters, shared copies), so that chains of steps can
/// run side by side, each on a thread of its own outside the rayon pool ([`run_chains`]). A chain starts only after those whose products
/// or steps it reads have ended: a product asked for before its step is registered fails for the whole session.
#[derive(Clone)]
pub struct Baker {
    store: Store,
    inputs: Arc<dyn Inputs>,
    steps: Arc<RwLock<HashMap<&'static str, Arc<dyn Step>>>>,
    pins: Arc<RwLock<Vec<Arc<Pin>>>>,
    resolved: Arc<Mutex<HashMap<ProductKey, Arc<Slot>>>>,
    stats: Arc<Mutex<BTreeMap<&'static str, StepStats>>>,
    /// Bytes all [`Handover`]s hold now.
    handed: Arc<AtomicU64>,
    shared: Arc<decoded::Shared>,
}

impl Baker {
    pub fn new(store: Store, inputs: Arc<dyn Inputs>) -> Self {
        Self {
            store,
            inputs,
            steps: Arc::default(),
            pins: Arc::default(),
            resolved: Arc::default(),
            stats: Arc::default(),
            handed: Arc::default(),
            shared: Arc::default(),
        }
    }

    /// Registers a step; replaces any step with the same id.
    pub fn register(&mut self, step: impl Step) -> &mut Self {
        self.steps.write().unwrap_or_else(PoisonError::into_inner).insert(step.id(), Arc::new(step));
        self
    }

    /// The ids of every step registered so far, sorted.
    pub fn step_ids(&self) -> Vec<&'static str> {
        let mut ids: Vec<&'static str> = self.steps.read().unwrap_or_else(PoisonError::into_inner).keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    /// Resolves one product (baking it and its dependencies if needed).
    pub fn product(&self, key: &ProductKey) -> Result<Digest, BakeError> {
        self.schedule(std::slice::from_ref(key));
        self.resolve(key, &[]).map(|(d, _)| d)
    }

    /// Resolves many products in parallel. Failures don't stop the others. What the store failed (not the product's own
    /// step, [`BakeError::is_failure`]) gets one more try once everything else is done (BG-487).
    pub fn bake(&self, keys: &[ProductKey]) -> BakeReport {
        let start = Instant::now();
        // What this call met: what it planned, and what its failures name behind that (dynamic reads, earlier calls).
        let mut met: HashSet<ProductKey> = self.schedule(keys).into_iter().collect();
        let mut again = Vec::new();
        for key in keys {
            let Err(e) = self.resolve(key, &[]) else { continue };
            if e.is_io() {
                again.push(key.clone());
                let mut e = &e;
                while let BakeError::Dependency { key, source } = e {
                    met.insert(key.clone());
                    e = source;
                }
            }
        }
        if !again.is_empty() {
            self.forget_store_failures(&met);
            self.schedule(&again);
        }
        let products = keys
            .iter()
            .map(|k| {
                let r = self.resolve(k, &[]).map(|(d, _)| d).map_err(Arc::new);
                (k.clone(), r)
            })
            .collect();
        BakeReport { products, steps: self.step_stats(), elapsed: start.elapsed() }
    }

    /// Drops what this session knows of `met` that the store failed, and of products whose object is no longer in it. Not
    /// other failures: a chain beside this one would get a try more or less, by chance.
    fn forget_store_failures(&self, met: &HashSet<ProductKey>) {
        self.resolved.lock().unwrap_or_else(PoisonError::into_inner).retain(|key, slot| match slot.done.get() {
            Some(Ok((digest, _))) => self.store.contains(digest),
            Some(Err(e)) => !(e.is_io() && met.contains(key)),
            None => true,
        });
    }

    /// Every product resolved successfully this session, as a manifest.
    pub fn manifest(&self) -> Manifest {
        let resolved = self.resolved.lock().unwrap_or_else(PoisonError::into_inner);
        let products = resolved
            .iter()
            .filter_map(|(k, slot)| match slot.done.get() {
                Some(Ok((d, _))) => Some((k.clone(), *d)),
                _ => None,
            })
            .collect();
        Manifest { products }
    }

    /// Every product that could not be made this session, sorted by key.
    pub fn failures(&self) -> Vec<(ProductKey, Arc<BakeError>)> {
        let resolved = self.resolved.lock().unwrap_or_else(PoisonError::into_inner);
        let mut failed: Vec<_> =
            resolved.iter().filter_map(|(k, slot)| Some((k.clone(), slot.done.get()?.as_ref().err()?.clone()))).collect();
        failed.sort_by(|a, b| a.0.cmp(&b.0));
        failed
    }

    pub fn step_stats(&self) -> BTreeMap<&'static str, StepStats> {
        self.stats.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Re-runs the given products from scratch (ignoring traces) and reports
    /// whether each reproduced its cached output bit for bit.
    pub fn verify(&self, keys: &[ProductKey]) -> Vec<(ProductKey, Result<bool, BakeError>)> {
        self.schedule(keys);
        keys.par_iter()
            .map(|key| {
                let check = || -> Result<bool, BakeError> {
                    let (cached, _) = self.resolve(key, &[])?;
                    let step = self.step(key)?;
                    let mut plan = PlanCx::default();
                    step.plan(&key.subject, &mut plan)?;
                    let chain = [key.clone()];
                    let handover = Handover::new(&self.handed);
                    let mut cx = RunCx { baker: self, chain: &chain, planned: &plan.inputs, dynamic: BTreeMap::new(), handover };
                    let bytes = step.run(&key.subject, &mut cx)?;
                    Ok(Digest::of(&bytes) == cached)
                };
                (key.clone(), check())
            })
            .collect()
    }

    fn step(&self, key: &ProductKey) -> Result<Arc<dyn Step>, BakeError> {
        self.steps.read().unwrap_or_else(PoisonError::into_inner).get(key.step.as_str()).cloned().ok_or_else(|| BakeError::UnknownStep(key.step.clone()))
    }

    fn slot(&self, key: &ProductKey) -> Arc<Slot> {
        let mut resolved = self.resolved.lock().unwrap_or_else(PoisonError::into_inner);
        resolved.entry(key.clone()).or_default().clone()
    }

    /// Bakes `roots` and their planned dependencies, each product only after
    /// its planned dependencies finished (a dependency-counting scheduler, as
    /// in cargo's job queue), so no product waits on another. Products left
    /// over (a planned cycle) are resolved inline, where cycles are reported.
    /// Returns every product it planned.
    fn schedule(&self, roots: &[ProductKey]) -> Vec<ProductKey> {
        let graph = self.discover(roots);
        // Listed before the first one starts: a node freed by a running one is started there, never here a second time.
        let ready: Vec<usize> = (0..graph.keys.len()).filter(|&i| graph.pending[i].load(Ordering::Acquire) == 0).collect();
        rayon::in_place_scope(|s| {
            for i in ready {
                let graph = &graph;
                s.spawn(move |s| self.run_node(graph, i, s));
            }
        });
        for (i, key) in graph.keys.iter().enumerate() {
            if graph.slots[i].done.get().is_none() {
                // Errors are reported through the slot.
                let _ = self.resolve(key, &[]);
            }
        }
        graph.keys
    }

    /// Plans every unfinished product reachable from `roots` through planned
    /// product inputs (plans are cheap; each is planned once).
    fn discover(&self, roots: &[ProductKey]) -> Graph {
        let mut index: HashMap<ProductKey, usize> = HashMap::new();
        let mut keys: Vec<ProductKey> = Vec::new();
        let mut slots: Vec<Arc<Slot>> = Vec::new();
        let mut frontier: Vec<usize> = Vec::new();
        // A new graph node for `key`, unless it is known or already finished.
        let mut add = |key: &ProductKey, keys: &mut Vec<ProductKey>, frontier: &mut Vec<usize>| -> Option<usize> {
            if let Some(&i) = index.get(key) {
                return Some(i);
            }
            if self.pinned(key).is_some() {
                return None;
            }
            let slot = self.slot(key);
            if slot.done.get().is_some() {
                return None;
            }
            let i = keys.len();
            index.insert(key.clone(), i);
            keys.push(key.clone());
            slots.push(slot);
            frontier.push(i);
            Some(i)
        };
        for key in roots {
            add(key, &mut keys, &mut frontier);
        }
        let mut deps: Vec<Vec<usize>> = Vec::new();
        let mut preps: Vec<Option<Result<Prep, BakeError>>> = Vec::new();
        while !frontier.is_empty() {
            let prepared: Vec<(usize, Result<Prep, BakeError>)> = frontier
                .par_iter()
                .map(|&i| (i, self.step(&keys[i]).and_then(|step| self.prepare(&*step, &keys[i]))))
                .collect();
            let mut next = Vec::new();
            for (i, prep) in prepared {
                let mut planned = Vec::new();
                if let Ok(prep) = &prep {
                    planned.extend(prep.planned_products().filter_map(|key| add(key, &mut keys, &mut next)));
                }
                deps.resize_with(keys.len(), Vec::new);
                preps.resize_with(keys.len(), || None);
                deps[i] = planned;
                preps[i] = Some(prep);
            }
            frontier = next;
        }
        let mut dependents = vec![Vec::new(); keys.len()];
        let pending = deps
            .iter()
            .enumerate()
            .map(|(i, d)| {
                for &j in d {
                    dependents[j].push(i);
                }
                AtomicUsize::new(d.len())
            })
            .collect();
        let preps = preps.into_iter().map(Mutex::new).collect();
        Graph { keys, slots, preps, pending, dependents }
    }

    /// Resolves graph node `i` (its planned dependencies are finished), then
    /// starts every dependent whose last dependency this was.
    fn run_node<'s>(&'s self, graph: &'s Graph, i: usize, s: &rayon::Scope<'s>) {
        let prep = graph.preps[i].lock().unwrap_or_else(PoisonError::into_inner).take();
        let _ = self.complete(&graph.keys[i], &graph.slots[i], &[], prep);
        for &d in &graph.dependents[i] {
            if graph.pending[d].fetch_sub(1, Ordering::AcqRel) == 1 {
                s.spawn(move |s| self.run_node(graph, d, s));
            }
        }
    }

    fn resolve(&self, key: &ProductKey, chain: &[ProductKey]) -> Result<(Digest, Outcome), BakeError> {
        if chain.contains(key) {
            let mut cycle = chain.to_vec();
            cycle.push(key.clone());
            return Err(BakeError::Cycle(cycle));
        }
        if let Some(pinned) = self.pinned(key) {
            return pinned.map(|digest| (digest, Outcome::Hit));
        }
        let slot = self.slot(key);
        self.complete(key, &slot, chain, None).map_err(|source| match &*source {
            // Keep cycles visible as cycles to callers up the chain.
            BakeError::Cycle(c) => BakeError::Cycle(c.clone()),
            _ => BakeError::Dependency { key: key.clone(), source },
        })
    }

    /// The slot's result, building the product here if it isn't finished:
    /// never blocks on another thread's build (see [`Slot`]).
    fn complete(
        &self,
        key: &ProductKey,
        slot: &Slot,
        chain: &[ProductKey],
        prep: Option<Result<Prep, BakeError>>,
    ) -> SlotResult {
        if let Some(done) = slot.done.get() {
            return done.clone();
        }
        let duplicate = slot.claimed.swap(true, Ordering::AcqRel);
        let mut chain = chain.to_vec();
        chain.push(key.clone());
        let result = self.build(key, &chain, prep, duplicate).map_err(Arc::new);
        // First result wins. The initializer only moves a value, so a
        // concurrent publisher waits for nothing longer than that.
        slot.done.get_or_init(|| result).clone()
    }

    /// `input`'s fingerprint now; a file that had to be read for it goes to the build's `handover`.
    fn fingerprint(&self, input: &Input, chain: &[ProductKey], handover: &mut Handover<'_>) -> Result<Digest, BakeError> {
        Ok(match input {
            Input::File(path) => match self.inputs.hash_file(path)? {
                Some((fp, bytes)) => {
                    if let Some(bytes) = bytes {
                        handover.keep(path, fp, bytes);
                    }
                    fp
                }
                None => Digest::MISSING,
            },
            Input::Record { kind, id } => self.inputs.record_fingerprint(kind, id)?.unwrap_or(Digest::MISSING),
            Input::Product(key) => self.resolve(key, chain)?.0,
        })
    }

    /// The override decision, or the plan.
    fn prepare(&self, step: &dyn Step, key: &ProductKey) -> Result<Prep, BakeError> {
        // Authored overrides win and need no planning.
        if let Some(path) = step.override_path(&key.subject)
            && let Some(fp) = self.inputs.file_fingerprint(&path)?
        {
            return Ok(Prep::Override(path, fp));
        }
        let mut plan = PlanCx::default();
        contained(key, || step.plan(&key.subject, &mut plan))?;
        Ok(Prep::Plan(plan))
    }

    fn build(
        &self,
        key: &ProductKey,
        chain: &[ProductKey],
        prep: Option<Result<Prep, BakeError>>,
        duplicate: bool,
    ) -> Result<(Digest, Outcome), BakeError> {
        let step = self.step(key)?;
        let result = prep
            .unwrap_or_else(|| self.prepare(&*step, key))
            .and_then(|prep| self.build_with(&*step, key, chain, prep));
        let mut stats = self.stats.lock().unwrap_or_else(PoisonError::into_inner);
        let s = stats.entry(step.id()).or_default();
        s.duplicates += u32::from(duplicate);
        match &result {
            Ok((_, Outcome::Hit, ..)) => s.hits += 1,
            Ok((_, Outcome::Built, ..)) => s.built += 1,
            Ok((_, Outcome::Override, ..)) => s.overrides += 1,
            Err(_) => s.failed += 1,
        }
        result.map(|(d, outcome, run_time, bytes)| {
            s.run_time += run_time;
            s.bytes_written += bytes;
            (d, outcome)
        })
    }

    /// Returns the digest, how it was obtained, run time, and bytes written.
    fn build_with(
        &self,
        step: &dyn Step,
        key: &ProductKey,
        chain: &[ProductKey],
        prep: Prep,
    ) -> Result<(Digest, Outcome, Duration, u64), BakeError> {
        let mut handover = Handover::new(&self.handed);
        let static_key = self.static_key(step, key, chain, &prep, &mut handover)?;
        let plan = match prep {
            Prep::Override(path, _) => {
                if let Some(output) = self.hit(key, static_key, chain, &mut handover) {
                    return Ok((output, Outcome::Override, Duration::ZERO, 0));
                }
                let bytes = self.inputs.read_file(&path)?;
                let digest = self.store.put(&bytes, step.compress())?;
                self.store.save_trace(key, &Trace::new(&key.subject, static_key, Vec::new(), digest))?;
                return Ok((digest, Outcome::Override, Duration::ZERO, bytes.len() as u64));
            }
            Prep::Plan(plan) => plan,
        };

        if let Some(output) = self.hit(key, static_key, chain, &mut handover) {
            return Ok((output, Outcome::Hit, Duration::ZERO, 0));
        }

        let started = Instant::now();
        let mut cx = RunCx { baker: self, chain, planned: &plan.inputs, dynamic: BTreeMap::new(), handover };
        let bytes = contained(key, || step.run(&key.subject, &mut cx))?;
        // Files hashed but never used wait for no store write.
        drop(cx.handover);
        let dynamic: Vec<(Input, Digest)> = cx.dynamic.into_iter().collect();
        let run_time = started.elapsed();
        let digest = self.store.put(&bytes, step.compress())?;
        self.store.save_trace(key, &Trace::new(&key.subject, static_key, dynamic, digest))?;
        Ok((digest, Outcome::Built, run_time, bytes.len() as u64))
    }

    /// The part of the cache key known before running: the override file, or
    /// the step, its parameters and its planned inputs. A file read for it goes
    /// to the build's `handover`.
    fn static_key(
        &self,
        step: &dyn Step,
        key: &ProductKey,
        chain: &[ProductKey],
        prep: &Prep,
        handover: &mut Handover<'_>,
    ) -> Result<Digest, BakeError> {
        let plan = match prep {
            Prep::Override(path, fp) => {
                return Ok(KeyHasher::new("sf_bake/override/1").str(path).digest(fp).finish());
            }
            Prep::Plan(plan) => plan,
        };
        // Sequential on purpose. Scheduled, the planned products are already
        // finished; inline (a dynamic read, a cycle check), a `par_iter` here
        // would let this thread steal unrelated work in the middle of a build.
        let fingerprints: Vec<(&Input, Digest)> = plan
            .inputs
            .iter()
            .map(|input| Ok((input, self.fingerprint(input, chain, handover)?)))
            .collect::<Result<_, BakeError>>()?;

        let mut h = KeyHasher::new("sf_bake/key/1");
        h.str(step.id()).u32(step.version()).str(&key.subject);
        for (name, value) in &plan.params {
            h.str(name).bytes(value);
        }
        for (input, fp) in fingerprints {
            h.bytes(&postcard::to_stdvec(input).map_err(|e| BakeError::Other(e.to_string()))?).digest(&fp);
        }
        Ok(h.finish())
    }

    /// The cached output, if the trace for `key` is still valid.
    fn hit(&self, key: &ProductKey, static_key: Digest, chain: &[ProductKey], handover: &mut Handover<'_>) -> Option<Digest> {
        let trace = self.store.load_trace(key)?;
        if trace.static_key != static_key || !self.store.contains(&trace.output) {
            return None;
        }
        // A product input recorded as failing ([`RunCx::product_builds`]) is unchanged while it still fails.
        let unchanged = trace.dynamic.iter().all(|(input, fp)| match self.fingerprint(input, chain, handover) {
            Ok(digest) => digest == *fp,
            Err(e) => *fp == Digest::FAILED && e.is_failure(),
        });
        unchanged.then_some(trace.output)
    }
}

/// `f`, a step's own code over files that may be damaged: a panic in it is that product's failure, and the bake goes on.
fn contained<T>(key: &ProductKey, f: impl FnOnce() -> Result<T, BakeError>) -> Result<T, BakeError> {
    // Unwind safe: what `f` was filling is dropped with the error.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|panic| {
        let said = panic.downcast_ref::<String>().map(String::as_str).or_else(|| panic.downcast_ref::<&str>().copied());
        Err(BakeError::step(key, format_args!("panicked: {}", said.unwrap_or("no message"))))
    })
}

#[cfg(test)]
mod pin_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod handover_tests;
#[cfg(test)]
mod side_by_side_tests;
#[cfg(test)]
mod sizes_tests;
#[cfg(test)]
mod store_layout_tests;
