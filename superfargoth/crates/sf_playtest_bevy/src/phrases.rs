//! Verbs made of the others ([`Make::chain`]): what a person means by one word.
//!
//! - `talk`: goes up to somebody and speaks to them. `with: (to: "<name>", near: 1.8, says: ["<prompt>"])`
//! - `ask`: a whole conversation: speaks to somebody, chooses the rows one after the other (a topic, an answer), waits for words of the reply to
//!   the last, and takes leave. `with: (to: "<name>", near: 1.8, says: ["<prompt>"], about: ["<topic>", "<answer>"], hears: ["<words>"], bye: "<row>")`
//! - `take`: picks up what lies there. `with: (what: "<name>", near: 1.2, says: ["<prompt>"])`

use bevy_app::App;
use serde::Deserialize;

use crate::PlaytestAppExt;

/// Opens and closes with a conversation.
const DIALOGUE: &str = "dialogue"; // content: code (the engine's screen, `sf_ui_screens`)

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TalkArgs {
    to: String,
    near: f32,
    says: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AskArgs {
    to: String,
    near: f32,
    says: Vec<String>,
    about: Vec<String>,
    #[serde(default)]
    hears: Vec<String>,
    bye: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TakeArgs {
    what: String,
    near: f32,
    says: Vec<String>,
}

pub(crate) fn add(app: &mut App) {
    app.add_verb("talk", |m| {
            let a: TalkArgs = m.step.args()?;
            m.chain(&[
                ("go_to", format!("(to: Thing({:?}), near: {:?})", a.to, a.near)),
                ("use", format!("(what: Thing({:?}), says: {:?})", a.to, a.says)),
                ("wait_for", format!("Screen({DIALOGUE:?})")),
            ])
        })
        .add_verb("ask", |m| {
            let a: AskArgs = m.step.args()?;
            let row = |row: &String| ("choose", format!("(row: {row:?})"));
            let mut parts = vec![("talk", format!("(to: {:?}, near: {:?}, says: {:?})", a.to, a.near, a.says))];
            parts.extend(a.about.iter().map(row));
            parts.extend(a.hears.iter().map(|words| ("wait_for", format!("Says({words:?})"))));
            parts.extend([row(&a.bye), ("wait_for", format!("Not(Screen({DIALOGUE:?}))"))]);
            m.chain(&parts)
        })
        .add_verb("take", |m| {
            let a: TakeArgs = m.step.args()?;
            m.chain(&[("go_to", format!("(to: Thing({:?}), near: {:?})", a.what, a.near)), ("use", format!("(what: Thing({:?}), says: {:?})", a.what, a.says))])
        });
}
