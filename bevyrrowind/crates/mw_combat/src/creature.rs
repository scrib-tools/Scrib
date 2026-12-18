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

// --- Tactics per rig (C6f): the generator lives in `sf_combat::creature` ---------------------------

pub use sf_combat::creature::{AttackClip, LUNGE_M, RigMove, RigSheet, build_rig_sheet, generate_tactics, tactics_for};

/// The VFS path of a rig's tactics file; a mod's layer wins, and a file replaces the generated default.
#[must_use]
pub fn tactics_path(skeleton: &str) -> String {
    format!("combat/creatures/{}.ron", skeleton.to_ascii_lowercase())
}

/// The shipped species files by lowercase skeleton name (tests and viewers; the game reads the VFS). The folder is
/// optional: none shipped is none.
#[must_use]
pub fn shipped_tactics() -> std::collections::BTreeMap<String, String> {
    let dir = mw_base::GAME.dir().ok().and_then(|d| std::fs::read_dir(d.join(crate::CREATURE_TACTICS_DIR)).ok());
    dir.into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().ends_with(".ron"))
        .filter_map(|e| Some((e.file_name().to_string_lossy().trim_end_matches(".ron").to_ascii_lowercase(), std::fs::read_to_string(e.path()).ok()?)))
        .collect()
}

use crate::windows::{CreatureKeys, WindowParams, cook_creature_attack};

/// A creature attack clip cooked from its `Start`/`Hit`/`Stop` keys (Morrowind text keys; [`cook_creature_attack`]) for
/// the engine's [`build_rig_sheet`]; `travel_m` is the baked root travel to the hit.
#[must_use]
pub fn cook_attack_clip(keys: &CreatureKeys, travel_m: f32, turn: f32, params: &WindowParams) -> AttackClip {
    let c = cook_creature_attack(keys, turn, params);
    AttackClip { windows: c.windows, hit: c.hit, synthetic_hit: c.synthetic_hit, travel_m }
}

#[cfg(test)]
mod adapter_tests {
    use super::*;

    #[test]
    fn the_file_path_is_the_lowercase_skeleton() {
        assert_eq!(tactics_path("LeastKagouti"), "combat/creatures/leastkagouti.ron");
    }

    #[test]
    fn the_shipped_template_cuts_to_a_rig_with_the_cooked_windows() {
        let template = sf_combat::SheetDef::from_ron(&crate::CREATURE_SHEET).expect("the shipped template parses");
        let has = |c: &str| ["Attack1", "Attack2", "Attack3", "Hit1"].contains(&c);
        let p = WindowParams::default();
        let attack = |c: &str, turn: f32| {
            let hit = match c {
                "Attack1" => Some(0.5),
                "Attack2" => Some(0.4),
                _ => None,
            };
            (c != "Attack3").then(|| cook_attack_clip(&CreatureKeys { start: 0.0, stop: 1.0, hit }, 0.97, turn, &p))
        };
        let rs = build_rig_sheet(&template, "kagouti", &has, &attack);
        assert_eq!(rs.def.moves.keys().collect::<Vec<_>>(), ["attack1", "attack2"]);
        let h = &rs.def.moves["attack1"].hits[0];
        assert!((h.window.0 - (0.5 - p.hit_min_s)).abs() < 1e-5, "{:?}", h.window);
        assert!(matches!(h.window.1, sf_combat::At::Secs(t) if (t - (0.5 + p.hit_tail_s).min(1.0)).abs() < 1e-5));
        assert_eq!(rs.def.reactions.len(), 6);
        let ok = sf_combat::compile(&rs.def, &|s| rs.bound.iter().any(|(b, _)| b == s).then_some(1.0));
        assert!(ok.is_ok(), "{ok:?}");
    }
}
