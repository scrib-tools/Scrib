//! An NPC's choice of a slot (`AI14a`, `docs/specs/ai-slots.md` section 2; interaction.md `IN8`, built
//! by the AI lane): [`pick_slot`] ranks the slots [`PointIndex::find_slots`] returns and keeps the first
//! one this user may take now.
//!
//! - **Order**: `find_slots`' order (score descending, then [`SlotRef`]), scored `advert(need) x (1 -
//!   d / radius)` (linear falloff, maths; a radius of 0 scores every slot 1). Deterministic.
//! - **Skipped**: a slot the shell has no [`SlotTerms`] for (its def is gone), one the host's
//!   `playable` predicate refuses (the body has no clips for its family), and one
//!   [`Claims::would_claim`] refuses for this user and priority (taken, group taken, disabled,
//!   filtered). A lower-priority Reserved claim does not stop it: the claim will preempt it.
//! - **Queue last**: only when no slot is free, the best slot refused `Taken` / `GroupTaken` whose
//!   terms have a queue with room is picked with [`PickOp::Enqueue`] (players never queue).
//! - **The caller holds nothing**: `would_claim` refuses `UserBusy` while the user holds a claim or
//!   ticket, so a holder gets `None`. A ticket holder waits for its promotion instead of re-picking.

use glam::Vec3;

use crate::{Claims, IndexedSlot, PointIndex, Refusal, SlotRef, SlotTerms, SlotUser, TagFilter, UserKey};

/// What a [`Pick`] asks the claim table for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickOp {
    /// [`Claims::claim`] (or a `Claim` request): the slot is free for this user.
    Claim,
    /// [`Claims::enqueue`] (or an `Enqueue` request): taken, with room in its queue.
    Enqueue,
}

/// The slot [`pick_slot`] chose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pick {
    pub slot: SlotRef,
    /// `find_slots`' score.
    pub score: f32,
    pub op: PickOp,
}

/// Who looks for a slot, where, and what for.
#[derive(Clone, Copy, Debug)]
pub struct PickQuery<'a> {
    /// The centre of the search (a directive's place), world.
    pub near: Vec3,
    /// Search radius, m (the directive's radius).
    pub radius: f32,
    /// The slot tags wanted (verb, family).
    pub want: &'a TagFilter,
    /// The user's tags and need.
    pub user: SlotUser<'a>,
    pub key: UserKey,
    /// Claim priority (`InteractParams::priority_*`).
    pub priority: u8,
}

/// The best slot `q.key` may take now (module docs), or `None`. `terms` resolves a slot's terms
/// (the def slot's [`SlotTerms::of`], `enabled` = still indexed); `playable` is the host's body
/// check.
#[must_use]
pub fn pick_slot<O: Clone>(
    index: &PointIndex<O>,
    claims: &Claims,
    q: &PickQuery<'_>,
    terms: impl Fn(SlotRef) -> Option<SlotTerms>,
    playable: impl Fn(&IndexedSlot<O>) -> bool,
) -> Option<Pick> {
    let radius = q.radius;
    let falloff = move |d: f32| if radius > 0.0 { 1.0 - d / radius } else { 1.0 };
    let mut queue: Option<Pick> = None;
    for (slot, score) in index.find_slots(q.near, q.radius, q.want, q.user, falloff) {
        let Some(t) = terms(slot) else { continue };
        if !index.get(slot).is_some_and(&playable) {
            continue;
        }
        match claims.would_claim(slot, &t, q.key, q.user.tags, q.priority) {
            Ok(()) => return Some(Pick { slot, score, op: PickOp::Claim }),
            Err(Refusal::Taken | Refusal::GroupTaken) if queue.is_none() && has_room(claims, slot, &t, q.key) => {
                queue = Some(Pick { slot, score, op: PickOp::Enqueue });
            }
            Err(_) => {}
        }
    }
    queue
}

/// Whether [`Claims::enqueue`] would give `user` a ticket on `slot` (taken): a queue in its terms
/// with fewer tickets than its capacity, and not a player.
fn has_room(claims: &Claims, slot: SlotRef, terms: &SlotTerms, user: UserKey) -> bool {
    !matches!(user, UserKey::Player(_))
        && terms.queue.is_some_and(|cap| claims.queue(slot).len() < usize::from(cap))
}

#[cfg(test)]
#[path = "tests_npc.rs"]
mod tests;
