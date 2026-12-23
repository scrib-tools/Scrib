//! Tags (magic.md "Tags"): dotted names from the wide to the narrow. A body carries what content gives it and what its
//! running effects grant; the granted part is computed from the active set, never stored or saved.

use crate::active::{ActiveSet, Phase};
use crate::def::{EffectTable, Tag};

/// The tag with a meaning in code: who carries it starts no cast and ends the one under way.
pub const SILENCED: &str = "state.silenced";

impl Tag {
    /// `other` is this tag or a narrower one: `element` covers `element.fire`, not `elemental`.
    #[must_use]
    pub fn covers(&self, other: &Self) -> bool {
        other.as_str().strip_prefix(self.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    }
}

/// Whatever can carry tags: a character now, a surface or a loose body later.
pub trait Tagged {
    /// It carries `tag` or a narrower one.
    fn has(&self, tag: &Tag) -> bool;
}

impl ActiveSet {
    /// A running effect grants `tag` or a narrower one.
    #[must_use]
    pub fn has_tag(&self, defs: &EffectTable, tag: &Tag) -> bool {
        let running = self.sources().iter().flat_map(|s| &s.effects).filter(|e| e.phase == Phase::Running);
        running.filter_map(|e| defs.get(&e.effect)).any(|d| d.grants.iter().any(|g| tag.covers(g)))
    }
}

/// A character's tags: its own and those its running effects grant.
#[derive(Clone, Copy, Debug)]
pub struct Carried<'a> {
    pub own: &'a [Tag],
    pub active: &'a ActiveSet,
    pub defs: &'a EffectTable,
}

impl Tagged for Carried<'_> {
    fn has(&self, tag: &Tag) -> bool {
        self.own.iter().any(|t| tag.covers(t)) || self.active.has_tag(self.defs, tag)
    }
}
