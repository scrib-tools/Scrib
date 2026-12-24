//! Morrowind combat content for the framework's `sf_combat` (`docs/specs/combat-adapter.md`):
//! the builtin moveset sheets, the slots they name (the host loads their clips from the baked
//! humanoid graph) and record stats to [`Fighter`] numbers. Bevy-free; the game's Bevy glue lives
//! in `mw_player_bevy` (player, training and sparring dummies; [`SWORD_1H_TACTICS`] is how an NPC fights with
//! the sword sheet, the sparring partner's table).
//!
//! One sheet so far, [`SWORD_1H`]; the held weapon's type picks a sheet through [`weapon_classes`] (combat-adapter.md
//! "Weapon classes as data"). Its attacks play Morrowind's swings (C4), and [`windows`] cooks their windows from
//! the clips' text keys (AN33, combat-clips.md "Morrowind attack clips"; [`windows::cook_sheet`] at load).

pub mod accent;
pub mod creature;
pub mod feel;
pub mod load;
pub mod modern;
pub mod noise;
pub mod npc;
pub mod poise;
pub mod push;
pub mod ranged;
pub mod react;
pub mod tint;
pub mod weapon_classes;
pub mod windows;

/// The tunables crate, for readers of [`windows::TUNABLES`] and [`accent::TUNABLES`] (their `Def` type).
pub use sf_tunables;

/// Every tunable this crate declares: the game catalog lists it, the combat host registers it
/// (BG-126). The framework's poise numbers are `sf_combat`'s, set by the builtin mod.
pub const ALL_TUNABLES: &[&dyn sf_tunables::AnyDef] = &[
    &accent::ACCENT_ANTIC, &accent::ACCENT_OVER, &accent::ACCENT_OVER_S,
    &load::EQUIP_SHARE, &load::HEAVY_RATIO, &load::OVER_SPEED_FLOOR, &load::HEAVY_STAMINA_SCALE,
    &modern::ABSORB_MAX, &modern::AR_HALF, &modern::DIR_MIN_FRAC, &modern::SKILL_DMG_BASE, &modern::SKILL_DMG_PER, &modern::REF_WEIGHT, &modern::WEIGHT_EXP, &modern::CHOP_POISE, &modern::SLASH_POISE, &modern::THRUST_POISE, &modern::BLUNT_MULT, &modern::HIT_ROLL, &modern::WEAPON_DAMAGE, &modern::CREATURE_DAMAGE, &modern::CREATURE_LIMBS,
    &ranged::ENABLED, &ranged::NPC_ENABLED, &ranged::NPC_MELEE_M, &ranged::NPC_MELEE_S, &ranged::HEIGHT_FRAC, &ranged::PROMOTE_WAIT_S, &ranged::GRAVITY_MULT, &ranged::STICK_ENABLED, &ranged::STICK_BODIES, &ranged::STICK_MOVERS, &ranged::STICK_MAX, &ranged::STICK_HANDOFF_S, &ranged::RECOVER_MULT,
    &noise::HIT_M, &noise::CLASH_M,
    &npc::PROMOTE_RADIUS, &npc::DEMOTE_S, &npc::DEMOTE_MARGIN,
    &poise::BASE, &poise::LIGHT, &poise::MEDIUM, &poise::HEAVY, &poise::PER_ATTR,
    &react::SMALL_RATE, &react::MEDIUM_RATE, &react::LARGE_RATE, &react::SMALL_FREE, &react::MEDIUM_FREE, &react::BLOCK_RATE, &react::GET_UP_ROLL_OUT, &react::GET_UP_FREE, &react::KNOCKDOWN_IMPULSE_PER_MV,
    &push::BASE_NS, &push::MAX_NS, &push::REF_ATTR, &push::STR_EXP, &push::SKILL_EXP, &push::AGI_EXP, &push::TIRED,
    &tint::SCALE,
    &windows::HIT_TAIL, &windows::HIT_MIN, &windows::CANCEL_CHAIN, &windows::CANCEL_DODGE, &windows::CANCEL_MOVE, &windows::CREATURE_HIT_FRAC, &windows::RATE_ANTIC, &windows::RATE_CHARGE, &windows::RATE_STRIKE, &windows::RATE_RECOVER, &windows::STEP_MAX, &windows::STEP_STOP_SLASH, &windows::STEP_STOP_THRUST, &windows::STEP_STOP_CHOP, &windows::STEP_CONE,
];

use sf_action::CharacterId;
use sf_combat::{CompiledSheet, Defense, Fighter, HurtShape, Offense, Pool, SheetDef, SheetError, Tier, Vitals};

/// The VFS path of the one-handed sword sheet (`bevyrrowind/base/combat/movesets/sword_1h.ron`; combat.md "C1b" first
/// sheet values). The game reads it through the VFS, so a mod's layer wins.
pub const SWORD_1H_PATH: &str = "combat/movesets/sword_1h.ron";

/// The VFS path of the creature template sheet (`combat/movesets/creature.ron`; combat-adapter.md "Creature fighters").
pub const CREATURE_SHEET_PATH: &str = "combat/movesets/creature.ron";

/// The VFS folder of the per-skeleton creature tactics files (`<skeleton>.ron`; [`creature::tactics_path`]).
pub const CREATURE_TACTICS_DIR: &str = "combat/creatures";

/// The shipped creature template sheet, for tests and viewers.
pub static CREATURE_SHEET: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| mw_base::GAME.text(CREATURE_SHEET_PATH));

/// The VFS path of the sword sheet's NPC tactics table (combat-npc.md "Move picker (C6b)", "Duelist (C6e)").
pub const SWORD_1H_TACTICS_PATH: &str = "combat/tactics/sword_1h.ron";

/// The shipped sword sheet, for tests and viewers (read from the base folder at run time: `mw_base::GAME`).
pub static SWORD_1H: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| mw_base::GAME.text(SWORD_1H_PATH));

/// The shipped sword tactics, for tests and viewers.
pub static SWORD_1H_TACTICS: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| mw_base::GAME.text(SWORD_1H_TACTICS_PATH));

/// The centre-to-centre reach a tactics table (`text`) gives move `mov` against a hurt capsule of `radius_m`: its row's
/// geometry, else the table's (`sf_combat::npc::MoveReach::reach_max`). `None`: the table doesn't parse.
#[must_use]
pub fn tactics_reach(text: &str, mov: &str, radius_m: f32) -> Option<f32> {
    let t = sf_combat::npc::Tactics::from_ron(text).ok()?;
    let g = t.row(mov).and_then(|r| r.reach).unwrap_or(t.geometry);
    Some(g.travel_m + g.sweep_m + radius_m)
}

/// Modern stamina = record fatigue x this (Morrowind.esm's player: 200 fatigue -> 100 stamina).
pub const STAMINA_PER_FATIGUE: f32 = 0.5;

/// The skeleton joint whose track carries the weapon (Morrowind's `Weapon Bone`), and the joint
/// used when a rig has none.
pub const WEAPON_BONES: [&str; 2] = ["Weapon Bone", "Bip01 R Hand"];

/// Attack value without a weapon's numbers (bare hands, `modern::WEAPON_DAMAGE` off): a mid iron sword's slash.
pub const DEFAULT_ATTACK: f32 = 10.0;

/// Share of a guarded hit's damage the sword guard absorbs (C2b; weapon records feed it at C3).
/// Elden Ring's straight swords negate roughly 60-70 % of guarded physical damage, shields 100 %.
pub const GUARD_ABSORB: f32 = 0.65;
/// The sword guard's stability (`StandardRules`: guarded stamina damage x 0.55 / this). 1 is the
/// weapon baseline; a shield record raises it (C3).
pub const GUARD_STABILITY: f32 = 1.0;

/// Modern stamina for a record's fatigue.
#[must_use]
pub fn stamina_from_fatigue(fatigue: f32) -> f32 {
    fatigue.max(0.0) * STAMINA_PER_FATIGUE
}

/// A sheet's RON parsed as `sf_combat::load` reads it (optional fields bare), before compiling: the host cooks
/// its Morrowind swings first ([`windows::cook_sheet`]).
///
/// # Errors
/// The sheet's RON doesn't parse.
pub fn parse_sheet(sheet: &str) -> Result<SheetDef, SheetError> {
    let ron = ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME);
    ron.from_str(sheet).map_err(|e| SheetError { sheet: "?".into(), mov: None, message: e.to_string() })
}

/// [`parse_sheet`] with what the sheet includes filled in ([`SheetDef::resolve`]); `read`: the text of a sheet of
/// `combat/movesets/`, by name.
///
/// # Errors
/// The RON doesn't parse, or an include names a sheet or a move that isn't there.
pub fn read_sheet(sheet: &str, read: &dyn Fn(&str) -> Result<String, String>) -> Result<SheetDef, SheetError> {
    let mut def = parse_sheet(sheet)?;
    def.resolve(&|name| parse_sheet(&read(name)?).map_err(|e| e.message))?;
    Ok(def)
}

/// The shipped text of the sheet file `name`, for tests and viewers.
///
/// # Errors
/// None: a missing shipped file panics, as every shipped file does.
#[allow(clippy::unnecessary_wraps)] // [`read_sheet`]'s reader
pub fn shipped_sheet(name: &str) -> Result<String, String> {
    Ok(mw_base::GAME.text(&weapon_classes::sheet_path(name)))
}

/// The shipped tactics table of the sheet `name`, if it has one ([`weapon_classes::tactics_path`]).
#[must_use]
pub fn shipped_tactics(name: &str) -> Option<String> {
    std::fs::read_to_string(mw_base::GAME.dir().ok()?.join(weapon_classes::tactics_path(name))).ok()
}

/// Every slot `sheet` names (moves and reactions, its includes from the shipped sheets), sorted and deduplicated.
///
/// # Errors
/// [`read_sheet`]'s.
pub fn sheet_slots(sheet: &str) -> Result<Vec<String>, SheetError> {
    Ok(read_sheet(sheet, &shipped_sheet)?.slots())
}

/// A fighter with `sheet`'s weapon: full `health` and stamina from `fatigue`, a hurt capsule of
/// the body's `radius` and `height`, the sword's guard numbers ([`GUARD_ABSORB`],
/// [`GUARD_STABILITY`]; they count only while a guard move is raised), every unguarded hit
/// staggers (`Small`).
#[must_use]
pub fn fighter(id: CharacterId, sheet: &CompiledSheet, health: f32, fatigue: f32, (radius, height): (f32, f32), hostile: bool) -> Fighter {
    Fighter {
        id,
        moveset: sheet.key,
        vitals: Vitals { health: Pool::full(health.max(1.0)), stamina: Pool::full(stamina_from_fatigue(fatigue)), poise: None },
        weapon: sheet.weapon,
        hurt: HurtShape::from_capsule(radius, height),
        offense: Offense { attack: DEFAULT_ATTACK },
        defense: Defense { absorb: 0.0, guard_absorb: GUARD_ABSORB, guard_stability: GUARD_STABILITY },
        hostile,
        min_tier: Tier::Small,
        poise: poise::PoiseParams::default().spec(),
    }
}

#[cfg(test)]
#[path = "."] // the files of `tests` lie beside this one: `src/tests/` does not exist, and Linux wants every folder of a path
mod tests {
    use super::*;

    #[path = "tests_roll.rs"]
    mod roll;

    /// Slot clip lengths, clip seconds: the Morrowind swings (male `WeaponOneHand`, `AN32a` digest: strike
    /// `Start`..`Hit`, follow-throughs), the roll and the guard's library clips.
    const CLIP_LENGTHS: [(&str, f32); 21] = [
        ("attack.sword_1h.chop", 0.80),
        ("attack.sword_1h.chop.small", 0.333),
        ("attack.sword_1h.chop.medium", 0.333),
        ("attack.sword_1h.slash", 0.80),
        ("attack.sword_1h.slash.small", 0.333),
        ("attack.sword_1h.slash.medium", 0.333),
        ("attack.sword_1h.thrust", 0.533),
        ("attack.sword_1h.thrust.small", 0.333),
        ("dodge.roll.fwd", 1.47),
        ("dodge.roll.mid", 1.47),
        ("dodge.roll.heavy", 1.47),
        ("dodge.roll.fat", 1.47),
        ("dodge.backstep.fat", 0.5),
        // AN37 `pose:backstep` (mw_graphs `backstep.pose.ron`, keys to 0.5 s).
        ("dodge.backstep", 0.5),
        ("guard.sword_1h.raise", 0.21),
        ("guard.sword_1h.idle", 0.30),
        ("guard.sword_1h.break", 1.07),
        // C32 `pose:drink` (mw_graphs `drink.pose.ron`, keys to 1.4 s).
        ("use.drink", 1.4),
        // `SpellCast` sections (Start..Stop of the install's keys).
        ("cast.self", 2.0),
        ("cast.touch", 2.0),
        ("cast.target", 2.0),
    ];

    pub(crate) fn first_candidates(slot: &str) -> Option<f32> {
        if slot.starts_with("react.") {
            return Some(0.6);
        }
        CLIP_LENGTHS.iter().find(|(n, _)| *n == slot).map(|(_, l)| *l)
    }

    #[test]
    fn the_sword_sheet_compiles_with_every_move_and_reaction() {
        let sheet = sf_combat::load(&SWORD_1H, &first_candidates).expect("sword_1h compiles");
        for mov in ["light1", "light2", "light3", "heavy1", "heavy2", "roll", "roll_mid", "roll_heavy", "roll_fat", "backstep_fat", "guard"] {
            assert!(sheet.moves.moves.contains_key(&sheet.rule_key(mov)), "move {mov}");
        }
        // A roll for every load class below the cap (C27): no load lint.
        assert!(!sheet.warnings.iter().any(|w| w.contains("no roll at load")), "{:?}", sheet.warnings);
        // Every attack limits the first-person look while committed (C4b), the guard its pitch
        // (C2b: free yaw); the roll looks free.
        for r in &sheet.rules {
            let limited = matches!(r.category, sf_action::Category::Attack | sf_action::Category::Guard);
            assert_eq!(r.look.is_some(), limited, "{}: look {:?}", r.id, r.look);
        }
        let guard = &sheet.moves.moves[&sheet.rule_key("guard")];
        let g = guard.guard.expect("the guard move guards");
        assert_eq!(g.raise, sf_action::ClockTime::from_ticks(4));
        assert!((g.arc_cos - 80f32.to_radians().cos()).abs() < 1e-6);
        assert_eq!(sheet.reactions.guard_break, Some(sheet.rule_key("guard.break")));
        assert_eq!(sheet.reactions.guard_hit, None, "no guard-hit clip: the guard holds");
        let slots = sheet_slots(&SWORD_1H).unwrap();
        // C2c2: + the backstep, the knockdown and its get-up; C32: + the drink; C27: + the medium and heavy rolls; A5b: + three casts.
        assert_eq!(slots.len(), 29, "{slots:?}");
        assert!(["dodge.backstep", "react.knockdown", "react.knockdown.get_up", "use.drink"].iter().all(|s| slots.iter().any(|x| x == s)), "{slots:?}");
        // C32: the drink walks at half speed on the upper body, sips at 0.8 s, and no warning names it.
        let drink = sheet.rules.iter().find(|r| r.id == "sword_1h.use").expect("the use move");
        assert_eq!((drink.owner, drink.steer, drink.move_scale, drink.layer), (sf_action::Owner::Sim, true, 0.5, sf_action::Layer::Upper));
        assert_eq!(sheet.moves.moves[&sheet.rule_key("use")].sip, Some(sf_action::ClockTime::from_secs(0.8)));
        assert!(!sheet.warnings.iter().any(|w| w.contains("'use'")), "{:?}", sheet.warnings);
        assert!(slots.iter().all(|s| first_candidates(s).is_some()), "{slots:?}");
    }

    /// Heavies chain among themselves; a light or a heavy cancels into the other class (light1 /
    /// heavy1 open from any state), and each heavy hits harder and costs more than any light (its
    /// stagger tier and hit-stop at least as big).
    #[test]
    fn heavies_chain_and_outweigh_lights() {
        use sf_action::ActionClass;
        use sf_combat::WindowDef;
        let ron = ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME);
        let def: SheetDef = ron.from_str(&SWORD_1H).unwrap();
        let hit = |n: &str| def.moves[n].hits[0].clone();
        let lights = ["light1", "light2", "light3"].map(hit);
        for (name, next) in [("heavy1", "heavy2"), ("heavy2", "heavy1")] {
            assert_eq!(def.moves[name].next.get(&ActionClass::Heavy).map(String::as_str), Some(next));
            let h = hit(name);
            assert!(lights.iter().all(|l| h.mv > l.mv && h.stamina > l.stamina && h.tier >= l.tier && h.stop >= l.stop), "{name}");
        }
        assert_eq!((def.moves["heavy1"].from.clone(), def.moves["heavy1"].rank), (def.moves["light1"].from.clone(), def.moves["light1"].rank));
        // Every attack cancels into both classes.
        for (name, m) in def.moves.iter().filter(|(n, _)| n.starts_with("light") || n.starts_with("heavy")) {
            let both = m.windows.iter().any(|w| matches!(w, WindowDef::Cancel(c, _, _) if c.contains(&ActionClass::Light) && c.contains(&ActionClass::Heavy)));
            assert!(both, "{name}");
        }
    }

    #[test]
    fn a_sheet_without_roll_clips_still_loads_its_attacks() {
        let sheet = sf_combat::load(&SWORD_1H, &|s| if s.starts_with("dodge.") { None } else { first_candidates(s) }).expect("loads");
        assert!(sheet.moves.moves.contains_key(&sheet.rule_key("light1")));
        assert!(!sheet.moves.moves.contains_key(&sheet.rule_key("roll")));
    }

    /// Reaction pick by tier x side on the sword sheet (combat.md "Reactions"): Small has all four
    /// sides; Medium, Large and Knockdown only Front (a missing side falls back to Front); Death has
    /// none (a missing tier falls back to the next lower: the knockdown, C2c2); Additive is no move.
    #[test]
    fn reactions_by_tier_and_side_fall_back_to_front_then_the_next_lower_tier() {
        use sf_combat::Side;
        let sheet = sf_combat::load(&SWORD_1H, &first_candidates).unwrap();
        let key = |slot: &str| sheet.rule_key(slot);
        for side in [Side::Front, Side::Back, Side::Left, Side::Right] {
            let small = format!("react.small.{side:?}").to_lowercase();
            let want = [
                (Tier::Additive, None),
                (Tier::Small, Some(key(&small))),
                (Tier::Medium, Some(key("react.medium.front"))),
                (Tier::Large, Some(key("react.large.front"))),
                (Tier::Knockdown, Some(key("react.knockdown.front"))),
                (Tier::Death, Some(key("react.knockdown.front"))),
            ];
            for (tier, mov) in want {
                assert_eq!(sheet.reactions.lookup(tier, side), mov, "{tier:?} x {side:?}");
            }
        }
    }

    /// The sword tactics parse, name the sheet, and every row is a move of it (the lint finds none missing).
    #[test]
    fn the_sword_tactics_parse_against_the_sheet() {
        let t = sf_combat::npc::Tactics::from_ron(&SWORD_1H_TACTICS).expect("tactics/sword_1h.ron");
        let sheet = sf_combat::load(&SWORD_1H, &|_: &str| Some(1.0)).expect("the sheet compiles");
        assert_eq!(t.sheet, sheet.id);
        assert!(t.rows.iter().any(|r| !r.chain_only), "an opener");
        let floors = sf_combat::lint::TelegraphFloors::default();
        let missing: Vec<_> = sf_combat::lint::telegraph(SWORD_1H_TACTICS_PATH, &t, &sheet, &floors)
            .into_iter()
            .filter(|w| matches!(w, sf_combat::lint::SheetWarning::MoveMissing { .. }))
            .collect();
        assert!(missing.is_empty(), "{missing:?}");
    }

    /// Guard numbers (C2b): a guarded light costs 24 x 0.55 = 13.2 of the player's 100 stamina, so
    /// the eighth light (or fifth heavy) on a full pool breaks the guard without regen; guarded
    /// damage keeps 35 %; and every attack rises into a held guard at its Dodge cancel.
    #[test]
    #[allow(clippy::default_trait_access)] // the contact's glam vectors, without a glam dependency
    fn the_sword_guard_breaks_after_eight_lights_or_five_heavies() {
        use sf_action::ActionClass;
        use sf_combat::{CombatRules, Contact, DefenderState, StandardRules, WindowDef};
        let sheet = sf_combat::load(&SWORD_1H, &first_candidates).unwrap();
        let rules = StandardRules::default();
        let blocks = |mov: &str| {
            let row = sheet.moves.moves[&sheet.rule_key(mov)].hits[0];
            let mut d = fighter(CharacterId(2), &sheet, 100.0, 200.0, (0.3, 1.8), false);
            let a = fighter(CharacterId(1), &sheet, 100.0, 200.0, (0.3, 1.8), true);
            let c = Contact {
                attacker: a.id,
                defender: d.id,
                move_key: sheet.rule_key(mov),
                hit: 0,
                strength: 1.0,
                kind: row.kind,
                mv: row.mv,
                damage: row.damage,
                poise: row.poise.unwrap_or(0.0),
                armor: 1.0,
                flags: row.flags,
                guard_damage: row.guard_damage,
                point: Default::default(),
                region: None,
                direction: Default::default(),
                side: sf_combat::Side::Front,
                defender_state: DefenderState { guarded: true, ..DefenderState::default() },
                luck: 0.5,
                shot: None,
            };
            for n in 1..=20 {
                let o = rules.resolve_contact(&c, &a, &d);
                assert!(o.guarded);
                let want = a.offense.attack * row.mv * (1.0 - GUARD_ABSORB);
                assert!((o.defender.health + want).abs() < 1e-5, "{mov}: {o:?}");
                if o.guard_break {
                    return n;
                }
                d.vitals.apply(o.defender);
            }
            panic!("{mov}: never broke");
        };
        assert_eq!(blocks("light1"), 8);
        assert_eq!(blocks("heavy1"), 5);
        let def: SheetDef = ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME).from_str(&SWORD_1H).unwrap();
        for (name, m) in def.moves.iter().filter(|(n, _)| n.starts_with("light") || n.starts_with("heavy")) {
            let accepts = m.windows.iter().any(|w| matches!(w, WindowDef::Accept(c, _, _) if c.contains(&ActionClass::Guard)));
            let rises = m.windows.iter().any(|w| matches!(w, WindowDef::Cancel(c, _, _) if c.contains(&ActionClass::Guard) && c.contains(&ActionClass::Dodge)));
            assert!(accepts && rises, "{name}");
        }
    }

    #[test]
    fn stamina_is_half_the_record_fatigue() {
        let sheet = sf_combat::load(&SWORD_1H, &first_candidates).unwrap();
        let f = fighter(CharacterId(1), &sheet, 50.0, 200.0, (0.3, 1.8), true);
        assert!((f.vitals.stamina.max - 100.0).abs() < 1e-6 && (f.vitals.health.cur - 50.0).abs() < 1e-6);
    }
}
