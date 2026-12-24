//! `mw/questions`: what scripts asked the player with buttons (`MessageBox "Pull it?" "Yes" "No"`) and nobody answered yet,
//! and the answers no script read yet (`GetButtonPressed`). The script's own "I asked" is a local and saved, so without this
//! it would wait for ever after a load. The boxes come up again by themselves, the answers reach whoever asked.
//! Also the questions of scripts with a call that does not run yet, whose answer was thrown away: asked again by the first
//! build that runs the script whole.
//! Left out while there is nothing; an older save has none. A question whose script is gone from the content is dropped.

use bevy_ecs::prelude::*;
use mw_rpg::{Asker, Question, UnreadAnswer};
use mw_rpg_bevy::dialogue::GlobalScripts;
use serde::{Deserialize, Serialize};
use sf_save_bevy::SaveSection;
use sf_save_bevy::sf_save::SectionKey;

pub const QUESTIONS: &str = "questions";
pub const QUESTIONS_VERSION: u32 = 1;

/// The section's value. An asker of `None` is a dialogue result or the console.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionsSave {
    /// In the order they were asked, one per asker.
    pub open: Vec<(Option<Asker>, Question)>,
    /// What was asked and the index of the button, one per asker.
    pub answers: Vec<UnreadAnswer>,
    /// Asked and answered, but the script does not run whole yet ([`mw_rpg::ScriptQuestions::kept`]); one per asker.
    pub kept: Vec<(Asker, Question)>,
}

pub(crate) fn section() -> SaveSection {
    SaveSection::value(
        SectionKey::new(crate::OWNER, QUESTIONS).expect("valid key"),
        QUESTIONS_VERSION,
        |w: &World| {
            let scripts = w.get_resource::<GlobalScripts>()?;
            let save =
                QuestionsSave { open: scripts.unanswered_questions(), answers: scripts.unread_answers(), kept: scripts.kept_questions() };
            (save != QuestionsSave::default()).then_some(save)
        },
        |w: &mut World, v: QuestionsSave| {
            if let Some(mut scripts) = w.get_resource_mut::<GlobalScripts>() {
                scripts.restore_questions(v.open, v.answers, v.kept);
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use mw_rpg_bevy::dialogue::LocalKey;
    use sf_save_bevy::sf_save::{decode, encode};

    use super::*;

    /// The bytes of a v1 section: what saves on disk hold. Another shape needs a new version and a migration.
    #[test]
    fn the_first_version_still_reads() {
        let ask = |text: &str, buttons: &[&str]| Question { text: text.into(), buttons: buttons.iter().map(|b| (*b).into()).collect() };
        let save = QuestionsSave {
            open: vec![
                (Some(Asker::Global("g".into())), ask("Go?", &["Y", "N"])),
                (Some(Asker::Local(LocalKey::Placement(300))), ask("", &["A"])),
                (None, ask("P", &["B"])),
            ],
            answers: vec![
                (Some(Asker::Local(LocalKey::Stack { holder: 1, stack: 7 })), ask("Q", &["C", "D"]), 1),
                (None, ask("R", &["E"]), 0),
            ],
            kept: vec![(Asker::Global("h".into()), ask("S", &["F"])), (Asker::Local(LocalKey::Placement(2)), ask("T", &["G"]))],
        };
        #[rustfmt::skip]
        let bytes = [
            3, // questions: who asked (none 0; some 1, then global 0 or local 1), the text, the buttons
            1, 0, 1, b'g', 3, b'G', b'o', b'?', 2, 1, b'Y', 1, b'N',
            1, 1, 0, 172, 2, 0, 1, 1, b'A',
            0, 1, b'P', 1, 1, b'B',
            2, // answers: who asked, the text, the buttons, the one chosen (zigzag)
            1, 1, 1, 1, 7, 1, b'Q', 2, 1, b'C', 1, b'D', 2,
            0, 1, b'R', 1, 1, b'E', 0,
            2, // kept: who asked (global 0 or local 1), the text, the buttons
            0, 1, b'h', 1, b'S', 1, 1, b'F',
            1, 0, 2, 1, b'T', 1, 1, b'G',
        ];
        assert_eq!(encode(&save), bytes);
        assert_eq!(decode::<QuestionsSave>(&bytes).expect("v1 reads"), save);
    }
}
