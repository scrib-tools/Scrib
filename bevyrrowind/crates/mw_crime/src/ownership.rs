//! Ownership, use and stolen goods (crime-adapter.md "Ownership (A1)", "Stolen items (A1)").
//!
//! The framework owns the rules' shape ([`sf_crime::StandardOwnership`], [`sf_crime::StolenLedger`],
//! [`sf_crime::stolen_veto`]); this module supplies what is Morrowind's:
//!
//! - [`is_lifted`]: a `BNAM` global frees the object when its integer value is nonzero.
//! - [`is_owned`]: `isOwned` (MM 78-106) over [`OwnerCtx`]; the taker's rank in the owning faction
//!   comes from its NPC stats (`None` = not a member).
//! - [`is_allowed_to_use`]: `isAllowedToUse` (MM 886-925): unlocked untrapped doors, targets without a
//!   tooltip and activators that are not beds (script name starting `Bed`, case-insensitive as
//!   `StringRefId::startsWith`) are free; an NPC target is free when dead or fighting, not when knocked
//!   down or when the taker sneaks (the pickpocket gate), else free; then the ownership verdict, and
//!   the `stolen_goods` evidence chest is never free ([`STOLEN_GOODS`]).
//! - [`item_taken`]: `itemTaken` (MM 1079-1135): the lot to record (never gold, [`is_gold`]; only with
//!   no victim or a live one) and the theft to commit when the take raises the alarm (`value = count`
//!   for gold, else `count x value`).
//! - [`merchant_view`] / [`is_item_stolen_from`]: `isItemStolenFrom` (MM 982-1002), the merchant's id or
//!   its primary faction.
//! - [`give_back_key`] / [`give_back`]: `confiscateStolenItemToOwner` (MM 1004-1046).
//! - [`confiscate_to_chest`]: `confiscateStolenItems` (MM 1048-1077), the chest locked at
//!   [`CONFISCATED_LOCK_LEVEL`].
//! - [`MwStolenRules`]: Classic is permanent and only the victim refuses (no reconcile, no cool-down,
//!   no fences: [`NoFences`]); Modern cools lots and other merchants refuse hot ones (decision 11).
//!
//! One deliberate divergence: `OpenMW` keys a take from an unowned never-free object (an evidence chest
//! nobody owns) under an empty faction id; the framework records no lot for it (an offence with no
//! lot, [`sf_crime::UseVerdict::Crime`] with no owner).
//!
//! MM = `apps/openmw/mwmechanics/mechanicsmanagerimp.cpp` at `OpenMW` commit `ca5e2576`; gold ids from
//! `apps/openmw/mwclass/misc.cpp` 37-42 (`Miscellaneous::isGold`), same commit.

use sf_crime::{
    ActorTargetState, Confiscated, Cooling, LockRules, LockState, MerchantView, NoFences, OwnerCtx, OwnerKey, OwnerRules,
    Ownership, OwnershipVerdict, StandardOwnership, StandardUse, StolenLedger, Taken, UseCtx, UseRules, UseVerdict,
    VetoPolicy, script_lock,
};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_records::RecordId;

use crate::refs::clean;

/// The evidence chest's base id: taking from it is never allowed (MM 922-923).
pub const STOLEN_GOODS: &str = "stolen_goods";

/// An activator whose script name starts with this is a bed (MM 900-902, case-insensitive).
pub const BED_SCRIPT_PREFIX: &str = "bed";

/// The lock level `confiscateStolenItems` puts on the evidence chest (MM 1075-1076).
// tunables: const (Morrowind content rule ported from OpenMW, hardcoded there: MM 1075-1076)
pub const CONFISCATED_LOCK_LEVEL: i32 = 50;

/// Morrowind's money: the five gold piles (`Miscellaneous::isGold`), compared on clean ids.
#[must_use]
pub fn is_gold(item: &str) -> bool {
    matches!(clean(item).as_str(), "gold_001" | "gold_005" | "gold_010" | "gold_025" | "gold_100")
}

/// A `BNAM` global frees the object when its integer value is nonzero (MM 95-100). `global_int`
/// reads a global's value as `getGlobalInt` does (a float global truncates; a missing one is 0).
#[must_use]
pub fn is_lifted(ownership: &Ownership, global_int: impl Fn(&RecordId) -> i32) -> bool {
    ownership.lifted_by.as_ref().is_some_and(|g| global_int(g) != 0)
}

/// `isOwned` for `taker` (MM 78-106): `rank` is the taker's rank in the object's owning faction (`None`:
/// not a member), `lifted` from [`is_lifted`].
#[must_use]
pub fn is_owned(ownership: &Ownership, taker: ActorKey, rank: Option<i32>, lifted: bool) -> OwnershipVerdict {
    StandardOwnership.owned_for(&OwnerCtx { ownership, taker, rank, lifted })
}

/// What kind of thing the taker uses or takes from (the `isAllowedToUse` class tests).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MwTarget<'a> {
    Door { locked: bool, trapped: bool },
    /// `script` is the activator's script id (`None` or empty: no script).
    Activator { script: Option<&'a str> },
    /// An NPC (its inventory, or the NPC itself).
    Npc(ActorTargetState),
    /// Anything else with a tooltip: an item, a container, a creature.
    Object,
}

/// One `isAllowedToUse` question. The host never asks about the taker itself or an empty target
/// (both allowed, MM 888-889).
#[derive(Clone, Debug)]
pub struct MwUse<'a> {
    pub target: MwTarget<'a>,
    /// The target's base record id (the `stolen_goods` test).
    pub base: &'a str,
    /// The target shows a tooltip (Morrowind: it has a name).
    pub has_tooltip: bool,
    /// [`is_owned`] of the target; for an NPC, of its inventory ([`Ownership::inventory_of`]).
    pub verdict: OwnershipVerdict,
    /// The taker is sneaking.
    pub sneaking: bool,
}

/// `isAllowedToUse` (MM 886-925); module docs for the order.
#[must_use]
pub fn is_allowed_to_use(u: &MwUse<'_>) -> UseVerdict {
    let crime = || match &u.verdict {
        OwnershipVerdict::Owned { owner, victim } => UseVerdict::Crime { owner: Some(owner.clone()), victim: *victim },
        OwnershipVerdict::Free => UseVerdict::Crime { owner: None, victim: None },
    };
    match u.target {
        MwTarget::Door { locked: false, trapped: false } => return UseVerdict::Allowed,
        _ if !u.has_tooltip => return UseVerdict::Allowed,
        MwTarget::Activator { script } if !script.is_some_and(|s| clean(s).starts_with(BED_SCRIPT_PREFIX)) => {
            return UseVerdict::Allowed;
        }
        MwTarget::Npc(state) => {
            return match state {
                // Morrowind has no sleeping actors; a mod's counts as knocked down (the framework's
                // helpless rule).
                ActorTargetState::KnockedOut | ActorTargetState::Sleeping => crime(),
                ActorTargetState::Awake if u.sneaking => crime(),
                ActorTargetState::Dead | ActorTargetState::InCombat | ActorTargetState::Awake => UseVerdict::Allowed,
            };
        }
        MwTarget::Door { .. } | MwTarget::Activator { .. } | MwTarget::Object => {}
    }
    StandardUse.use_allowed(&UseCtx { verdict: u.verdict.clone(), actor: None, never_take: clean(u.base) == STOLEN_GOODS })
}

/// One take, as the host reports it (`itemTaken`; pickpocket passes `alarm = false`).
#[derive(Clone, Debug)]
pub struct MwTake<'a> {
    /// The item's base id.
    pub item: &'a str,
    pub count: u32,
    /// The item's value per piece.
    pub value: i32,
    /// [`is_allowed_to_use`] of the container (or of the loose item).
    pub verdict: &'a UseVerdict,
    /// The source ref's faction (`CNAM` of the container, else of the item): the theft's faction.
    pub faction: Option<RecordId>,
    /// The victim actor is alive and still in the world (`getCount() > 0`); ignored with no victim.
    pub victim_alive: bool,
    pub alarm: bool,
    /// `sf_rpg::GameTime::day` and where (an interior's exterior entrance), for the lot.
    pub day: u32,
    pub at: WorldPos,
}

/// The theft a take commits (`commitCrime(OT_Theft, faction, value)`; A2 assesses it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MwTheft {
    pub victim: Option<ActorKey>,
    pub faction: Option<RecordId>,
    pub value: i32,
}

/// What [`item_taken`] answers for a take that is not allowed.
#[derive(Clone, Debug, PartialEq)]
pub struct MwTaken {
    /// The lot for [`StolenLedger::record_taken`] (`None`: nothing to record: no owner key).
    pub lot: Option<Taken>,
    /// Set when the take raised the alarm.
    pub theft: Option<MwTheft>,
}

/// `value = count` for gold, else `count x value` (MM 1128-1131), saturating.
#[must_use]
pub fn theft_value(item: &str, count: u32, value: i32) -> i32 {
    let count = i32::try_from(count).unwrap_or(i32::MAX);
    if is_gold(item) { count } else { count.saturating_mul(value) }
}

/// `itemTaken` (MM 1079-1135): `None` when the take is allowed.
#[must_use]
pub fn item_taken(t: &MwTake<'_>) -> Option<MwTaken> {
    let UseVerdict::Crime { owner, victim } = t.verdict else { return None };
    let lot = owner.clone().map(|owner| Taken {
        item: RecordId::new(&clean(t.item)),
        owner,
        count: t.count,
        day: t.day,
        at: t.at,
        currency: is_gold(t.item),
        victim_dead: victim.is_some() && !t.victim_alive,
    });
    let theft = t.alarm.then(|| MwTheft {
        victim: *victim,
        faction: t.faction.clone(),
        value: theft_value(t.item, t.count, t.value),
    });
    Some(MwTaken { lot, theft })
}

/// The merchant as `isItemStolenFrom` sees it: its key and its NPC record's faction (empty: none).
#[must_use]
pub fn merchant_view(actor: ActorKey, npc_faction: &str) -> MerchantView {
    let faction = Some(clean(npc_faction)).filter(|f| !f.is_empty()).map(|f| RecordId::new(&f));
    MerchantView { actor, faction }
}

/// `isItemStolenFrom` (MM 982-1002): any piece of `item` was stolen from the merchant or its primary
/// faction.
#[must_use]
pub fn is_item_stolen_from(ledger: &StolenLedger, item: &RecordId, merchant: &MerchantView) -> bool {
    ledger.stolen_from(item, merchant.actor, merchant.faction.as_ref()) > 0
}

/// The owner key `confiscateStolenItemToOwner` gives back to (MM 1015-1024): the victim's primary
/// faction when the item's faction is that faction, else the victim.
#[must_use]
pub fn give_back_key(victim: &MerchantView, item_faction: Option<&RecordId>) -> OwnerKey {
    match (&victim.faction, item_faction) {
        (Some(v), Some(i)) if v == i => OwnerKey::Faction(v.clone()),
        _ => OwnerKey::Actor(victim.actor),
    }
}

/// `confiscateStolenItemToOwner` (MM 1004-1046): the pieces handed back and the theft committed
/// (always, `value x moved`; the victim is the merchant).
#[must_use]
pub fn give_back(
    ledger: &mut StolenLedger,
    item: &RecordId,
    victim: &MerchantView,
    item_faction: Option<&RecordId>,
    count: u32,
    value: i32,
) -> (u32, MwTheft) {
    let moved = ledger.take_from(item, &give_back_key(victim, item_faction), count);
    let theft = MwTheft {
        victim: Some(victim.actor),
        faction: item_faction.cloned(),
        value: i32::try_from(moved).unwrap_or(i32::MAX).saturating_mul(value),
    };
    (moved, theft)
}

/// `confiscateStolenItems` (MM 1048-1077): the pieces to move to the evidence chest and the chest's new
/// lock (its key kept, locked at [`CONFISCATED_LOCK_LEVEL`]). Per item, owners in map order consume
/// what is held; lots beyond it **stay** in the ledger (`OpenMW` keeps them: a sold piece bought back
/// is still stolen), unlike [`StolenLedger::confiscate`], which empties it (the same in Modern, where
/// `reconcile` keeps the ledger within what is held).
#[must_use]
pub fn confiscate_to_chest(
    ledger: &mut StolenLedger,
    held: impl Fn(&RecordId) -> u32,
    chest_lock: Option<&LockState>,
    rules: &dyn LockRules,
) -> (Vec<Confiscated>, LockState) {
    let lots: Vec<(RecordId, OwnerKey, u32)> =
        ledger.iter().map(|(item, owner, lots)| (item.clone(), owner.clone(), lots.iter().map(|l| l.count).sum())).collect();
    let mut moved = Vec::new();
    let mut left: Option<(RecordId, u32)> = None;
    for (item, owner, stolen) in lots {
        let remaining = match &mut left {
            Some((i, n)) if *i == item => n,
            _ => &mut left.insert((item.clone(), held(&item))).1,
        };
        let count = stolen.min(*remaining);
        *remaining -= count;
        if count > 0 {
            ledger.take_from(&item, &owner, count);
            moved.push(Confiscated { item, owner, count });
        }
    }
    let lock = script_lock(&chest_lock.cloned().unwrap_or_default(), Some(CONFISCATED_LOCK_LEVEL), CONFISCATED_LOCK_LEVEL, rules);
    (moved, lock)
}

/// The stolen-goods preset (crime-adapter.md "Stolen items (A1)", options row `stolen`). Morrowind
/// content has no fences: the veto always runs with [`NoFences`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MwStolenRules {
    pub policy: VetoPolicy,
    pub cooling: Cooling,
    /// Run [`StolenLedger::reconcile`] after inventory changes (Modern only: `OpenMW` never does).
    pub reconcile: bool,
}

impl MwStolenRules {
    /// Classic: stolen forever, only the victim refuses and confiscates.
    #[must_use]
    pub const fn classic() -> Self {
        Self { policy: VetoPolicy::VictimOnly, cooling: Cooling::Permanent, reconcile: false }
    }

    /// Modern: lots cool off (`crime.stolen.cool_days`, `crime.stolen.cool_distance_m`, bound by the
    /// host), other merchants refuse hot lots.
    #[must_use]
    pub const fn modern(cool_days: u32, cool_distance_m: f32) -> Self {
        Self { policy: VetoPolicy::Hot, cooling: Cooling::Modern { days: cool_days, distance_m: cool_distance_m }, reconcile: true }
    }
}

/// Morrowind's fences: none (a mod may flag one through its own [`sf_crime::FenceRules`]).
pub const MW_FENCES: NoFences = NoFences;
