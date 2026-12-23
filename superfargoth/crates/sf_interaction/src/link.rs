//! A use of one object that runs a verb on another, as data (interaction-outcomes.md, IN34): the `sf.interact.link`
//! record kind, its validation, and what waits for a target that is not loaded. Bevy-free; the shell
//! (`sf_interaction_bevy::link`) resolves the names and runs it.
//!
//! - A lever, a button and a switch are ordinary objects: where they stand is a state their own outcome sets, and the
//!   link only says which verb of the target follows which verb of theirs.
//! - `from` and `to` are names the host resolves to placements; what they look like is the host's.
//! - [`PendingLinks`]: per link the last verb asked of an absent target, oldest first, so a lever pulled there and back
//!   asks one thing; [`PendingLinks::to_bytes`] is its part of a save.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordId};

use crate::data::{Checker, DataIssue, Problem, Vocabulary, last_source};
use crate::def::TagId;

/// Record kind of a link ([`LinkData`]).
pub const LINK_KIND: &str = "sf.interact.link";
/// The overlay's owner name of a target's [`PendingLinks`].
pub const PENDING_LINKS_OWNER: &str = "link";
const PENDING_VERSION: u8 = 1;

/// `sf.interact.link`: a use of `from` runs a verb on each of `to`; record id = the link's own name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LinkData {
    /// The object used, by the host's name.
    pub from: String,
    /// The objects acted on.
    pub to: Vec<String>,
    /// A verb of `from` to the verb it runs on `to`.
    pub runs: BTreeMap<String, String>,
}

/// A validated link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub id: RecordId,
    /// The id as a small key ([`PendingLink::link`]).
    pub tag: TagId,
    pub from: String,
    pub to: Vec<String>,
    pub runs: Vec<(TagId, TagId)>,
}

impl Link {
    /// The target's verb that follows `verb`.
    #[must_use]
    pub fn follows(&self, verb: TagId) -> Option<TagId> {
        self.runs.iter().find(|(from, _)| *from == verb).map(|(_, to)| *to)
    }
}

/// Every valid link of the records, in id order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Links(Vec<Link>);

impl Links {
    /// Every `sf.interact.link` record of `db`, checked against `vocab` (with `db`'s records added). A bad pair of
    /// verbs or an empty target is skipped with one issue; a link with no source, target or pair left is skipped whole.
    #[must_use]
    pub fn from_db(db: &RecordDb, vocab: &Vocabulary) -> (Self, Vec<DataIssue>) {
        let mut out = Vec::new();
        let mut issues = Vec::new();
        for (id, data) in db.iter::<LinkData>() {
            let mut c = Checker { vocab, record_kind: LINK_KIND, record: id, issues: Vec::new() };
            out.extend(compile(&mut c, data));
            if !c.issues.is_empty() {
                let source = last_source::<LinkData>(db, id);
                issues.extend(c.issues.into_iter().map(|i| DataIssue { source: source.clone(), ..i }));
            }
        }
        out.sort_by(|a, b| a.id.cmp(&b.id));
        (Self(out), issues)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Link> {
        self.0.iter()
    }

    #[must_use]
    pub fn get(&self, i: usize) -> Option<&Link> {
        self.0.get(i)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

fn compile(c: &mut Checker<'_>, data: &LinkData) -> Option<Link> {
    let mut to = Vec::new();
    for (i, name) in data.to.iter().enumerate() {
        if name.is_empty() {
            c.issue(Problem::BadValue, &format!("to.{i}"), "an empty name".into());
        } else if !to.contains(name) {
            to.push(name.clone());
        }
    }
    let mut runs = Vec::new();
    for (from, verb) in &data.runs {
        let field = format!("runs.{from}");
        if c.key(&field, from) && c.verb(&field, from) && c.verb(&field, verb) {
            runs.push((TagId::of(from), TagId::of(verb)));
        }
    }
    for (field, missing) in [("from", data.from.is_empty()), ("to", to.is_empty()), ("runs", runs.is_empty())] {
        if missing {
            c.issue(Problem::BadValue, field, "a link needs an object, a target and a pair of verbs".into());
            return None;
        }
    }
    Some(Link { id: c.record.clone(), tag: TagId::of(c.record.as_str()), from: data.from.clone(), to, runs })
}

/// One use an absent target still owes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PendingLink {
    /// [`Link::tag`].
    pub link: TagId,
    /// The target's verb.
    pub verb: TagId,
    /// Who used the source, as scripts know them.
    pub actor: u128,
}

/// What one absent target still owes, oldest first (module docs).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PendingLinks(Vec<PendingLink>);

impl PendingLinks {
    /// Adds `p`; it replaces what its link asked before.
    pub fn push(&mut self, p: PendingLink) {
        self.0.retain(|old| old.link != p.link);
        self.0.push(p);
    }

    /// Takes the oldest.
    pub fn pop(&mut self) -> Option<PendingLink> {
        if self.0.is_empty() { None } else { Some(self.0.remove(0)) }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The saved form; empty when nothing waits.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        if self.0.is_empty() {
            return Vec::new();
        }
        let mut out = vec![PENDING_VERSION];
        for p in &self.0 {
            out.extend(p.link.0.to_le_bytes());
            out.extend(p.verb.0.to_le_bytes());
            out.extend(p.actor.to_le_bytes());
        }
        out
    }

    /// [`Self::to_bytes`] back; unreadable bytes are nothing.
    #[must_use]
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let Some((&PENDING_VERSION, rest)) = bytes.split_first() else { return Self::default() };
        let (entries, left) = rest.as_chunks::<24>();
        if !left.is_empty() {
            return Self::default();
        }
        let word = |e: &[u8; 24], at: usize| TagId(u32::from_le_bytes([e[at], e[at + 1], e[at + 2], e[at + 3]]));
        let actor = |e: &[u8; 24]| e[8..].iter().rev().fold(0, |n, b| (n << 8) | u128::from(*b));
        let mut out = Self::default();
        for e in entries {
            out.push(PendingLink { link: word(e, 0), verb: word(e, 4), actor: actor(e) });
        }
        out
    }
}
