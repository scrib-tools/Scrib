//! The kinds of cloth there are.

use std::collections::HashMap;
use std::sync::Arc;

use sf_records::{RecordDb, RecordId};

use crate::{ClothKind, KIND};

/// The checked kinds of cloth of the records, by id.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library(HashMap<RecordId, Arc<ClothKind>>);

impl Library {
    /// Takes the kinds of `db`, and says what it refused. A refused one that was good before stays as it was; one the records no
    /// longer hold is gone.
    pub fn refill(&mut self, db: &RecordDb) -> Vec<String> {
        let mut refused = Vec::new();
        let mut next = HashMap::new();
        for (id, def) in db.iter::<ClothKind>() {
            let before = self.0.get(id);
            match def.check() {
                Ok(()) => {
                    let same = before.filter(|b| ***b == *def).cloned();
                    next.insert(id.clone(), same.unwrap_or_else(|| Arc::new(def.clone())));
                }
                Err(why) => {
                    refused.push(format!("{KIND} {}: {why}{}", id.as_str(), if before.is_some() { " (the last good one stays)" } else { "" }));
                    if let Some(before) = before {
                        next.insert(id.clone(), before.clone());
                    }
                }
            }
        }
        self.0 = next;
        refused
    }

    #[must_use]
    pub fn get(&self, id: &RecordId) -> Option<&Arc<ClothKind>> {
        self.0.get(id)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&RecordId, &Arc<ClothKind>)> {
        self.0.iter()
    }
}
