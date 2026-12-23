//! Repairing one's own gear with a hammer or prongs, the rules (crafting-adapter.md "Repair by the player", slice RP1):
//! whether a try succeeds and how much it mends ([`attempt`]), and what a tool is ([`tool`]). What can be mended is
//! [`crate::damaged`], as at a smith. The host is `mw_rpg_bevy::self_repair`.
//!
//! Ported from `OpenMW` (GPL-3.0) at commit `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f`,
//! `apps/openmw/mwmechanics/repair.cpp` `Repair::repair` 20-113 (one roll decides and gives the points, so a skilled hand
//! both succeeds more often and mends more at best) and `apps/openmw/mwclass/repair.cpp` 93-98 (a tool's full uses are its
//! record's, what is left is its condition).

use sf_records::{RecordDb, RecordId};
use sf_rpg::Attrs;
use tes3::esp::RepairItem;

use crate::barter::item_health;

/// Who repairs: the current values of the sheet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mender {
    pub strength: f32,
    pub luck: f32,
    pub armorer: f32,
    /// `getFatigueTerm`: lower when tired.
    pub fatigue_term: f32,
}

/// What came of a try.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attempt {
    Failed,
    /// The condition points it gives back, at least 1.
    Mended(i32),
}

/// One try with a tool of `quality`; `roll` is 0 to 99, `amount_mult` is `fRepairAmountMult` (`repair.cpp` 50-57).
#[must_use]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, reason = "a roll below 100; `int()` as the original")]
pub fn attempt(who: &Mender, quality: f32, amount_mult: f32, roll: u32) -> Attempt {
    let x = (0.1 * who.strength + 0.1 * who.luck + who.armorer) * who.fatigue_term;
    let roll = roll as f32;
    if roll <= x { Attempt::Mended(((amount_mult * quality * roll) as i32).max(1)) } else { Attempt::Failed }
}

/// The condition after `points`; `None`: whole again, which is no condition attribute at all, so it stacks with whole ones.
#[must_use]
pub fn mended(condition: i32, max: i32, points: i32) -> Option<i32> {
    Some(condition.saturating_add(points)).filter(|c| *c < max)
}

/// A repair tool in the bag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tool {
    pub uses: i32,
    pub max_uses: i32,
    pub quality: f32,
}

/// `item` with `attrs` as a repair tool; `None` for anything else.
#[must_use]
pub fn tool(records: &RecordDb, item: &RecordId, attrs: &Attrs) -> Option<Tool> {
    let data = &records.get::<RepairItem>(item)?.data;
    let max_uses = i32::try_from(data.uses).unwrap_or(i32::MAX);
    Some(Tool { uses: item_health(attrs, max_uses), max_uses, quality: data.quality })
}
