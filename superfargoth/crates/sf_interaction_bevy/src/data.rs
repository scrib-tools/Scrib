//! Interactions as data, shell (interaction-data.md "Resolve", "Reload, saves, net"; IN48b):
//! [`InteractionData`] holds the compiled layers, bindings and vocabulary rebuilt from the record db,
//! and resolves one base object's def for a hook, cached per (layer, record) until the next rebuild.
//! [`rebuild_interaction_data`] sends [`InteractionDataChanged`] when a rebuild changed anything, so
//! hooks re-resolve their residents. No per-frame work: load and (dev) reload only.
//!
//! The shell does not log: [`InteractionData::issues`] are the last rebuild's skipped entries, and the
//! game's hook logs them once per changed rebuild.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use sf_interaction::{InteractableDef, Links, Motion, Outcome, Outcomes, TagId};
use sf_interaction::data::{Bindings, DataIssue, DefData, Layer, ObjectFacts, ResolvedDef, Vocabulary, compile, last_source, overlay, overlay_keyed, slot_keys};
use sf_records::{RecordDb, RecordId};

/// A rebuild changed the layers, bindings or vocabulary: hooks re-resolve their residents.
#[derive(Message, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InteractionDataChanged {
    /// [`InteractionData::generation`] after the rebuild.
    pub generation: u64,
}

/// What [`InteractionData::resolve`] gives a hook.
#[derive(Clone, Debug, PartialEq)]
pub enum Resolved {
    /// No layer applies: the hook sends its code default untouched.
    Code,
    /// The layer over the code default.
    Data(Arc<ResolvedDef>),
    /// The layer removes every use: the placement is not indexed.
    None,
}

/// The resolved interaction data (`sf.interact.*` records).
///
/// The cache keys on (layer, record): hooks build one code default per base record, so a record's
/// overlay is the same for each of its placements.
#[derive(Resource, Debug, Default)]
pub struct InteractionData {
    vocab: Vocabulary,
    layers: HashMap<RecordId, Layer>,
    bindings: Bindings,
    outcomes: Outcomes,
    links: Links,
    /// What a hook said about each base record it resolved: what an outcome's `match` is read against at a use.
    facts: HashMap<RecordId, ObjectFacts>,
    issues: Vec<DataIssue>,
    cache: HashMap<(Option<RecordId>, RecordId), Option<Arc<ResolvedDef>>>,
    generation: u64,
}

impl InteractionData {
    /// Rebuilds from `db` over the adapter's `base` vocabulary (its code verbs, tags and families; the
    /// db's `sf.interact.verb` records are added). Returns whether anything changed (then the cache is
    /// cleared and the generation moves on). The issues are replaced either way.
    pub fn rebuild(&mut self, db: &RecordDb, base: &Vocabulary) -> bool {
        let mut vocab = base.clone();
        vocab.add_records(db);
        let mut issues = Vec::new();
        let mut layers = HashMap::new();
        for (id, data) in db.iter::<DefData>() {
            let (layer, mut found) = compile(id, data, &vocab);
            if !found.is_empty() {
                let source = last_source::<DefData>(db, id);
                for issue in &mut found {
                    issue.source.clone_from(&source);
                }
                issues.extend(found);
            }
            layers.insert(id.clone(), layer);
        }
        let (bindings, bind_issues) = Bindings::from_db(db);
        issues.extend(bind_issues);
        let (outcomes, outcome_issues) = Outcomes::from_db(db, &vocab);
        issues.extend(outcome_issues);
        let (links, link_issues) = Links::from_db(db, &vocab);
        issues.extend(link_issues);
        // A new issue alone counts: a skipped record changes nothing else, and its author must read why.
        let changed = vocab != self.vocab
            || layers != self.layers
            || bindings != self.bindings
            || outcomes != self.outcomes
            || links != self.links
            || issues != self.issues;
        self.issues = issues;
        if changed {
            self.vocab = vocab;
            self.layers = layers;
            self.bindings = bindings;
            self.outcomes = outcomes;
            self.links = links;
            self.cache.clear();
            self.generation += 1;
        }
        changed
    }

    /// The last rebuild's skipped entries (with the mod that wrote each).
    #[must_use]
    pub fn issues(&self) -> &[DataIssue] {
        &self.issues
    }

    /// The vocabulary of the last changed rebuild (prompt labels).
    #[must_use]
    pub fn vocabulary(&self) -> &Vocabulary {
        &self.vocab
    }

    /// Moves on at each rebuild that changed something.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Number of def layers.
    #[must_use]
    pub fn layer_count(&self) -> usize {
        self.layers.len()
    }

    /// The layer that applies to `facts`: the def whose id is the record, else the binding's.
    #[must_use]
    pub fn layer_for(&self, facts: &ObjectFacts) -> Option<&RecordId> {
        match self.layers.get_key_value(&facts.record) {
            Some((id, _)) => Some(id),
            None => self.bindings.resolve(facts),
        }
    }

    /// The object's prop class (object use): the `prop_class` of the layer that applies to `facts`.
    #[must_use]
    pub fn prop_class(&self, facts: &ObjectFacts) -> Option<&RecordId> {
        self.layer_for(facts).and_then(|id| self.layers.get(id)).and_then(|l| l.prop_class.as_ref())
    }

    /// Every layer that names a prop class: (layer id, class).
    pub fn prop_classes(&self) -> impl Iterator<Item = (&RecordId, &RecordId)> {
        self.layers.iter().filter_map(|(id, l)| l.prop_class.as_ref().map(|c| (id, c)))
    }

    /// The def for `facts` over the hook's `code` default (cached until the next rebuild).
    pub fn resolve(&mut self, facts: &ObjectFacts, code: Option<&InteractableDef>) -> Resolved {
        self.remember(facts);
        if !self.applies(facts) {
            return Resolved::Code;
        }
        let key = (self.layer_for(facts).cloned(), facts.record.clone());
        if let Some(hit) = self.cache.get(&key) {
            return hit.clone().map_or(Resolved::None, Resolved::Data);
        }
        let out = self.layered(facts, code).map(Arc::new);
        self.cache.insert(key, out.clone());
        out.map_or(Resolved::None, Resolved::Data)
    }

    /// [`Self::resolve`] without the cache, for hooks whose code default differs per placement
    /// (a door's doorway, a light's flame: built from the placement's model and scale).
    #[must_use]
    pub fn resolve_fresh(&mut self, facts: &ObjectFacts, code: Option<&InteractableDef>) -> Resolved {
        self.remember(facts);
        if !self.applies(facts) {
            return Resolved::Code;
        }
        self.layered(facts, code).map_or(Resolved::None, |r| Resolved::Data(Arc::new(r)))
    }

    fn remember(&mut self, facts: &ObjectFacts) {
        if self.facts.get(&facts.record) != Some(facts) {
            self.facts.insert(facts.record.clone(), facts.clone());
        }
    }

    /// What a use of `verb` does on an object with `def`; `None` when no outcome answers it or `def` has no such verb.
    /// A `match` by model or class needs the object's def to have come from [`Self::resolve`] or [`Self::resolve_fresh`].
    #[must_use]
    pub fn outcome(&self, def: &InteractableDef, verb: TagId) -> Option<&Arc<Outcome>> {
        if self.outcomes.is_empty() || !def.slots.iter().map(|s| &s.verb).chain(&def.verbs).any(|v| v.verb == verb) {
            return None;
        }
        let only_record = || ObjectFacts { record: def.id.clone(), model: None, class: TagId::default() };
        let facts = self.facts.get(&def.id).cloned().unwrap_or_else(only_record);
        // The layer applied last is the strongest.
        let layers = self.bindings.added(&facts).rev().chain(self.layer_for(&facts));
        self.outcomes.resolve(verb, &facts, layers)
    }

    /// How an object with `def` moves with its states, in name order: its layers' motions, the later layer's winning a name.
    #[must_use]
    pub fn motions(&self, def: &InteractableDef) -> Vec<Motion> {
        let only_record = || ObjectFacts { record: def.id.clone(), model: None, class: TagId::default() };
        self.motions_of(&self.facts.get(&def.id).cloned().unwrap_or_else(only_record))
    }

    /// [`Self::motions`] of the objects of `facts`.
    #[must_use]
    pub fn motions_of(&self, facts: &ObjectFacts) -> Vec<Motion> {
        let layers = self.layer_for(facts).into_iter().chain(self.bindings.added(facts));
        let mut by_name = std::collections::BTreeMap::new();
        for (name, motion) in layers.filter_map(|id| self.layers.get(id)).flat_map(|l| &l.motions) {
            by_name.insert(name, motion.as_ref());
        }
        by_name.into_values().flatten().cloned().collect()
    }

    /// The valid outcomes.
    #[must_use]
    pub fn outcomes(&self) -> &Outcomes {
        &self.outcomes
    }

    /// The valid links.
    #[must_use]
    pub fn links(&self) -> &Links {
        &self.links
    }

    /// The text key of a `UseRefused::reason` an outcome's need gave; `None` for another gate's.
    #[must_use]
    pub fn reason_text(&self, reason: TagId) -> Option<&str> {
        self.outcomes.reason_text(reason)
    }

    /// Whether any layer applies to `facts`: its own, a binding's, an added one.
    fn applies(&self, facts: &ObjectFacts) -> bool {
        self.layer_for(facts).is_some_and(|id| self.layers.contains_key(id)) || self.bindings.added(facts).next().is_some()
    }

    /// `code` under the one layer that applies to `facts`, then under every added one (`BindData::adds`).
    fn layered(&self, facts: &ObjectFacts, code: Option<&InteractableDef>) -> Option<ResolvedDef> {
        let mut out = match self.layer_for(facts).and_then(|id| self.layers.get(id)) {
            Some(layer) => overlay(code, layer, &facts.record, &self.vocab),
            None => code.map(|d| ResolvedDef { def: d.clone(), slot_keys: slot_keys(d, &self.vocab) }),
        };
        for layer in self.bindings.added(facts).filter_map(|id| self.layers.get(id)) {
            out = overlay_keyed(out.as_ref().map(|r| (&r.def, r.slot_keys.clone())), layer, &facts.record);
        }
        out
    }
}

/// Rebuilds the world's [`InteractionData`] (inserted if missing) and sends one
/// [`InteractionDataChanged`] when it changed. Returns whether it changed.
pub fn rebuild_interaction_data(world: &mut World, db: &RecordDb, base: &Vocabulary) -> bool {
    let mut data = world.get_resource_or_init::<InteractionData>();
    if !data.rebuild(db, base) {
        return false;
    }
    let generation = data.generation();
    world.write_message(InteractionDataChanged { generation });
    true
}
