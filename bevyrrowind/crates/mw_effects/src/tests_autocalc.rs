//! The new player's spells by skill (`crate::autocalc`): who is picked, hand-computed from `OpenMW`'s formulas.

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
