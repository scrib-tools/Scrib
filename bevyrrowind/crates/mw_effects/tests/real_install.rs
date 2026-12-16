//! Every SPEL and ALCH record of the installed game files (last version of each ID, load order)
//! maps without dropping an effect of an unknown index (effects-adapter.md "Tests": real
//! install). Prints MGEF gaps, argument notes, and how many entries have no A1 def yet (they
//! are rejected as unknown effects when they land, until their slice). Skips (passes) when no
//! Morrowind install is detected.

use std::collections::BTreeMap;

use mw_effects::{MapNote, MwEffectGmst, MwEffects, effect_index, effect_key, effect_name, map_potion, map_spell};
use sf_effects::{Archetype, StatTarget};
use sf_stats::StatKey;
use mw_install::MorrowindInstall;
use tes3::esp::{Alchemy, MagicEffect, ObjectFlags, Plugin, Spell, TES3Object};

/// The installed game files' MGEF, SPEL and ALCH records (last version of each ID, load order).
struct Records {
    mgefs: BTreeMap<i32, MagicEffect>,
    spells: BTreeMap<String, Spell>,
    potions: BTreeMap<String, Alchemy>,
}

fn records() -> Option<Records> {
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let mut mgefs: BTreeMap<i32, MagicEffect> = BTreeMap::new();
    let mut spells: BTreeMap<String, Spell> = BTreeMap::new();
    let mut potions: BTreeMap<String, Alchemy> = BTreeMap::new();
    for file in install.game_files() {
        let bytes = std::fs::read(install.data_files.join(&file)).unwrap();
        let mut plugin = Plugin::new();
        plugin.load_bytes_filtered(&bytes, |tag| matches!(&tag, b"TES3" | b"MGEF" | b"SPEL" | b"ALCH")).unwrap();
        for object in plugin.objects {
            match object {
                TES3Object::MagicEffect(r) => {
                    mgefs.insert(r.effect_id as i32, r);
                }
                TES3Object::Spell(r) => {
                    let id = r.id.to_ascii_lowercase();
                    if r.flags.contains(ObjectFlags::DELETED) {
                        spells.remove(&id);
                    } else {
                        spells.insert(id, r);
                    }
                }
                TES3Object::Alchemy(r) => {
                    let id = r.id.to_ascii_lowercase();
                    if r.flags.contains(ObjectFlags::DELETED) {
                        potions.remove(&id);
                    } else {
                        potions.insert(id, r);
                    }
                }
                _ => {}
            }
        }
    }
    Some(Records { mgefs, spells, potions })
}

#[test]
#[ignore = "real install"]
fn every_spell_and_potion_maps() {
    let Some(Records { mgefs, spells, potions }) = records() else { return };
    let fx = MwEffects::from_records(mgefs.values());
    let missing: Vec<&str> = fx.missing().filter_map(effect_name).collect();
    eprintln!("MGEF records: {}; indices without one: {missing:?}; bad: {:?}", mgefs.len(), fx.bad_records());
    assert!(fx.bad_records().is_empty());

    let g = MwEffectGmst::vanilla();
    let mut dropped = Vec::new();
    let mut missing_args = Vec::new();
    let mut not_in_a1: BTreeMap<String, u32> = BTreeMap::new();
    let mut entries = 0_u32;
    let mut sources = Vec::new();
    for spell in spells.values() {
        let (src, notes) = map_spell(&fx, &g, spell);
        sources.push((format!("SPEL {}", spell.id), src, notes));
    }
    for potion in potions.values() {
        let (src, notes) = map_potion(&fx, potion);
        sources.push((format!("ALCH {}", potion.id), src, notes));
    }
    for (id, src, notes) in &sources {
        for note in notes {
            match note {
                MapNote::DroppedEffect { index } => dropped.push(format!("{id}: {index}")),
                MapNote::MissingArg { effect, value } => missing_args.push(format!("{id}: {effect} {value}")),
                MapNote::TooManyEffects { dropped: n } => dropped.push(format!("{id}: {n} past the limit")),
            }
        }
        for e in &src.effects {
            entries += 1;
            if fx.table().get(&e.effect).is_none() {
                *not_in_a1.entry(e.effect.to_string()).or_default() += 1;
            }
        }
    }
    eprintln!("SPEL {} ALCH {} entries {entries}", spells.len(), potions.len());
    eprintln!("missing arguments: {} {:?}", missing_args.len(), missing_args.iter().take(30).collect::<Vec<_>>());
    eprintln!("entries without an A1 def: {}", not_in_a1.values().sum::<u32>());
    for (key, n) in &not_in_a1 {
        eprintln!("  {key:<28} {n}");
    }
    assert!(dropped.is_empty(), "dropped effects: {dropped:?}");
}

/// SW-11a (swimming.md SW-11; Water Walking: EF-WW): the install's Water Breathing, Swift Swim and
/// Water Walking potions map to sources whose effects the game's effect table runs as their
/// magnitude stats (EF-W, EF-WW), so a potion the owner drinks in WA-18 reaches the breath and swim
/// systems. Prints the potion IDs (the check's console
/// `player->additem` lines).
#[test]
#[ignore = "real install"]
fn swimming_potions_reach_their_magnitude_stats() {
    let Some(Records { mgefs, potions, .. }) = records() else { return };
    let fx = MwEffects::from_records(mgefs.values());
    for (name, stat) in [("WaterBreathing", "waterbreathing"), ("SwiftSwim", "swiftswim"), ("WaterWalking", "waterwalking")] {
        let key = effect_index(name).and_then(effect_key).unwrap();
        let def = fx.table().get(&key).unwrap_or_else(|| panic!("no {name} def in the effect table"));
        assert_eq!(def.archetype, Archetype::MagnitudeStat { stat: StatTarget::Fixed(StatKey::new(stat)) }, "{name}");
        let carrying: Vec<(&str, f32)> = potions
            .values()
            .filter_map(|p| {
                let (src, notes) = map_potion(&fx, p);
                assert!(notes.is_empty(), "{}: {notes:?}", p.id);
                src.effects.iter().find(|e| e.effect == key).map(|e| (p.id.as_str(), e.magnitude.0))
            })
            .collect();
        eprintln!("{name}: {} potions {carrying:?}", carrying.len());
        assert!(!carrying.is_empty(), "no installed potion carries {name}");
    }
}

/// The installed game files' MGEF and INGR records (last version of each ID, load order).
fn ingredient_records() -> Option<(MwEffects, BTreeMap<String, tes3::esp::Ingredient>)> {
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let mut mgefs: BTreeMap<i32, MagicEffect> = BTreeMap::new();
    let mut ingredients = BTreeMap::new();
    for file in install.game_files() {
        let bytes = std::fs::read(install.data_files.join(&file)).unwrap();
        let mut plugin = Plugin::new();
        plugin.load_bytes_filtered(&bytes, |tag| matches!(&tag, b"TES3" | b"MGEF" | b"INGR")).unwrap();
        for object in plugin.objects {
            match object {
                TES3Object::MagicEffect(r) => {
                    mgefs.insert(r.effect_id as i32, r);
                }
                TES3Object::Ingredient(r) => {
                    let id = r.id.to_ascii_lowercase();
                    if r.flags.contains(ObjectFlags::DELETED) {
                        ingredients.remove(&id);
                    } else {
                        ingredients.insert(id, r);
                    }
                }
                _ => {}
            }
        }
    }
    Some((MwEffects::from_records(mgefs.values()), ingredients))
}

/// The level-inventory pack's ingredients can be eaten: their first effect has a record and a def.
#[test]
#[ignore = "real install"]
fn the_pack_ingredients_can_be_eaten() {
    let Some((fx, ingredients)) = ingredient_records() else { return };
    for id in ["ingred_bonemeal_01", "ingred_scrib_jelly_01"] {
        let ingredient = ingredients.get(id).unwrap_or_else(|| panic!("{id} is not in the install"));
        let eaten = mw_effects::map_ingredient(&fx, ingredient, 100.0, 50);
        let mw_effects::IngredientUse::Effect(source, notes) = eaten else { panic!("{id}: {eaten:?}") };
        assert!(notes.is_empty(), "{id}: {notes:?}");
        assert!(fx.table().get(&source.effects[0].effect).is_some(), "{id}: no def for {}", source.effects[0].effect);
    }
}

/// Prints the ingredients whose first effect the runtime does not know (no record, or no def of ours).
#[test]
#[ignore = "measurement: ingredients whose first effect the runtime does not know"]
fn ingredients_with_an_unknown_first_effect() {
    let Some((fx, ingredients)) = ingredient_records() else { return };
    let mut unknown = Vec::new();
    for (id, ingredient) in &ingredients {
        match mw_effects::map_ingredient(&fx, ingredient, 100.0, 50) {
            mw_effects::IngredientUse::Effect(source, _) if fx.table().get(&source.effects[0].effect).is_none() => {
                unknown.push(format!("{id} ({})", source.effects[0].effect));
            }
            mw_effects::IngredientUse::Unknown(i) => unknown.push(format!("{id} (index {i}, no record)")),
            _ => {}
        }
    }
    eprintln!("INGR {}; first effect unknown: {}: {unknown:?}", ingredients.len(), unknown.len());
}
