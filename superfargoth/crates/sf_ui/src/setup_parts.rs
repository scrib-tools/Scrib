//! The parts of a step's work, as a page lists them, each with its state, its clock, its size and what went wrong. A part is data
//! ([`SetupPartDef`], in the step's record): it names the work it is made of, in the words the verb tells [`crate::progress::Progress`]
//! (a stage, or work that runs beside other work), and the kinds of product it owns, in the words of the host's store.
//!
//! [`crate::setup::SetupRun::parts`] gives them; what is kept of each from one start to the next is [`PartKept`].

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::progress::{WorkFailure, WorkTime};

/// A part of a [`crate::setup::SetupKind::Work`]. Its texts are keys of strings, or plain text.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetupPartDef {
    pub id: String,
    pub label: String,
    /// The names of the work it is made of, as the verb tells them.
    #[serde(default)]
    pub work: Vec<String>,
    /// The kinds of product it owns, as the host's store names them: its size is theirs, and so are its failures.
    #[serde(default)]
    pub steps: Vec<String>,
    /// The game starts without it, so the player may leave it for later. Its verb asks [`crate::progress::Progress::wants`] for each of its
    /// `work` and answers [`crate::setup::SetupCheck::DoneButLeft`] once it went without some.
    #[serde(default)]
    pub can_wait: bool,
    /// What the game lacks without it.
    #[serde(default)]
    pub without: String,
}

/// How many products there are, and how large they are together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stock {
    pub count: u64,
    pub bytes: u64,
}

/// What is there of a verb's products, by their kinds.
pub type Stocks = BTreeMap<String, Stock>;

/// What is remembered of a part, in [`crate::setup::SetupChoices`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PartKept {
    /// The time its last whole run took.
    pub seconds: Option<u64>,
    /// What it was made from when it last ended ([`crate::setup::SetupVerbs::made_from`]).
    pub made_from: Option<String>,
    /// What went wrong the last time.
    pub failures: Vec<WorkFailure>,
    /// The player left it for later ([`crate::setup::SetupRun::leave`]): no run makes it until it is taken back.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub left: bool,
    /// The player wants it prepared again ([`crate::setup::SetupRun::prepare_again`]): each run looks its products over until one came to
    /// its end with that. Never beside `left`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub again: bool,
}

/// How a part stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PartState {
    /// Never made.
    #[default]
    Missing,
    /// Made from something else than is there now, or not known: a run looks at it.
    ToCheck,
    /// In the run under way, not yet its turn.
    Waiting,
    Running,
    Ready,
    /// The player left it for later. What an earlier run made of it stays.
    Left,
    /// [`PartNow::failures`] says why.
    Failed,
}

/// A part for a page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartNow {
    /// The id of its step.
    pub step: String,
    pub id: String,
    /// As in the record, and so is `without`.
    pub label: String,
    pub without: String,
    pub can_wait: bool,
    /// It can be left for later now ([`crate::setup::SetupRun::leave`]).
    pub can_leave: bool,
    pub state: PartState,
    /// Of the run under way once it has begun there, else of the last one; none for a part that is left.
    pub seconds: Option<f64>,
    /// None: the host does not say.
    pub stock: Option<Stock>,
    pub failures: Vec<WorkFailure>,
}

/// Which of `parts` has the work or product kind `name`. The only one has everything.
pub(crate) fn owner(parts: &[SetupPartDef], name: &str) -> Option<usize> {
    let named = parts.iter().position(|p| p.steps.iter().chain(&p.work).any(|n| n == name));
    named.or_else(|| (parts.len() == 1).then_some(0))
}

/// What the work of a part has come to in one run.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Ran {
    /// How long any of it ran: what runs side by side counts once.
    pub seconds: f64,
    pub begun: bool,
    pub running: bool,
    /// All of it ended, none of it cut short.
    pub whole: bool,
}

/// `now`: the run's clock.
pub(crate) fn ran(part: &SetupPartDef, times: &[WorkTime], now: f64) -> Ran {
    let of = |name: &'_ String| times.iter().filter(|t| t.id == *name).collect::<Vec<_>>();
    let own: Vec<Vec<&WorkTime>> = part.work.iter().map(of).collect();
    let mut spans: Vec<(f64, f64)> = own.iter().flatten().map(|t| (t.began, t.ended.unwrap_or(now))).collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut seconds, mut until) = (0.0, 0.0_f64);
    for (began, ended) in spans {
        seconds += (ended - began.max(until)).max(0.0);
        until = until.max(ended);
    }
    Ran {
        seconds,
        begun: own.iter().any(|times| !times.is_empty()),
        running: own.iter().flatten().any(|t| t.ended.is_none()),
        whole: !own.is_empty() && own.iter().all(|times| times.last().is_some_and(|t| t.ended.is_some() && !t.cut)),
    }
}

/// The failures of part `n` of `parts`.
pub(crate) fn failures_of(parts: &[SetupPartDef], n: usize, failures: &[WorkFailure]) -> Vec<WorkFailure> {
    failures.iter().filter(|f| owner(parts, &f.step) == Some(n)).cloned().collect()
}

/// The stock of part `n` of `parts`.
pub(crate) fn stock_of(parts: &[SetupPartDef], n: usize, stocks: &Stocks) -> Stock {
    let own = stocks.iter().filter(|(step, _)| owner(parts, step) == Some(n));
    own.fold(Stock::default(), |sum, (_, s)| Stock { count: sum.count + s.count, bytes: sum.bytes + s.bytes })
}
