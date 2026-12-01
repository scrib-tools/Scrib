//! `player.look.*`: how the player looks, as dialogue facts (dialogue-checks.md "`player.look.*`",
//! DQ-43b; KCD2's attire in persuasion).
//!
//! - `player.look.attire` (0-100): the mean over the adapter's body zones of the **outermost**
//!   worn item's look value, 0 for a bare zone. The adapter's [`LookRules`] say which zones an
//!   item covers, on which layer and how fine it looks; the highest layer in a zone covers the
//!   others (a coat over rags shows the coat; on one layer the finer item shows). Read on demand
//!   from what is worn ([`worn`] over a [`Loadout`]), so taking a piece off changes it at once.
//! - `player.look.bloody`, `player.look.groomed`: `Missing` until a blood or grooming state exists;
//!   criteria on them pass or fail as their `MissingIs` says.
//!
//! An item covers zones as a bit mask (zone `i` = bit `i`, at most [`MAX_ZONES`]), so a robe
//! covers the torso and the legs with one entry.

use sf_records::RecordId;

use crate::Loadout;
use crate::rules::{FactPath, FactValue, sym};

/// `player.look.attire`.
pub const ATTIRE: &str = "attire";
/// `player.look.bloody` (`Missing` for now).
pub const BLOODY: &str = "bloody";
/// `player.look.groomed` (`Missing` for now).
pub const GROOMED: &str = "groomed";

/// The top of the attire scale (a fully, finely dressed body).
// tunables: const (format: the 0-100 scale of `player.look.attire`)
pub const FULL: f32 = 100.0;

/// Zones an adapter may name (bits of [`LookItem::zones`]).
// tunables: const (capacity: the zone mask is a u32)
pub const MAX_ZONES: u32 = 32;

/// How one item looks when worn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LookItem {
    /// The zones it covers, one bit each.
    pub zones: u32,
    /// Higher covers lower in the same zone.
    pub layer: u8,
    /// 0..=[`FULL`].
    pub value: f32,
}

/// Adapter hook: the game's body zones and how its items look.
pub trait LookRules {
    /// The number of body zones (at most [`MAX_ZONES`]).
    fn zone_count(&self) -> u32;
    /// How `item` looks worn; `None` for items that show nothing (rings, weapons).
    fn item(&self, item: &RecordId) -> Option<LookItem>;
}

/// The items `loadout` wears, one per equipped slot (an item in two slots shows once per slot;
/// it covers the same zones, so the attire is the same).
pub fn worn(loadout: &Loadout) -> impl Iterator<Item = &RecordId> + '_ {
    loadout.equipped().filter_map(|(_, stack)| loadout.inventory().get(stack)).map(|s| &s.item)
}

/// `player.look.attire` over the `worn` items (see the module docs).
#[expect(clippy::cast_precision_loss, reason = "the zone count is at most 32")]
pub fn attire<'a>(rules: &dyn LookRules, worn: impl IntoIterator<Item = &'a RecordId>) -> f32 {
    let zones = rules.zone_count().min(MAX_ZONES);
    if zones == 0 {
        return 0.0;
    }
    let mut outer: [Option<LookItem>; MAX_ZONES as usize] = [None; MAX_ZONES as usize];
    for item in worn.into_iter().filter_map(|i| rules.item(i)) {
        for (z, shown) in outer.iter_mut().enumerate().take(zones as usize) {
            if item.zones & (1 << z) == 0 {
                continue;
            }
            let covers = shown.is_none_or(|o| item.layer > o.layer || (item.layer == o.layer && item.value > o.value));
            if covers {
                *shown = Some(item);
            }
        }
    }
    let sum: f32 = outer.iter().take(zones as usize).flatten().map(|i| i.value.clamp(0.0, FULL)).sum();
    sum / zones as f32
}

/// A `player.look.<field>` key's value, `Missing` for any other path or an unknown field.
pub fn look_fact<'a>(rules: &dyn LookRules, worn: impl IntoIterator<Item = &'a RecordId>, path: &FactPath) -> FactValue {
    if path.head != sym::LOOK || path.tail.is_some() {
        return FactValue::Missing;
    }
    match path.arg.as_ref().map(RecordId::as_str) {
        Some(ATTIRE) => FactValue::Float(attire(rules, worn)),
        _ => FactValue::Missing,
    }
}
