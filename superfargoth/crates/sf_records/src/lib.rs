//! Layered record database.
//!
//! Content (base game, DLC, mods) is applied as an ordered sequence of
//! *sources*. Each source can define, patch, or delete records. The database
//! keeps the resolved value of every record plus its full provenance, which
//! drives conflict reports, debugging, and later save-game overlays.
//!
//! The database is game-agnostic: record types are arbitrary Rust types
//! registered under a kind name. Adapters (e.g. the Morrowind content pack)
//! decide which types exist and how their source formats map onto
//! define/patch/delete operations.
//!
//! Kinds registered with serde ([`RecordDb::register_serde`]) can also be
//! written by name: native record files ([`apply_record_file`], RON or TOML)
//! define, patch and delete them, patches edit a generic [`Value`] tree with
//! field paths ([`PatchOp`]), and every patch records the fields it wrote, so
//! the conflict report tells real conflicts (two unrelated sources wrote one
//! field) from automatic merges (disjoint fields). See mods.md "Native record files".

mod file;
pub mod file_edit;
mod glob;
mod id;
mod kinds;
mod patch;
mod report;
mod store;
mod value;

pub use file::{FileError, FileOutcome, RecordFormat, apply_record_file};
pub use glob::glob;
pub use id::RecordId;
pub use kinds::Fingerprint;
pub use patch::{PatchOp, PathError, paths_overlap};
pub use report::{ConflictReport, KindSummary, RecordConflict, describe};
pub use store::{Entry, Op, Touch};
pub use value::{Raw, Value, ValueError};

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::collections::hash_map::Entry as MapEntry;
use std::sync::Arc;

use serde::Serialize;
use serde::de::DeserializeOwned;
use smallvec::SmallVec;

use kinds::{KindEntry, KindRegistry, PatchFailure, SerdeCodec};
use store::Store;

/// Index of a content source (one mod, plugin, or content file) in apply order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourceId(pub u32);

/// Metadata about a registered content source.
#[derive(Clone, Debug)]
pub struct SourceInfo {
    pub name: String,
    /// Sources this one was authored against (its masters / dependencies).
    /// Only earlier sources can be dependencies.
    pub depends_on: Vec<SourceId>,
}

#[derive(Debug, thiserror::Error)]
pub enum RecordError {
    #[error("record kind {0} is not registered")]
    UnregisteredKind(&'static str),
    #[error("record kind name {0:?} is already registered for another type")]
    DuplicateKindName(String),
    #[error("{kind} record {id:?} does not exist and cannot be patched")]
    PatchMissing { kind: String, id: RecordId },
    #[error("unknown record kind {0:?}")]
    UnknownKind(String),
    #[error("record kind {0:?} can't be read from files (registered without serde)")]
    NotSerde(String),
    #[error("record kind {0:?} has no fingerprint function")]
    NoFingerprint(String),
    #[error("{kind} record {id:?}: {error}")]
    Value { kind: String, id: RecordId, error: ValueError },
    #[error("{kind} record {id:?}: {error}")]
    Path { kind: String, id: RecordId, error: PathError },
}

impl RecordError {
    /// Byte offset in the record file, for errors inside file text.
    pub fn offset(&self) -> Option<usize> {
        match self {
            Self::Value { error, .. } => error.at,
            _ => None,
        }
    }
}

/// The record database, or a layer over another one ([`RecordDb::over`]).
#[derive(Default)]
pub struct RecordDb {
    /// What this database reads through to; `None` for an ordinary one.
    base: Option<Arc<RecordDb>>,
    sources: Vec<SourceInfo>,
    stores: HashMap<TypeId, Box<dyn ErasedStore>>,
    kinds: KindRegistry,
}

impl RecordDb {
    pub fn new() -> Self {
        Self::default()
    }

    /// An empty layer over `base`: it reads as `base` does, and what is written to it stays in it
    /// (records made while the program runs, over the content everybody shares). A record the layer
    /// defines wins, one it deletes is gone, one it patches is copied up first; `base` never
    /// changes. The kinds and sources are the base's, so a source added here comes after them.
    /// A layer may lie over another layer.
    pub fn over(base: Arc<RecordDb>) -> Self {
        Self { sources: base.sources.clone(), base: Some(base), ..Self::default() }
    }

    /// Registers a content source. Sources must be added in apply order;
    /// later sources win. `depends_on` lists the sources it was authored
    /// against; it decides whether an override is intentional or a conflict.
    pub fn add_source(&mut self, name: impl Into<String>, depends_on: &[SourceId]) -> SourceId {
        let id = SourceId(u32::try_from(self.sources.len()).expect("too many sources"));
        assert!(depends_on.iter().all(|d| *d < id), "a source can only depend on earlier sources");
        self.sources.push(SourceInfo { name: name.into(), depends_on: depends_on.to_vec() });
        id
    }

    /// `knows[b][a]` is true when source `b` (transitively) depends on `a`.
    fn dependency_closure(&self) -> Vec<Vec<bool>> {
        let n = self.sources.len();
        let mut knows = vec![vec![false; n]; n];
        for (b, info) in self.sources.iter().enumerate() {
            knows[b][b] = true;
            for dep in &info.depends_on {
                let (earlier, row) = knows.split_at_mut(b);
                for (a, known) in earlier[dep.0 as usize].iter().enumerate() {
                    row[0][a] |= *known;
                }
            }
        }
        knows
    }

    pub fn source(&self, id: SourceId) -> &SourceInfo {
        &self.sources[id.0 as usize]
    }

    pub fn sources(&self) -> &[SourceInfo] {
        &self.sources
    }

    /// Registers a record type under a human-readable kind name.
    /// Registering the same type twice is a no-op.
    pub fn register<T: Send + Sync + 'static>(&mut self, kind: &str) -> Result<(), RecordError> {
        let type_id = TypeId::of::<T>();
        match find_kind(&self.kinds, self.base.as_deref(), kind) {
            Some(existing) if existing.type_id == type_id => return Ok(()),
            Some(_) => return Err(RecordError::DuplicateKindName(kind.to_owned())),
            None => {}
        }
        self.kinds.kinds.insert(kind.to_owned(), KindEntry { type_id, codec: None, fingerprint: None });
        self.stores.insert(type_id, Box::new(Store::<T>::new(kind.to_owned())));
        Ok(())
    }

    /// Registers a serde record type: like [`Self::register`], and the kind can
    /// be defined and patched by name ([`apply_record_file`],
    /// [`Self::define_value`], [`Self::patch_value`]) and fingerprinted
    /// (blake3 of its postcard bytes unless [`Self::set_fingerprint`] chose
    /// another function). Upgrades a kind registered without serde.
    pub fn register_serde<T>(&mut self, kind: &str) -> Result<(), RecordError>
    where
        T: Serialize + DeserializeOwned + Send + Sync + 'static,
    {
        self.register::<T>(kind)?;
        self.add_serde_codec::<T>(kind)
    }

    /// Gives a kind already registered as `T` ([`Self::register`]) its serde
    /// codec, as [`Self::register_serde`] does. Its own step so a game can
    /// register its kinds where the hot record code lives and add the codecs
    /// from a crate built for cold code (only serde code is generic here).
    /// A layer takes its base's codec; it can't give the base's kind one.
    pub fn add_serde_codec<T>(&mut self, kind: &str) -> Result<(), RecordError>
    where
        T: Serialize + DeserializeOwned + Send + Sync + 'static,
    {
        let Some(entry) = self.kinds.kinds.get_mut(kind) else {
            let inherited = self.kind_entry(kind)?;
            return match (inherited.type_id == TypeId::of::<T>(), &inherited.codec) {
                (false, _) => Err(RecordError::DuplicateKindName(kind.to_owned())),
                (true, None) => Err(RecordError::NotSerde(kind.to_owned())),
                (true, Some(_)) => Ok(()),
            };
        };
        if entry.type_id != TypeId::of::<T>() {
            return Err(RecordError::DuplicateKindName(kind.to_owned()));
        }
        entry.codec.get_or_insert_with(|| Box::new(SerdeCodec::<T>::new()));
        entry.fingerprint.get_or_insert_with(kinds::serde_fingerprint::<T>);
        Ok(())
    }

    /// Sets the fingerprint function of a registered kind (bake inputs).
    /// Adapters may hash their source bytes instead of the decoded value.
    pub fn set_fingerprint<T: Send + Sync + 'static>(&mut self, f: fn(&T) -> Fingerprint) -> Result<(), RecordError> {
        let type_id = TypeId::of::<T>();
        let entry = self.kinds.kinds.values_mut().find(|k| k.type_id == type_id);
        let entry = entry.ok_or(RecordError::UnregisteredKind(std::any::type_name::<T>()))?;
        entry.fingerprint = Some(kinds::custom_fingerprint(f));
        Ok(())
    }

    /// Registered kind names, sorted.
    pub fn kind_names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.layers().flat_map(|db| db.kinds.kinds.keys()).map(String::as_str).collect();
        names.sort_unstable();
        names
    }

    /// Whether `kind` is registered with serde (writable by name).
    pub fn is_serde_kind(&self, kind: &str) -> bool {
        self.kind_entry(kind).is_ok_and(|k| k.codec.is_some())
    }

    fn kind_entry(&self, kind: &str) -> Result<&KindEntry, RecordError> {
        find_kind(&self.kinds, self.base.as_deref(), kind).ok_or_else(|| RecordError::UnknownKind(kind.to_owned()))
    }

    /// This database, then what it lies over, down to the content.
    fn layers(&self) -> impl Iterator<Item = &RecordDb> {
        std::iter::successors(Some(self), |db| db.base.as_deref())
    }

    /// The topmost store that knows `id` (a deletion counts).
    fn erased_store_of(&self, type_id: TypeId, id: &RecordId) -> Option<&dyn ErasedStore> {
        self.layers().filter_map(|db| db.stores.get(&type_id)).map(|s| &**s).find(|s| s.has(id))
    }

    /// Before a write to `id`: this layer's own store of the kind, holding what the base did to the
    /// record so far, so its history goes on. An ordinary database has nothing to do.
    fn own(&mut self, type_id: TypeId, id: &RecordId) {
        let Some(base) = self.base.as_deref() else { return };
        let store = match self.stores.entry(type_id) {
            MapEntry::Occupied(own) => own.into_mut(),
            MapEntry::Vacant(none) => {
                let Some(below) = base.layers().find_map(|db| db.stores.get(&type_id)) else { return };
                none.insert(below.empty())
            }
        };
        if !store.has(id)
            && let Some(history) = base.erased_store_of(type_id, id).and_then(|s| s.history(id))
        {
            store.seed(id, history);
        }
    }

    /// Before a patch of `id`: [`Self::own`], with a copy of the base's live value to patch. True
    /// when it made one: a patch that then fails takes it back ([`ErasedStore::forget`]).
    fn copy_up(&mut self, type_id: TypeId, id: &RecordId) -> Result<bool, RecordError> {
        let Some(base) = self.base.clone() else { return Ok(false) };
        if self.stores.get(&type_id).is_some_and(|s| s.has(id)) {
            return Ok(false);
        }
        let Some(record) = base.erased_store_of(type_id, id).and_then(|s| s.get_any(id)) else { return Ok(false) };
        let (kind, entry) = base
            .layers()
            .find_map(|db| db.kinds.kinds.iter().find(|(_, k)| k.type_id == type_id))
            .expect("a kind with a store is registered");
        let codec = entry.codec.as_ref().ok_or_else(|| RecordError::NotSerde(kind.clone()))?;
        let copy = codec.encode(record).and_then(|tree| codec.decode(&tree));
        let copy = copy.map_err(|error| RecordError::Value { kind: kind.clone(), id: id.clone(), error })?;
        self.own(type_id, id);
        self.stores.get_mut(&type_id).expect("own made it").fill(id, copy);
        Ok(true)
    }

    fn forget(&mut self, type_id: TypeId, id: &RecordId) {
        if let Some(store) = self.stores.get_mut(&type_id) {
            store.forget(id);
        }
    }

    /// Defines (or fully replaces) a record of a serde kind from a value tree.
    pub fn define_value(&mut self, source: SourceId, kind: &str, id: RecordId, value: &Value) -> Result<(), RecordError> {
        let entry = self.kind_entry(kind)?;
        let codec = entry.codec.as_ref().ok_or_else(|| RecordError::NotSerde(kind.to_owned()))?;
        let value = match codec.decode(value) {
            Ok(value) => value,
            Err(error) => return Err(RecordError::Value { kind: kind.to_owned(), id, error }),
        };
        let type_id = entry.type_id;
        self.own(type_id, &id);
        self.stores.get_mut(&type_id).expect("registered kinds have stores").define_any(source, id, value);
        Ok(())
    }

    /// Patches a record of a serde kind with field-path operations, all or
    /// nothing. The touch records the field paths written.
    pub fn patch_value(&mut self, source: SourceId, kind: &str, id: &RecordId, ops: &[PatchOp]) -> Result<(), RecordError> {
        let entry = self.kind_entry(kind)?;
        if entry.codec.is_none() {
            return Err(RecordError::NotSerde(kind.to_owned()));
        }
        let type_id = entry.type_id;
        let copied = self.copy_up(type_id, id)?;
        // Looked up again: the copy needed the whole database, the patch needs the kind beside the store.
        let entry = find_kind(&self.kinds, self.base.as_deref(), kind).expect("found above");
        let codec = entry.codec.as_ref().expect("checked above");
        let result = match self.stores.get_mut(&type_id) {
            Some(store) => kinds::patch(codec.as_ref(), store.as_mut(), source, id, ops),
            None => Err(PatchFailure::Missing), // a layer that wrote nothing of this kind, and no such record below
        };
        if result.is_err() && copied {
            self.forget(type_id, id);
        }
        result.map_err(|failure| {
            let (kind, id) = (kind.to_owned(), id.clone());
            match failure {
                PatchFailure::Missing => RecordError::PatchMissing { kind, id },
                PatchFailure::Path(error) => RecordError::Path { kind, id, error },
                PatchFailure::Value(error) => RecordError::Value { kind, id, error },
            }
        })
    }

    /// Deletes a record of any registered kind by name.
    pub fn delete_by_name(&mut self, source: SourceId, kind: &str, id: RecordId) -> Result<(), RecordError> {
        let type_id = self.kind_entry(kind)?.type_id;
        self.own(type_id, &id);
        self.stores.get_mut(&type_id).expect("registered kinds have stores").delete(source, id);
        Ok(())
    }

    /// The record of a serde kind as a value tree (inspection, debugging);
    /// `Ok(None)` when absent or deleted.
    pub fn value_of(&self, kind: &str, id: &RecordId) -> Result<Option<Value>, RecordError> {
        let entry = self.kind_entry(kind)?;
        let codec = entry.codec.as_ref().ok_or_else(|| RecordError::NotSerde(kind.to_owned()))?;
        let Some(store) = self.erased_store_of(entry.type_id, id) else { return Ok(None) };
        kinds::to_value(codec.as_ref(), store, id).transpose().map_err(|error| RecordError::Value { kind: kind.to_owned(), id: id.clone(), error })
    }

    /// The record's fingerprint (`Ok(None)` when absent or deleted). A kind
    /// without a fingerprint function can't be a bake input.
    pub fn fingerprint(&self, kind: &str, id: &RecordId) -> Result<Option<Fingerprint>, RecordError> {
        let entry = self.kind_entry(kind)?;
        let f = entry.fingerprint.as_ref().ok_or_else(|| RecordError::NoFingerprint(kind.to_owned()))?;
        Ok(self.erased_store_of(entry.type_id, id).and_then(|s| s.get_any(id)).and_then(f))
    }

    /// The history of a record of any kind, by name.
    pub fn history_of(&self, kind: &str, id: &RecordId) -> Result<Option<Vec<Touch>>, RecordError> {
        let type_id = self.kind_entry(kind)?.type_id;
        Ok(self.erased_store_of(type_id, id).and_then(|s| s.history(id)))
    }

    /// Defines (or fully replaces) a record.
    pub fn define<T: Send + Sync + 'static>(&mut self, source: SourceId, id: RecordId, value: T) -> Result<(), RecordError> {
        self.own(TypeId::of::<T>(), &id);
        self.store_mut::<T>()?.define(source, id, value);
        Ok(())
    }

    /// Modifies an existing record in place. Fails if the record does not
    /// exist or was deleted, and in a layer when the base's record can't be
    /// copied (its kind has no serde codec).
    pub fn patch<T: Send + Sync + 'static>(
        &mut self,
        source: SourceId,
        id: &RecordId,
        patch: impl FnOnce(&mut T),
    ) -> Result<(), RecordError> {
        self.copy_up(TypeId::of::<T>(), id)?;
        self.own(TypeId::of::<T>(), id);
        let store = self.store_mut::<T>()?;
        if store.patch(source, id, patch, None) {
            Ok(())
        } else {
            Err(RecordError::PatchMissing { kind: store.kind.clone(), id: id.clone() })
        }
    }

    /// Defines the record if absent, otherwise patches it. Useful for formats
    /// whose records merge into earlier definitions (e.g. cells).
    pub fn upsert<T: Send + Sync + 'static>(
        &mut self,
        source: SourceId,
        id: RecordId,
        define: impl FnOnce() -> T,
        patch: impl FnOnce(&mut T),
    ) -> Result<(), RecordError> {
        self.copy_up(TypeId::of::<T>(), &id)?;
        self.own(TypeId::of::<T>(), &id);
        let store = self.store_mut::<T>()?;
        if !store.patch(source, &id, patch, None) {
            store.define(source, id, define());
        }
        Ok(())
    }

    /// Deletes a record. Deleting an unknown record is recorded too, so a
    /// later conflict report can show it.
    pub fn delete<T: Send + Sync + 'static>(&mut self, source: SourceId, id: RecordId) -> Result<(), RecordError> {
        self.own(TypeId::of::<T>(), &id);
        self.store_mut::<T>()?.delete(source, id);
        Ok(())
    }

    /// The resolved value of a record, or `None` if absent or deleted.
    pub fn get<T: Send + Sync + 'static>(&self, id: &RecordId) -> Option<&T> {
        self.entry(id)?.value.as_ref()
    }

    /// The full entry (resolved value and provenance).
    pub fn entry<T: Send + Sync + 'static>(&self, id: &RecordId) -> Option<&Entry<T>> {
        self.layers().filter_map(RecordDb::store::<T>).find_map(|s| s.entries.get(id))
    }

    /// Iterates live (non-deleted) records of a kind, in first-definition order
    /// (a layer's new records after its base's).
    pub fn iter<T: Send + Sync + 'static>(&self) -> impl Iterator<Item = (&RecordId, &T)> {
        // Top first; walked from the bottom, where a record was defined first.
        let stores: SmallVec<[&Store<T>; 2]> = self.layers().filter_map(RecordDb::store::<T>).collect();
        (0..stores.len()).rev().flat_map(move |at| {
            let stores = stores.clone();
            let own = stores[at];
            own.entries.iter().filter_map(move |(id, entry)| {
                let (above, below) = (&stores[..at], &stores[at + 1..]);
                if below.iter().any(|s| s.entries.contains_key(id)) {
                    return None; // came already, with this layer's value
                }
                let entry = above.iter().find_map(|s| s.entries.get(id)).unwrap_or(entry);
                entry.value.as_ref().map(|v| (id, v))
            })
        })
    }

    /// Number of live records of a kind.
    pub fn len<T: Send + Sync + 'static>(&self) -> usize {
        let Some(base) = self.base.as_deref() else { return self.store::<T>().map_or(0, |s| s.live) };
        let Some(own) = self.store::<T>() else { return base.len::<T>() };
        base.len::<T>() + own.live - own.entries.keys().filter(|id| base.get::<T>(id).is_some()).count()
    }

    /// Whether a kind has no live records.
    pub fn is_empty<T: Send + Sync + 'static>(&self) -> bool {
        self.len::<T>() == 0
    }

    /// Summarizes overrides and conflicts across all kinds. It is about the content, so a layer
    /// answers with its base's report.
    pub fn conflict_report(&self) -> ConflictReport {
        if let Some(base) = &self.base {
            return base.conflict_report();
        }
        let knows = self.dependency_closure();
        let mut kinds: Vec<KindSummary> = self.stores.values().map(|s| s.summarize(&knows)).collect();
        kinds.sort_by(|a, b| a.kind.cmp(&b.kind));
        ConflictReport { kinds }
    }

    /// This database's own store, without the base's.
    fn store<T: Send + Sync + 'static>(&self) -> Option<&Store<T>> {
        self.stores.get(&TypeId::of::<T>()).map(|s| {
            s.as_any().downcast_ref::<Store<T>>().expect("store type matches its TypeId key")
        })
    }

    fn store_mut<T: Send + Sync + 'static>(&mut self) -> Result<&mut Store<T>, RecordError> {
        self.stores
            .get_mut(&TypeId::of::<T>())
            .map(|s| s.as_any_mut().downcast_mut::<Store<T>>().expect("store type matches its TypeId key"))
            .ok_or(RecordError::UnregisteredKind(std::any::type_name::<T>()))
    }
}

/// `kind` as registered here or below. Takes the fields, so a store can be borrowed beside it.
fn find_kind<'a>(kinds: &'a KindRegistry, base: Option<&'a RecordDb>, kind: &str) -> Option<&'a KindEntry> {
    kinds.kinds.get(kind).or_else(|| base?.layers().find_map(|db| db.kinds.kinds.get(kind)))
}

trait ErasedStore: Send + Sync {
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn summarize(&self, knows: &[Vec<bool>]) -> KindSummary;
    fn delete(&mut self, source: SourceId, id: RecordId);
    fn history(&self, id: &RecordId) -> Option<Vec<Touch>>;
    /// Whether any source touched `id` (a deleted record too).
    fn has(&self, id: &RecordId) -> bool;
    /// An empty store of the same kind (a layer's).
    fn empty(&self) -> Box<dyn ErasedStore>;
    /// An entry with this history and no value yet (a layer about to write a record of its base).
    fn seed(&mut self, id: &RecordId, history: Vec<Touch>);
    /// The value of a seeded entry, touched by nobody.
    fn fill(&mut self, id: &RecordId, value: Box<dyn Any>);
    /// Takes the entry out as if nothing had been written.
    fn forget(&mut self, id: &RecordId);
    /// The live record (the store's type behind `&dyn Any`).
    fn get_any(&self, id: &RecordId) -> Option<&dyn Any>;
    /// Defines a record; `value` is the store's type, boxed.
    fn define_any(&mut self, source: SourceId, id: RecordId, value: Box<dyn Any>);
    /// Replaces a live record's value as a patch writing `fields`; false when
    /// the record is absent or deleted.
    fn patch_any(&mut self, source: SourceId, id: &RecordId, value: Box<dyn Any>, fields: Vec<String>) -> bool;
}

impl<T: Send + Sync + 'static> ErasedStore for Store<T> {
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
    fn summarize(&self, knows: &[Vec<bool>]) -> KindSummary {
        self.summarize(knows)
    }
    fn delete(&mut self, source: SourceId, id: RecordId) {
        Store::delete(self, source, id);
    }
    fn history(&self, id: &RecordId) -> Option<Vec<Touch>> {
        self.entries.get(id).map(|e| e.history.to_vec())
    }
    fn has(&self, id: &RecordId) -> bool {
        self.entries.contains_key(id)
    }
    fn empty(&self) -> Box<dyn ErasedStore> {
        Box::new(Store::<T>::new(self.kind.clone()))
    }
    fn seed(&mut self, id: &RecordId, history: Vec<Touch>) {
        self.entries.insert(id.clone(), Entry { value: None, history: history.into() });
    }
    fn fill(&mut self, id: &RecordId, value: Box<dyn Any>) {
        let value = value.downcast::<T>().expect("value matches its store type");
        if let Some(entry) = self.entries.get_mut(id)
            && entry.value.replace(*value).is_none()
        {
            self.live += 1;
        }
    }
    fn forget(&mut self, id: &RecordId) {
        if self.entries.shift_remove(id).is_some_and(|e| e.value.is_some()) {
            self.live -= 1;
        }
    }
    fn get_any(&self, id: &RecordId) -> Option<&dyn Any> {
        self.get(id).map(|r| r as &dyn Any)
    }
    fn define_any(&mut self, source: SourceId, id: RecordId, value: Box<dyn Any>) {
        let value = value.downcast::<T>().expect("value matches its store type");
        self.define(source, id, *value);
    }
    fn patch_any(&mut self, source: SourceId, id: &RecordId, value: Box<dyn Any>, fields: Vec<String>) -> bool {
        let value = value.downcast::<T>().expect("value matches its store type");
        self.patch(source, id, |v| *v = *value, Some(fields))
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_layer;
#[cfg(test)]
mod tests_native;

#[cfg(test)]
mod tests_damage;
