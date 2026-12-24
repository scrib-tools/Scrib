//! The questions scripts ask with buttons (`MessageBox "Pull it?" "Yes" "No"`) and the answers `GetButtonPressed` reads.
//!
//! - **Who asked.** Each asker (a global script, a placed object's or a carried thing's own script) hears only the answers
//!   to its own questions. A box nobody of these asked (a dialogue result, the console) answers whoever listens: a script
//!   that reads `GetButtonPressed` but never shows a box with buttons itself ([`listens`]).
//! - **Once.** An answer is read once, the index of the button; every other read is -1: nothing asked, not answered yet, or
//!   read already. A new question of the same asker drops an answer nobody read (`OpenMW` `apps/openmw/mwgui/messagebox.cpp`
//!   `createInteractiveMessageBox`, `readPressedButton` @ 4e718b50).
//! - **One box per asker.** The same question asked again keeps the box that is up, or the answer it just got; another one
//!   replaces it. So a script that asks in every tick has one box, and boxes are never more than askers.
//! - **An asker that stops** leaves its box up (a script that says "OK" and stops itself is normal), and nobody hears it.
//!
//! **Different on purpose:** `OpenMW` has one box and one answer for the whole game: a second question closes the first
//! unanswered, and any script reads the answer of any other's box.
//!
//! **A save** holds what is still owed an answer and the answers nobody read ([`ScriptQuestions::unanswered`],
//! [`ScriptQuestions::answers`]): the script's "I asked" is a local and saved, so it would wait for ever otherwise. After the
//! load ([`ScriptQuestions::restore`]) the boxes come up again.
//!
//! **A script that does not run whole yet** ([`AnswerRule::barred`]) never hears its answer, and it may ask only once in its
//! life. So the question whose answer was thrown away is kept ([`ScriptQuestions::kept`]) and saved: under a build that runs the
//! script whole it is asked again ([`ScriptQuestions::ask_kept`]), until then it stays kept, without a box.
//!
//! The order of things: a run asks ([`ScriptQuestions::asks`], through [`crate::ScriptHost::with_questions`]), the applied
//! op brings the finished text ([`ScriptQuestions::pose`]), the screen puts up what is due ([`ScriptQuestions::show_due`]) and
//! reports the choice ([`ScriptQuestions::answer`]). Boxes are known here by the number the screen gave them.

use mw_script::ast::{Arg, Script};
use mw_script::functions::FunctionTable;
use mw_script::LocalKey;
use mw_ui::message::{MessageArg, message_box_from_args};
use serde::{Deserialize, Serialize};

/// The script a question came from.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Asker {
    /// A global script, by its lower-cased id.
    Global(String),
    /// The script of a placed object or of a stack somebody carries.
    Local(LocalKey),
}

/// What a box says: the text, its names filled in (key names are the screen's), and the buttons.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    pub text: String,
    pub buttons: Vec<String>,
}

/// A question nobody answered yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenQuestion {
    /// `None`: a dialogue result's or the console's.
    pub asker: Option<Asker>,
    pub question: Question,
    /// The box it is on; `None`: not on screen yet.
    shown: Option<u64>,
    /// Its asker still runs.
    pub heard: bool,
}

/// An answer nobody read yet: who asked, what, and the index of the button.
pub type UnreadAnswer = (Option<Asker>, Question, i32);

/// Every question open and every answer unread (module docs): all there is to know about them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScriptQuestions {
    /// In the order they were asked. Of one asker at most two: the box that is up and the question to replace it.
    open: Vec<OpenQuestion>,
    /// At most one per asker.
    answers: Vec<UnreadAnswer>,
    /// The last question of an asker whose answer was thrown away ([`AnswerRule::barred`]); at most one per asker, and none of
    /// an asker with an open question or an unread answer.
    kept: Vec<(Asker, Question)>,
    /// Askers whose answer was thrown away and that go on asking, and whether they did in this tick: their boxes would come
    /// back at every choice, and the player could never leave. Not saved.
    hushed: Vec<(Asker, bool)>,
    /// Who got an answer since the last tick. Not saved.
    just_answered: Vec<Asker>,
}

impl ScriptQuestions {
    /// `asker` asks something new, whose text [`Self::pose`] brings: the answer it did not read is gone at once.
    pub(crate) fn asks(&mut self, asker: Option<&Asker>) {
        self.answers.retain(|(of, ..)| of.as_ref() != asker);
        self.kept.retain(|(of, _)| Some(of) != asker);
    }

    /// [`Self::asks`] of an asker that never hears its answers: one that asks in the very tick after the choice asks in every
    /// tick, before it reads, and is not shown again either ([`Self::discard`]).
    pub(crate) fn asks_unheard(&mut self, asker: &Asker) {
        if self.just_answered.contains(asker) {
            self.discard(asker);
        }
        self.asks(Some(asker));
    }

    /// `asker`'s question, to be shown.
    pub fn pose(&mut self, asker: Option<Asker>, question: Question) {
        self.asks(asker.as_ref());
        if let Some((of, again)) = self.hushed.iter_mut().find(|(of, _)| asker.as_ref() == Some(of)) {
            *again = true;
            self.kept.push((of.clone(), question));
            return;
        }
        let waiting = self.open.iter_mut().find(|o| o.shown.is_none() && asker.is_some() && o.asker == asker);
        if let Some(waiting) = waiting {
            waiting.question = question;
            waiting.heard = true;
        } else {
            self.open.push(OpenQuestion { asker, question, shown: None, heard: true });
        }
    }

    /// Is there anything for [`Self::show_due`]?
    pub fn is_due(&self) -> bool {
        self.open.iter().any(|o| o.shown.is_none())
    }

    /// Puts the waiting questions on screen: `show` gets the box to take down (the same asker's earlier question), if
    /// there is one, and the question, and returns the new box's number. Not called for a question whose box is up.
    pub fn show_due(&mut self, mut show: impl FnMut(Option<u64>, &Question) -> u64) {
        let mut i = 0;
        while i < self.open.len() {
            let waiting = &self.open[i];
            if waiting.shown.is_some() {
                i += 1;
                continue;
            }
            let up = self.open.iter().position(|o| o.shown.is_some() && o.asker.is_some() && o.asker == waiting.asker);
            // The box that is up was asked before: `up < i`.
            if let Some(up) = up {
                if self.open[up].question == waiting.question {
                    self.open[up].heard = waiting.heard;
                    self.open.remove(i);
                    continue;
                }
                let old = self.open.remove(up).shown;
                i -= 1;
                self.open[i].shown = Some(show(old, &self.open[i].question));
            } else {
                self.open[i].shown = Some(show(None, &waiting.question));
            }
            i += 1;
        }
    }

    /// Button `index` was chosen on the box `shown`; `true`: somebody may read it. A box that was replaced, or whose asker
    /// stopped, answers nobody.
    pub fn answer(&mut self, shown: u64, index: usize) -> bool {
        let Some(at) = self.open.iter().position(|o| o.shown == Some(shown)) else { return false };
        let mut of = self.open.remove(at);
        // Asked again since: the same question has its answer, another one replaces it.
        let again = self.open.iter().position(|o| o.shown.is_none() && o.asker.is_some() && o.asker == of.asker);
        if let Some(again) = again {
            if self.open[again].question != of.question {
                return false;
            }
            of.heard = self.open.remove(again).heard;
        }
        if of.heard {
            self.answered((of.asker, of.question, i32::try_from(index).unwrap_or(i32::MAX)));
        }
        of.heard
    }

    fn answered(&mut self, answer: UnreadAnswer) {
        self.asks(answer.0.as_ref());
        self.just_answered.extend(answer.0.clone());
        self.answers.push(answer);
    }

    /// `GetButtonPressed`: `asker`'s answer, once.
    pub(crate) fn take(&mut self, asker: Option<&Asker>) -> Option<i32> {
        self.take_answer(asker).map(|(.., index)| index)
    }

    fn take_answer(&mut self, asker: Option<&Asker>) -> Option<UnreadAnswer> {
        let at = self.answers.iter().position(|(of, ..)| of.as_ref() == asker)?;
        Some(self.answers.remove(at))
    }

    /// Throws `asker`'s answer away and keeps the question. While it asks in every tick from here on, it is not shown again.
    pub(crate) fn discard(&mut self, asker: &Asker) {
        let Some((_, question, _)) = self.take_answer(Some(asker)) else { return };
        self.kept.push((asker.clone(), question));
        if !self.hushed.iter().any(|(of, _)| of == asker) {
            self.hushed.push((asker.clone(), false));
        }
    }

    /// The kept questions of the askers that run whole now, which `whole` tells, are to be shown again.
    pub fn ask_kept(&mut self, mut whole: impl FnMut(&Asker) -> bool) {
        let (again, kept) = std::mem::take(&mut self.kept).into_iter().partition(|(of, _)| whole(of));
        self.kept = kept;
        for (asker, question) in again {
            self.hushed.retain(|(of, _)| *of != asker);
            self.pose(Some(asker), question);
        }
    }

    /// The end of a tick, after its questions: who did not ask again may be shown the next time.
    pub fn end_tick(&mut self) {
        self.just_answered.clear();
        self.hushed.retain_mut(|(_, again)| std::mem::take(again));
    }

    /// Forgets what the askers `runs` does not hold for wait for; their boxes stay up.
    pub fn retain(&mut self, mut runs: impl FnMut(&Asker) -> bool) {
        self.answers.retain(|(of, ..)| of.as_ref().is_none_or(&mut runs));
        self.kept.retain(|(of, _)| runs(of));
        for open in &mut self.open {
            open.heard = open.heard && open.asker.as_ref().is_none_or(&mut runs);
        }
    }

    /// Nothing asked, nothing answered (a load, a new game). The boxes are the screen's to drop.
    pub fn clear(&mut self) {
        self.open.clear();
        self.answers.clear();
        self.kept.clear();
        self.hushed.clear();
        self.just_answered.clear();
    }

    /// Every question without an answer, in the order they were asked.
    pub fn open(&self) -> &[OpenQuestion] {
        &self.open
    }

    /// The questions somebody still waits for, in the order they were asked: one per asker, the last, as the box it
    /// replaces is not to come back.
    pub fn unanswered(&self) -> impl Iterator<Item = &OpenQuestion> {
        let replaced = |i: usize, of: &Asker| self.open[i + 1..].iter().any(|later| later.asker.as_ref() == Some(of));
        self.open.iter().enumerate().filter(move |(i, o)| o.heard && !o.asker.as_ref().is_some_and(|of| replaced(*i, of))).map(|(_, o)| o)
    }

    /// Everything replaced by a save's: `open` ([`Self::unanswered`]) is to be shown again, `answers` are to be read, `kept`
    /// ([`Self::kept`]) stay so until [`Self::ask_kept`]. Askers that `runs` does not hold for are left out: nobody would hear
    /// them.
    pub fn restore(
        &mut self,
        open: Vec<(Option<Asker>, Question)>,
        answers: Vec<UnreadAnswer>,
        kept: Vec<(Asker, Question)>,
        mut runs: impl FnMut(&Asker) -> bool,
    ) {
        self.clear();
        self.kept.extend(kept.into_iter().filter(|(of, _)| runs(of)));
        for (asker, question) in open {
            if asker.as_ref().is_none_or(&mut runs) {
                self.pose(asker, question);
            }
        }
        // After the questions: asking drops the asker's answer, and of nobody's two boxes one can be answered already.
        for answer in answers {
            if answer.0.as_ref().is_none_or(&mut runs) {
                self.answered(answer);
            }
        }
        // One that asks in every tick had no box when it was saved.
        self.hushed.extend(self.kept.iter().map(|(of, _)| (of.clone(), false)));
    }

    /// Every answer nobody read yet.
    pub fn answers(&self) -> &[UnreadAnswer] {
        &self.answers
    }

    /// The questions whose answer was thrown away, for a build that runs their askers whole.
    pub fn kept(&self) -> &[(Asker, Question)] {
        &self.kept
    }
}

/// How a script reads answers ([`crate::ScriptHost::with_questions`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AnswerRule<'a> {
    /// The call of it that does not run yet ([`mw_script::first_unbound`]): it could take the price of a "yes" and give
    /// nothing for it, so it reads -1 whatever is chosen.
    pub barred: Option<&'a str>,
    /// It reads the answers to nobody's questions ([`listens`]).
    pub listens: bool,
}

/// Does `script` read `GetButtonPressed` without ever showing a box with buttons? Then somebody else asks for it, and it reads
/// the last answer to a question that no script asked (module docs).
pub fn listens(script: &Script, table: &FunctionTable) -> bool {
    let (mut reads, mut asks) = (false, false);
    script.walk_calls(&mut |call| match table.function(call.function).name.as_str() {
        "GetButtonPressed" => reads = true,
        "MessageBox" => asks = asks || has_buttons(&call.args),
        _ => {}
    });
    reads && !asks
}

/// Whether a `MessageBox` with these arguments has buttons, whatever its numbers are.
fn has_buttons(args: &[Arg]) -> bool {
    let Some(Arg::Str(format) | Arg::Word(format)) = args.first() else { return false };
    let values: Vec<_> = args[1..]
        .iter()
        .filter_map(|arg| match arg {
            Arg::Expr(_) => Some(MessageArg::Num(0.0)),
            Arg::Str(s) => Some(MessageArg::Str(s.clone())),
            Arg::Word(s) => Some(MessageArg::Word(s.clone())),
            Arg::Id(id) => Some(MessageArg::Word(id.text.clone())),
            Arg::Axis(_) | Arg::Missing => None,
        })
        .collect();
    message_box_from_args(format, &values).is_modal()
}
