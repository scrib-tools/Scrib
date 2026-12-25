//! A pick by questionnaire (record [`QUESTIONS_RECORD`]): questions with one answer for each `leaning`, a tally of the leanings
//! the answers stood for, and the first row of `results` that fits the tally. No words of its own, no game. One can go back a question ([`Asking::back`]; ours).
//!
//! The walk through the questions (answers in an order of their own each time, tallies from zero when it is entered again)
//! is ported from `OpenMW` @ `00c983a732bc910914db6693f82f9d4a0664ba89`, `apps/openmw/mwgui/charactercreation.cpp`
//! (`generateClassSteps`, `onClassQuestionChosen`, `showClassQuestionDialog`), GPL-3.0; what the tallies come to is the record's.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::rules::splitmix64;

/// The record kind of [`Questionnaire`].
pub const QUESTIONS_RECORD: &str = "sf.chargen.questionnaire";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Questionnaire {
    pub questions: QuestionSource,
    /// What the answers of a question stand for: its first answer for the first of these, and so on.
    pub leanings: Vec<String>,
    /// The answers of a question are shown in an order of their own, another one each time.
    #[serde(default)]
    pub shuffled: bool,
    /// The first that fits is the result.
    #[serde(default)]
    pub results: Vec<ResultRow>,
    /// The result when no row fits.
    pub otherwise: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuestionSource {
    /// The game's provider of this name.
    Host(String),
    /// Written here.
    Asked(Vec<Question>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Question {
    pub text: String,
    /// One for each leaning, in their order.
    pub answers: Vec<String>,
    /// Spoken with it: the game's own name of a sound.
    #[serde(default)]
    pub voice: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultRow {
    /// All of them must hold.
    pub when: Vec<(String, Tally)>,
    pub gives: String,
}

/// What a leaning's tally must be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tally {
    Is(u32),
    Over(u32),
    Under(u32),
}

impl Tally {
    fn holds(self, n: u32) -> bool {
        match self {
            Self::Is(m) => n == m,
            Self::Over(m) => n > m,
            Self::Under(m) => n < m,
        }
    }
}

impl Questionnaire {
    /// What these tallies come to; a leaning without one has none.
    #[must_use]
    pub fn result(&self, tallies: &BTreeMap<String, u32>) -> &str {
        let fits = |row: &&ResultRow| row.when.iter().all(|(leaning, tally)| tally.holds(tallies.get(leaning).copied().unwrap_or(0)));
        self.results.iter().find(fits).map_or(self.otherwise.as_str(), |row| row.gives.as_str())
    }

    /// Why it cannot be asked with these `questions`: there are none, one has not an answer for each leaning, or a row counts
    /// a leaning that no answer stands for.
    #[must_use]
    pub fn problem(&self, questions: &[Question]) -> Option<String> {
        if questions.is_empty() || self.leanings.is_empty() {
            return Some("no questions".into());
        }
        if let Some(i) = questions.iter().position(|q| q.text.trim().is_empty() || q.answers.len() != self.leanings.len() || q.answers.iter().any(|a| a.trim().is_empty())) {
            return Some(format!("question {} is not whole: it needs a text and {} answers", i + 1, self.leanings.len()));
        }
        let unknown = self.results.iter().flat_map(|r| &r.when).find(|(leaning, _)| !self.leanings.contains(leaning))?;
        Some(format!("a result counts {:?}, which no answer stands for", unknown.0))
    }
}

/// One walk through the questions; entering again is a new one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asking {
    questions: Vec<Question>,
    leanings: Vec<String>,
    shuffled: bool,
    seed: u64,
    /// The places that were answered, from the first question on.
    given: Vec<usize>,
}

impl Asking {
    /// `questions`: those of the record, or the host's; without a [`Questionnaire::problem`]. `seed`: another order of the
    /// answers for another seed.
    #[must_use]
    pub fn new(record: &Questionnaire, questions: Vec<Question>, seed: u64) -> Self {
        Self { questions, leanings: record.leanings.clone(), shuffled: record.shuffled, seed, given: Vec::new() }
    }

    /// The open question, from 0; the number of questions when all are answered.
    #[must_use]
    pub fn at(&self) -> usize {
        self.given.len()
    }

    /// How many questions there are.
    #[must_use]
    pub fn count(&self) -> usize {
        self.questions.len()
    }

    /// The open question; none when all are answered.
    #[must_use]
    pub fn question(&self) -> Option<&Question> {
        self.questions.get(self.at())
    }

    /// The places of the open question's answers in the order they are shown.
    #[must_use]
    pub fn order(&self) -> Vec<usize> {
        self.order_of(self.at())
    }

    /// The same each time for the same question: one who goes back finds it as it was.
    fn order_of(&self, question: usize) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.questions.get(question).map_or(0, |q| q.answers.len())).collect();
        if self.shuffled {
            let mut roll = splitmix64(self.seed ^ splitmix64(question as u64));
            for i in (1..order.len()).rev() {
                order.swap(i, usize::try_from(roll % (i as u64 + 1)).unwrap_or(0));
                roll = splitmix64(roll);
            }
        }
        order
    }

    /// The open question's answers as they are shown.
    #[must_use]
    pub fn answers(&self) -> Vec<&str> {
        let Some(question) = self.question() else { return Vec::new() };
        self.order().into_iter().filter_map(|i| question.answers.get(i)).map(String::as_str).collect()
    }

    /// The answer shown at `place` is taken and the next question opens. Whether there was one.
    pub fn answer(&mut self, place: usize) -> bool {
        let there = place < self.order().len();
        if there {
            self.given.push(place);
        }
        there
    }

    /// The question before the open one opens again and its answer no longer counts. The place of that answer; none in the first.
    pub fn back(&mut self) -> Option<usize> {
        self.given.pop()
    }

    /// The tallies once every question is answered.
    #[must_use]
    pub fn finished(&self) -> Option<BTreeMap<String, u32>> {
        if self.at() < self.count() {
            return None;
        }
        let mut tallies = BTreeMap::new();
        for (question, place) in self.given.iter().enumerate() {
            if let Some(leaning) = self.order_of(question).get(*place).and_then(|i| self.leanings.get(*i)) {
                *tallies.entry(leaning.clone()).or_default() += 1;
            }
        }
        Some(tallies)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};

    use super::*;

    const FILE: &str = r#"[
        define(kind: "sf.chargen.questionnaire", id: "pets", value: (
            questions: Asked([
                (text: "It rains.", answers: ["Purr", "Dig", "Sing"], voice: Some("rain")),
                (text: "It is dark.", answers: ["Prowl", "Bark", "Sleep"]),
                (text: "A guest!", answers: ["Hide", "Greet", "Mock"]),
            ]),
            leanings: ["cat", "dog", "bird"],
            shuffled: true,
            results: [
                (when: [("cat", over(2))], gives: "tiger"),
                (when: [("dog", is(2)), ("bird", under(1))], gives: "fox"),
                (when: [("dog", is(2))], gives: "gull"),
            ],
            otherwise: "newt",
        )),
    ]"#;

    fn record() -> Questionnaire {
        let mut db = RecordDb::new();
        crate::chargen::register_kinds(&mut db).unwrap();
        let source = db.add_source("test", &[]);
        let outcome = apply_record_file(&mut db, source, FILE, RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        db.get::<Questionnaire>(&RecordId::new("pets")).unwrap().clone()
    }

    fn asked(record: &Questionnaire) -> Vec<Question> {
        let QuestionSource::Asked(questions) = &record.questions else { panic!("not in the file") };
        questions.clone()
    }

    /// Answers every question with the answer that stands for the leaning of that place in `with`.
    fn walk(record: &Questionnaire, seed: u64, with: [usize; 3]) -> String {
        let mut asking = Asking::new(record, asked(record), seed);
        for leaning in with {
            assert!(asking.finished().is_none());
            let place = asking.order().iter().position(|i| *i == leaning).unwrap();
            assert_eq!(asking.answers()[place], asking.question().unwrap().answers[leaning], "what is shown is what is counted");
            assert!(asking.answer(place));
        }
        assert!(asking.question().is_none() && !asking.answer(0), "nothing after the last");
        record.result(&asking.finished().unwrap()).to_owned()
    }

    #[test]
    fn answers_are_counted_for_what_they_stand_for_in_any_order_and_the_first_row_that_fits_wins() {
        let record = record();
        assert_eq!(record.problem(&asked(&record)), None);
        for seed in 0..20 {
            assert_eq!(walk(&record, seed, [0, 0, 0]), "tiger");
            assert_eq!(walk(&record, seed, [1, 0, 1]), "fox");
            assert_eq!(walk(&record, seed, [2, 1, 1]), "gull");
            assert_eq!(walk(&record, seed, [0, 1, 2]), "newt", "no row fits");
        }
    }

    #[test]
    fn an_answer_changed_by_going_back_counts_as_if_given_at_once() {
        let record = record();
        for seed in 0..20 {
            let place = |asking: &Asking, leaning| asking.order().iter().position(|i| *i == leaning).unwrap();
            let mut asking = Asking::new(&record, asked(&record), seed);
            assert_eq!((asking.back(), asking.at(), asking.count()), (None, 0, 3), "nothing before the first");
            let mut seen = Vec::new();
            for leaning in [0, 2, 2] {
                seen.push((asking.answers().join("|"), place(&asking, leaning)));
                assert!(asking.answer(place(&asking, leaning)));
            }
            // From the end to the second question, each as it was.
            for at in [2, 1] {
                assert_eq!(asking.back(), Some(seen[at].1));
                assert_eq!((asking.at(), asking.answers().join("|")), (at, seen[at].0.clone()));
                assert!(asking.finished().is_none());
            }
            for leaning in [1, 1] {
                assert!(asking.answer(place(&asking, leaning)));
            }
            assert_eq!(record.result(&asking.finished().unwrap()), walk(&record, seed, [0, 1, 1]));
            assert_eq!(asking.finished().unwrap(), [("cat".to_owned(), 1), ("dog".to_owned(), 2)].into());
        }
    }

    #[test]
    fn the_order_is_the_seeds_every_order_comes_and_without_the_word_it_is_the_files() {
        let mut record = record();
        let order = |record: &Questionnaire, seed| Asking::new(record, asked(record), seed).order();
        assert_eq!(order(&record, 7), order(&record, 7));
        let seen: BTreeSet<_> = (0..200).map(|seed| order(&record, seed)).collect();
        assert_eq!(seen.len(), 6, "all orders of three");
        record.shuffled = false;
        assert!((0..20).all(|seed| order(&record, seed) == [0, 1, 2]));
    }

    #[test]
    fn questions_that_are_not_whole_are_not_asked() {
        let record = record();
        assert!(record.problem(&[]).is_some());
        let mut questions = asked(&record);
        questions[1].answers.pop();
        assert!(record.problem(&questions).unwrap().contains("question 2"));
        questions[1].answers.push(" ".into());
        assert!(record.problem(&questions).is_some(), "an empty answer is none");
        let mut wrong = record.clone();
        wrong.results[0].when[0].0 = "fish".into();
        assert!(wrong.problem(&asked(&record)).unwrap().contains("fish"));
    }
}
