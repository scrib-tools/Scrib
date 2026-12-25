//! Bevy-free view-models for the RPG screens over `sf_rpg` state. Logic only: the widgets,
//! styling and input live in the UI crates.
//!
//! Game state lives in `sf_rpg`; screens never read it. This crate turns that state into
//! what a screen binds to (MVVM, ui.md "Canonical technique") and turns player input back
//! into requests.
//!
//! Dialogue window (ui.md "Dialogue window view-model"):
//!
//! - [`DialogueView`]: the dialogue window over a `sf_rpg::DialogueSession`: scrollback of
//!   lines split into hyperlinked runs, the sorted topic list (new vs known), choices,
//!   goodbye, journal-updated notices, scroll requests and keyboard/gamepad focus. Input
//!   ([`DialogueNav`], pointer activation) yields [`DialogueRequest`]s the host applies to
//!   the session; the view never mutates game state (net-ready: the same requests travel
//!   from a client).
//!
//! Journal screen (`docs/specs/journal-ui.md`), over `sf_rpg`'s journal, quest log and known
//! topics:
//!
//! - [`book`]: blocks flowed into pages behind the [`Paginator`] trait; the stock
//!   [`LinePaginator`] takes line breaks from a [`TextMeasure`] and applies orphans, widows and
//!   keep-with-next.
//! - [`QuestRow`] / [`TopicIndexRow`]: `sf_ui` view-models for the quest list (active /
//!   finished) and the topic index with [`Alphabet`] letter tabs.
//! - [`SearchQuery`]: case-insensitive AND search with highlight ranges.
//! - [`JournalSeen`]: per-player "new" markers.
//! - [`JournalScreen`]: the state machine tying them together.
//!
//! NPC services (`docs/specs/services.md` "Screens"), over `sf_rpg::service`:
//!
//! - [`TradeView`]: the trade screen over a host-owned trade session: two `sf_ui_inventory`
//!   [`InventoryView`](sf_ui_inventory::InventoryView) panes with a price column, the
//!   [`DealBar`] (staged lines, totals, gold, balance, haggle stepper), count dialog, drag and
//!   focus. Input yields `ServiceRequest`s; host `ServiceEvent`s update it.
//! - [`ServiceListView`]: priced rows (training, travel...) with disabled rows and their
//!   reasons, confirmation for lasting effects, `BuyEntry` requests.
//!
//! The followed quest on the HUD ([`tracked_line`], quests.md): when its line shows.
//!
//! Crime record ([`crime_record`], crime.md fairness, LW17): each jurisdiction's bounty and
//! the crimes behind it ([`BountyRow`], [`CrimeRow`]) for the stats screen and the journal.
//!
//! No rendering, no Bevy, no clock: the Bevy screens (`sf_ui_screens`) bind these values to
//! nodes, map their `UiAction`s to navigation and time notices themselves.

pub mod book;
mod crime_record;
mod dialogue;
mod labels;
mod option_rows;
mod replies;
mod rows;
mod screen;
mod search;
mod seen;
mod service_list;
pub mod tracked_line;
mod trade;

#[cfg(test)]
mod tests_crime_record;
#[cfg(test)]
mod tests_dialogue;
#[cfg(test)]
mod tests_journal;
#[cfg(test)]
mod tests_replies;
#[cfg(test)]
mod tests_service_list;
#[cfg(test)]
mod tests_trade;
#[cfg(test)]
mod tests_option_rows;

pub use book::{
    Block, BlockKey, BlockStyle, FixedWidthMeasure, LinePaginator, Page, PageMetrics, PageSlice,
    Paginator, TextMeasure,
};
pub use crime_record::{
    BountyRow, CrimeLabels, CrimeRecord, CrimeRow, CrimeStatus, crime_record, recognition_key,
};
pub use dialogue::{
    ActionId, ActionOption, DEFAULT_MAX_ENTRIES, DialogueAction, DialogueFocus, DialogueMode, DialogueNav, DialogueRequest, DialogueView,
    Entry, EntryId, EntryKind, LAYOUT, LinkState, SHOW_STANDING, Standing, TextRun, TopicLink, TopicRow, ViewLine,
};
pub use labels::JournalLabels;
pub use option_rows::{
    CheckShown, LIKELY_FROM, OddsBand, OddsEdges, OptionLabels, OptionRowView, UNLIKELY_BELOW, fill, interjection_line, option_rows, stat_number,
    option_row,
};
pub use replies::{CONFIRM_S, REPLY_ACTIONS, ReplyPanel, ReplyPanelState, ReplyRow};

/// `journal.hand.enabled`: where the journal opens (`docs/specs/journal-in-hand.md`).
pub const JOURNAL_IN_HAND: sf_tunables::Def<bool> = sf_tunables::def!(bool "journal.hand.enabled" = false)
    .help("The journal opens as a book in the player's hands, where a body can hold one; off: over the whole screen")
    .source(sf_tunables::Source::Guess)
    .scope(sf_tunables::Scope::Dev)
    .net(sf_tunables::Net::Presentation)
    .lifetime(sf_tunables::Lifetime::Live);

/// `reading.hand.enabled`: where a text found in the world opens (`docs/specs/journal-in-hand.md`, point 11).
pub const READING_IN_HAND: sf_tunables::Def<bool> = sf_tunables::def!(bool "reading.hand.enabled" = false)
    .help("A book or note lying in the world is read in the player's hands, where a body can hold it; off: over the whole screen")
    .source(sf_tunables::Source::Guess)
    .scope(sf_tunables::Scope::Dev)
    .net(sf_tunables::Net::Presentation)
    .lifetime(sf_tunables::Lifetime::Live);

/// Every tunable this crate declares: the game catalog lists it, the dialogue host registers it.
pub const TUNABLES: &[&dyn sf_tunables::AnyDef] = &[
    &UNLIKELY_BELOW,
    &LIKELY_FROM,
    &SHOW_STANDING,
    &LAYOUT,
    &CONFIRM_S,
    &JOURNAL_IN_HAND,
    &READING_IN_HAND,
    &tracked_line::TRACKED_LINE,
    &tracked_line::LINES,
    &tracked_line::FLASH_S,
    &tracked_line::FADE_S,
];
pub use rows::{
    Alphabet, LetterTab, QuestRow, TopicIndexRow, letter_tabs, quest_rows, topic_rows,
};
pub use screen::{
    BookContent, EntryHit, JournalCtx, JournalScreen, QuestFilter, QuestSort, SearchResults,
};
pub use search::{SearchQuery, highlights_in};
pub use seen::JournalSeen;
pub use service_list::{
    ConfirmRule, ListNav, ListOutcome, ListToast, RowReason, SERVICE_ROW_FIELDS, ServiceListView, ServiceRow,
    confirm_lasting,
};
pub use trade::{
    BarLine, CountDialog, CountTarget, DealBar, DealProblem, DropTarget, Held, RowBlock, TradeFocus, TradeNav,
    TradePane, TradeRow, TradeToast, TradeView,
};
