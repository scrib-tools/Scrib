//! Spells put together word by word (magic.md "Making a spell"), and ways of casting as words.

// Exact float assertions are the point (CONTRIBUTING "Tests": logic and data are exact).
#![allow(clippy::float_cmp)]

use sf_records::RecordId;

use super::{Grammar, SpellDraft};
use crate::tests_words::{CONTENT, built, source};
use crate::{At, Breaks, Casting, EffectTable, Limits, MagicTables, SentenceError, SourceDef};

const WAYS: &str = r#"[
  define(kind: "sf.effects.word", id: "gathered", value: (word: Casts(casting: WindUp(seconds: 1.0), what: [(of: Magnitude, times: 2.0)]), cost_times: 1.5)),
  define(kind: "sf.effects.word", id: "held", value: (word: Casts(casting: Held(every_s: 0.5, longest_s: 4.0), what: [(of: Magnitude, times: 0.5)]), cost_times: 0.5)),
  define(kind: "sf.effects.spell", id: "slow_dart", value: (words: ["bolt", "gathered", "flame"])),
]"#;

struct Desk {
    tables: MagicTables,
    effects: EffectTable,
    limits: Limits,
}

impl Desk {
    fn new() -> Self {
        let limits = Limits::default();
        let (tables, issues) = built(&[CONTENT, WAYS], &limits);
        assert_eq!(issues, Vec::<String>::new());
        Self { effects: EffectTable::new(tables.effects.clone()).unwrap(), tables, limits }
    }

    fn grammar(&self) -> Grammar<'_> {
        Grammar { words: &self.tables.words, effects: &self.effects, limits: &self.limits }
    }

    /// The draft these words make, added one by one.
    fn draft(&self, words: &str) -> SpellDraft {
        let mut draft = SpellDraft::default();
        for word in words.split_whitespace() {
            draft.add(&RecordId::new(word), self.grammar()).unwrap_or_else(|e| panic!("{word}: {e}"));
        }
        draft
    }

    fn made(&self, draft: &SpellDraft) -> Result<SourceDef, SentenceError> {
        draft.sources(&RecordId::new("made"), self.grammar()).map(|mut s| s.remove(0))
    }
}

fn read(draft: &SpellDraft) -> String {
    draft.words().iter().map(RecordId::as_str).collect::<Vec<_>>().join(" ")
}

fn at(at: usize, word: &str) -> At {
    At { at, word: word.into() }
}

#[test]
fn a_way_of_casting_is_a_word_that_changes_every_part_and_the_price() {
    let desk = Desk::new();
    let slow = source(&desk.tables, "slow_dart");
    assert_eq!(slow.casting, Some(Casting::WindUp { seconds: 1.0, breaks: Breaks::Stagger }));
    // 1.5 for the bolt x 6 for the flame x 1.5 for the way.
    assert_eq!((slow.effects[0].magnitude, slow.cost), ((16.0, 24.0), Some(13.5)));
    let held = desk.made(&desk.draft("bolt held flame")).unwrap();
    assert!(matches!(held.casting, Some(Casting::Held { .. })));
    assert_eq!((held.effects[0].magnitude, held.cost), ((4.0, 6.0), Some(4.5)));
}

#[test]
fn a_way_of_casting_stands_once_behind_the_first_word_and_not_beside_the_records_own() {
    let bad = r#"[
      define(kind: "sf.effects.spell", id: "late", value: (words: ["bolt", "flame", "gathered"])),
      define(kind: "sf.effects.spell", id: "both", value: (words: ["bolt", "gathered", "flame"], casting: Instant)),
      define(kind: "sf.effects.spell", id: "released", value: (words: ["self", "when_struck", "touch", "held", "flame"])),
    ]"#;
    let (_, issues) = built(&[CONTENT, WAYS, bad], &Limits::default());
    assert_eq!(issues, [
        "sf.effects.spell `late`: word 3 `gathered` says how the spell is cast; it stands right behind the first word of the spell, once (mod2)",
        "sf.effects.spell `both`: word 2 `gathered` says how the spell is cast, and so does `casting`; leave one out (mod2)",
        "sf.effects.spell `released`: word 4 `held` says how the spell is cast; it stands right behind the first word of the spell, once (mod2)",
    ]);
}

#[test]
fn a_draft_is_the_spell_its_record_gives() {
    let desk = Desk::new();
    let mut made = desk.made(&desk.draft("bolt flame stronger stronger wide")).unwrap();
    let shipped = source(&desk.tables, "great_ember");
    (made.id, made.casting) = (shipped.id.clone(), shipped.casting);
    assert_eq!(made, *shipped);
    assert_eq!(desk.draft("bolt flame").spell("Mine").words, ["bolt", "flame"]);
}

#[test]
fn a_word_that_does_not_fit_says_why_and_changes_nothing() {
    let desk = Desk::new();
    let refused = |draft: &str, word: &str| {
        let mut d = desk.draft(draft);
        let why = d.add(&RecordId::new(word), desk.grammar()).unwrap_err();
        assert_eq!(read(&d), draft);
        assert_eq!(d.offer(&RecordId::new(word), desk.grammar()), Err(why.clone()));
        why
    };
    assert_eq!(refused("", "flame"), SentenceError::NotFirst(at(1, "flame")));
    assert_eq!(refused("bolt", "stronger"), SentenceError::DoesNothing(at(2, "stronger")));
    assert!(matches!(refused("bolt flame", "longer"), SentenceError::Unfit { .. }));
    assert_eq!(refused("bolt flame wide", "wide"), SentenceError::TooOften { word: "wide".into(), times: 2, max: 1 });
    assert_eq!(refused("bolt flame flame flame stronger stronger stronger wide", "mend"), SentenceError::TooLong { has: 9, max: 8 });
    assert_eq!(refused("self", "lost"), SentenceError::Unknown(at(2, "lost")));
}

#[test]
fn unfinished_is_not_wrong_but_no_spell() {
    let desk = Desk::new();
    for draft in ["", "bolt", "bolt held", "self when_struck", "self when_struck touch"] {
        let why = desk.made(&desk.draft(draft)).unwrap_err();
        assert!(why.is_unfinished(), "{draft}: {why}");
    }
}

#[test]
fn how_it_travels_and_is_cast_take_the_place_of_the_word_there() {
    let desk = Desk::new();
    assert_eq!(read(&desk.draft("bolt flame touch")), "touch flame");
    assert_eq!(read(&desk.draft("bolt flame gathered held")), "bolt held flame");
    assert_eq!(read(&desk.draft("self when_struck touch flame bolt")), "self when_struck bolt flame");
}

#[test]
fn a_word_goes_with_what_means_nothing_without_it() {
    let desk = Desk::new();
    let without = |draft: &str, at: usize| {
        let mut d = desk.draft(draft);
        d.remove(at, &desk.tables.words);
        read(&d)
    };
    assert_eq!(without("bolt flame stronger mend longer", 1), "bolt mend longer");
    assert_eq!(without("bolt flame stronger wide", 2), "bolt flame wide");
    assert_eq!(without("bolt held flame", 1), "bolt flame");
    assert_eq!(without("self mend when_struck touch flame", 2), "self mend");
    assert_eq!(without("bolt flame", 0), "");
    assert_eq!(without("bolt flame", 9), "bolt flame");
}

#[test]
fn the_prices_of_the_words_are_the_price_of_the_spell() {
    let desk = Desk::new();
    for words in ["bolt flame", "bolt gathered flame stronger wide", "self when_struck touch flame"] {
        let draft = desk.draft(words);
        let prices = draft.prices(desk.grammar());
        assert_eq!(prices.len(), draft.words().len());
        let cost = desk.made(&draft).unwrap().cost.unwrap();
        assert!((prices.iter().sum::<f32>() - cost).abs() < 1e-3, "{words}: {prices:?} is not {cost}");
    }
    assert_eq!(desk.draft("bolt flame").prices(desk.grammar()), [0.0, 9.0]);
}
