//! Spellmaking (crafting-adapter.md "Spellmaking"): the effects a player can put in a spell ([`known_effects`]), the
//! draft and its limits ([`add_effect`], [`change`]), what it costs to cast and to have made ([`spell_cost`],
//! [`price_base`]), why it can't be made ([`refusal`]) and the spell's record ([`spell_record`]).
//!
//! Ported from `OpenMW` `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f`, `apps/openmw/mwgui/spellcreationdialog.cpp`: a new
//! entry 125-172, the range button 278-310, the magnitude sliders 342-371, `onBuyButtonClicked` 625-672,
//! `notifyEffectsChanged` 694-735, `startEditing` 773-844, the ninth effect 885, one effect twice 904-929; the cost per
//! effect is `mw_effects::EffectCostMethod::PlayerSpell`. Differences: an effect that can't be cast at any range is not
//! offered (there: it is, and lands on target), and a name of blanks only is no name.

use mw_effects::{EffectCostMethod, MwEffectGmst, MwEffectInfo, MwEffects, effect_cost_by, flag};
use mw_stats::MwGmst;
use std::ops::RangeInclusive;
use tes3::esp::{Effect, EffectRange, Spell, SpellData, SpellFlags, SpellType};

use crate::alchemy::{EffectArg, EffectUse};

/// The most effects of one spell.
pub const MAX_EFFECTS: usize = 8; // tunables: const (Morrowind's rule)
/// What a magnitude can be set to.
pub const MAGNITUDE: RangeInclusive<u32> = 1..=100; // tunables: const (Morrowind's rule)
/// What a duration can be set to, in seconds.
pub const DURATION: RangeInclusive<u32> = 1..=1440; // tunables: const (Morrowind's rule)
/// What an area can be set to, in feet.
pub const AREA: RangeInclusive<u32> = 0..=50; // tunables: const (Morrowind's rule)

/// The ranges in the order the button goes through them.
const RANGES: [EffectRange; 3] = [EffectRange::OnSelf, EffectRange::OnTouch, EffectRange::OnTarget];

/// The MGEF index and info of an entry's effect, if the content has it.
fn info_of<'a>(fx: &'a MwEffects, e: &Effect) -> Option<(usize, &'a MwEffectInfo)> {
    let index = usize::try_from(e.magic_effect as i16).ok()?;
    Some((index, fx.info(index).filter(|i| i.has_record)?))
}

/// The effects (MGEF indices) a player who knows `spells` can use: those of the spells proper (no powers, abilities or
/// diseases) that Morrowind allows in spellmaking, each once, by `name`.
#[must_use]
pub fn known_effects<'a>(fx: &MwEffects, spells: impl IntoIterator<Item = &'a Spell>, name: impl Fn(usize) -> String) -> Vec<usize> {
    let mut known = Vec::new();
    for spell in spells.into_iter().filter(|s| s.data.spell_type == SpellType::Spell) {
        for (index, info) in spell.effects.iter().filter_map(|e| info_of(fx, e)) {
            if info.has(flag::ALLOW_SPELLMAKING) && first_range(info).is_some() && !known.contains(&index) {
                known.push(index);
            }
        }
    }
    known.sort_by_cached_key(|i| (name(*i).to_lowercase(), *i));
    known
}

fn allowed(info: &MwEffectInfo, range: EffectRange) -> bool {
    let ranges = info.ranges();
    match range {
        EffectRange::OnSelf => ranges.on_self,
        EffectRange::OnTouch => ranges.touch,
        EffectRange::OnTarget => ranges.target,
    }
}

fn first_range(info: &MwEffectInfo) -> Option<EffectRange> {
    RANGES.into_iter().find(|r| allowed(info, *r))
}

/// The range `steps` after `range` (before it when negative) among those the effect allows, round and round; `range`
/// itself when it is the only one.
#[must_use]
pub fn next_range(info: &MwEffectInfo, range: EffectRange, steps: isize) -> EffectRange {
    let ranges: Vec<EffectRange> = RANGES.into_iter().filter(|r| allowed(info, *r)).collect();
    let (Some(at), Ok(count)) = (ranges.iter().position(|r| *r == range), isize::try_from(ranges.len())) else { return range };
    let to = (at.cast_signed() + steps).rem_euclid(count);
    ranges[to.cast_unsigned()]
}

/// Why an effect can't join the draft.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddRefusal {
    /// [`MAX_EFFECTS`] are in it (`sNotifyMessage28`).
    Full,
    /// It is in it, and takes no skill or attribute (`sOnetypeEffectMessage`).
    Twice,
    /// Not an effect spellmaking has, or the skill or attribute it needs is missing.
    NotOffered,
}

/// Puts an effect at the end of `draft`: the first range it allows of self, touch and target, magnitude 1, one second,
/// no area. Its place in the draft. One that takes a skill or an attribute may be in it more than once.
pub fn add_effect(fx: &MwEffects, draft: &mut Vec<Effect>, new: EffectUse) -> Result<usize, AddRefusal> {
    if draft.len() >= MAX_EFFECTS {
        return Err(AddRefusal::Full);
    }
    let info = fx.info(new.effect).filter(|i| i.has_record && i.has(flag::ALLOW_SPELLMAKING)).ok_or(AddRefusal::NotOffered)?;
    let fits = match new.arg {
        EffectArg::Skill(_) => info.has(flag::TARGET_SKILL),
        EffectArg::Attribute(_) => !info.has(flag::TARGET_SKILL) && info.has(flag::TARGET_ATTRIBUTE),
        EffectArg::None => !info.has(flag::TARGET_SKILL) && !info.has(flag::TARGET_ATTRIBUTE),
    };
    let (true, Some(range), Some(entry)) = (fits, first_range(info), new.entry()) else { return Err(AddRefusal::NotOffered) };
    if new.arg == EffectArg::None && draft.iter().any(|e| e.magic_effect == entry.magic_effect) {
        return Err(AddRefusal::Twice);
    }
    draft.push(Effect {
        range,
        area: *AREA.start(),
        duration: *DURATION.start(),
        min_magnitude: *MAGNITUDE.start(),
        max_magnitude: *MAGNITUDE.start(),
        ..entry
    });
    Ok(draft.len() - 1)
}

/// Which numbers of an entry mean anything, so which the player is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    pub magnitude: bool,
    pub duration: bool,
    pub area: bool,
}

/// What an effect cast at `range` is asked for.
#[must_use]
pub fn asked(info: &MwEffectInfo, range: EffectRange) -> Asked {
    Asked {
        magnitude: !info.has(flag::NO_MAGNITUDE),
        duration: !info.has(flag::NO_DURATION),
        area: range != EffectRange::OnSelf,
    }
}

/// A new value for one entry of the draft.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Range(EffectRange),
    /// The lowest magnitude; the highest goes up with it.
    Lowest(u32),
    /// The highest magnitude; it stops at the lowest.
    Highest(u32),
    Duration(u32),
    Area(u32),
}

/// Changes an entry, kept within the limits. A range the effect does not allow and a number it is not [`asked`] for
/// change nothing; on self there is no area.
pub fn change(info: &MwEffectInfo, entry: &mut Effect, change: Change) {
    let within = |v: u32, limits: &RangeInclusive<u32>| v.clamp(*limits.start(), *limits.end());
    let asked = asked(info, entry.range);
    match change {
        Change::Range(range) if allowed(info, range) => {
            entry.range = range;
            if range == EffectRange::OnSelf {
                entry.area = *AREA.start();
            }
        }
        Change::Lowest(v) if asked.magnitude => {
            entry.min_magnitude = within(v, &MAGNITUDE);
            entry.max_magnitude = entry.max_magnitude.max(entry.min_magnitude);
        }
        Change::Highest(v) if asked.magnitude => entry.max_magnitude = within(v, &MAGNITUDE).max(entry.min_magnitude),
        Change::Duration(v) if asked.duration => entry.duration = within(v, &DURATION),
        Change::Area(v) if asked.area => entry.area = within(v, &AREA),
        _ => {}
    }
}

/// What the draft costs to cast, not yet cut to a whole number ([`spell_record`] cuts it). Each effect costs at least
/// 1; one at target multiplies the *whole* total so far by 1.5, so the order counts.
#[must_use]
pub fn spell_cost(fx: &MwEffects, gmst: &MwEffectGmst, draft: &[Effect]) -> f32 {
    let mut total = 0.0;
    for e in draft {
        let Some((_, info)) = info_of(fx, e) else { continue };
        total += effect_cost_by(EffectCostMethod::PlayerSpell, info, e, gmst).max(1.0);
        if e.range == EffectRange::OnTarget {
            total *= 1.5;
        }
    }
    total
}

/// What a spell of [`spell_cost`] `cost` is worth to its maker, before haggling (`mw_rpg::barter_offer`).
#[must_use]
#[allow(clippy::cast_possible_truncation, reason = "OpenMW's int(...) truncates toward zero, as `as` does")]
pub fn price_base(gmst: &MwGmst, cost: f32) -> i32 {
    ((cost * gmst.spell_making_value_mult) as i32).max(1)
}

/// Why a spell can't be made, in the order the player is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// `sNotifyMessage30`.
    NoEffects,
    /// `sNotifyMessage10`.
    NoName,
    /// It would cost nothing to cast (`sEnchantmentMenu8`).
    NoCost,
    /// `sNotifyMessage18`.
    TooLittleGold,
}

/// Whether the draft can be made: `cost` from [`spell_cost`], `price` after haggling, `gold` what the player has.
#[must_use]
pub fn refusal(draft: &[Effect], name: &str, cost: f32, price: i32, gold: i32) -> Option<Refusal> {
    if draft.is_empty() {
        Some(Refusal::NoEffects)
    } else if name.trim().is_empty() {
        Some(Refusal::NoName)
    } else if cost < 1.0 {
        Some(Refusal::NoCost)
    } else if price > gold {
        Some(Refusal::TooLittleGold)
    } else {
        None
    }
}

/// The draft as a record: a spell proper that costs `cost` cut to a whole number. Its `id` stays empty.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "OpenMW's int(...); no cost is negative")]
pub fn spell_record(name: &str, draft: &[Effect], cost: f32) -> Spell {
    Spell {
        name: name.trim().to_owned(),
        effects: draft.to_vec(),
        data: SpellData { spell_type: SpellType::Spell, cost: cost as u32, flags: SpellFlags::empty() },
        ..Spell::default()
    }
}

#[cfg(test)]
mod tests;
