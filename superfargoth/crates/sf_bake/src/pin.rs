//! Running steps against a bake that is already finished ([`Baker::pin`]).

use std::collections::BTreeSet;
use std::sync::{Arc, PoisonError};

use crate::handover::Handover;
use crate::{BakeError, Baker, Digest, Inputs, Manifest, ObjectTail, Outcome, ProductKey, Store};

/// The products of `steps`, as a finished bake left them.
#[derive(Debug)]
pub(crate) struct Pin {
    steps: BTreeSet<String>,
    products: Arc<Manifest>,
    store: Store,
}

impl Pin {
    pub(crate) fn store(&self) -> &Store {
        &self.store
    }
}

fn lost(step: &str, subject: &str, e: &std::io::Error) -> BakeError {
    std::io::Error::new(e.kind(), format!("{step}({subject}) of the finished bake: {e}")).into()
}

impl Baker {
    /// Takes every product of `steps` from a finished bake: its manifest
    /// `products` and the `store` it wrote. A step that reads one gets the
    /// digest and the bytes of that bake; the producing step never runs and
    /// need not be registered, not even for a product the bake doesn't have
    /// ([`BakeError::NotInBake`]). The last pin of a step counts.
    ///
    /// Everything else is as in any bake: this baker's own steps run, their
    /// products and traces go to its own store, and a trace holds while the
    /// pinned digests it was made from do. So a later bake that changed a
    /// pinned product makes again exactly what was made from it.
    ///
    /// The pinned `store` is only read, by object name: its trace log is
    /// never opened (loading one may rewrite it), so its own process may bake
    /// on meanwhile. Pinned products are in neither [`Baker::manifest`] nor
    /// [`Baker::step_stats`]: they are not this baker's.
    pub fn pin<S: Into<String>>(
        &mut self,
        steps: impl IntoIterator<Item = S>,
        products: Arc<Manifest>,
        store: Store,
    ) -> &mut Self {
        let pin = Pin { steps: steps.into_iter().map(Into::into).collect(), products, store };
        self.pins.write().unwrap_or_else(PoisonError::into_inner).push(Arc::new(pin));
        self
    }

    /// Every pin, for a reader that outlives the lock.
    pub(crate) fn pins(&self) -> Vec<Arc<Pin>> {
        self.pins.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn pin_of(&self, step: &str) -> Option<Arc<Pin>> {
        self.pins.read().unwrap_or_else(PoisonError::into_inner).iter().rev().find(|pin| pin.steps.contains(step)).cloned()
    }

    /// A pinned product's digest; `None` for a step that isn't pinned.
    pub(crate) fn pinned(&self, key: &ProductKey) -> Option<Result<Digest, BakeError>> {
        let pin = self.pin_of(&key.step)?;
        Some(pin.products.products.get(key).copied().ok_or_else(|| BakeError::NotInBake(key.clone())))
    }

    /// The bytes of a resolved product, from the store that holds it.
    pub(crate) fn read(&self, step: &str, subject: &str, digest: &Digest) -> Result<Vec<u8>, BakeError> {
        let Some(pin) = self.pin_of(step) else { return Ok(self.store.get(digest)?) };
        pin.store.get(digest).map_err(|e| lost(step, subject, &e))
    }

    /// The end of a resolved product, from the store that holds it.
    pub(crate) fn tail(&self, step: &str, subject: &str, digest: &Digest) -> Result<ObjectTail, BakeError> {
        let Some(pin) = self.pin_of(step) else { return Ok(self.store.tail(digest)?) };
        pin.store.tail(digest).map_err(|e| lost(step, subject, &e))
    }

    /// [`Baker::product`] on the calling thread alone, whatever it needs with
    /// it: no thread pool is entered, so a host's own worker can call it. The
    /// second part says whether a step ran now or the store had it.
    pub fn product_inline(&self, key: &ProductKey) -> Result<(Digest, Outcome), BakeError> {
        match self.finished(key) {
            Some(Ok(digest)) => Ok((digest, Outcome::Hit)),
            _ => self.resolve(key, &[]),
        }
    }

    /// What this session already found out about `key`.
    fn finished(&self, key: &ProductKey) -> Option<Result<Digest, ()>> {
        let resolved = self.resolved.lock().unwrap_or_else(PoisonError::into_inner);
        let done = resolved.get(key)?.done.get()?;
        Some(done.as_ref().map(|(digest, _)| *digest).map_err(|_| ()))
    }

    /// The product if it is up to date in the store; its step never runs. (An
    /// input that is a product of a step not pinned is brought up to date for
    /// the comparison.)
    pub fn cached(&self, key: &ProductKey) -> Option<Digest> {
        if let Some(pinned) = self.pinned(key) {
            return pinned.ok();
        }
        if let Some(done) = self.finished(key) {
            return done.ok();
        }
        let step = self.step(key).ok()?;
        let prep = self.prepare(&*step, key).ok()?;
        let chain = std::slice::from_ref(key);
        let mut handover = Handover::new(&self.handed);
        let static_key = self.static_key(&*step, key, chain, &prep, &mut handover).ok()?;
        self.hit(key, static_key, chain, &mut handover)
    }

    /// Drops what this session remembers of `key`, so the next request
    /// resolves it anew: for a session that outlives a passing fault (a full
    /// disk), whose error would otherwise be the answer until its end.
    pub fn forget(&self, key: &ProductKey) {
        self.resolved.lock().unwrap_or_else(PoisonError::into_inner).remove(key);
    }
}

/// No source files and no records: the [`Inputs`] of a baker whose steps read
/// only products.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoInputs;

impl Inputs for NoInputs {
    fn file_fingerprint(&self, _: &str) -> Result<Option<Digest>, BakeError> {
        Ok(None)
    }

    fn read_file(&self, path: &str) -> Result<Vec<u8>, BakeError> {
        Err(BakeError::MissingInput(crate::Input::File(path.to_owned())))
    }

    fn record_fingerprint(&self, _: &str, _: &str) -> Result<Option<Digest>, BakeError> {
        Ok(None)
    }
}
