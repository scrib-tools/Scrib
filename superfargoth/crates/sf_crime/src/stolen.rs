//! Stolen goods (crime.md "Ownership" ledger and "Fences and stolen goods in services", slice
//! `LW1`): a per-player [`StolenLedger`] keyed by (item record, owner), not a stack flag, so
//! stacks still merge (decision 11; KCD2 hot goods).
//!
//! - [`StolenLedger::record_taken`] pushes a [`Lot`]; currency and dead victims are skipped
//!   (`OpenMW` `itemTaken`, MM 1079-1135).
//! - [`StolenLedger::reconcile`] after every inventory change clamps an item's lots to what is held,
//!   oldest first, so sold goods stop being stolen (Modern; Classic never calls it, as `OpenMW`).
//! - [`StolenLedger::cool`] drops lots by age or distance ([`Cooling::Modern`]); [`Cooling::Permanent`]
//!   never does (Classic).
//! - [`StolenLedger::confiscate`] empties the ledger in map order against what is held
//!   (`confiscateStolenItems`, MM 1048-1077); [`StolenLedger::take_from`] gives one owner's lots
//!   back (`confiscateStolenItemToOwner`, MM 1004-1046).
//! - [`stolen_veto`] is the services veto: the victim merchant confiscates in both presets, others
//!   refuse hot goods in Modern unless [`FenceRules::price_mult`] says it is a fence; fences buy them at
//!   [`fence_price`]. Which pieces of a sale are hot is one count for the veto and the price
//!   ([`hot_pieces`], [`sale_price`]).
//! - **Who is a fence is data**: `sf.crime.fence` records ([`FENCE_KIND`], [`FenceTable`]) keyed `npc:<id>`,
//!   `class:<id>` or `faction:<id>`; of a merchant's [`MerchantView::keys`] the first with a row decides.
//!
//! MM = `apps/openmw/mwmechanics/mechanicsmanagerimp.cpp` at `OpenMW` commit `ca5e2576`
//! (crime-adapter.md "Stolen items (A1)").

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_records::{RecordDb, RecordError, RecordId};
use sf_rpg::service::{DealVeto, LabelRef, Side, TradeLine};

use crate::ownership::OwnerKey;

/// Some stolen pieces of one item from one owner, taken together.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lot {
    pub count: u32,
    /// `sf_rpg::GameTime::day` it was taken on.
    pub day: u32,
    /// Where it was taken, in the worldspace cooling measures in (the host passes an interior's
    /// exterior entrance, so a distance always compares one space).
    pub at: WorldPos,
}

/// One take, as the host reports it to [`StolenLedger::record_taken`].
#[derive(Clone, Debug, PartialEq)]
pub struct Taken {
    pub item: RecordId,
    pub owner: OwnerKey,
    pub count: u32,
    pub day: u32,
    pub at: WorldPos,
    /// The game's money item: never recorded.
    pub currency: bool,
    /// The owning actor is dead (adapter opt-in; `OpenMW` records only with no victim or a live one).
    pub victim_dead: bool,
}

/// How stolen lots cool off.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Cooling {
    /// Never (Classic).
    Permanent,
    /// A lot drops `days` game days after it was taken, or once the player is `distance_m` from
    /// where it was taken (`0` = no distance rule). The host binds `crime.stolen.cool_days` and
    /// `crime.stolen.cool_distance_m` (crime.md tunables).
    Modern { days: u32, distance_m: f32 },
}

/// Pieces moved out of the ledger (confiscation, give-back), for the host's inventory commands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confiscated {
    pub item: RecordId,
    pub owner: OwnerKey,
    pub count: u32,
}

/// One player's stolen goods (crime.md `StolenLedger`). Lots of one key stay oldest first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StolenLedger {
    entries: BTreeMap<(RecordId, OwnerKey), Vec<Lot>>,
}

impl StolenLedger {
    /// Records a take; `false` when it is not recorded (currency, dead victim, zero count).
    pub fn record_taken(&mut self, t: Taken) -> bool {
        if t.currency || t.victim_dead || t.count == 0 {
            return false;
        }
        let lots = self.entries.entry((t.item, t.owner)).or_default();
        lots.push(Lot { count: t.count, day: t.day, at: t.at });
        // Oldest first; a push with an earlier day (a script's backdated take) keeps the order.
        lots.sort_by_key(|l| l.day);
        true
    }

    /// Stolen pieces of `item`, all owners ("N stolen" on an unsplit stack).
    #[must_use]
    pub fn stolen_count(&self, item: &RecordId) -> u32 {
        self.item_entries(item).map(|(_, lots)| lots.iter().map(|l| l.count).sum::<u32>()).sum()
    }

    /// Stolen pieces of `item` taken from `merchant` or, when given, its primary faction
    /// (`isItemStolenFrom`, MM 982-1002).
    #[must_use]
    pub fn stolen_from(&self, item: &RecordId, merchant: ActorKey, faction: Option<&RecordId>) -> u32 {
        self.item_entries(item)
            .filter(|((_, owner), _)| match owner {
                OwnerKey::Actor(a) => *a == merchant,
                OwnerKey::Faction(f) => faction == Some(f),
            })
            .map(|(_, lots)| lots.iter().map(|l| l.count).sum::<u32>())
            .sum()
    }

    /// Clamps `item`'s lots to `held` pieces, dropping the oldest first (across owners: by day,
    /// then owner order). Run after every inventory change in Modern.
    pub fn reconcile(&mut self, item: &RecordId, held: u32) {
        let _ = self.take_out(item, self.stolen_count(item).saturating_sub(held));
    }

    /// The stolen pieces among `count` of the `held` ones that leave the player, honest copies first (as a sale counts them,
    /// [`VetoPolicy::Hot`]): out of the ledger, to lie in the world with the item. [`Self::put_back`] returns them.
    pub fn leave(&mut self, item: &RecordId, count: u32, held: u32) -> Vec<(OwnerKey, Lot)> {
        let honest = held.saturating_sub(self.stolen_count(item));
        self.take_out(item, count.saturating_sub(honest))
    }

    /// Lots that left with [`Self::leave`] come back, with their owner, day and place.
    pub fn put_back(&mut self, item: &RecordId, lots: Vec<(OwnerKey, Lot)>) {
        for (owner, lot) in lots.into_iter().filter(|(_, l)| l.count > 0) {
            let of = self.entries.entry((item.clone(), owner)).or_default();
            of.push(lot);
            of.sort_by_key(|l| l.day);
        }
    }

    /// Takes up to `count` of `item`'s stolen pieces out, the oldest first.
    fn take_out(&mut self, item: &RecordId, count: u32) -> Vec<(OwnerKey, Lot)> {
        let (mut excess, mut out) = (count, Vec::new());
        if excess == 0 {
            return out;
        }
        // (day, owner, index) of every lot of the item, oldest first.
        let mut order: Vec<(u32, OwnerKey, usize)> = self
            .item_entries(item)
            .flat_map(|((_, owner), lots)| lots.iter().enumerate().map(move |(i, l)| (l.day, owner.clone(), i)))
            .collect();
        order.sort();
        for (_, owner, i) in order {
            if excess == 0 {
                break;
            }
            let Some(lots) = self.entries.get_mut(&(item.clone(), owner.clone())) else { continue };
            let lot = &mut lots[i];
            let cut = lot.count.min(excess);
            lot.count -= cut;
            excess -= cut;
            out.push((owner, Lot { count: cut, ..*lot }));
        }
        self.prune();
        out
    }

    /// Drops the lots that cooled off by `day` for a player at `here` (`None`: no position in the
    /// lots' space, so only age counts). Run daily and before each sale offer.
    pub fn cool(&mut self, day: u32, here: Option<WorldPos>, cooling: Cooling) {
        let Cooling::Modern { days, distance_m } = cooling else { return };
        for lots in self.entries.values_mut() {
            lots.retain(|l| {
                let old = day.saturating_sub(l.day) >= days;
                let far = distance_m > 0.0 && here.is_some_and(|p| l.at.delta(p).length() >= f64::from(distance_m));
                !(old || far)
            });
        }
        self.prune();
    }

    /// Empties the ledger: per item in map order, owners in map order consume what is `held`
    /// (`confiscateStolenItems`, MM 1048-1077). Returns the pieces to move to the evidence store;
    /// lots beyond what is held are dropped too (nothing left to take).
    pub fn confiscate(&mut self, held: impl Fn(&RecordId) -> u32) -> Vec<Confiscated> {
        let mut out = Vec::new();
        let mut remaining: BTreeMap<RecordId, u32> = BTreeMap::new();
        for ((item, owner), lots) in std::mem::take(&mut self.entries) {
            let left = remaining.entry(item.clone()).or_insert_with(|| held(&item));
            let stolen: u32 = lots.iter().map(|l| l.count).sum();
            let count = stolen.min(*left);
            *left -= count;
            if count > 0 {
                out.push(Confiscated { item, owner, count });
            }
        }
        out
    }

    /// Gives up to `count` pieces of `item` stolen from `owner` back (oldest first); returns how
    /// many (`confiscateStolenItemToOwner`, MM 1004-1046: `min(count, stolen)`, erased at 0).
    pub fn take_from(&mut self, item: &RecordId, owner: &OwnerKey, count: u32) -> u32 {
        let Some(lots) = self.entries.get_mut(&(item.clone(), owner.clone())) else { return 0 };
        let mut left = count;
        for lot in lots.iter_mut() {
            let cut = lot.count.min(left);
            lot.count -= cut;
            left -= cut;
        }
        self.prune();
        count - left
    }

    /// Every (item, owner) with its lots, in map order (saves, the crime record).
    pub fn iter(&self) -> impl Iterator<Item = (&RecordId, &OwnerKey, &[Lot])> {
        self.entries.iter().map(|((item, owner), lots)| (item, owner, lots.as_slice()))
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn item_entries<'a>(&'a self, item: &'a RecordId) -> impl Iterator<Item = (&'a (RecordId, OwnerKey), &'a Vec<Lot>)> {
        self.entries.iter().filter(move |((i, _), _)| i == item)
    }

    fn prune(&mut self) {
        for lots in self.entries.values_mut() {
            lots.retain(|l| l.count > 0);
        }
        self.entries.retain(|_, lots| !lots.is_empty());
    }
}

/// The merchant a sale goes to, as the veto sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MerchantView {
    pub actor: ActorKey,
    /// Its primary faction (`isItemStolenFrom` matches it).
    pub faction: Option<RecordId>,
    /// The ids of the [`FENCE_KIND`] rows that may speak of it, the most particular first ([`FenceTable::pick`]).
    pub keys: Vec<RecordId>,
}

/// Which merchants buy hot goods, and at what price (crime.md decision 11; Skyrim, KCD2 fences).
pub trait FenceRules: Send + Sync {
    /// The fraction of the plain price `merchant` pays for a hot piece of `item`; `None`: it is no fence.
    fn price_mult(&self, merchant: &MerchantView, item: &RecordId) -> Option<f32>;
}

/// No fences.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoFences;

impl FenceRules for NoFences {
    fn price_mult(&self, _merchant: &MerchantView, _item: &RecordId) -> Option<f32> {
        None
    }
}

/// Record kind: who buys hot goods. The id is one of a merchant's [`MerchantView::keys`]: `npc:<id>`, `class:<id>`
/// or `faction:<id>`.
pub const FENCE_KIND: &str = "sf.crime.fence";

/// A [`FENCE_KIND`] record.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FenceDef {
    /// `false`: no fence, whatever a less particular row says.
    #[serde(default = "yes")]
    pub buys: bool,
    /// The fraction of the plain price it pays for a hot piece, 0-1; absent: the host's (`crime.fence.fresh_price_mult`).
    #[serde(default)]
    pub price: Option<f32>,
}

const fn yes() -> bool {
    true
}

/// Registers [`FENCE_KIND`]. Call once before loading mods.
///
/// # Errors
/// The kind name is already registered with another type.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<FenceDef>(FENCE_KIND)
}

/// The fence rows in force.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FenceTable(BTreeMap<RecordId, FenceDef>);

impl FenceTable {
    /// The rows of `db`; the second value lists the refused ones (a price outside 0-1), which count as absent.
    #[must_use]
    pub fn from_db(db: &RecordDb) -> (Self, Vec<String>) {
        let (mut table, mut errors) = (Self::default(), Vec::new());
        for (key, def) in db.iter::<FenceDef>() {
            match def.price {
                Some(p) if !(0.0..=1.0).contains(&p) => {
                    errors.push(format!("{FENCE_KIND} {}: price {p} is not within 0-1; ignored", key.as_str()));
                }
                _ => {
                    table.0.insert(key.clone(), *def);
                }
            }
        }
        (table, errors)
    }

    /// The row of the first of `keys` that has one.
    #[must_use]
    pub fn pick(&self, keys: &[RecordId]) -> Option<&FenceDef> {
        keys.iter().find_map(|k| self.0.get(k))
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// The fences of the records, any item.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RecordFences {
    pub table: FenceTable,
    /// What a row without a price pays (`crime.fence.fresh_price_mult`).
    pub fresh_price_mult: f32,
}

impl FenceRules for RecordFences {
    fn price_mult(&self, merchant: &MerchantView, _item: &RecordId) -> Option<f32> {
        self.table.pick(&merchant.keys).filter(|d| d.buys).map(|d| d.price.unwrap_or(self.fresh_price_mult))
    }
}

/// Who refuses stolen goods.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VetoPolicy {
    /// Classic: only the victim merchant (id or primary faction), forever; any stolen piece of the
    /// line counts (`isItemStolenFrom` is a presence test).
    VictimOnly,
    /// Modern: the victim confiscates and every other non-fence merchant refuses hot pieces; honest
    /// copies of the same item are sold first.
    Hot,
}

/// Why [`stolen_veto`] stopped a deal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StolenRefusal {
    /// The merchant is the victim: the pieces go back to it and a theft offence follows (both
    /// presets). The host applies [`StolenLedger::take_from`] and the inventory moves.
    Confiscate(Vec<Confiscated>),
    /// Modern: the merchant will not buy these hot items (no offence).
    Refuse(Vec<RecordId>),
}

/// The veto reason labels (`DealVeto.reason`): the host that sees one re-runs [`stolen_veto`]
/// (pure, same inputs) for the lines to confiscate.
pub const CONFISCATE_LABEL: &str = "crime.stolen.confiscate";
pub const REFUSE_LABEL: &str = "crime.stolen.refuse";

impl StolenRefusal {
    /// The services veto (`sf_rpg` `DealVeto`; no effects: the crime host applies the confiscation). A refusal leaves
    /// the trade open; a confiscation ends it, as Morrowind does (`OpenMW` `tradewindow.cpp`).
    #[must_use]
    pub fn to_deal_veto(&self) -> DealVeto {
        let label = match self {
            Self::Confiscate(_) => CONFISCATE_LABEL,
            Self::Refuse(_) => REFUSE_LABEL,
        };
        DealVeto { reason: LabelRef(RecordId::new(label)), closes: matches!(self, Self::Confiscate(_)), effects: Vec::new() }
    }
}

/// The hot pieces among the first `n` sold of an item the player holds `held` of, `stolen` of them stolen: honest copies
/// go first.
#[must_use]
pub fn hot_pieces(n: u32, held: u32, stolen: u32) -> u32 {
    n.saturating_sub(held.saturating_sub(stolen)).min(stolen)
}

/// The stolen-goods check of a deal's sell lines (crime.md `StolenVeto`): `held(item)` is what the
/// player holds of it before the deal. Pure.
pub fn stolen_veto(
    ledger: &StolenLedger,
    lines: &[TradeLine],
    held: impl Fn(&RecordId) -> u32,
    merchant: &MerchantView,
    fences: &dyn FenceRules,
    policy: VetoPolicy,
) -> Result<(), StolenRefusal> {
    // Sold pieces per item (a deal may stage one item from several stacks).
    let mut sold: BTreeMap<&RecordId, u32> = BTreeMap::new();
    for line in lines.iter().filter(|l| l.side == Side::Sell) {
        *sold.entry(&line.item).or_default() += line.count;
    }
    let mut confiscate = Vec::new();
    let mut refuse = Vec::new();
    for (item, count) in sold {
        let stolen = ledger.stolen_count(item);
        if stolen == 0 {
            continue;
        }
        let hot = match policy {
            VetoPolicy::VictimOnly => count.min(stolen),
            VetoPolicy::Hot => hot_pieces(count, held(item), stolen),
        };
        if hot == 0 {
            continue;
        }
        let mut left = hot;
        for ((_, owner), lots) in ledger.item_entries(item) {
            let from_merchant = match owner {
                OwnerKey::Actor(a) => *a == merchant.actor,
                OwnerKey::Faction(f) => merchant.faction.as_ref() == Some(f),
            };
            if !from_merchant || left == 0 {
                continue;
            }
            let n = lots.iter().map(|l| l.count).sum::<u32>().min(left);
            left -= n;
            confiscate.push(Confiscated { item: item.clone(), owner: owner.clone(), count: n });
        }
        if policy == VetoPolicy::Hot && left > 0 && fences.price_mult(merchant, item).is_none() {
            refuse.push(item.clone());
        }
    }
    if !confiscate.is_empty() {
        return Err(StolenRefusal::Confiscate(confiscate));
    }
    if !refuse.is_empty() {
        return Err(StolenRefusal::Refuse(refuse));
    }
    Ok(())
}

/// A fence's price for `pieces` hot pieces worth `price` together: `price × mult` (`crime.fence.fresh_price_mult`), rounded
/// down, but at least 1 a piece and never more than `price`. Goods worth nothing, or a `mult` of 0 or less: 0.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // prices are far below 2^53
pub fn fence_price(price: i64, pieces: u32, mult: f32) -> i64 {
    let mult = mult.max(0.0);
    if price <= 0 || mult <= 0.0 {
        return 0;
    }
    let share = ((price as f64) * f64::from(mult)).floor() as i64;
    share.max(i64::from(pieces)).min(price)
}

/// Some pieces of one item on a sale's line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaleLine<'a> {
    pub item: &'a RecordId,
    /// Pieces of the same item on the sale's earlier lines.
    pub before: u32,
    pub count: u32,
    /// What the player holds of the item before the deal.
    pub held: u32,
}

/// What `merchant` pays for `line`, `plain(n)` being the honest price of `n` of its pieces: a fence pays
/// [`fence_price`] for the hot ones ([`hot_pieces`], as [`stolen_veto`] counts them), everybody else the plain price
/// (the veto stops what they will not buy). [`VetoPolicy::VictimOnly`] knows no hot goods. Pure.
pub fn sale_price(
    ledger: &StolenLedger,
    line: SaleLine<'_>,
    merchant: &MerchantView,
    fences: &dyn FenceRules,
    policy: VetoPolicy,
    plain: impl Fn(u32) -> i64,
) -> i64 {
    let stolen = ledger.stolen_count(line.item);
    let hot = match policy {
        VetoPolicy::VictimOnly => 0,
        VetoPolicy::Hot => {
            hot_pieces(line.before.saturating_add(line.count), line.held, stolen) - hot_pieces(line.before, line.held, stolen)
        }
    };
    match fences.price_mult(merchant, line.item) {
        Some(mult) if hot > 0 => {
            let honest = line.count - hot;
            // A price rule may ask 1 for nothing (`max(1)`), so nothing is never priced.
            (if honest > 0 { plain(honest) } else { 0 }).saturating_add(fence_price(plain(hot), hot, mult))
        }
        _ => plain(line.count),
    }
}
