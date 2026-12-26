//! Typing with a pad (`docs/specs/pad-typing.md`): the letters on the screen as `ui.type_keys` records, and [`Typist`], what the
//! keys do to a text. Plain logic, no engine; `sf_ui_screens::type_screen` draws it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError};
use sf_tunables::{Def, Lifetime, Net, Scope, Source, def};

// spec: superfargoth/docs/specs/pad-typing.md
/// `ui.typing.enabled`: confirm on a text field opens the letters on the screen while the pad is in use.
pub const ENABLED: Def<bool> = def!(bool "ui.typing.enabled" = true)
    .help("With a pad, confirm on a text field opens a keyboard on the screen; off, a pad can only take the suggested name")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `ui.typing.keys`: the id of a `ui.type_keys` record; an id nobody defines takes the first by order.
pub const KEYS: Def<&'static str> = def!(text "ui.typing.keys" = "qwerty")
    .help("The letters of the keyboard on the screen: the id of a ui.type_keys record; an unknown one takes the first")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `options_from` of a setting whose choices are the loaded letters.
pub const TYPE_KEYS_OPTIONS: &str = "typing.keys";

pub const TYPING_TUNABLES: &[&dyn sf_tunables::AnyDef] = &[&ENABLED, &KEYS];

/// Record kind of [`TypeKeysDef`].
pub const TYPE_KEYS_KIND: &str = "ui.type_keys";

/// Registers [`TYPE_KEYS_KIND`].
pub fn register_type_keys_kind(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<TypeKeysDef>(TYPE_KEYS_KIND)
}

/// `ui.type_keys`: rows of letters, from the top. The three pages have the same shape: a page only changes what stands on the keys.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TypeKeysDef {
    /// Its name in the options, a text id or the words themselves; empty: the record's id, made readable.
    #[serde(default)]
    pub label: String,
    /// Lowest first; ties by id.
    #[serde(default)]
    pub order: i32,
    pub small: Vec<String>,
    pub capitals: Vec<String>,
    pub symbols: Vec<String>,
}

impl TypeKeysDef {
    /// Why it cannot be used.
    #[must_use]
    pub fn refused(&self) -> Option<String> {
        let shape = |page: &[String]| page.iter().map(|row| row.chars().count()).collect::<Vec<_>>();
        let small = shape(&self.small);
        if small.is_empty() || small.contains(&0) {
            return Some("a row of small letters is empty, or there is none".to_owned());
        }
        [("capitals", &self.capitals), ("symbols", &self.symbols)]
            .into_iter()
            .find(|(_, page)| shape(page) != small)
            .map(|(name, page)| format!("{name} has rows of {:?} keys, small has {small:?}", shape(page)))
    }
}

/// The usable letters of `db` by id, and what is wrong with the others.
#[must_use]
pub fn type_keys(db: &RecordDb) -> (BTreeMap<String, TypeKeysDef>, Vec<String>) {
    let (mut good, mut issues) = (BTreeMap::new(), Vec::new());
    for (id, def) in db.iter::<TypeKeysDef>() {
        match def.refused() {
            Some(why) => issues.push(format!("{id}: {why}")),
            None => {
                good.insert(id.to_string(), def.clone());
            }
        }
    }
    (good, issues)
}

/// What stands on the keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TypePage {
    #[default]
    Small,
    Capitals,
    Symbols,
}

/// The keys under the letters, from the left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TypeVerb {
    Capitals,
    Symbols,
    Space,
    Delete,
    Done,
}

impl TypeVerb {
    pub const ALL: [Self; 5] = [Self::Capitals, Self::Symbols, Self::Space, Self::Delete, Self::Done];
}

/// One key, by row and place; the row under the letters holds [`TypeVerb::ALL`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TypeSpot {
    pub row: usize,
    pub at: usize,
}

/// A text being typed and the key the player is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Typist {
    keys: TypeKeysDef,
    text: String,
    /// Most characters; `None`: no end.
    most: Option<usize>,
    page: TypePage,
    spot: TypeSpot,
}

impl Typist {
    /// `keys`: usable ([`TypeKeysDef::refused`]).
    #[must_use]
    pub fn new(keys: TypeKeysDef, text: String, most: Option<usize>) -> Self {
        let mut new = Self { keys, text, most, page: TypePage::Small, spot: TypeSpot::default() };
        new.page = new.next_page();
        new
    }

    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    #[must_use]
    pub const fn page(&self) -> TypePage {
        self.page
    }

    #[must_use]
    pub const fn spot(&self) -> TypeSpot {
        self.spot
    }

    /// How many keys each row has, the verbs last.
    #[must_use]
    pub fn shape(&self) -> Vec<usize> {
        self.keys.small.iter().map(|row| row.chars().count()).chain([TypeVerb::ALL.len()]).collect()
    }

    /// The letter on a key now; `None` for a verb.
    #[must_use]
    pub fn letter(&self, spot: TypeSpot) -> Option<char> {
        let page = match self.page {
            TypePage::Small => &self.keys.small,
            TypePage::Capitals => &self.keys.capitals,
            TypePage::Symbols => &self.keys.symbols,
        };
        page.get(spot.row)?.chars().nth(spot.at)
    }

    /// The verb on a key; `None` for a letter.
    #[must_use]
    pub fn verb(&self, spot: TypeSpot) -> Option<TypeVerb> {
        (spot.row == self.keys.small.len()).then(|| TypeVerb::ALL.get(spot.at).copied()).flatten()
    }

    /// One key on, round at the edges: `right` and `down` are -1, 0 or 1. Between rows of another length the place keeps its share of the row.
    pub fn step(&mut self, right: i32, down: i32) {
        let shape = self.shape();
        let round = |at: usize, by: i32, of: usize| (at + of).saturating_add_signed(by as isize) % of;
        let row = round(self.spot.row, down, shape.len());
        let (from, to) = (shape[self.spot.row], shape[row]);
        let at = if from == to { self.spot.at } else { (2 * self.spot.at + 1) * to / (2 * from) };
        self.spot = TypeSpot { row, at: round(at, right, to) };
    }

    /// Goes to a key (a click).
    pub fn go_to(&mut self, spot: TypeSpot) {
        if self.shape().get(spot.row).is_some_and(|len| spot.at < *len) {
            self.spot = spot;
        }
    }

    /// Presses the key the player is on. Whether the text is done.
    pub fn press(&mut self) -> bool {
        if let Some(verb) = self.verb(self.spot) {
            return self.act(verb);
        }
        if let Some(letter) = self.letter(self.spot) {
            self.add(letter);
        }
        false
    }

    /// Whether the text is done.
    pub fn act(&mut self, verb: TypeVerb) -> bool {
        let turn = |now: TypePage, to: TypePage| if now == to { TypePage::Small } else { to };
        match verb {
            TypeVerb::Capitals => self.page = turn(self.page, TypePage::Capitals),
            TypeVerb::Symbols => self.page = turn(self.page, TypePage::Symbols),
            TypeVerb::Space => self.add(' '),
            TypeVerb::Delete => {
                self.text.pop();
                self.turn_page();
            }
            TypeVerb::Done => return true,
        }
        false
    }

    /// Adds a letter if there is room.
    pub fn add(&mut self, letter: char) {
        if self.most.is_none_or(|most| self.text.chars().count() < most) {
            self.text.push(letter);
            self.turn_page();
        }
    }

    /// Symbols stay until the player leaves them.
    fn turn_page(&mut self) {
        if self.page != TypePage::Symbols {
            self.page = self.next_page();
        }
    }

    /// A word begins with a capital.
    fn next_page(&self) -> TypePage {
        if self.text.chars().next_back().is_none_or(char::is_whitespace) { TypePage::Capitals } else { TypePage::Small }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys() -> TypeKeysDef {
        let rows = |rows: [&str; 2]| rows.map(str::to_owned).to_vec();
        TypeKeysDef { label: String::new(), order: 0, small: rows(["abcdef", "ghi"]), capitals: rows(["ABCDEF", "GHI"]), symbols: rows(["123456", "-'."]) }
    }

    #[test]
    fn a_word_begins_with_a_capital_and_the_length_holds() {
        let mut t = Typist::new(keys(), String::new(), Some(5));
        for spot in [(0, 1), (0, 0), (1, 2)] {
            t.go_to(TypeSpot { row: spot.0, at: spot.1 });
            assert!(!t.press());
        }
        t.act(TypeVerb::Space);
        t.press();
        t.press();
        assert_eq!(t.text(), "Bai I", "the sixth has no room");
        t.act(TypeVerb::Delete);
        assert_eq!((t.text(), t.page()), ("Bai ", TypePage::Capitals));
        t.act(TypeVerb::Capitals);
        t.press();
        assert_eq!(t.text(), "Bai i", "the player's choice wins");
        assert!(t.act(TypeVerb::Done));
    }

    #[test]
    fn symbols_stay_and_delete_on_nothing_is_nothing() {
        let mut t = Typist::new(keys(), String::new(), None);
        t.act(TypeVerb::Delete);
        t.act(TypeVerb::Symbols);
        t.press();
        t.press();
        assert_eq!((t.text(), t.page()), ("11", TypePage::Symbols));
        t.act(TypeVerb::Symbols);
        assert_eq!(t.page(), TypePage::Small);
    }

    #[test]
    fn the_cross_goes_round_and_reaches_every_key() {
        let mut t = Typist::new(keys(), String::new(), None);
        t.step(-1, 0);
        assert_eq!(t.spot(), TypeSpot { row: 0, at: 5 });
        t.step(0, 1);
        assert_eq!(t.spot(), TypeSpot { row: 1, at: 2 }, "right end to right end");
        t.step(0, 1);
        assert_eq!(t.verb(t.spot()), Some(TypeVerb::Done));
        t.step(0, 1);
        assert_eq!(t.spot().row, 0);
        for (row, len) in t.shape().into_iter().enumerate() {
            let seen: std::collections::HashSet<_> = (0..len).map(|_| { t.step(1, 0); t.spot() }).collect();
            assert!(seen.len() == len && seen.iter().all(|s| s.row == row));
            t.step(0, 1);
        }
    }

    #[test]
    fn pages_of_another_shape_are_refused() {
        assert_eq!(keys().refused(), None);
        assert!(TypeKeysDef { symbols: vec!["1".into()], ..keys() }.refused().unwrap().starts_with("symbols"));
        assert!(TypeKeysDef::default().refused().is_some());
    }

    /// The shipped letters load, and a mod's own come in beside them.
    #[test]
    fn the_shipped_letters_can_be_used() {
        let mut db = RecordDb::new();
        register_type_keys_kind(&mut db).unwrap();
        let base = db.add_source("framework", &[]);
        let own = r#"[define(kind: "ui.type_keys", id: "runes", value: (small: ["xy"], capitals: ["XY"], symbols: ["12"]))]"#;
        for text in [include_str!("../../../base/framework/records/type_keys.ron"), own] {
            let out = sf_records::apply_record_file(&mut db, base, text, sf_records::RecordFormat::Ron).unwrap();
            assert!(out.errors.is_empty(), "{:?}", out.errors);
        }
        let (good, issues) = type_keys(&db);
        assert!(issues.is_empty(), "{issues:?}");
        assert!(good.len() > 1 && good.contains_key("runes") && good.contains_key("qwerty"));
    }
}
