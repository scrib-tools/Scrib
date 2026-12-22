//! The new player's and an autocalc NPC's spells by skill (`crate::autocalc`): who is picked, hand-computed from `OpenMW`'s formulas.

use mw_stats::{MwGmst, SKILLS, attr};
use tes3::esp::{AttributeId2, EffectId2, EffectRange, Spell, SpellFlags, SpellType};

use crate::tests::{effects, entry, spell};
use crate::*;

fn who(destruction: f32, restoration: f32) -> AutoSpellActor {
    let mut a = AutoSpellActor { attributes: [40.0; 8], skills: [5.0; 27] };
    let at = |k: &str| SKILLS.iter().position(|s| *s == k).unwrap();
    a.skills[at("destruction")] = destruction;
    a.skills[at("restoration")] = restoration;
    a
}

fn pick(auto: AutoSpellGmst, spells: &[Spell], powers: &[String], who: &AutoSpellActor) -> Vec<String> {
    auto_player_spells(&effects(), (&MwEffectGmst::vanilla(), &auto, &MwGmst::vanilla()), spells, powers, who)
}

fn start(id: &str, cost: u32, effect: EffectId2) -> Spell {
    spell(id, SpellType::Spell, SpellFlags::PC_START_SPELL, cost, vec![entry(effect, EffectRange::OnSelf, (1, 1), 1, 0)])
}

#[test]
fn a_new_player_knows_what_the_skills_can_cast() {
    let g = AutoSpellGmst::vanilla();
    let mut no_flag = start("no_flag", 5, EffectId2::FireDamage);
    no_flag.data.flags = SpellFlags::empty();
    let mut power = start("power", 5, EffectId2::FireDamage);
    power.data.spell_type = SpellType::Power;
    let spells =
        [start("fire", 5, EffectId2::FireDamage), start("heal", 5, EffectId2::RestoreHealth), no_flag, power, start("dear", 41, EffectId2::FireDamage)];
    // Chance = 2 x skill - 5 + 0.2 x 40 + 0.1 x 40 = 2 x skill + 7: 50 needs a skill of 21.5.
    assert_eq!(pick(g, &spells, &[], &who(22.0, 21.0)), ["fire"]);
    assert_eq!(pick(g, &spells, &[], &who(21.0, 22.0)), ["heal"]);
    // "dear" costs more than the 40 magicka, however good the skill; a race power is not picked twice.
    assert_eq!(pick(g, &spells, &[], &who(100.0, 100.0)), ["fire", "heal"]);
    assert_eq!(pick(g, &spells, &["FIRE".to_owned()], &who(100.0, 100.0)), ["heal"]);
    let mut always = start("always", 5, EffectId2::FireDamage);
    always.data.flags |= SpellFlags::ALWAYS_SUCCEEDS;
    assert_eq!(pick(g, &[always], &[], &who(0.0, 0.0)), ["always"]);
}

#[test]
fn an_attribute_spell_asks_for_that_attribute() {
    let g = AutoSpellGmst::vanilla();
    let mut s = start("might", 5, EffectId2::FortifyAttribute);
    s.effects[0].attribute = AttributeId2::Strength;
    let mut a = who(5.0, 100.0);
    a.attributes[attr::STRENGTH] = 69.0;
    assert!(pick(g, std::slice::from_ref(&s), &[], &a).is_empty());
    a.attributes[attr::STRENGTH] = 70.0;
    assert_eq!(pick(g, &[s], &[], &a), ["might"]);
}

#[test]
fn past_the_limit_a_dearer_spell_replaces_the_cheapest() {
    let g = AutoSpellGmst { max: 2.0, ..AutoSpellGmst::vanilla() };
    let fire = |id: &str, cost| start(id, cost, EffectId2::FireDamage);
    let spells = [fire("a", 5), fire("b", 3), fire("c", 3), fire("d", 4), fire("e", 9)];
    // Full with a, b (cheapest 3): c is no dearer; d replaces b; e replaces d.
    assert_eq!(pick(g, &spells, &[], &who(100.0, 100.0)), ["a", "e"]);
}

fn npc_pick(auto: &AutoSpellGmst, spells: &[Spell], powers: &[String], who: &AutoSpellActor) -> Vec<String> {
    auto_npc_spells(&effects(), (&MwEffectGmst::vanilla(), auto, &MwGmst::vanilla()), spells, powers, who)
}

/// An `F_Autocalc` spell of one second on self: Fire Damage costs a quarter of its points, Restore Health a twentieth.
fn auto(id: &str, effect: EffectId2, points: u32) -> Spell {
    let entry = entry(effect, EffectRange::OnSelf, (points, points), 1, 0);
    spell(id, SpellType::Spell, SpellFlags::AUTO_CALCULATE, 0, vec![entry])
}

fn fire(id: &str, cost: u32) -> Spell {
    auto(id, EffectId2::FireDamage, cost * 4)
}

fn heal(id: &str, cost: u32) -> Spell {
    auto(id, EffectId2::RestoreHealth, cost * 20)
}

#[test]
fn an_npc_knows_what_its_magicka_and_skills_can_cast() {
    let g = AutoSpellGmst::vanilla();
    let mut stored = fire("stored", 5);
    (stored.data.flags, stored.data.cost) = (SpellFlags::PC_START_SPELL, 5);
    let mut power = fire("power", 5);
    power.data.spell_type = SpellType::Power;
    let spells = [fire("spark", 5), fire("flame", 10), fire("blaze", 15), fire("pyre", 27), heal("balm", 5), stored, power];
    // Chance = 2 x skill - cost + 0.2 x 40 + 0.1 x 40: at skill 40, 92 - cost has to reach 80.
    assert_eq!(npc_pick(&g, &spells, &[], &who(40.0, 5.0)), ["spark", "flame"]);
    // Magicka is 2 x 40; three casts of "pyre" ask for 81, however good the skill.
    assert_eq!(npc_pick(&g, &spells, &[], &who(100.0, 100.0)), ["spark", "flame", "blaze", "balm"]);
    assert_eq!(npc_pick(&g, &spells, &["FLAME".to_owned()], &who(40.0, 40.0)), ["spark", "balm"], "a race power is its own");
    let mut might = auto("might", EffectId2::FortifyAttribute, 1);
    might.effects[0].attribute = AttributeId2::Strength;
    let mut a = who(5.0, 100.0);
    assert!(npc_pick(&g, std::slice::from_ref(&might), &[], &a).is_empty());
    a.attributes[attr::STRENGTH] = 70.0;
    assert_eq!(npc_pick(&g, &[might], &[], &a), ["might"]);
}

/// The limits by [`SCHOOLS`] order: destruction is 2, restoration 5.
fn limits(destruction: f32, restoration: f32) -> AutoSpellGmst {
    let mut g = AutoSpellGmst::vanilla();
    (g.npc_school_max[2], g.npc_school_max[5]) = (destruction, restoration);
    g
}

#[test]
fn a_full_school_swaps_its_cheapest_for_a_dearer_spell() {
    let a = who(100.0, 100.0);
    let spells = [fire("a", 5), fire("b", 10), fire("c", 15), fire("d", 10), fire("e", 20)];
    // Full with a, b; c replaces a; d is no dearer than b; e replaces b.
    assert_eq!(npc_pick(&limits(2.0, 5.0), &spells, &[], &a), ["c", "e"]);
    assert!(npc_pick(&limits(0.0, 5.0), &spells, &[], &a).is_empty());
}

/// `OpenMW`'s quirk, kept: the cheapest is looked for in every school, so one school takes out another's pick and that
/// one's next swap takes out nothing.
#[test]
fn the_cheapest_of_any_school_leaves() {
    let spells = [heal("balm", 5), fire("a", 10), fire("b", 15), fire("c", 20), heal("salve", 10)];
    // b replaces a and marks balm; c replaces balm; salve finds balm gone.
    assert_eq!(npc_pick(&limits(1.0, 1.0), &spells, &[], &who(100.0, 100.0)), ["b", "c", "salve"]);
}

/// The cost of one NPC's pick at its spawn over a content list of 1000 spells.
#[test]
#[ignore = "measurement: one NPC's autocalc spells over 1000 records (prints)"]
fn auto_npc_spells_timing() {
    let spells: Vec<Spell> = (0..1000).map(|i| if i % 2 == 0 { fire(&format!("f{i}"), 1 + i % 26) } else { heal(&format!("h{i}"), 1 + i % 26) }).collect();
    let (fx, g, auto, stats, a) = (effects(), MwEffectGmst::vanilla(), AutoSpellGmst::vanilla(), MwGmst::vanilla(), who(100.0, 100.0));
    let runs = 200;
    let start = std::time::Instant::now();
    let mut known = 0;
    for _ in 0..runs {
        known += auto_npc_spells(&fx, (&g, &auto, &stats), &spells, &[], &a).len();
    }
    println!("one NPC: {:?}, {} spells known", start.elapsed() / runs, known / runs as usize);
}
