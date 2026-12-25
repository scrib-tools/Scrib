//! A spell while it is put together (magic.md "Making a spell"): words go in and out, each step judged by the grammar of
//! [`crate::words`]. A draft may be unfinished, never wrong in a way no further word can cure.

use sf_records::RecordId;

use crate::book::SourceDef;
use crate::data::{SpellData, Word, WordData};
use crate::def::EffectTable;
use crate::settings::Limits;
use crate::words::{At, SentenceError, Words, sources};

/// What a draft is judged against.
#[derive(Clone, Copy, Debug)]
pub struct Grammar<'a> {
    pub words: &'a Words,
    pub effects: &'a EffectTable,
    pub limits: &'a Limits,
}

/// The words so far, in order. For a save or a message: words that came from elsewhere are judged by [`SpellDraft::sources`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpellDraft(Vec<RecordId>);

impl SpellDraft {
    #[must_use]
    pub fn new(words: Vec<RecordId>) -> Self {
        Self(words)
    }

    #[must_use]
    pub fn words(&self) -> &[RecordId] {
        &self.0
    }

    /// `word` goes where it belongs: one that says how the spell travels or is cast takes the place of the one there, every other goes
    /// behind the last. Behind a word that waits for something, one that travels starts the sentence it releases.
    ///
    /// # Errors
    /// Why it does not fit; the draft stays as it was.
    pub fn add(&mut self, word: &RecordId, g: Grammar) -> Result<(), SentenceError> {
        *self = self.with(word, g)?;
        Ok(())
    }

    /// Whether `word` can be added now.
    ///
    /// # Errors
    /// As [`SpellDraft::add`].
    pub fn offer(&self, word: &RecordId, g: Grammar) -> Result<(), SentenceError> {
        self.with(word, g).map(|_| ())
    }

    /// The word at `at` (from 0) goes, with what means nothing without it: the changes right behind one that does something, the
    /// sentence behind one that waits, everything behind one that travels.
    pub fn remove(&mut self, at: usize, words: &Words) {
        let Some(gone) = self.0.get(at) else { return };
        let word = |id: &RecordId| words.get(id).map(|w| &w.word);
        let changes = self.0[at + 1..].iter().take_while(|w| matches!(word(w), Some(Word::Changes { .. }))).count();
        let end = match word(gone) {
            Some(Word::Travels { .. } | Word::Then { .. }) => self.0.len(),
            Some(Word::Does { .. }) => at + 1 + changes,
            _ => at + 1,
        };
        self.0.drain(at..end);
    }

    /// The sources the draft compiles to, under `id`.
    ///
    /// # Errors
    /// What is missing or wrong.
    pub fn sources(&self, id: &RecordId, g: Grammar) -> Result<Vec<SourceDef>, SentenceError> {
        sources(id, &self.spell(""), g.words, g.effects, g.limits)
    }

    /// What each word added to the cost, in order; together the whole. A word whose sentence is not finished at its place adds nothing,
    /// the one that finishes it adds both.
    #[must_use]
    pub fn prices(&self, g: Grammar) -> Vec<f32> {
        let id = RecordId::new("draft");
        let mut before = 0.0;
        (1..=self.0.len())
            .map(|n| {
                let now = Self(self.0[..n].to_vec()).sources(&id, g).ok().and_then(|s| s.first()?.cost).unwrap_or(before);
                now - std::mem::replace(&mut before, now)
            })
            .collect()
    }

    /// The record to keep: the sentence, never its numbers, so that a changed word changes the spell.
    #[must_use]
    pub fn spell(&self, title: &str) -> SpellData {
        SpellData {
            title: title.to_owned(),
            words: self.0.iter().map(ToString::to_string).collect(),
            casting: None,
            cost: None,
            cost_of: None,
            skill: None,
            cooldown_s: 0.0,
            tags: Vec::new(),
        }
    }

    fn with(&self, word: &RecordId, g: Grammar) -> Result<Self, SentenceError> {
        let is = |w: &RecordId, kind: fn(&Word) -> bool| g.words.get(w).is_some_and(|w: &WordData| kind(&w.word));
        let (travels, casts): (fn(&Word) -> bool, fn(&Word) -> bool) = (|w| matches!(w, Word::Travels { .. }), |w| matches!(w, Word::Casts { .. }));
        let mut words = self.0.clone();
        if is(word, travels) {
            let last = words.iter().rposition(|w| is(w, travels));
            let waits = words.iter().rposition(|w| is(w, |w| matches!(w, Word::Then { .. })));
            match last {
                Some(at) if waits.is_none_or(|w| w < at) => words[at] = word.clone(),
                _ => words.push(word.clone()),
            }
        } else if is(word, casts) && !words.is_empty() {
            if words.get(1).is_some_and(|w| is(w, casts)) {
                words[1] = word.clone();
            } else {
                words.insert(1, word.clone());
            }
        } else {
            words.push(word.clone());
        }
        judged(&words, g)?;
        Ok(Self(words))
    }
}

/// Fine as it is, or once more words follow.
fn judged(words: &[RecordId], g: Grammar) -> Result<(), SentenceError> {
    // A change needs something that does: right behind the first word it would only wait for one.
    let waits_for = |w: &RecordId| g.words.get(w).is_some_and(|w| matches!(w.word, Word::Changes { .. }));
    match SpellDraft(words.to_vec()).sources(&RecordId::new("draft"), g) {
        Err(SentenceError::DoesNothing(_)) if words.last().is_some_and(waits_for) => {
            Err(SentenceError::DoesNothing(At { at: words.len(), word: words[words.len() - 1].to_string() }))
        }
        Err(e) if !e.is_unfinished() => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
#[path = "tests_draft.rs"]
mod tests;
