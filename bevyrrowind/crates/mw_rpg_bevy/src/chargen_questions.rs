//! The questions of character creation that find a class, as the player's game has them: `Morrowind.ini`'s `[Question 1]`..
//! `[Question 10]` with `Question`, `AnswerOne`, `AnswerTwo` and `AnswerThree`. The app reads them from the install; a
//! questionnaire record asks for them by [`PROVIDER`] (`base/records/chargen_questions.ron`).
//!
//! Which keys, how many, and the voice of each: `OpenMW` @ `00c983a732bc910914db6693f82f9d4a0664ba89` (GPL-3.0),
//! `apps/openmw/mwgui/charactercreation.cpp` (`generateClassSteps`), `apps/mwiniimporter/importer.cpp`.

use bevy_ecs::prelude::*;
use sf_rpg::chargen::Question;

/// What a questionnaire record calls them (`QuestionSource::Host`).
pub const PROVIDER: &str = "questions";

/// How many the original asks.
const COUNT: usize = 10; // tunables: const (file format)
const ANSWERS: [&str; 3] = ["AnswerOne", "AnswerTwo", "AnswerThree"];

/// The questions of the player's `Morrowind.ini`: none without one, else all ten, with what is missing left empty (then
/// `Questionnaire::problem` says which, and they are not asked).
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct IniQuestions(pub Vec<Question>);

impl IniQuestions {
    /// `get`: a value by section and key.
    #[must_use]
    pub fn from_ini<'a>(get: impl Fn(&str, &str) -> Option<&'a str>) -> Self {
        let question = |n: usize| {
            let value = |key: &str| get(&format!("Question {n}"), key).map(unquoted).unwrap_or_default().to_owned();
            Question { text: value("Question"), answers: ANSWERS.map(value).to_vec(), voice: Some(format!("vo/misc/chargen qa{n}.wav")) }
        };
        let questions: Vec<_> = (1..=COUNT).map(question).collect();
        let empty = questions.iter().all(|q| q.text.is_empty() && q.answers.iter().all(String::is_empty));
        Self(if empty { Vec::new() } else { questions })
    }
}

/// A value without the quotes around it, if there are any.
fn unquoted(value: &str) -> &str {
    let value = value.trim();
    value.strip_prefix('"').and_then(|v| v.strip_suffix('"')).map_or(value, str::trim)
}

#[cfg(test)]
#[path = "chargen_questions_tests.rs"]
pub(crate) mod tests;
