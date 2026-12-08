//! State that lives on things: named quantities (a portion left, work done), keyed by an opaque id the host binds. The
//! runner keeps nothing of its own worth saving: after any stop, a new run continues from what the things say. The host
//! owns this table and saves it with the things.

use std::collections::BTreeMap;

use sf_records::RecordId;

/// A thing of the host's world (a placed object, a slot, an item the actor carries), opaque to the core.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Thing(pub u64);

/// A thing bound to a role, and its class (`<class>.<use>` names its moves).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bound {
    pub thing: Thing,
    pub class: RecordId,
}

/// The quantities of every thing that has one. Never below 0.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Props(BTreeMap<Thing, BTreeMap<String, f32>>);

impl Props {
    #[must_use]
    pub fn get(&self, thing: Thing, quantity: &str) -> Option<f32> {
        self.0.get(&thing)?.get(quantity).copied()
    }

    /// Sets a quantity (clamped to 0 and up; a value that is not finite is ignored).
    pub fn set(&mut self, thing: Thing, quantity: &str, value: f32) {
        if value.is_finite() {
            self.0.entry(thing).or_default().insert(quantity.to_owned(), value.max(0.0));
        }
    }

    /// Adds `by` to a quantity (an absent one counts as 0); the new value.
    pub fn add(&mut self, thing: Thing, quantity: &str, by: f32) -> f32 {
        let value = self.get(thing, quantity).unwrap_or(0.0) + by;
        self.set(thing, quantity, value);
        self.get(thing, quantity).unwrap_or(0.0)
    }

    /// Sets a quantity the thing does not have yet (a role's start value).
    pub fn start(&mut self, thing: Thing, quantity: &str, value: f32) {
        if self.get(thing, quantity).is_none() {
            self.set(thing, quantity, value);
        }
    }

    /// The thing is gone.
    pub fn forget(&mut self, thing: Thing) {
        self.0.remove(&thing);
    }

    /// Every quantity of `thing`, by name.
    pub fn of(&self, thing: Thing) -> impl Iterator<Item = (&str, f32)> {
        self.0.get(&thing).into_iter().flatten().map(|(q, v)| (q.as_str(), *v))
    }
}
