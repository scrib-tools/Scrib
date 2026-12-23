//! State save shell (`docs/specs/interaction-world-rules.md` "`IN39d` save"), slice `IN39d2`: the rule
//! states ([`InteractionObjectStates`]) and fire state ([`InteractionFire`]) of each placement as one
//! blob for the host's overlay, and a saved blob back. The codecs are the core's
//! ([`ObjectStates::rest_bytes`], [`Fire::rest_bytes`]): remaining time, never absolute ticks.
//!
//! - **Blob**: `[OBJECT_STATES_BLOB_VERSION, fire rest bytes (FIRE_REST_LEN), states rest bytes]`; an
//!   empty blob = fresh (no state, no heat, nothing burning or queued), the host may drop its entry.
//! - **Not saved**: a state of a use that goes on ([`ObjectStates::add_unsaved`]) is in no blob and no change.
//! - **Changes** ([`ObjectStateSystems`], `FixedUpdate` after [`FireSystems`]): a placement whose
//!   state tags or queued ignition differ from its last written blob writes one
//!   [`ObjectStatesChanged`] (a refreshed TTL or a heat change alone writes nothing; the last write
//!   carries them). Placements walked: those with a state, those last written, the queued ones.
//! - **Unload**: an [`IndexChange::unload`] (`OwnerUnloaded`; a destroyed placement keeps its states)
//!   writes the placement's blob at that tick (empty when fresh and never written: nothing), then
//!   drops its states, fire and the mirrored state tags. That write says so ([`ObjectStatesChanged::unload`]): a
//!   placement that unloads and enters again in one tick (a save loaded in place) must not have it saved over the new world.
//! - **Rest** ([`ObjectStatesRest`], same system, after the tick's removals, in send order): replaces
//!   the placement's states and fire with the blob's, timed from the tick it applies, and mirrors its
//!   state tags into [`InteractionStateTags`]; no write echoes it. A wrong version or length = fresh.
//!   The fire culprit is not saved: a restored fire spreads with none.
//!
//! Not here: a flush of every resident placement before the host saves (a save while resident keeps
//! the TTLs of each placement's last write).

use std::collections::BTreeMap;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use sf_interaction::{FIRE_REST_LEN, Fire, InvalidReason, ObjectStates, TagId, Tick};
use sf_world::PlacementId;
use smallvec::SmallVec;

use crate::{FireSystems, IndexChange, InteractionFire, InteractionObjectStates, InteractionStateTags, InteractionTick};

/// The layout version of the [`ObjectStatesChanged`] blob.
pub const OBJECT_STATES_BLOB_VERSION: u8 = 1;

/// One placement's state blob for the host's overlay (module docs, "Blob"); empty = fresh.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ObjectStatesChanged {
    pub placement: PlacementId,
    pub bytes: Vec<u8>,
    /// Written because the placement unloaded: what it was, not a change.
    pub unload: bool,
}

/// A saved blob to apply to a resident placement (a cell load, a save load).
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ObjectStatesRest {
    pub placement: PlacementId,
    pub bytes: Vec<u8>,
}

/// Where states are written and restored: `FixedUpdate`, after [`FireSystems`].
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ObjectStateSystems;

/// What a written blob said: the state tags (tag order) and a queued ignition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Signature {
    tags: SmallVec<[TagId; 4]>,
    queued: bool,
}

/// The signature of each placement's last written (or restored) non-fresh blob.
#[derive(Resource, Clone, Debug, Default)]
pub(crate) struct WrittenStates(BTreeMap<PlacementId, Signature>);

pub(crate) fn build(app: &mut App) {
    app.init_resource::<WrittenStates>()
        .add_message::<ObjectStatesChanged>()
        .add_message::<ObjectStatesRest>()
        .configure_sets(FixedUpdate, ObjectStateSystems.after(FireSystems))
        .add_systems(FixedUpdate, save.in_set(ObjectStateSystems));
}

/// `placement`'s blob at `now` (module docs, "Blob").
#[must_use]
pub fn object_blob(placement: PlacementId, states: &ObjectStates, fire: &Fire, now: Tick) -> Vec<u8> {
    let f = fire.rest_bytes(placement, now);
    if states.saved_tags(placement).is_empty() && f == Fire::new().rest_bytes(placement, now) {
        return Vec::new();
    }
    let s = states.rest_bytes(placement, now);
    let mut out = Vec::with_capacity(1 + f.len() + s.len());
    out.push(OBJECT_STATES_BLOB_VERSION);
    out.extend_from_slice(&f);
    out.extend_from_slice(&s);
    out
}

/// Replaces `placement`'s states and fire with `bytes`' at `now` (module docs, "Rest"). Returns
/// false (and leaves it fresh) on an empty or unreadable blob.
pub fn restore_blob(placement: PlacementId, bytes: &[u8], states: &mut ObjectStates, fire: &mut Fire, now: Tick) -> bool {
    match bytes.split_first() {
        Some((&OBJECT_STATES_BLOB_VERSION, rest)) if rest.len() >= FIRE_REST_LEN => {
            let (f, s) = rest.split_at(FIRE_REST_LEN);
            let fire_ok = fire.restore(placement, f, now);
            let states_ok = states.from_rest_bytes(placement, s, now);
            if !(fire_ok && states_ok) {
                fire.forget(placement);
                states.forget(placement);
            }
            fire_ok && states_ok
        }
        _ => {
            fire.forget(placement);
            states.forget(placement);
            false
        }
    }
}

/// The state tags [`restore_blob`] puts back from `bytes`, for a host that draws an object before it is resident.
#[must_use]
pub fn blob_tags(placement: PlacementId, bytes: &[u8]) -> SmallVec<[TagId; 4]> {
    let (mut states, mut fire) = (ObjectStates::default(), Fire::new());
    restore_blob(placement, bytes, &mut states, &mut fire, Tick::default());
    states.tags(placement)
}

fn signature(placement: PlacementId, states: &ObjectStates, queued: &[PlacementId]) -> Signature {
    Signature { tags: states.saved_tags(placement), queued: queued.contains(&placement) }
}

/// Drops `placement`'s state tags from the mirror (before its states change).
fn unmirror(placement: PlacementId, states: &ObjectStates, tags: &mut InteractionStateTags) {
    for t in states.tags(placement) {
        tags.remove(placement, t);
    }
}

/// The tick's removals, rests and changed placements (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
fn save(
    tick: Res<InteractionTick>,
    mut index: MessageReader<IndexChange>,
    mut rests: MessageReader<ObjectStatesRest>,
    mut states: ResMut<InteractionObjectStates>,
    mut fire: ResMut<InteractionFire>,
    mut tags: ResMut<InteractionStateTags>,
    mut written: ResMut<WrittenStates>,
    mut out: MessageWriter<ObjectStatesChanged>,
) {
    let now = tick.0;
    for change in index.read() {
        let IndexChange::Remove { placement: p, reason: InvalidReason::OwnerUnloaded } = change else { continue };
        let bytes = object_blob(*p, &states.0, &fire.0, now);
        if written.0.remove(p).is_some() || !bytes.is_empty() {
            out.write(ObjectStatesChanged { placement: *p, bytes, unload: true });
        }
        unmirror(*p, &states.0, &mut tags);
        states.0.forget(*p);
        fire.0.forget(*p);
    }
    for r in rests.read() {
        let p = r.placement;
        unmirror(p, &states.0, &mut tags);
        restore_blob(p, &r.bytes, &mut states.0, &mut fire.0, now);
        for t in states.0.tags(p) {
            tags.insert(p, t);
        }
        if object_blob(p, &states.0, &fire.0, now).is_empty() {
            written.0.remove(&p);
        } else {
            written.0.insert(p, signature(p, &states.0, &fire.0.queued()));
        }
    }
    let queued = fire.0.queued();
    if states.0.is_empty() && written.0.is_empty() && queued.is_empty() {
        return;
    }
    let mut walk: Vec<PlacementId> =
        states.0.placements().chain(written.0.keys().copied()).chain(queued.iter().copied()).collect();
    walk.sort_unstable();
    walk.dedup();
    for p in walk {
        let sig = signature(p, &states.0, &queued);
        if written.0.get(&p) == Some(&sig) {
            continue;
        }
        let bytes = object_blob(p, &states.0, &fire.0, now);
        if bytes.is_empty() {
            if written.0.remove(&p).is_some() {
                out.write(ObjectStatesChanged { placement: p, bytes, unload: false });
            }
        } else {
            written.0.insert(p, sig);
            out.write(ObjectStatesChanged { placement: p, bytes, unload: false });
        }
    }
}
