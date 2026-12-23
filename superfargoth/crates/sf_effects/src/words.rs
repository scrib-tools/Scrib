//! Spells as sentences of words (magic.md "Way B"): the grammar and [`compile`], which makes [`SourceDef`]s of a sentence
//! at load, on a live edit and when a player makes a spell; never at a cast.
//!
//! ```text
//! sentence = travels  changes*  part+          changes right after `travels` apply to every part
//! part     = does  changes*
//!          | then  changes*  sentence          released by the trigger; nothing follows it
//! ```

use std::collections::BTreeMap;

use sf_records::RecordId;

use crate::active::SourceClass;
use crate::book::SourceDef;
use crate::casting::{Casting, stagger};
use crate::data::{MagicIssue, Quantity, SPELL_RECORD, Shape, SpellData, Word, WordData};
use crate::def::{EffectKey, EffectTable, Tag};
use crate::facts::Conditions;
use crate::op::{EffectEntry, Range};
use crate::settings::Limits;
use crate::trigger::Trigger;

/// The words content defines.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Words(BTreeMap<RecordId, WordData>);

impl Words {
    pub fn insert(&mut self, id: RecordId, word: WordData) {
        self.0.insert(id, word);
    }

    #[must_use]
    pub fn get(&self, id: &RecordId) -> Option<&WordData> {
        self.0.get(id)
    }

    /// By id.
    pub fn iter(&self) -> impl Iterator<Item = (&RecordId, &WordData)> {
        self.0.iter()
    }
}

/// A word where it stands.
#[derive(Clone, Copy)]
struct Placed<'a> {
    /// Its place in the spell, from 1.
    at: usize,
    id: &'a str,
    data: &'a WordData,
    /// How strong it is: 1, and less with each repeat in its sentence.
    share: f32,
}

/// A `does` or `then` word and the changes behind it.
struct Part<'a> {
    word: Placed<'a>,
    changes: Vec<Placed<'a>>,
}

/// The sources of `spell`: itself, then the sentences it releases (`<id>/then`, `<id>/then/then`).
///
/// # Errors
/// What is wrong with the sentence, naming the word and the cure.
pub fn compile(id: &RecordId, spell: &SpellData, words: &Words, effects: &EffectTable, limits: &Limits) -> Result<Vec<SourceDef>, MagicIssue> {
    sources(id, spell, words, effects, limits)
        .map_err(|message| MagicIssue { kind: SPELL_RECORD, id: id.clone(), message, by: String::new() })
}

fn sources(id: &RecordId, spell: &SpellData, words: &Words, effects: &EffectTable, limits: &Limits) -> Result<Vec<SourceDef>, String> {
    let mut placed = Vec::new();
    // How often each word stood already in its sentence, which starts at the word that travels.
    let mut used: BTreeMap<RecordId, i32> = BTreeMap::new();
    for (i, word) in spell.words.iter().enumerate() {
        let at = i + 1;
        let data = words.get(&RecordId::new(word)).ok_or_else(|| format!("word {at} `{word}` is not defined"))?;
        if matches!(data.word, Word::Travels { .. }) {
            used.clear();
        }
        let before = used.entry(RecordId::new(word)).or_default();
        placed.push(Placed { at, id: word, data, share: limits.repeat_share.powi(*before) });
        *before += 1;
    }
    if placed.len() > limits.max {
        return Err(format!("has {} words, at most {}", placed.len(), limits.max));
    }
    let mut out = Vec::new();
    let cost = sentence(id, &placed, effects, limits, 0, &mut out)?;
    let main = &mut out[0];
    main.cost = Some(spell.cost.unwrap_or(cost));
    main.cost_of.clone_from(&spell.cost_of);
    main.skill.clone_from(&spell.skill);
    main.cooldown = ticks(spell.cooldown_s, limits.dt);
    if let Some(casting) = spell.casting {
        main.casting = Some(casting);
    }
    main.casting = main.casting.map(|c| wound_up(c, &placed));
    add_tags(main, &spell.tags);
    Ok(out)
}

/// One sentence into `out` (and what it releases behind it); its full cost.
fn sentence(id: &RecordId, words: &[Placed<'_>], effects: &EffectTable, limits: &Limits, depth: usize, out: &mut Vec<SourceDef>) -> Result<f32, String> {
    let Some(first) = words.first() else { return Err("has no words; a sentence starts with a word that says how it travels".to_owned()) };
    let Word::Travels { shape, casting } = &first.data.word else {
        return Err(format!("word {} `{}` does not travel; a sentence starts with a word that says how it travels", first.at, first.id));
    };
    // A sentence ends with the one its `then` word releases.
    let own = words.iter().position(|w| matches!(w.data.word, Word::Then { .. })).map_or(words.len(), |then| {
        then + 1 + words[then + 1..].iter().take_while(|w| matches!(w.data.word, Word::Changes { .. })).count()
    });
    let (words, released) = words.split_at(own);
    let (all, parts) = parts(words)?;
    if parts.is_empty() {
        return Err(format!("nothing behind word {} `{}` does anything", first.at, first.id));
    }
    let (range, travel) = match shape {
        Shape::OnSelf => (Range::OnSelf, None),
        Shape::Touch => (Range::Touch, None),
        Shape::Bolt(projectile) => (Range::Target, Some(RecordId::new(projectile))),
    };
    let slot = out.len();
    let mut source = SourceDef::new(id.as_str(), SourceClass::Cast, <_>::default());
    (source.travel, source.casting) = (travel, Some(casting.unwrap_or_default()));
    for w in words {
        add_tags(&mut source, &w.data.tags);
    }
    out.push(source);
    let (mut sum, mut behind) = (first.data.cost, 0.0);
    for part in &parts {
        let changes: Vec<Placed<'_>> = all.iter().chain(&part.changes).copied().collect();
        let (word, data) = (part.word, part.word.data);
        let of = |quantity, base| changed(quantity, base, &changes);
        let (effect, arg, magnitude, duration, area) = match &data.word {
            Word::Does { effect, arg, magnitude: (low, high), duration_s, area_m } => {
                let strong = |m| of(Quantity::Magnitude, m) * word.share;
                (effect, arg.clone(), (strong(*low), strong(*high)), *duration_s, *area_m)
            }
            Word::Then { effect, duration_s, on, to, when, chance, cooldown_s } => {
                if depth >= limits.max_then {
                    return Err(format!("word {} `{}` releases a sentence {} deep, at most {}", word.at, word.id, depth + 1, limits.max_then));
                }
                if released.is_empty() {
                    return Err(format!("nothing follows word {} `{}`, which releases the sentence behind it", word.at, word.id));
                }
                let then = RecordId::new(&format!("{id}/then"));
                behind = sentence(&then, released, effects, limits, depth + 1, out)?;
                out[slot].triggers.push(Trigger {
                    on: *on,
                    while_running: Some(EffectKey::new(effect)),
                    when: Conditions::parse(when, None).map_err(|e| format!("word {} `{}`: when{e}", word.at, word.id))?,
                    chance: *chance,
                    cooldown: ticks(*cooldown_s, limits.dt),
                    to: *to,
                    then,
                });
                (effect, None, (0.0, 0.0), *duration_s, 0.0)
            }
            Word::Travels { .. } | Word::Changes { .. } => continue,
        };
        let effect = EffectKey::new(effect);
        let def = effects.get(&effect).ok_or_else(|| format!("word {} `{}`: effect `{effect}` is not defined", word.at, word.id))?;
        fits(word, &changes, &def.tags)?;
        let entry = EffectEntry { effect, arg, range, area: of(Quantity::Area, area), duration: of(Quantity::Duration, duration), magnitude };
        if matches!(data.word, Word::Then { .. }) && entry.duration <= 0.0 {
            return Err(format!("word {} `{}` waits for 0 seconds after its changes; it needs more", word.at, word.id));
        }
        out[slot].effects.push(entry);
        let plain = data.cost * data.cost_times;
        let price = (data.cost + changes.iter().map(|c| c.data.cost).sum::<f32>()) * data.cost_times * changes.iter().map(|c| c.data.cost_times).product::<f32>();
        sum += price.max(plain * limits.min_cost_share);
        let entry = &out[slot].effects[out[slot].effects.len() - 1];
        if ![entry.magnitude.0, entry.magnitude.1, entry.duration, entry.area, sum].iter().all(|v| v.is_finite()) {
            return Err(format!("word {} `{}` and its changes come to numbers without end; make them smaller", word.at, word.id));
        }
    }
    // The released sentence is priced by its own way of travel.
    let cost = first.data.cost_times * sum + behind;
    out[slot].cost = Some(cost);
    Ok(cost)
}

/// The words of one sentence behind the first: the changes for every part, and the parts.
#[allow(clippy::type_complexity, reason = "one caller")]
fn parts<'a>(words: &[Placed<'a>]) -> Result<(Vec<Placed<'a>>, Vec<Part<'a>>), String> {
    let (mut all, mut parts) = (Vec::new(), Vec::<Part<'a>>::new());
    for &word in words {
        let total = words.iter().filter(|w| w.id.eq_ignore_ascii_case(word.id)).count();
        if total > usize::from(word.data.max) {
            return Err(format!("`{}` is used {total} times, at most {}", word.id, word.data.max));
        }
        match &word.data.word {
            Word::Travels { .. } if word.at == words[0].at => {}
            Word::Travels { .. } => return Err(format!("word {} `{}` travels, but only the first word of a sentence does", word.at, word.id)),
            Word::Changes { .. } => parts.last_mut().map_or(&mut all, |p| &mut p.changes).push(word),
            Word::Does { .. } | Word::Then { .. } => parts.push(Part { word, changes: Vec::new() }),
        }
    }
    Ok((all, parts))
}

/// `(base + sum of plus) x product of times`, each change as strong as its share; never below 0.
fn changed(quantity: Quantity, base: f32, changes: &[Placed<'_>]) -> f32 {
    let (mut plus, mut times) = (0.0, 1.0);
    for word in changes {
        let Word::Changes { what, .. } = &word.data.word else { continue };
        for change in what.iter().filter(|c| c.of == quantity) {
            plus += change.plus * word.share;
            times *= 1.0 + (change.times - 1.0) * word.share;
        }
    }
    ((base + plus) * times).max(0.0)
}

/// The casting with what the spell's words do to its wind-up; an instant one becomes a wind-up when they give it one.
fn wound_up(casting: Casting, words: &[Placed<'_>]) -> Casting {
    let of = |base| changed(Quantity::WindUp, base, words);
    match casting {
        Casting::Instant if of(0.0) > 0.0 => Casting::WindUp { seconds: of(0.0), breaks: stagger() },
        Casting::Instant => casting,
        Casting::WindUp { seconds, breaks } => Casting::WindUp { seconds: of(seconds), breaks },
        Casting::Held { wind_up_s, every_s, longest_s, breaks } => Casting::Held { wind_up_s: of(wind_up_s), every_s, longest_s, breaks },
    }
}

fn fits(word: Placed<'_>, changes: &[Placed<'_>], effect_tags: &[Tag]) -> Result<(), String> {
    let mut has: Vec<&Tag> = word.data.tags.iter().collect();
    has.extend(effect_tags.iter().filter(|t| !word.data.tags.contains(t)));
    for change in changes {
        let Word::Changes { fits, .. } = &change.data.word else { continue };
        if !fits.is_empty() && !fits.iter().any(|f| has.iter().any(|t| f.covers(t))) {
            let list = |tags: &[&Tag]| tags.iter().map(|t| t.as_str()).collect::<Vec<_>>().join(", ");
            let wants = list(&fits.iter().collect::<Vec<_>>());
            return Err(format!("word {} `{}` fits [{wants}], but `{}` has [{}]", change.at, change.id, word.id, list(&has)));
        }
    }
    Ok(())
}

fn add_tags(source: &mut SourceDef, tags: &[Tag]) {
    for tag in tags {
        if !source.tags.contains(tag) {
            source.tags.push(tag.clone());
        }
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "saturating float-to-int cast")]
fn ticks(seconds: f32, dt: f32) -> u32 {
    if dt > 0.0 { (seconds / dt).round() as u32 } else { 0 }
}
