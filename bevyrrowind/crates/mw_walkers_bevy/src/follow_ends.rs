//! Where a script's follow orders end (`docs/specs/ai-adapter.md` "Doors and followers"): the end point of each
//! `AIFollow` / `AIFollowCell` that names one, by actor and directive, in [`FollowEnds`].
//!
//! A record package's end point is mapped again from the record whenever its actor spawns
//! ([`crate::directives::extras_of`]); a script's is known only from the call. So it is kept here and not on the body: it
//! outlives a despawn, a door and a load (`mw_saves_bevy` writes it as section `mw/follow_ends`), as `OpenMW` saves
//! `AiFollow::mX, mY, mZ, mCellId` (`aifollow.cpp` @ 4e718b50, `writeState`).
//!
//! [`FollowEnds::settle`] keeps it to the stacks: an order that repeated takes its end point along to its new id, one
//! that ended loses it. A push takes away every follow a script gave before (`mw_ai`'s policy), so the one repeating
//! script follow with a newer id is the repeat.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use sf_ai::{DirectiveId, DirectiveKind, DirectiveSource, DirectiveStack};
use sf_ai_bevy::AiDirectives;
use sf_ids::ActorKey;
use sf_world::Location;

/// The end points of the follow orders scripts gave (module docs).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct FollowEnds(BTreeMap<ActorKey, BTreeMap<DirectiveId, Location>>);

impl FollowEnds {
    pub fn get(&self, actor: ActorKey, id: DirectiveId) -> Option<&Location> {
        self.0.get(&actor)?.get(&id)
    }

    pub fn insert(&mut self, actor: ActorKey, id: DirectiveId, end: Location) {
        self.0.entry(actor).or_default().insert(id, end);
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Every end point, by actor and then by directive.
    pub fn iter(&self) -> impl Iterator<Item = (ActorKey, DirectiveId, &Location)> {
        self.0.iter().flat_map(|(actor, ends)| ends.iter().map(|(id, end)| (*actor, *id, end)))
    }

    /// After a push onto `actor`'s `stack`: moves its end points to the new ids of what repeated (`renewed`: old, new, in
    /// order) and drops those of the orders the push took away.
    pub(crate) fn pushed(&mut self, actor: ActorKey, renewed: &[(DirectiveId, DirectiveId)], stack: &DirectiveStack) {
        let Some(ends) = self.0.get_mut(&actor) else { return };
        for (old, new) in renewed {
            if let Some(end) = ends.remove(old) {
                ends.insert(*new, end);
            }
        }
        ends.retain(|id, _| stack.get(*id).is_some());
        if ends.is_empty() {
            self.0.remove(&actor);
        }
    }

    /// Whether an end point's directive is on no stack any more.
    fn stale(&self, stacks: &AiDirectives) -> bool {
        self.iter().any(|(actor, id, _)| stacks.get(actor).is_none_or(|s| s.get(id).is_none()))
    }

    /// Brings `actor`'s end points to its `stack` (module docs).
    pub(crate) fn settle(&mut self, actor: ActorKey, stack: Option<&DirectiveStack>) {
        let Some(ends) = self.0.get_mut(&actor) else { return };
        let gone: Vec<DirectiveId> = ends.keys().filter(|id| stack.is_none_or(|s| s.get(**id).is_none())).copied().collect();
        for old in gone {
            let end = ends.remove(&old).expect("listed above");
            let again = stack.into_iter().flat_map(DirectiveStack::iter).find(|d| {
                let repeats = d.spec.repeat && d.spec.source == DirectiveSource::Script && matches!(d.spec.kind, DirectiveKind::Follow(_));
                repeats && d.id > old && !ends.contains_key(&d.id)
            });
            if let Some(d) = again {
                ends.insert(d.id, end);
            }
        }
        if ends.is_empty() {
            self.0.remove(&actor);
        }
    }
}

impl FromIterator<(ActorKey, DirectiveId, Location)> for FollowEnds {
    fn from_iter<T: IntoIterator<Item = (ActorKey, DirectiveId, Location)>>(ends: T) -> Self {
        let mut out = Self::default();
        for (actor, id, end) in ends {
            out.insert(actor, id, end);
        }
        out
    }
}

/// `FixedUpdate`, after the directive drive: settles every end point ([`FollowEnds::settle`]); touches the store only when
/// an order ended or repeated.
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn settle_ends(ends: Option<ResMut<FollowEnds>>, stacks: Option<Res<AiDirectives>>) {
    let (Some(mut ends), Some(stacks)) = (ends, stacks) else { return };
    if !ends.stale(&stacks) {
        return;
    }
    let actors: Vec<ActorKey> = ends.0.keys().copied().collect();
    for actor in actors {
        ends.settle(actor, stacks.get(actor));
    }
}
