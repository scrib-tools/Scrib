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

// --- Tactics per rig (C6f) -----------------------------------------------------------------------

use sf_combat::npc::{TacticRow, Tactics, Whiff};
use sf_combat::tokens::TokenKind;
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

/// A creature move whose baked root travel (`Start` to `Hit`) is at least this is a lunge: the one `Charged` row of
/// the generated sheet. 0.75 m marks 12 rigs of 75 (`AN32b`: 225 keyed moves; `combat-adapter.md` "Creatures (C6f)").
pub const LUNGE_M: Def<f32> = def!(float "mw.combat.creature.lunge_m" = 0.75)
    .range(0.25, 2.0)
    .unit(Unit::Meters)
    .help("Creature attacks: a move travelling at least this far is a charged lunge (one per sheet)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The VFS path of a rig's tactics file; a mod's layer wins, and a file replaces the generated default.
#[must_use]
pub fn tactics_path(skeleton: &str) -> String {
    format!("combat/creatures/{}.ron", skeleton.to_ascii_lowercase())
}

/// One generated sheet move: its key and the root travel the bake measured (m).
#[derive(Clone, Debug, PartialEq)]
pub struct RigMove {
    pub key: String,
    pub travel_m: f32,
}

/// The default tactics of a rig sheet (`sheet` key, `moves` in `Attack1..N` order): a `Melee` row of weight 1 per move;
/// the single move with the longest travel, if it reaches `lunge_m`, a `Charged` row with `whiff: WallStagger`
/// (one, so a creature keeps a quick attack). Ties go to the first move.
#[must_use]
pub fn generate_tactics(sheet: &str, moves: &[RigMove], lunge_m: f32) -> Tactics {
    let lunge = moves
        .iter()
        .enumerate()
        .filter(|(_, m)| m.travel_m.is_finite() && m.travel_m >= lunge_m)
        .fold(None::<(usize, f32)>, |best, (i, m)| match best {
            Some((_, t)) if t >= m.travel_m => best,
            _ => Some((i, m.travel_m)),
        })
        .map(|(i, _)| i);
    let rows = moves
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let charged = lunge == Some(i);
            TacticRow {
                mov: m.key.clone(),
                token: Some(if charged { TokenKind::Charged } else { TokenKind::Melee }),
                whiff: charged.then_some(Whiff::WallStagger),
                reach: Some(sf_combat::npc::MoveGeometry { travel_m: m.travel_m.max(0.0), ..Default::default() }),
                ..TacticRow::default()
            }
        })
        .collect();
    Tactics { sheet: sheet.to_owned(), rows, ..Tactics::default() }
}

/// The tactics a rig fights with: the file's (`file` is its text, read through the VFS at [`tactics_path`]) when there
/// is one, else [`generate_tactics`].
///
/// # Errors
/// The file's RON error (a bad file is an error to show, never silently replaced by the default).
pub fn tactics_for(sheet: &str, moves: &[RigMove], lunge_m: f32, file: Option<&str>) -> Result<Tactics, ron::error::SpannedError> {
    file.map_or_else(|| Ok(generate_tactics(sheet, moves, lunge_m)), Tactics::from_ron)
}

#[cfg(test)]
mod tactics_tests {
    use super::*;

    fn moves(travel: &[f32]) -> Vec<RigMove> {
        travel.iter().enumerate().map(|(i, &t)| RigMove { key: format!("attack{}", i + 1), travel_m: t }).collect()
    }

    fn charged(t: &Tactics) -> Vec<&str> {
        t.rows.iter().filter(|r| r.token == Some(TokenKind::Charged)).map(|r| r.mov.as_str()).collect()
    }

    #[test]
    fn the_longest_travel_over_the_threshold_is_the_one_charged_lunge() {
        // The kagouti: Attack1 0.97, Attack2 0.61, Attack3 0.81: two over 0.75, only the longest is charged.
        let t = generate_tactics("beast", &moves(&[0.97, 0.61, 0.81]), LUNGE_M.default_value());
        assert_eq!(charged(&t), ["attack1"]);
        assert_eq!(t.rows.len(), 3);
        assert!(t.rows.iter().all(|r| (r.weight - 1.0).abs() < f32::EPSILON));
        assert_eq!(t.rows[0].whiff, Some(Whiff::WallStagger));
        assert!(t.rows[1..].iter().all(|r| r.token == Some(TokenKind::Melee) && r.whiff.is_none()));
        assert!((t.rows[2].reach.unwrap().travel_m - 0.81).abs() < 1e-6);
    }

    #[test]
    fn nothing_under_the_threshold_is_charged_and_the_threshold_is_the_tunable() {
        let m = moves(&[0.1, 0.6]);
        assert!(charged(&generate_tactics("s", &m, 0.75)).is_empty());
        assert_eq!(charged(&generate_tactics("s", &m, 0.5)), ["attack2"], "an override of lunge_m changes the sheet");
        assert!(charged(&generate_tactics("s", &[], 0.75)).is_empty());
        assert!(charged(&generate_tactics("s", &moves(&[f32::NAN]), 0.0)).is_empty());
    }

    #[test]
    fn a_file_wins_over_the_generated_default() {
        let m = moves(&[1.4, 0.2]);
        let file = r#"(sheet: "beast", rows: [(move: "attack2", token: Melee, weight: 3.0)])"#;
        let t = tactics_for("beast", &m, 0.75, Some(file)).unwrap();
        assert_eq!(t.rows.len(), 1);
        assert!(charged(&t).is_empty());
        let t = tactics_for("beast", &m, 0.75, None).unwrap();
        assert_eq!(charged(&t), ["attack1"]);
        assert!(tactics_for("beast", &m, 0.75, Some("(((")).is_err());
    }

    #[test]
    fn the_file_path_is_the_lowercase_skeleton() {
        assert_eq!(tactics_path("LeastKagouti"), "combat/creatures/leastkagouti.ron");
    }

    #[test]
    fn a_whiff_row_round_trips_through_the_file_format() {
        let t = Tactics::from_ron(r#"(sheet: "b", rows: [(move: "attack1", token: Charged, whiff: WallStagger)])"#).unwrap();
        assert_eq!(t.rows[0].whiff, Some(Whiff::WallStagger));
    }
}
