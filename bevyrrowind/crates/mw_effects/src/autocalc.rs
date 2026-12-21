//! The spells a new player knows by skill (effects-adapter.md "Build plan" A3b).
//!
//! Ported from `OpenMW` `5f3aafb` (GPL-3.0), `apps/openmw/mwmechanics/autocalcspell.cpp`:
//! `autoCalcPlayerSpells` (every SPEL record with `F_PCStart`, in record order: affordable once with the
//! base magicka, not a race power, cast chance at least `fAutoPCSpellChance`, taught attributes and skills
//! at least `iAutoSpellAttSkillMin`; past `iAutoPCSpellMax` a dearer spell replaces the cheapest),
//! `attrSkillCheck`, `calcWeakestSchool` and `calcAutoCastChance`. Base attributes and skills, no fatigue.
//! `calcWeakestSchool` counts `1 + duration` seconds and at least one foot of area, unlike the cast chance.
//! The NPC side (`autoCalcNpcSpells`) waits for the first reader of an NPC's spells.

use mw_stats::{ATTRIBUTES, MwGmst, SKILLS, attr};
use sf_records::{RecordDb, RecordId};
use tes3::esp::{EffectRange, GameSetting, GameSettingValue, Spell, SpellFlags, SpellType};

use crate::mgef::{MwEffects, flag};
use crate::source::{MwEffectGmst, info_of, spell_cost};

/// The GMSTs of the new player's spell pick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoSpellGmst {
    /// `fAutoPCSpellChance`: the lowest cast chance picked, percent.
    pub chance: f32,
    /// `iAutoPCSpellMax`: how many spells.
    pub max: f32,
    /// `iAutoSpellAttSkillMin`: the lowest attribute or skill a spell on it asks for.
    pub att_skill_min: f32,
}

impl AutoSpellGmst {
    /// `OpenMW`'s defaults (`apps/opencs/model/world/defaultgmsts.cpp` 1639-1895).
    #[must_use]
    pub fn vanilla() -> Self {
        Self { chance: 50.0, max: 100.0, att_skill_min: 70.0 }
    }

    /// The values of `db`; a missing one keeps the default.
    #[must_use]
    #[allow(clippy::cast_precision_loss, reason = "a GMST integer is far below 2^24")]
    pub fn from_db(db: &RecordDb) -> Self {
        let mut g = Self::vanilla();
        for (name, slot) in [
            ("fAutoPCSpellChance", &mut g.chance),
            ("iAutoPCSpellMax", &mut g.max),
            ("iAutoSpellAttSkillMin", &mut g.att_skill_min),
        ] {
            match db.get::<GameSetting>(&RecordId::new(name)).map(|s| &s.value) {
                Some(GameSettingValue::Float(v)) => *slot = *v,
                Some(GameSettingValue::Integer(v)) => *slot = *v as f32,
                _ => {}
            }
        }
        g
    }
}

/// The base values the pick reads, in ESM order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoSpellActor {
    pub attributes: [f32; ATTRIBUTES.len()],
    pub skills: [f32; SKILLS.len()],
}

impl AutoSpellActor {
    fn at(values: &[f32], index: i32) -> f32 {
        usize::try_from(index).ok().and_then(|i| values.get(i)).copied().unwrap_or(0.0)
    }
}

/// `attrSkillCheck`: every attribute or skill the spell works on is good enough.
fn attr_skill_check(fx: &MwEffects, spell: &Spell, who: &AutoSpellActor, min: f32) -> bool {
    spell.effects.iter().filter_map(|e| Some((info_of(fx, e).ok()?, e))).all(|(info, e)| {
        (!info.has(flag::TARGET_SKILL) || AutoSpellActor::at(&who.skills, i32::from(e.skill as i8)) >= min)
            && (!info.has(flag::TARGET_ATTRIBUTE)
                || AutoSpellActor::at(&who.attributes, i32::from(e.attribute as i8)) >= min)
    })
}

/// `calcWeakestSchool`'s skill term: twice the skill of the school that leaves the least chance.
#[allow(clippy::cast_precision_loss, reason = "ESM magnitudes, durations and areas are far below 2^24")]
fn weakest_skill_term(fx: &MwEffects, g: MwEffectGmst, spell: &Spell, who: &AutoSpellActor) -> f32 {
    let mut lowest = f32::MAX;
    let mut term = 0.0;
    for e in &spell.effects {
        let Ok(info) = info_of(fx, e) else { continue };
        let (min, max) = if info.has(flag::NO_MAGNITUDE) { (1, 1) } else { (e.min_magnitude.max(1), e.max_magnitude.max(1)) };
        let mut duration = if info.has(flag::NO_DURATION) { 0 } else { e.duration };
        if !info.has(flag::APPLIED_ONCE) {
            duration = duration.max(1);
        }
        let mut x = f32::midpoint(min as f32, max as f32) * 0.1 * info.base_cost * (1.0 + duration as f32);
        x += 0.05 * e.area.max(1) as f32 * info.base_cost;
        x *= g.effect_cost_mult;
        if e.range == EffectRange::OnTarget {
            x *= 1.5;
        }
        let skill = SKILLS.iter().position(|s| *s == info.school.as_str()).map_or(0.0, |i| 2.0 * who.skills[i]);
        if skill - x < lowest {
            lowest = skill - x;
            term = skill;
        }
    }
    term
}

/// `calcAutoCastChance` of a type 0 spell, percent, uncapped.
fn auto_cast_chance(fx: &MwEffects, g: MwEffectGmst, spell: &Spell, who: &AutoSpellActor) -> f32 {
    if spell.data.flags.contains(SpellFlags::ALWAYS_SUCCEEDS) {
        return 100.0;
    }
    weakest_skill_term(fx, g, spell, who) - spell_cost(fx, &g, spell)
        + 0.2 * who.attributes[attr::WILLPOWER]
        + 0.1 * who.attributes[attr::LUCK]
}

/// `autoCalcPlayerSpells`: what a new player with these values knows, of `spells` in record order.
#[must_use]
pub fn auto_player_spells<'a>(
    fx: &MwEffects,
    (effects, auto, stats): (&MwEffectGmst, &AutoSpellGmst, &MwGmst),
    spells: impl IntoIterator<Item = &'a Spell>,
    race_powers: &[String],
    who: &AutoSpellActor,
) -> Vec<String> {
    let magicka = stats.pc_base_magicka_mult * who.attributes[attr::INTELLIGENCE];
    // The picks with their cost, in pick order; the cheapest leaves first (the first of equals).
    let mut picked: Vec<(&Spell, f32)> = Vec::new();
    let mut full = false;
    for spell in spells {
        if spell.data.spell_type != SpellType::Spell || !spell.data.flags.contains(SpellFlags::PC_START_SPELL) {
            continue;
        }
        let cost = spell_cost(fx, effects, spell);
        let cheapest = picked.iter().map(|p| p.1).reduce(f32::min);
        if (full && cheapest.is_some_and(|c| cost <= c))
            || race_powers.iter().any(|p| p.eq_ignore_ascii_case(&spell.id))
            || magicka < cost
            || auto_cast_chance(fx, *effects, spell, who) < auto.chance
            || !attr_skill_check(fx, spell, who, auto.att_skill_min)
        {
            continue;
        }
        if full && let Some(i) = cheapest.and_then(|c| picked.iter().position(|p| p.1 <= c)) {
            picked.remove(i);
        }
        picked.push((spell, cost));
        #[allow(clippy::cast_precision_loss, reason = "a spell count")]
        let count = picked.len() as f32;
        full = full || count >= auto.max;
    }
    picked.into_iter().map(|(s, _)| s.id.clone()).collect()
}
