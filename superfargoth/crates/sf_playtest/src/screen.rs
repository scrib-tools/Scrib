//! What stands on the screens, and the verbs that need nothing else: `choose`, `press`, `wait_for`, `save` and `load`.

use std::collections::BTreeSet;

use serde::Deserialize;
use sf_action::ActionClass;

use crate::fight::PRESS_TICKS;
use crate::{EventLog, Expect, Hands, Key, Progress, Sight, Way, Words};

/// How long the finger is off the keys after a press, ticks.
const REST_TICKS: u32 = 3; // tunables: const (a press is let go and its effect drawn before the next one)

/// What a person reads: no hidden words, no other screen's than those that show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Screen {
    /// The screens that show, the lowest first.
    pub open: Vec<String>,
    /// Every text that shows, in reading order.
    pub lines: Vec<Line>,
    /// What can be chosen on the screen that hears the keys, in reading order.
    pub rows: Vec<Row>,
    /// The row with the highlight.
    pub lit: Option<u64>,
    /// What using the thing in front would do.
    pub prompt: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Line {
    /// `""`: on none of the screens, a short notice.
    pub screen: String,
    pub words: String,
}

/// A button or a row of a list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub id: u64,
    pub words: Vec<String>,
    pub greyed: bool,
    /// From the screen's root down: which child it is in, and whether the children there stand side by side.
    pub path: Vec<(usize, bool)>,
}

impl Screen {
    #[must_use]
    pub fn says(&self, words: &str) -> bool {
        self.lines.iter().any(|l| l.words.contains(words))
    }

    /// The row with these words; before one that only has them within (`1. Yes`) or in other letters (`YES`); of several, the first.
    #[must_use]
    pub fn row(&self, words: &str) -> Option<&Row> {
        let has = |fits: fn(&str, &str) -> bool| self.rows.iter().find(|r| r.words.iter().any(|w| fits(w, words)));
        let same = |w: &str, words: &str| w.to_lowercase() == words.to_lowercase();
        has(|w, words| w == words).or_else(|| has(|w, words| w.contains(words))).or_else(|| has(same))
    }
}

impl Row {
    /// Which way `other` is from here, as far as the order of the two tells.
    fn way_to(&self, other: &Self) -> Way {
        let part = self.path.iter().zip(&other.path).find(|(a, b)| a.0 != b.0);
        match part {
            Some((a, b)) if a.1 => if b.0 < a.0 { Way::Left } else { Way::Right },
            Some((a, b)) if b.0 < a.0 => Way::Up,
            _ => Way::Down,
        }
    }
}

/// A key that goes down, comes up and rests.
#[derive(Clone, Debug, Default)]
struct Tap {
    key: Option<Key>,
    left: u32,
}

impl Tap {
    fn on(key: Key) -> Self {
        Self { key: Some(key), left: PRESS_TICKS + REST_TICKS }
    }

    /// One tick; `false` once it is over.
    fn tick(&mut self, hands: &mut Hands) -> bool {
        if self.left == 0 {
            return false;
        }
        if self.left > REST_TICKS {
            hands.key.clone_from(&self.key);
        }
        self.left -= 1;
        true
    }
}

/// `with: (row: "<key or words>")`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChooseArgs {
    pub row: String,
}

/// The verb `choose`: moves the highlight to a row and confirms it, as with the arrow keys or a pad. It waits for the row to be there.
#[derive(Clone, Debug)]
pub struct Choose {
    words: String,
    tap: Tap,
    confirmed: bool,
    /// Ways already gone from a row: where the look of the screen misleads, the others are tried, each once.
    tried: BTreeSet<(Option<u64>, Way)>,
}

impl Choose {
    #[must_use]
    pub fn new(args: &ChooseArgs, words: Words) -> Self {
        Self { words: words(&args.row), tap: Tap::default(), confirmed: false, tried: BTreeSet::new() }
    }

    pub fn tick(&mut self, sight: &Sight, hands: &mut Hands) -> Progress {
        if self.tap.tick(hands) {
            return Progress::Going;
        }
        if self.confirmed {
            return Progress::Done;
        }
        let screen = &sight.screen;
        let Some(row) = screen.row(&self.words) else { return Progress::Going };
        if row.greyed {
            return Progress::Failed(format!("{:?} is greyed out", self.words));
        }
        let key = if screen.lit == Some(row.id) {
            self.confirmed = true;
            Key::Confirm
        } else {
            let first = screen.rows.iter().find(|r| Some(r.id) == screen.lit).map_or(Way::Down, |lit| lit.way_to(row));
            let ways = [first, Way::Down, Way::Up, Way::Right, Way::Left];
            let Some(way) = ways.into_iter().find(|w| self.tried.insert((screen.lit, *w))) else {
                return Progress::Failed(format!("the highlight does not get to {:?}", self.words));
            };
            Key::To(way)
        };
        self.tap = Tap::on(key);
        self.tap.tick(hands);
        Progress::Going
    }
}

/// `with: Key("<context>.<action>")`, an action of the player's keymap on its key; or `with: Button(Jump)`, one the character's
/// body carries out. The body does not hear the first kind.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub enum PressArgs {
    Key(String),
    Button(ActionClass),
}

/// The verb `press`: once, short.
#[derive(Clone, Debug)]
pub struct Press {
    what: PressArgs,
    ticks: u32,
}

impl Press {
    #[must_use]
    pub fn new(what: PressArgs) -> Self {
        Self { what, ticks: 0 }
    }

    pub fn tick(&mut self, hands: &mut Hands) -> Progress {
        self.ticks += 1;
        if self.ticks > PRESS_TICKS {
            return if self.ticks > PRESS_TICKS + REST_TICKS { Progress::Done } else { Progress::Going };
        }
        match &self.what {
            PressArgs::Key(action) => hands.key = Some(Key::Action(action.clone())),
            PressArgs::Button(class) => hands.held.insert(*class),
        }
        Progress::Going
    }
}

/// The verb `wait_for` (`with: Screen("...")`, any [`Expect`]): a condition, never a time.
#[derive(Clone, Debug)]
pub struct WaitFor {
    until: Expect,
    /// The events before the step.
    before: Option<usize>,
}

impl WaitFor {
    #[must_use]
    pub fn new(until: Expect, words: Words) -> Self {
        Self { until: until.worded(words), before: None }
    }

    pub fn tick(&mut self, sight: &Sight, log: &EventLog) -> Progress {
        let before = *self.before.get_or_insert(log.0.len());
        if self.until.met(sight, log, before) { Progress::Done } else { Progress::Going }
    }
}

/// `with: (press: "<context>.<action>", says: "<key or words>")`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AskArgs {
    pub press: String,
    /// The notice that says it is done.
    pub says: String,
}

/// The verbs `save` and `load`: a key, and the game's notice that it did it. A notice that still stands from the last time does
/// not count: the player waits until it is gone before they press.
#[derive(Clone, Debug)]
pub struct Ask {
    press: Press,
    says: String,
    pressed: bool,
    asked: bool,
}

impl Ask {
    #[must_use]
    pub fn new(args: AskArgs, words: Words) -> Self {
        Self { says: words(&args.says), press: Press::new(PressArgs::Key(args.press)), pressed: false, asked: false }
    }

    pub fn tick(&mut self, sight: &Sight, hands: &mut Hands) -> Progress {
        let says = sight.screen.says(&self.says);
        self.asked |= !says;
        if !self.asked {
            return Progress::Going;
        }
        if !self.pressed {
            self.pressed = self.press.tick(hands) == Progress::Done;
        }
        if self.pressed && says { Progress::Done } else { Progress::Going }
    }
}
