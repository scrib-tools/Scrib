//! Morrowind's half of the hit feel (C29m; `docs/specs/combat-adapter.md` "Hit feel (C29)"): the
//! struck material tags and the sounds a hit cue plays.
//!
//! `OpenMW` (`files/data-mw/scripts/omw/combat/local.lua` 20-47 and 100-110 @ `388d36c`, via the
//! adapter spec): a hit plays the armour class sound of one randomly picked armour slot of the
//! struck actor (`Light Armor Hit`, `Medium Armor Hit`, `Heavy Armor Hit`; nothing for bare
//! flesh), then `Health Damage` when the hit took health. A guarded hit plays no health sound
//! (a Morrowind block takes no health, `combat.cpp` blocker, same commit); the slot pick is the
//! framework's per-hit hash over the body's materials (`sf_combat_bevy::HitMaterial`).

use sf_action::TagId;

/// A light armour piece was struck.
pub const LIGHT_ARMOR: TagId = TagId::of("light_armor");
/// A medium armour piece was struck.
pub const MEDIUM_ARMOR: TagId = TagId::of("medium_armor");
/// A heavy armour piece was struck.
pub const HEAVY_ARMOR: TagId = TagId::of("heavy_armor");

/// The armour sound record of a struck material (`None`: flesh and anything else).
pub fn armour_sound(material: TagId) -> Option<&'static str> {
    match material {
        LIGHT_ARMOR => Some("Light Armor Hit"),
        MEDIUM_ARMOR => Some("Medium Armor Hit"),
        HEAVY_ARMOR => Some("Heavy Armor Hit"),
        _ => None,
    }
}

/// The health damage sound record.
pub const HEALTH_DAMAGE: &str = "Health Damage";

/// The sound records a hit cue plays, in order: the struck armour's, then `Health Damage` when
/// the hit was not guarded.
pub fn hit_sounds(material: TagId, guarded: bool) -> impl Iterator<Item = &'static str> {
    armour_sound(material).into_iter().chain((!guarded).then_some(HEALTH_DAMAGE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_sounds_by_material_and_guard() {
        let s = |m, g| hit_sounds(m, g).collect::<Vec<_>>();
        assert_eq!(s(LIGHT_ARMOR, false), ["Light Armor Hit", "Health Damage"]);
        assert_eq!(s(MEDIUM_ARMOR, false), ["Medium Armor Hit", "Health Damage"]);
        assert_eq!(s(HEAVY_ARMOR, true), ["Heavy Armor Hit"]);
        assert_eq!(s(sf_combat::feel::FLESH, false), ["Health Damage"]);
        assert!(s(sf_combat::feel::FLESH, true).is_empty());
    }
}
