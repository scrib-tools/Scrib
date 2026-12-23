//! Soul gems (crafting-adapter.md "Soul capture"): which items are gems ([`SoulGems`] records), what each holds, and which
//! one takes a soul. A filled gem names its creature in [`ATTR_SOUL`], on that piece alone.
//!
//! Ported from `OpenMW` `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f` `apps/openmw/`: `mwmechanics/actors.cpp` `soulTrap`
//! 166-230 (the smallest empty gem that is large enough, the first of equal ones, one piece of its stack) and
//! `mwclass/misc.cpp` `isSoulGem` 265-268 (by the start of the id: here a record, so a mod adds its own).

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};
use sf_rpg::{AttrValue, Attrs, InventoryError, Loadout, StackId};
use tes3::esp::{Creature, GameSetting, GameSettingValue, MiscItem};

/// The attribute of a filled gem: the record of the creature whose soul it holds.
pub const ATTR_SOUL: &str = "mw.soul";

/// The record kind of [`SoulGems`].
pub const SOUL_GEMS: &str = "mw.soul_gems";

/// A family of miscellaneous items that hold souls (`records/soul_gems.ron`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoulGems {
    /// What their record ids start with, in lower case.
    pub prefix: String,
}

/// Registers [`SOUL_GEMS`].
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<SoulGems>(SOUL_GEMS)
}

/// The record of the creature whose soul a piece with `attrs` holds.
#[must_use]
pub fn soul_of(attrs: &Attrs) -> Option<&RecordId> {
    match attrs.get(&RecordId::new(ATTR_SOUL)) {
        Some(AttrValue::Id(creature)) => Some(creature),
        _ => None,
    }
}

/// How large a soul `item` can hold; `None`: it is no soul gem.
#[must_use]
#[allow(clippy::cast_precision_loss, reason = "item values are far below 2^24")]
pub fn gem_capacity(db: &RecordDb, item: &RecordId) -> Option<f32> {
    let gem = db.get::<MiscItem>(item)?;
    let mult = match db.get::<GameSetting>(&RecordId::new("fSoulgemMult")).map(|s| &s.value) {
        Some(GameSettingValue::Float(v)) => *v,
        // The value of `OpenMW`'s `apps/opencs/model/world/defaultgmsts.cpp`.
        _ => 3.0,
    };
    let is_gem = db.iter::<SoulGems>().any(|(_, g)| item.as_str().starts_with(&g.prefix));
    is_gem.then_some(gem.data.value as f32 * mult)
}

/// The size of the soul of the creature `id`; `None`: it has none, or is no creature.
#[must_use]
pub fn soul_size(db: &RecordDb, id: &RecordId) -> Option<u32> {
    db.get::<Creature>(id).map(|c| c.data.soul).filter(|soul| *soul > 0)
}

/// The soul of `creature` goes into one piece of the smallest empty gem of `bag` that is large enough. `None`: no such gem,
/// or no soul; else where the filled piece is now.
#[allow(clippy::cast_precision_loss, reason = "souls are far below 2^24")]
pub fn trap_soul(db: &RecordDb, bag: &mut Loadout, creature: &RecordId) -> Option<Result<StackId, InventoryError>> {
    let soul = soul_size(db, creature)? as f32;
    let empty = bag.inventory().stacks().iter().filter(|s| soul_of(&s.attrs).is_none());
    let fits = empty.filter_map(|s| Some((s.id, s.count, gem_capacity(db, &s.item).filter(|c| *c >= soul)?)));
    // The first of equal ones: `min_by` keeps it.
    let (stack, count, _) = fits.min_by(|a, b| a.2.total_cmp(&b.2))?;
    Some((|| {
        if count > 1 {
            bag.split(stack, count - 1)?;
        }
        bag.set_attr(stack, RecordId::new(ATTR_SOUL), Some(AttrValue::Id(creature.clone())))
    })())
}
