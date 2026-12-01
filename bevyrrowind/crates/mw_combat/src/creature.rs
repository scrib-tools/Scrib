//! Creature sheet routing (C17b; `bevyrrowind/docs/specs/combat-clips.md` "Creature attack clips",
//! `combat-adapter.md` "Creatures (C6f)"): which sheet a creature fights with, from what its rig can play and what its
//! record says. Data-driven: no rig names, only the rig's animation groups.
//!
//! - **Weapon path** ([`CreatureSheet::Weapon`]): a creature with the `Weapon and Shield` flag holding a weapon whose
//!   group its rig has, when it is a biped or its rig has no `Attack1-3`: the humanoid weapon sheet of that group
//!   (combat-adapter.md "Weapon classes as data"). `OpenMW`: `Creature::hasInventoryStore` is the weapon flag, then the
//!   NPC weapon path; `getWeaponAnimation` gives `attack1` to non-bipeds only (combat-clips.md, `character.cpp` @
//!   `5f3aafb`). The eight weapon-biped rigs (dremora, golden saint, skeleton, liche, ...) land here.
//! - **Rig sheet** ([`CreatureSheet::Rig`]): the consecutive `Attack1..N` groups from `Attack1` (N ≤ 3), one move each
//!   (`OpenMW` picks among the consecutive ones that exist, `chooseRandomGroup("attack")`).
//! - **Fist** ([`CreatureSheet::Fist`]): no attack group but `HandToHand` (the werewolf, or a weapon creature with
//!   nothing in hand): the `fist` sheet from its own keys (`OpenMW`: the NPC path, `getHandToHandDamage`).
//! - **Target** ([`CreatureSheet::Target`]): none of these (raven, `heart_akulakhan`): struck, never strikes.

/// The weapon-less group (the `fist` sheet's).
pub const HAND_TO_HAND: &str = "handtohand";

/// What routes a creature to its sheet ([`route`]): its rig's animation groups and its record.
#[derive(Clone, Copy, Debug)]
pub struct CreatureRig<'a> {
    /// The rig's animation group names (its text keys' groups), any case.
    pub groups: &'a [&'a str],
    /// The record's `Weapon and Shield` flag.
    pub weapon_flag: bool,
    /// The record's `Biped` flag.
    pub biped: bool,
    /// The animation group of the weapon it holds (`WeaponOneHand`, ...; any case); `None`: empty-handed.
    pub weapon_group: Option<&'a str>,
}

/// The sheet a creature fights with (module docs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreatureSheet<'a> {
    /// The humanoid weapon sheet of this animation group (as the record names it in [`CreatureRig::weapon_group`]).
    Weapon(&'a str),
    /// A sheet generated from the rig's `Attack1..attacks` groups (1-3).
    Rig { attacks: u8 },
    /// The `fist` sheet from the rig's own `HandToHand` keys.
    Fist,
    /// No sheet: a target only.
    Target,
}

/// Most `AttackN` groups a creature rig has (Morrowind's `Attack1-3`).
// tunables: const (the format's group count)
pub const MAX_ATTACKS: u8 = 3;

impl CreatureRig<'_> {
    fn has(&self, group: &str) -> bool {
        self.groups.iter().any(|g| g.eq_ignore_ascii_case(group))
    }

    /// The consecutive `Attack1..N` groups from `Attack1`.
    fn attacks(&self) -> u8 {
        (1..=MAX_ATTACKS).take_while(|n| self.has(&format!("attack{n}"))).last().unwrap_or(0)
    }
}

/// The sheet `rig` fights with (module docs).
#[must_use]
pub fn route<'a>(rig: &CreatureRig<'a>) -> CreatureSheet<'a> {
    let attacks = rig.attacks();
    if rig.weapon_flag
        && (rig.biped || attacks == 0)
        && let Some(group) = rig.weapon_group.filter(|g| rig.has(g))
    {
        return CreatureSheet::Weapon(group);
    }
    if attacks > 0 {
        return CreatureSheet::Rig { attacks };
    }
    if rig.has(HAND_TO_HAND) {
        return CreatureSheet::Fist;
    }
    CreatureSheet::Target
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rig<'a>(groups: &'a [&'a str], weapon_flag: bool, biped: bool, weapon_group: Option<&'a str>) -> CreatureRig<'a> {
        CreatureRig { groups, weapon_flag, biped, weapon_group }
    }

    #[test]
    fn each_rig_kind_routes_to_its_sheet() {
        // A beast (kagouti): its own three attacks.
        let beast = ["Idle", "WalkForward", "Attack1", "Attack2", "Attack3", "Death1"];
        assert_eq!(route(&rig(&beast, false, false, None)), CreatureSheet::Rig { attacks: 3 });
        // Two attacks, and a gap: only the consecutive ones from Attack1 count.
        assert_eq!(route(&rig(&["attack1", "attack2"], false, false, None)), CreatureSheet::Rig { attacks: 2 });
        assert_eq!(route(&rig(&["Attack1", "Attack3"], false, false, None)), CreatureSheet::Rig { attacks: 1 });
        assert_eq!(route(&rig(&["Attack2", "Attack3"], false, false, None)), CreatureSheet::Target);
        // A weapon biped (dremora, skeleton): no Attack groups, the weapon flag, a long blade in hand.
        let biped = ["Idle", "WeaponOneHand", "WeaponTwoHand", "HandToHand", "Death1"];
        assert_eq!(route(&rig(&biped, true, true, Some("WeaponOneHand"))), CreatureSheet::Weapon("WeaponOneHand"));
        assert_eq!(route(&rig(&biped, true, true, Some("WeaponTwoHand"))), CreatureSheet::Weapon("WeaponTwoHand"));
        // ... empty-handed, or holding what its rig can't swing: hand to hand.
        assert_eq!(route(&rig(&biped, true, true, None)), CreatureSheet::Fist);
        assert_eq!(route(&rig(&biped, true, true, Some("BowAndArrow"))), CreatureSheet::Fist);
        // A weapon biped whose rig also has attack groups (a goblin) swings its weapon; a non-biped never does.
        let goblin = ["Attack1", "Attack2", "WeaponOneHand", "HandToHand"];
        assert_eq!(route(&rig(&goblin, true, true, Some("weapononehand"))), CreatureSheet::Weapon("weapononehand"));
        assert_eq!(route(&rig(&goblin, true, false, Some("WeaponOneHand"))), CreatureSheet::Rig { attacks: 2 });
        // The weapon flag off: whatever it carries stays in the pack.
        assert_eq!(route(&rig(&goblin, false, true, Some("WeaponOneHand"))), CreatureSheet::Rig { attacks: 2 });
        // The werewolf: no attack groups, no weapon flag, its own HandToHand keys.
        assert_eq!(route(&rig(&["Idle", "HandToHand", "RunForward"], false, true, None)), CreatureSheet::Fist);
        // Raven, heart_akulakhan: nothing to swing.
        assert_eq!(route(&rig(&["Idle", "Death1"], false, false, None)), CreatureSheet::Target);
        assert_eq!(route(&rig(&[], true, true, Some("WeaponOneHand"))), CreatureSheet::Target);
    }
}
