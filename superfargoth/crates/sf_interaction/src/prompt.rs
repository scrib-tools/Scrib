//! Which offered verbs the prompt shows on which key (interaction-actions.md "The model", slice
//! `IN47a`): the primary on interact (tap), the secondary on its own key, the rest in the hold
//! list. A verb that must be held to commit (taking an owned item) is never the primary, so the
//! interact key keeps one meaning (tap = primary, hold = list; research pattern 3).
//!
//! What needs a commit is a rule of the verb, not of one def ([`CommitRules`]): the same "take" is
//! a theft on every owned object, def'd or not, so the host's def-less class verbs read the same
//! table. Pure; the shell passes ownership per target.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use smallvec::SmallVec;

use crate::def::{InteractableDef, SlotKind, TagId};
use crate::params::InteractParams;
use crate::verbs::VerbChoice;

/// When a verb runs only after its key is held `interact.focus.commit_hold_s`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Commit {
    /// A tap runs it.
    #[default]
    Never,
    /// Always held (a costly act whatever the target).
    Always,
    /// Held when the target has an owner (taking it is a theft).
    IfOwned,
}

impl Commit {
    /// Whether a use on a target that is (or isn't) `owned` must be held.
    #[must_use]
    pub const fn required(self, owned: bool) -> bool {
        match self {
            Commit::Never => false,
            Commit::Always => true,
            Commit::IfOwned => owned,
        }
    }
}

/// The pack's commit rule per verb; a verb not in it is [`Commit::Never`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitRules(BTreeMap<TagId, Commit>);

impl CommitRules {
    /// Sets `verb`'s rule (replacing an earlier one).
    pub fn set(&mut self, verb: TagId, commit: Commit) {
        self.0.insert(verb, commit);
    }

    /// `verb`'s rule.
    #[must_use]
    pub fn get(&self, verb: TagId) -> Commit {
        self.0.get(&verb).copied().unwrap_or_default()
    }

    /// Whether `verb` on a target that is (or isn't) `owned` must be held.
    #[must_use]
    pub fn required(&self, verb: TagId, owned: bool) -> bool {
        self.get(verb).required(owned)
    }
}

/// Where the offered verbs go: indices into the ranked list the prompt was built from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PromptSlots {
    /// The interact key's tap: the first verb that needs no commit. `None` when every offered verb
    /// needs one (an owned item with only Take).
    pub primary: Option<usize>,
    /// The secondary key: the first verb that needs a commit, else the next verb after the primary
    /// that is another verb (a bench's second seat offers the same Sit: no second key for it).
    pub secondary: Option<usize>,
    /// The secondary must be held to commit (the prompt shows the ring).
    pub secondary_commit: bool,
    /// Holding interact opens the list (two or more offered verbs).
    pub list: bool,
}

/// The prompt's slots for `verbs` (`rank_verbs` order), with `commit_required(verb)` for this
/// target (its rule and ownership). Rules 1-3 of interaction-actions.md "The model".
#[must_use]
pub fn prompt_slots(verbs: &[VerbChoice], commit_required: impl Fn(TagId) -> bool) -> PromptSlots {
    let commits: Vec<bool> = verbs.iter().map(|c| commit_required(c.verb)).collect();
    let primary = commits.iter().position(|c| !c);
    let first = primary.map(|i| verbs[i].verb);
    let secondary = commits.iter().position(|c| *c).or_else(|| (0..verbs.len()).find(|&i| Some(verbs[i].verb) != first));
    PromptSlots {
        primary,
        secondary,
        secondary_commit: secondary.is_some_and(|i| commits[i]),
        list: verbs.len() >= 2,
    }
}

/// One choice per verb, the best ranked kept, in `verbs`' order (`IN47g`, BG-104): a bench offers
/// Sit once per seat and a counter Lean once per standing place, but the prompt and its hold list
/// name actions, not slots. The kept choice is the first offered, so a seat another user holds
/// (dropped by `rank_verbs`) never hides a free one.
#[must_use]
pub fn distinct_verbs(verbs: &[VerbChoice]) -> SmallVec<[VerbChoice; 4]> {
    let mut out: SmallVec<[VerbChoice; 4]> = SmallVec::new();
    for c in verbs {
        if !out.iter().any(|o| o.verb == c.verb) {
            out.push(*c);
        }
    }
    out
}

/// The most uses `def` can ever list at once: its use slots (not put-down surfaces) and slotless
/// verbs.
#[must_use]
pub fn list_rows(def: &InteractableDef) -> usize {
    def.slots.iter().filter(|s| !matches!(s.kind, SlotKind::Surface { .. })).count() + def.verbs.len()
}

/// The def lint: `def` can list more uses than `interact.focus.list_warn_rows` (the host logs it
/// once per def at load).
#[must_use]
pub fn list_too_long(def: &InteractableDef, params: &InteractParams) -> bool {
    list_rows(def) > usize::from(params.focus_list_warn_rows)
}
