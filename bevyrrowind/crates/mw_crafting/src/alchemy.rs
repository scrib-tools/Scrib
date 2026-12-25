//! Alchemy (crafting-adapter.md "Alchemy"): what ingredients have in common ([`shared_effects`]), what the potion
//! does and is worth ([`potion`]), whether one brew succeeds ([`brew_one`]), what the brewer can tell beforehand
//! ([`revealed`]) and the potion's record ([`potion_record`]).
//!
//! Ported from `OpenMW` `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f`, `apps/openmw/mwmechanics/alchemy.cpp`: `toKey`
//! 32-40, `listEffects` 58-86, `applyTools` 88-145, `updateEffects` 147-237, `addPotion` 297-334, `getAlchemyFactor`
//! 341-348, `countPotionsToBrew` 361-378, `addIngredient` 446-476, `knownEffect` 517-526, `createSingle` 572-595; and
//! `components/esm3/loadingr.cpp` 135-155 (an argument the effect does not take is cleared). f32 arithmetic in its
//! order. Differences: an effect without an MGEF record, or with a base cost of 0 or less, is left out (there: an
//! exception), and a tool quality of 0 leaves a harmful effect as it is (there: an exception).

use mw_effects::{MwEffectInfo, MwEffects, flag};
use mw_stats::MwGmst;
use serde::{Deserialize, Serialize};
use sf_crafting::Way;
use tes3::esp::{Alchemy, AlchemyData, ApparatusType, AttributeId2, Effect, EffectId2, EffectRange, Ingredient, SkillId2};

/// The `sf.craft.way` record a brew is staged by (`base/records/brewing.ron`): how many ingredients go in, the fewest, and
/// none twice. It has no `otherwise`: what comes out is worked out here, not by `sf_crafting::Making`.
pub const WAY: &str = "mw.alchemy"; // content: code (the one way that is worked out by the formulas here)

/// The [`WAY`] of content that has no such record: Morrowind's own rule (`setAlchemist`, `getReadyStatus`, `addIngredient`),
/// the same as the shipped record.
#[must_use]
pub fn usual_way() -> Way {
    // tunables: const (Morrowind's rule; the record is what a mod changes)
    Way { label: "alchemy-title".to_owned(), places: 4, least: 2, twins: false, accepts: Vec::new(), quality: (1.0, 1.0), otherwise: None, taste: None }
}

/// The effects of a potion a brewer can ever tell (`knownEffect`).
const TOLD: usize = 8; // tunables: const (Morrowind's rule)

/// The skill or attribute an effect works on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EffectArg {
    #[default]
    None,
    Skill(i8),
    Attribute(i8),
}

/// What ingredients share: an effect and what it works on. Fortify Strength and Fortify Luck are two.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EffectUse {
    /// The MGEF index.
    pub effect: usize,
    pub arg: EffectArg,
}

impl EffectUse {
    /// It as an entry of an effect list: on self, every number 0. `None` for an effect, skill or attribute Morrowind
    /// does not have.
    pub(crate) fn entry(self) -> Option<Effect> {
        let (skill, attribute) = match self.arg {
            EffectArg::None => (SkillId2::None, AttributeId2::None),
            EffectArg::Skill(s) => (SkillId2::try_from(s).ok()?, AttributeId2::None),
            EffectArg::Attribute(a) => (SkillId2::None, AttributeId2::try_from(a).ok()?),
        };
        Some(Effect {
            magic_effect: EffectId2::try_from(i16::try_from(self.effect).ok()?).ok()?,
            skill,
            attribute,
            range: EffectRange::OnSelf,
            area: 0,
            duration: 0,
            min_magnitude: 0,
            max_magnitude: 0,
        })
    }
}

/// The effect in `ingredient`'s place `i` (0 to 3); `None` for an empty place or an effect the content does not have.
#[must_use]
pub fn effect_at(fx: &MwEffects, ingredient: &Ingredient, i: usize) -> Option<EffectUse> {
    let d = &ingredient.data;
    let effect = usize::try_from(*d.effects.get(i)? as i32).ok()?;
    let info = fx.info(effect).filter(|e| e.has_record)?;
    let arg = |v: i32| i8::try_from(v).ok().filter(|v| *v >= 0);
    let arg = if info.has(flag::TARGET_SKILL) {
        arg(d.skills[i] as i32).map(EffectArg::Skill)
    } else if info.has(flag::TARGET_ATTRIBUTE) {
        arg(d.attributes[i] as i32).map(EffectArg::Attribute)
    } else {
        None
    };
    Some(EffectUse { effect, arg: arg.unwrap_or_default() })
}

/// The effects at least two of `ingredients` (in slot order) have in common, each once. The order counts: a potion's
/// effects land in it, so the player orders them by the slots.
#[must_use]
pub fn shared_effects(fx: &MwEffects, ingredients: &[&Ingredient]) -> Vec<EffectUse> {
    let places = ingredients.first().map_or(0, |i| i.data.effects.len());
    let mut shared = Vec::new();
    for (n, first) in ingredients.iter().enumerate() {
        for second in &ingredients[n + 1..] {
            for key in (0..places).filter_map(|i| effect_at(fx, first, i)) {
                if !shared.contains(&key) && (0..places).any(|j| effect_at(fx, second, j) == Some(key)) {
                    shared.push(key);
                }
            }
        }
    }
    shared
}

/// The qualities of the best tools at hand, one per kind. Only the mortar must be there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tools {
    pub mortar: Option<f32>,
    pub alembic: Option<f32>,
    pub calcinator: Option<f32>,
    pub retort: Option<f32>,
}

impl Tools {
    /// Takes the tool if it is better than the one of its kind here (`setAlchemist` 380-419).
    pub fn offer(&mut self, kind: ApparatusType, quality: f32) {
        let slot = match kind {
            ApparatusType::MortarAndPestle => &mut self.mortar,
            ApparatusType::Alembic => &mut self.alembic,
            ApparatusType::Calcinator => &mut self.calcinator,
            ApparatusType::Retort => &mut self.retort,
        };
        if slot.is_none_or(|best| quality > best) {
            *slot = Some(quality);
        }
    }
}

/// `value` (a magnitude or a duration) after the tools: a retort and a calcinator add to a wanted effect, an alembic
/// divides a harmful one. A calcinator alone adds to both.
#[must_use]
pub fn apply_tools(info: &MwEffectInfo, tools: &Tools, value: f32) -> f32 {
    let both = !info.has(flag::NO_MAGNITUDE) && !info.has(flag::NO_DURATION);
    let harmful = info.has(flag::HARMFUL);
    let tool = if harmful { tools.alembic } else { tools.retort };
    let quality = match (tool, tools.calcinator) {
        (Some(t), Some(c)) if harmful => 2.0 * t + 3.0 * c,
        (Some(t), Some(c)) if both => 2.0 * t + c,
        (Some(t), Some(c)) => 2.0 / 3.0 * (t + c) + 0.5,
        (Some(t), None) if harmful => 1.0 + t,
        (Some(t), None) => if both { t } else { t + 0.5 },
        (None, Some(c)) => if both { c } else { c + 0.5 },
        (None, None) => return value,
    };
    if tool.is_none() || !harmful {
        value + quality
    } else if quality == 0.0 {
        value
    } else {
        value / quality
    }
}

/// The brewer's strength: Alchemy plus a tenth of Intelligence and of Luck. No fatigue term.
#[must_use]
pub fn factor(alchemy: f32, intelligence: f32, luck: f32) -> f32 {
    alchemy + 0.1 * intelligence + 0.1 * luck
}

/// Input of rule `mw.alchemy.potion`.
#[derive(Clone, Copy, Debug)]
pub struct PotionIn<'a> {
    /// [`factor`].
    pub factor: f32,
    pub tools: Tools,
    /// [`shared_effects`].
    pub shared: &'a [EffectUse],
    pub fx: &'a MwEffects,
    pub gmst: &'a MwGmst,
}

/// One effect of the potion, always on the drinker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PotionEffect {
    pub key: EffectUse,
    pub magnitude: u32,
    /// Seconds.
    pub duration: u32,
    /// Its place among the shared effects, by which [`revealed`] shows it.
    pub index: usize,
}

/// What the brew makes. No effects: too weak a brewer, or nothing in common; every try fails.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PotionOut {
    pub effects: Vec<PotionEffect>,
    /// Gold. The tools do not raise it.
    pub value: u32,
}

/// Rule `mw.alchemy.potion`. Nothing without a mortar.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "OpenMW truncates; negatives become 0")]
pub fn potion(i: &PotionIn<'_>) -> PotionOut {
    let Some(mortar) = i.tools.mortar else { return PotionOut::default() };
    let g = i.gmst;
    let x = i.factor * mortar * g.potion_strength_mult;
    let effects = i.shared.iter().enumerate().filter_map(|(index, &key)| {
        let info = i.fx.info(key.effect).filter(|e| e.base_cost > 0.0)?;
        let strength = |without: u32, mult: f32| {
            if info.has(without) { 1.0 } else { apply_tools(info, &i.tools, x / mult / info.base_cost).round() }
        };
        let magnitude = strength(flag::NO_MAGNITUDE, g.potion_t1_mag_mult);
        let duration = strength(flag::NO_DURATION, g.potion_t1_dur_mult);
        (magnitude > 0.0 && duration > 0.0 && magnitude.is_finite() && duration.is_finite())
            .then_some(PotionEffect { key, magnitude: magnitude as u32, duration: duration as u32, index })
    });
    PotionOut { effects: effects.collect(), value: (x * g.alchemy_mod) as u32 }
}

/// Whether one try succeeds: `roll` is 0 to 99. The ingredients are used up either way; the skill is only used by a
/// success.
#[must_use]
#[allow(clippy::cast_precision_loss, reason = "a roll is under 100")]
pub fn brew_one(factor: f32, potion: &PotionOut, roll: u32) -> bool {
    !potion.effects.is_empty() && factor >= roll as f32
}

/// How many of the 100 rolls succeed: the percentage to show. Certain from a factor of 99.
#[must_use]
pub fn chance(factor: f32, potion: &PotionOut) -> u32 {
    (0..100).map(|roll| u32::from(brew_one(factor, potion, roll))).sum() // tunables: const (percent)
}

/// Whether the brewer can tell the shared effect at `index` beforehand: two more for each step of `wort`
/// (`fWortChanceValue`) in Alchemy, eight at most. Display only: the potion has them all.
#[must_use]
#[allow(clippy::cast_precision_loss, reason = "a small index")]
pub fn revealed(index: usize, alchemy: f32, wort: f32) -> bool {
    index < TOLD && alchemy >= wort * (index / 2 + 1) as f32
}

/// How a potion looks: its model and picture, as content paths.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Look {
    pub mesh: String,
    pub icon: String,
}

/// The potion's record: the player's name for it, the ingredients' mean weight, the effects on the drinker, one of
/// `looks`. Its `id` stays empty. `OpenMW` draws one of its six looks per brew; here the potion itself decides
/// ([`look_of`]), so equal brews are equal records and stack.
#[must_use]
#[allow(clippy::cast_precision_loss, reason = "four ingredients at most")]
pub fn potion_record(name: &str, ingredients: &[&Ingredient], potion: &PotionOut, looks: &[Look]) -> Alchemy {
    let weight = ingredients.iter().map(|i| i.data.weight).sum::<f32>() / ingredients.len().max(1) as f32;
    let mut record = Alchemy {
        name: name.to_owned(),
        effects: potion.effects.iter().filter_map(effect_record).collect(),
        data: AlchemyData { weight, value: potion.value, ..AlchemyData::default() },
        ..Alchemy::default()
    };
    if let Some(look) = look_of(&record, looks.len()).and_then(|n| looks.get(n)) {
        record.mesh.clone_from(&look.mesh);
        record.icon.clone_from(&look.icon);
    }
    record
}

fn effect_record(e: &PotionEffect) -> Option<Effect> {
    Some(Effect { duration: e.duration, min_magnitude: e.magnitude, max_magnitude: e.magnitude, ..e.key.entry()? })
}

/// Which of `looks` a potion has: always the same for the same name, weight, value and effects. The arithmetic is
/// spelled out (FNV-1a) because a standard hasher may change between toolchains, and a look with it.
#[must_use]
#[allow(clippy::cast_possible_truncation, reason = "a remainder below `looks`")]
pub fn look_of(potion: &Alchemy, looks: usize) -> Option<usize> {
    let numbers = potion.effects.iter().flat_map(|e| {
        [e.magic_effect as i64, e.skill as i64, e.attribute as i64, i64::from(e.duration), i64::from(e.max_magnitude)]
    });
    let numbers = [i64::from(potion.data.weight.to_bits()), i64::from(potion.data.value)].into_iter().chain(numbers);
    let bytes = potion.name.bytes().chain(numbers.flat_map(i64::to_le_bytes));
    let hash = bytes.fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    hash.checked_rem(looks as u64).map(|n| n as usize)
}

#[cfg(test)]
mod tests;
