//! The kind registry: record kinds by name, their Rust type, and optionally
//! a serde codec (native record files, generic patches) and a fingerprint
//! function (bake inputs, bake.md "Inputs and fingerprints").

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::marker::PhantomData;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::patch::{PatchOp, PathError, apply_ops, path_exists};
use crate::value::{Value, ValueError};
use crate::{ErasedStore, RecordId, SourceId};

/// A 32-byte content fingerprint (blake3 for the default).
pub type Fingerprint = [u8; 32];

/// Fingerprint of one live record (passed as `&dyn Any`, the kind's type).
pub(crate) type FingerprintFn = Box<dyn Fn(&dyn Any) -> Option<Fingerprint> + Send + Sync>;

pub(crate) struct KindEntry {
    pub(crate) type_id: TypeId,
    pub(crate) codec: Option<Box<dyn Codec>>,
    pub(crate) fingerprint: Option<FingerprintFn>,
}

/// Kinds by name. Several names may not share one type: a type's store has one kind name.
#[derive(Default)]
pub(crate) struct KindRegistry {
    pub(crate) kinds: HashMap<String, KindEntry>,
}


/// Why a generic patch failed.
pub(crate) enum PatchFailure {
    Missing,
    Path(PathError),
    Value(ValueError),
}

/// Type-erased serde conversion of one kind's records. Only this part is
/// generic over the record type: store access and the patch logic below go
/// through `ErasedStore`, so the crate that adds a codec instantiates serde
/// code and nothing the hot record paths share (build time: cold codecs can
/// compile unoptimized, docs/ledger/build.md 2026-12-01).
pub(crate) trait Codec: Send + Sync {
    /// Deserializes a value tree into a boxed record of the kind's type.
    fn decode(&self, value: &Value) -> Result<Box<dyn Any>, ValueError>;
    /// Serializes a record (the kind's type behind `&dyn Any`) into a value tree.
    fn encode(&self, record: &dyn Any) -> Result<Value, ValueError>;
}

pub(crate) struct SerdeCodec<T>(PhantomData<fn() -> T>);

impl<T> SerdeCodec<T> {
    pub(crate) fn new() -> Self {
        Self(PhantomData)
    }
}

fn record<T: 'static>(record: &dyn Any) -> &T {
    record.downcast_ref::<T>().expect("codec matches its store type")
}

impl<T: Serialize + DeserializeOwned + Send + Sync + 'static> Codec for SerdeCodec<T> {
    fn decode(&self, value: &Value) -> Result<Box<dyn Any>, ValueError> {
        let value: T = value.deserialize_into()?;
        Ok(Box::new(value))
    }

    fn encode(&self, r: &dyn Any) -> Result<Value, ValueError> {
        Value::from_serialize(record::<T>(r))
    }
}

/// Defines (or fully replaces) a record from a value tree.
pub(crate) fn define(
    codec: &dyn Codec,
    store: &mut dyn ErasedStore,
    source: SourceId,
    id: RecordId,
    value: &Value,
) -> Result<(), ValueError> {
    let value = codec.decode(value)?;
    store.define_any(source, id, value);
    Ok(())
}

/// Patches a live record with field-path operations, all or nothing.
pub(crate) fn patch(
    codec: &dyn Codec,
    store: &mut dyn ErasedStore,
    source: SourceId,
    id: &RecordId,
    ops: &[PatchOp],
) -> Result<(), PatchFailure> {
    let current = store.get_any(id).ok_or(PatchFailure::Missing)?;
    let mut tree = codec.encode(current).map_err(PatchFailure::Value)?;
    let written = apply_ops(&mut tree, ops).map_err(PatchFailure::Path)?;
    let patched = codec.decode(&tree).map_err(PatchFailure::Value)?;
    // Serde ignores unknown struct fields unless the type denies them, so
    // check that everything written made it into the record.
    let result = codec.encode(&*patched).map_err(PatchFailure::Value)?;
    if let Some(path) = written.values.iter().find(|p| !path_exists(&result, p)) {
        let message = "does not exist in this record kind".to_owned();
        return Err(PatchFailure::Path(PathError { path: path.clone(), message }));
    }
    store.patch_any(source, id, patched, written.all());
    Ok(())
}

/// A live record as a value tree, `None` when absent or deleted.
pub(crate) fn to_value(codec: &dyn Codec, store: &dyn ErasedStore, id: &RecordId) -> Option<Result<Value, ValueError>> {
    store.get_any(id).map(|r| codec.encode(r))
}

/// The default fingerprint of serde kinds: blake3 of the postcard bytes.
pub(crate) fn serde_fingerprint<T: Serialize + 'static>() -> FingerprintFn {
    Box::new(|r| {
        let bytes = postcard::to_stdvec(record::<T>(r)).ok()?;
        Some(*blake3::hash(&bytes).as_bytes())
    })
}

pub(crate) fn custom_fingerprint<T: 'static>(f: fn(&T) -> Fingerprint) -> FingerprintFn {
    Box::new(move |r| Some(f(record::<T>(r))))
}
