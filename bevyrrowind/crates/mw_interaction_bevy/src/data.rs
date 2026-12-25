//! Interactions as data, game hooks (`IN48c`; adapter spec "Defs from data (IN48)", superfargoth
//! `interaction-data.md` "Resolve" and "Reload, saves, net").
//!
//! - **Facts** ([`facts`]): a placement's base record id, model path and class tag (its lowercased
//!   TES3 tag: `"stat"`, `"cont"`, `"door"`, `"ligh"`, ...).
//! - **Pick** ([`pick_with`]): each hook resolves its code default through the shell's
//!   `InteractionData`; furniture per record (the baked def is the same for every placement, so the
//!   shell's cache applies), doors and lights per placement (their doorway and flame come from the
//!   model and scale). No layer at all: the code default, without building facts.
//! - **Switches still win**: sit off disables a data def's `Pose` slots ([`pose_slots`]; indices stay
//!   stable, its other uses stay), snuff off its `Light` slots ([`light_slots`]).
//! - **Reload** ([`reinsert_changed`]): on `InteractionDataChanged` every hook re-resolves its
//!   residents. An unchanged def sends nothing; a changed one whose old slot keys are a prefix of the
//!   new ones is a plain `Insert` (holds keep their slot), else `Remove { SlotDisabled }` then
//!   `Insert` (every hold on it ends, its saved state comes back from the overlay): [`change`].
//! - **Rebuild** ([`rebuild`]): from a record db over the pack's [`PackVocabulary`], logging each
//!   skipped entry once per changed rebuild; the host calls it at load ([`insert_records`]) and on a
//!   dev record reload.

use std::sync::Arc;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use sf_interaction::data::{ObjectFacts, Vocabulary, slot_keys};
use sf_interaction::{InteractableDef, SlotKind, TagId};
use sf_interaction_bevy::{InteractionData, ObjectUseData, Resolved, rebuild_interaction_data, rebuild_object_use_data};
use sf_records::RecordDb;
use sf_world::Placement;
use smallvec::SmallVec;

/// The pack's base vocabulary the data layers validate against (its code verbs, tags and
/// families; `IN48d` builds it from the activation rows).
#[derive(Resource, Clone, Debug, Default)]
pub struct PackVocabulary(pub Vocabulary);

/// What a hook passes for `p` (module docs, "Facts").
#[must_use]
pub fn facts(p: &Placement) -> ObjectFacts {
    ObjectFacts {
        record: p.base.id.clone(),
        model: p.model.as_ref().map(|m| m.as_str().to_owned()),
        class: TagId::of(&p.base.kind.to_ascii_lowercase()),
    }
}

/// A hook's def after the data layers.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Picked {
    pub def: Option<Arc<InteractableDef>>,
    /// The slot keys of a data def (`Some(&[])` when a layer removed every use); `None`: the code
    /// default.
    pub keys: Option<Arc<[String]>>,
}

impl Picked {
    fn code(def: Option<Arc<InteractableDef>>) -> Self {
        Self { def, keys: None }
    }

    /// Resolved from a data layer.
    pub fn data(&self) -> bool {
        self.keys.is_some()
    }
}

/// `p`'s def over `code` through `data` (cached per record when `per_record`; module docs, "Pick").
pub(crate) fn pick_with(data: Option<&mut InteractionData>, p: &Placement, code: Option<Arc<InteractableDef>>, per_record: bool) -> Picked {
    let Some(data) = data.filter(|d| d.layer_count() > 0) else { return Picked::code(code) };
    let f = facts(p);
    let resolved = if per_record { data.resolve(&f, code.as_deref()) } else { data.resolve_fresh(&f, code.as_deref()) };
    match resolved {
        Resolved::Code => Picked::code(code),
        Resolved::Data(r) => Picked { def: Some(Arc::new(r.def.clone())), keys: Some(r.slot_keys.as_slice().into()) },
        Resolved::None => Picked { def: None, keys: Some(Arc::from([])) },
    }
}

/// [`pick_with`] on the world's `InteractionData`.
pub(crate) fn pick(world: &mut World, p: &Placement, code: Option<Arc<InteractableDef>>, per_record: bool) -> Picked {
    pick_with(world.get_resource_mut::<InteractionData>().as_deref_mut(), p, code, per_record)
}

/// Whether the world has a def layer (a re-resolve of code defs can change something).
pub(crate) fn any_layer(world: &World) -> bool {
    world.get_resource::<InteractionData>().is_some_and(|d| d.layer_count() > 0)
}

fn slots_where(def: &InteractableDef, keep: impl Fn(&SlotKind) -> bool) -> SmallVec<[u8; 4]> {
    def.slots.iter().enumerate().filter(|(_, s)| keep(&s.kind)).filter_map(|(i, _)| u8::try_from(i).ok()).collect()
}

/// `def`'s `Pose` slot indices (switched off with sitting).
#[must_use]
pub fn pose_slots(def: &InteractableDef) -> SmallVec<[u8; 4]> {
    slots_where(def, |k| matches!(k, SlotKind::Pose { .. }))
}

/// `def`'s `Light` slot indices (switched off with snuffing).
#[must_use]
pub fn light_slots(def: &InteractableDef) -> SmallVec<[u8; 4]> {
    slots_where(def, |k| matches!(k, SlotKind::Light(_)))
}

/// Whether `def` offers anything with the `disabled` slots off: a verb, another slot, a carry or a
/// destructible.
#[must_use]
pub fn uses_without(def: &InteractableDef, disabled: &[u8]) -> bool {
    let slot_left = (0..def.slots.len()).any(|i| u8::try_from(i).is_ok_and(|i| !disabled.contains(&i)));
    slot_left || !def.verbs.is_empty() || def.carry.is_some() || def.destructible.is_some()
}

/// The slot keys of an indexed def: a data def's own, else the code def's in `vocab`.
pub(crate) fn keys_of(def: Option<&InteractableDef>, keys: Option<&Arc<[String]>>, vocab: &Vocabulary) -> Vec<String> {
    match (keys, def) {
        (Some(k), _) => k.to_vec(),
        (None, Some(d)) => slot_keys(d, vocab),
        (None, None) => Vec::new(),
    }
}

/// What a re-resolve sends for one resident (module docs, "Reload").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    /// The same def and disabled slots: nothing.
    Keep,
    /// A plain re-insert (holds on slots it disables or drops end).
    Insert,
    /// Slots moved: `Remove { SlotDisabled }`, then the `Insert`.
    RemoveInsert,
    /// Nothing left to index: `Remove { SlotDisabled }`.
    Remove,
}

/// An indexed def and its disabled slots.
pub(crate) type Entry<'a> = Option<(&'a Arc<InteractableDef>, &'a [u8])>;

/// The change from `old` to `new` (the prefix rule on their slot keys, computed only when needed).
pub(crate) fn change(old: Entry<'_>, new: Entry<'_>, keys: impl FnOnce() -> (Vec<String>, Vec<String>)) -> Change {
    match (old, new) {
        (None, None) => Change::Keep,
        (Some(_), None) => Change::Remove,
        (None, Some(_)) => Change::Insert,
        (Some((a, ad)), Some((b, bd))) if (Arc::ptr_eq(a, b) || **a == **b) && ad == bd => Change::Keep,
        (Some(_), Some(_)) => {
            let (old_keys, new_keys) = keys();
            if new_keys.starts_with(&old_keys) { Change::Insert } else { Change::RemoveInsert }
        }
    }
}

/// The vocabulary of the last changed rebuild (empty without data).
pub(crate) fn vocabulary(world: &World) -> Vocabulary {
    world.get_resource::<InteractionData>().map(|d| d.vocabulary().clone()).unwrap_or_default()
}

/// Rebuilds the interaction data from `db` over the [`PackVocabulary`] and logs the skipped entries
/// when it changed. Returns whether it changed (then `InteractionDataChanged` is sent).
///
/// The object-use table (`sf.interact.use` and its kinds, OU1) and the activities over it (`sf.interact.activity`) are rebuilt from the same db each time, over the
/// same vocabulary, and logs its own skipped rows when it changed (`ObjectUseChanged`).
pub fn rebuild(world: &mut World, db: &RecordDb) -> bool {
    let mut base = world.get_resource::<PackVocabulary>().map(|v| v.0.clone()).unwrap_or_default();
    // What an object carries in the world that reacts is a tag of it (`sf_burning_things_bevy`): to ask for, not to set.
    for (_, state) in db.iter::<sf_effects::StateData>() {
        base.owned.insert(TagId::of(state.tag.as_str()));
        base.tags.insert(state.tag.as_str().to_owned());
    }
    let changed = rebuild_interaction_data(world, db, &base);
    crate::links::check_refs(world, db);
    if changed {
        let data = world.resource::<InteractionData>();
        log_issues(data.issues());
        info!("interact: {} interaction def layers, {} issues", data.layer_count(), data.issues().len());
    }
    let vocab = vocabulary(world);
    if rebuild_object_use_data(world, db, &vocab) {
        let data = world.resource::<ObjectUseData>();
        log_issues(data.issues());
        let t = data.table();
        info!(
            "interact: object use: {} prop classes, {} uses, {} hand poses, {} hand frames, {} activities, {} mannerisms, {} issues",
            t.classes.len(),
            t.uses.len(),
            t.poses.len(),
            t.frames.len(),
            data.life().activities.len(),
            data.mannerisms().rows().len(),
            data.issues().len()
        );
    }
    changed
}

fn log_issues(issues: &[sf_interaction::data::DataIssue]) {
    for issue in issues {
        let source = issue.source.as_deref().unwrap_or("?");
        warn!("interact: {source}: {} {} `{}`: {} (entry skipped)", issue.record_kind, issue.record, issue.field, issue.message);
    }
}

/// The host's load step: the interaction data from the loaded records.
pub fn insert_records(app: &mut App, db: &RecordDb) {
    rebuild(app.world_mut(), db);
}

/// The data changed: every hook re-resolves its residents (module docs, "Reload").
pub(crate) fn reinsert_changed(world: &mut World) {
    let furniture = crate::index::reresolve(world);
    let doors = crate::door::reresolve(world);
    let lights = crate::light::reresolve(world);
    if furniture + doors + lights > 0 {
        info!("interact: data changed: {furniture} furniture, {doors} door and {lights} light placements re-indexed");
    }
}
