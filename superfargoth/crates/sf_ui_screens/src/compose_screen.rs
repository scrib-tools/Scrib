//! A composing screen's data (`superfargoth/docs/specs/crafting.md` "UI"): on the left what can go in, on the right what is
//! in it, one entry open with its values, below them what it comes to, a name and Make. The screen knows no rules and no
//! words: the app fills [`ComposeScreenModel`] and answers each [`ComposeIntent`] with a new one. The model only; nothing
//! draws it yet.
//!
//! - **Values:** a [`ComposeRow`] that means nothing for its entry is not in the list. `Step` asks for so many steps from
//!   the value the app has, so two presses in one frame both count; `Set` is for a slider that is dragged.
//! - **A question** ([`ComposeQuestion`]) comes before an option that needs a second pick; while it is there it takes the
//!   options' place, and nothing was added yet.

/// Something that can be added, or an answer to a question.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ComposeOption {
    /// The app's own number for it.
    pub key: u64,
    pub name: String,
    /// It is in already.
    pub marked: bool,
}

/// What a value is and what it can become.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComposeValue {
    /// One of a few, gone through round and round; not `live`: the only one.
    Choice { live: bool },
    Number { value: u32, min: u32, max: u32, step: u32 },
}

/// One value of the open entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposeRow {
    /// The app's own number for it.
    pub key: u64,
    pub label: String,
    /// The value in words, with its unit.
    pub text: String,
    pub value: ComposeValue,
}

/// Asked before an option goes in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ComposeQuestion {
    pub title: String,
    pub options: Vec<ComposeOption>,
    pub cancel_label: String,
}

/// A line of what it comes to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ComposeTotal {
    pub label: String,
    pub value: String,
}

/// What the app shows (module docs); every string is the app's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ComposeScreenModel {
    pub heading: String,
    pub options_title: String,
    pub options: Vec<ComposeOption>,
    /// In the list's place while it is empty.
    pub no_options: String,
    pub question: Option<ComposeQuestion>,
    pub entries_title: String,
    /// A line per entry, in order.
    pub entries: Vec<String>,
    /// In the list's place while it is empty.
    pub no_entries: String,
    /// The entry whose `rows` are shown.
    pub open: Option<usize>,
    pub rows: Vec<ComposeRow>,
    pub remove_label: String,
    /// Closes the open entry's values.
    pub done_label: String,
    pub totals: Vec<ComposeTotal>,
    pub name_label: String,
    pub name: String,
    /// What came of the last request, else what is missing.
    pub note: String,
    pub make_label: String,
    pub close_label: String,
    /// Make can be pressed.
    pub ready: bool,
}

/// What the player asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComposeIntent {
    /// The option with this key.
    Add(u64),
    /// The question's option with this key.
    Answer(u64),
    /// The question goes away, nothing is added.
    Cancel,
    /// The values of entry `n`.
    Open(usize),
    /// The open entry's values close.
    Done,
    /// Entry `n` out.
    Remove(usize),
    /// The open entry's row with this key, `by` steps on (back when negative).
    Step { row: u64, by: i32 },
    /// The open entry's row with this key to `value`.
    Set { row: u64, value: u32 },
    Name(String),
    Make,
    Close,
}
