//! Morrowind's half of the hit feel (C29m; `docs/specs/combat-adapter.md` "Hit feel (C29)"): the struck material tags. What each
//! looks and sounds like is a row of `base/records/hit_feel.ron`.

use sf_action::TagId;

/// A light armour piece was struck.
pub const LIGHT_ARMOR: TagId = TagId::of("light_armor");
/// A medium armour piece was struck.
pub const MEDIUM_ARMOR: TagId = TagId::of("medium_armor");
/// A heavy armour piece was struck.
pub const HEAVY_ARMOR: TagId = TagId::of("heavy_armor");
