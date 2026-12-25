//! How a player comes to a person (`docs/specs/human-creator.md`, "Design (way C)"): they start from somebody, make them a little like a
//! second one, and move single sliders. No words and no order of rows: those are the screen's.

use std::collections::BTreeMap;

use super::Book;
use crate::HumanShape;

/// Whom the shaping starts from.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Start {
    /// The game's own look: no shape at all.
    #[default]
    Own,
    /// Somebody who has a shape already, as they are.
    Now(HumanShape),
    /// This ready person.
    Preset(String),
}

/// What was chosen so far. [`Self::shape`] is what it comes to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shaping {
    /// The pages whose sliders a second person moves.
    mixes: Vec<String>,
    /// How much of the second person there is when one is chosen for the first time.
    first_mix: f32,
    start: Start,
    second: Option<String>,
    /// `None`: there was no second person yet.
    how_much: Option<f32>,
    moved: BTreeMap<String, f32>,
}

impl Shaping {
    #[must_use]
    pub fn new(start: Start, mixes: Vec<String>, first_mix: f32) -> Self {
        Self { mixes, first_mix: share(first_mix), start, ..Self::default() }
    }

    #[must_use]
    pub fn start(&self) -> &Start {
        &self.start
    }

    #[must_use]
    pub fn second(&self) -> Option<&str> {
        self.second.as_deref()
    }

    /// 0 the first person, 1 the second.
    #[must_use]
    pub fn how_much(&self) -> f32 {
        if self.second.is_some() { self.how_much.unwrap_or(0.0) } else { 0.0 }
    }

    /// Another first person starts afresh: no second one, no slider moved.
    pub fn choose(&mut self, start: Start) {
        if self.start != start {
            *self = Self::new(start, std::mem::take(&mut self.mixes), self.first_mix);
        }
    }

    /// A second person, or nobody. The first one ever comes in by the share given to [`Self::new`], so that something is seen.
    pub fn liken(&mut self, second: Option<String>) {
        if second.is_some() {
            self.how_much.get_or_insert(self.first_mix);
        }
        self.second = second;
    }

    /// How much of the second person; a number that is none is not taken.
    pub fn mix(&mut self, how_much: f32) {
        if how_much.is_finite() {
            self.how_much = Some(share(how_much));
        }
    }

    /// The player moves a slider: from now on it stands there, whoever is mixed in. Not taken: one the book does not have, a number that is none.
    pub fn slide(&mut self, book: &Book, slider: &str, to: f32) {
        if to.is_finite() && book.sliders.contains_key(slider) {
            self.moved.insert(slider.to_owned(), within(book, slider, to));
        }
    }

    /// Where a slider stands.
    #[must_use]
    pub fn value(&self, book: &Book, slider: &str) -> f32 {
        self.shape(book).get(slider).unwrap_or(0.0)
    }

    /// The person all of it comes to, each slider within its range; empty for the game's own look and only for it.
    #[must_use]
    pub fn shape(&self, book: &Book) -> HumanShape {
        let preset = |id: &str| book.presets.get(id).map(super::Preset::person).unwrap_or_default();
        let first = match &self.start {
            Start::Own => return HumanShape::default(),
            Start::Now(shape) => shape.finite(),
            Start::Preset(id) => preset(id),
        };
        let mut out = first.clone();
        if let Some(second) = &self.second {
            let mixed = first.mix(&preset(second), self.how_much());
            for (name, slider) in &book.sliders {
                if self.mixes.contains(&slider.page)
                    && let Some(weight) = mixed.get(name)
                {
                    out.set(name, weight);
                }
            }
        }
        for (name, weight) in &self.moved {
            out.set(name, *weight);
        }
        for (name, weight) in &mut out.0 {
            *weight = within(book, name, *weight);
        }
        // An average person has no weights, and is somebody all the same.
        if out.0.is_empty()
            && let Some(name) = book.sliders.keys().next()
        {
            out.set(name, 0.0);
        }
        out
    }
}

fn share(t: f32) -> f32 {
    if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 }
}

/// `weight` in the slider's range; a name that is no slider (a shape of the model) keeps its own.
fn within(book: &Book, slider: &str, weight: f32) -> f32 {
    book.sliders.get(slider).map_or(weight, |s| weight.max(s.range.0).min(s.range.1))
}

#[cfg(test)]
#[expect(clippy::float_cmp, reason = "exact values: which number is taken")]
mod tests {
    use super::super::{Preset, Slider};
    use super::*;

    fn book() -> Book {
        let slider = |page: &str| Slider { page: page.into(), changes: BTreeMap::new(), holds: Vec::new(), uses: Vec::new(), range: (-2.0, 2.0) };
        let person = |weights: &[(&str, f32)]| Preset { weights: weights.iter().map(|(n, w)| ((*n).to_owned(), *w)).collect() };
        Book {
            sliders: [("reach", "limbs"), ("brow", "mask"), ("snout", "mask")].map(|(n, p)| (n.to_owned(), slider(p))).into(),
            presets: [("heron", person(&[("reach", 2.0), ("snout", 1.0), ("feather", 5.0)])), ("badger", person(&[("reach", -1.0), ("brow", 1.0), ("snout", 9.0)])), ("plain", person(&[]))]
                .map(|(n, p)| (n.to_owned(), p))
                .into(),
            ..Book::default()
        }
    }

    fn heron() -> Shaping {
        Shaping::new(Start::Preset("heron".into()), vec!["mask".into()], 0.5)
    }

    #[test]
    fn a_second_person_moves_only_the_mixed_pages_and_never_a_moved_slider() {
        let b = book();
        let mut s = heron();
        assert_eq!((s.value(&b, "reach"), s.value(&b, "feather"), s.how_much()), (2.0, 5.0, 0.0));
        s.liken(Some("badger".into()));
        assert_eq!((s.how_much(), s.value(&b, "reach"), s.value(&b, "brow")), (0.5, 2.0, 0.5), "the share it starts with, the limbs stay");
        assert_eq!(s.value(&b, "snout"), 2.0, "within its range");
        s.slide(&b, "brow", -1.0);
        s.mix(1.0);
        assert_eq!((s.value(&b, "brow"), s.value(&b, "feather")), (-1.0, 5.0));
        s.liken(None);
        assert_eq!((s.how_much(), s.value(&b, "snout"), s.value(&b, "brow")), (0.0, 1.0, -1.0));
        s.liken(Some("badger".into()));
        assert_eq!(s.how_much(), 1.0, "only the first time by itself");
    }

    #[test]
    fn another_first_person_starts_afresh_and_the_same_one_changes_nothing() {
        let b = book();
        let mut s = heron();
        s.liken(Some("badger".into()));
        s.slide(&b, "reach", 0.5);
        let before = s.clone();
        s.choose(Start::Preset("heron".into()));
        assert_eq!(s, before);
        s.choose(Start::Preset("badger".into()));
        assert_eq!(s, Shaping::new(Start::Preset("badger".into()), vec!["mask".into()], 0.5));
    }

    #[test]
    fn only_the_games_own_look_has_no_shape() {
        let b = book();
        let mut s = Shaping::default();
        s.slide(&b, "reach", 1.0);
        assert_eq!(s.shape(&b), HumanShape::default());
        s.choose(Start::Preset("plain".into()));
        assert!(!s.shape(&b).0.is_empty(), "an average person is somebody");
        let now = HumanShape(vec![("brow".into(), 1.5), ("body_017".into(), -4.0)]);
        s.choose(Start::Now(now.clone()));
        assert_eq!(s.shape(&b), now, "as they are");
        s.slide(&b, "nobody knows it", 1.0);
        s.slide(&b, "brow", f32::NAN);
        s.mix(f32::NAN);
        assert_eq!(s.shape(&b), now);
        s.slide(&b, "brow", 7.0);
        assert_eq!(s.value(&b, "brow"), 2.0);
    }
}
