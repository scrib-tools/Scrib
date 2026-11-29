//! Ownership (crime.md "Ownership", slice `LW1`): who may take or use a placed object.
//!
//! Content puts an [`Ownership`] on placed objects (the game's adapter fills it; Morrowind:
//! `ANAM`/`CNAM`/`INDX`/`BNAM`, crime-adapter.md "Ownership (A1)"); a container hands its owner to
//! its contents and an actor owns its inventory ([`Ownership::contents_of`],
//! [`Ownership::inventory_of`]). [`OwnerRules::owned_for`] is pure over the taker's rank and the
//! lifting global's value (the framework has no script globals: the host reads the adapter's value
//! into [`OwnerCtx::lifted`]); [`UseRules::use_allowed`] adds the state of an actor target and the
//! adapter's never-take list. [`StandardOwnership`] and [`StandardUse`] are the defaults, a port of
//! `OpenMW` `MechanicsManager::isOwned` / `isAllowedToUse` (`apps/openmw/mwmechanics/
//! mechanicsmanagerimp.cpp` 78-106 and 886-925 at `OpenMW` commit `ca5e2576`, as read for crime-adapter.md).

use serde::{Deserialize, Serialize};
use sf_ids::ActorKey;
use sf_records::RecordId;

/// Who owns a placed object (crime.md `Owner`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Owner {
    #[default]
    None,
    Actor(ActorKey),
    /// Members of `id` at rank `>= min_rank` may take it.
    Faction { id: RecordId, min_rank: i32 },
}

/// An object's ownership as content data (crime.md `Ownership`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Ownership {
    pub owner: Owner,
    /// A game global whose nonzero value frees the object (Morrowind `BNAM`); the host reads its
    /// value into [`OwnerCtx::lifted`].
    pub lifted_by: Option<RecordId>,
}

impl Ownership {
    /// What a container's contents inherit: the container's own ownership.
    #[must_use]
    pub fn contents_of(container: &Self) -> Self {
        container.clone()
    }

    /// An actor's inventory belongs to the actor.
    #[must_use]
    pub const fn inventory_of(actor: ActorKey) -> Self {
        Self { owner: Owner::Actor(actor), lifted_by: None }
    }
}

/// The ledger's owner key (`OpenMW`'s `(RefId, bool)` pair: an actor, or a faction): [`Owner`]
/// without the rank, ordered (actors before factions) so ledger walks are deterministic.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum OwnerKey {
    Actor(ActorKey),
    Faction(RecordId),
}

/// What [`OwnerRules::owned_for`] answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OwnershipVerdict {
    Free,
    /// Taking it is theft from `owner`; `victim` is the owning actor (none for a faction).
    Owned { owner: OwnerKey, victim: Option<ActorKey> },
}

/// One ownership question: the object's ownership, who takes it, and what the host knows.
#[derive(Clone, Copy, Debug)]
pub struct OwnerCtx<'a> {
    pub ownership: &'a Ownership,
    /// The taker's actor key (a player's character: `ActorKey::player`).
    pub taker: ActorKey,
    /// The taker's rank in the owning faction; `None` = not a member (or no faction owner).
    pub rank: Option<i32>,
    /// The lifting global (`Ownership::lifted_by`) is set and nonzero.
    pub lifted: bool,
}

/// Adapter rule: is this object owned for this taker (pure).
pub trait OwnerRules: Send + Sync {
    fn owned_for(&self, ctx: &OwnerCtx<'_>) -> OwnershipVerdict;
}

/// The default: `isOwned` (MM 78-106). An actor owner other than the taker owns it; a faction
/// owns it for non-members and members below `min_rank`; a lifted object is free.
#[derive(Clone, Copy, Debug, Default)]
pub struct StandardOwnership;

impl OwnerRules for StandardOwnership {
    fn owned_for(&self, ctx: &OwnerCtx<'_>) -> OwnershipVerdict {
        if ctx.lifted {
            return OwnershipVerdict::Free;
        }
        match &ctx.ownership.owner {
            Owner::None => OwnershipVerdict::Free,
            Owner::Actor(a) if *a == ctx.taker => OwnershipVerdict::Free,
            Owner::Actor(a) => OwnershipVerdict::Owned { owner: OwnerKey::Actor(*a), victim: Some(*a) },
            Owner::Faction { id, min_rank } => match ctx.rank {
                Some(rank) if rank >= *min_rank => OwnershipVerdict::Free,
                _ => OwnershipVerdict::Owned { owner: OwnerKey::Faction(id.clone()), victim: None },
            },
        }
    }
}

/// The condition of an actor target (taking from its inventory, or using it), as the host sees it;
/// the host picks the first that holds, in this order: dead, fighting, knocked out, asleep, awake.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActorTargetState {
    #[default]
    Awake,
    Dead,
    InCombat,
    KnockedOut,
    Sleeping,
}

/// One use question (crime.md `use_allowed(&UseCtx)`).
#[derive(Clone, Debug)]
pub struct UseCtx {
    /// [`OwnerRules::owned_for`] of the object (for an actor target: of its inventory).
    pub verdict: OwnershipVerdict,
    /// Set when the target is an actor.
    pub actor: Option<ActorTargetState>,
    /// The object is on the adapter's never-take list (Morrowind: the `stolen_goods` evidence
    /// chest): taking from it is always a crime, whoever owns it.
    pub never_take: bool,
}

/// What [`UseRules::use_allowed`] answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UseVerdict {
    Allowed,
    /// Taking or using it is a crime; `owner` keys the stolen ledger (none for a never-take object
    /// nobody owns: an offence with no lot).
    Crime { owner: Option<OwnerKey>, victim: Option<ActorKey> },
}

impl UseVerdict {
    #[must_use]
    pub const fn is_allowed(&self) -> bool {
        matches!(self, Self::Allowed)
    }
}

/// Adapter rule: may the taker use or take this (pure).
pub trait UseRules: Send + Sync {
    fn use_allowed(&self, ctx: &UseCtx) -> UseVerdict;
}

/// The default: `isAllowedToUse` (MM 886-925) for the take path. A never-take object is a crime;
/// a dead or fighting actor's things are free (corpses, `containeritemmodel.cpp` 256-258); a
/// knocked-out or sleeping actor's are not (taking from the helpless); else the ownership verdict.
#[derive(Clone, Copy, Debug, Default)]
pub struct StandardUse;

impl UseRules for StandardUse {
    fn use_allowed(&self, ctx: &UseCtx) -> UseVerdict {
        let crime = || match &ctx.verdict {
            OwnershipVerdict::Owned { owner, victim } => UseVerdict::Crime { owner: Some(owner.clone()), victim: *victim },
            OwnershipVerdict::Free => UseVerdict::Crime { owner: None, victim: None },
        };
        if ctx.never_take {
            return crime();
        }
        match ctx.actor {
            Some(ActorTargetState::Dead | ActorTargetState::InCombat) => return UseVerdict::Allowed,
            Some(ActorTargetState::KnockedOut | ActorTargetState::Sleeping) => return crime(),
            Some(ActorTargetState::Awake) | None => {}
        }
        match ctx.verdict {
            OwnershipVerdict::Free => UseVerdict::Allowed,
            OwnershipVerdict::Owned { .. } => crime(),
        }
    }
}
