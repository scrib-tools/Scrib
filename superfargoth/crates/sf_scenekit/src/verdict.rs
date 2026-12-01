//! The Checks tab's answers as `scene-verdicts.toml` entries (append-only: one `[[verdict]]` per
//! answered question, one `[[note]]` per saved note), which agents copy into the visual-check
//! entries. The kit never judges: it records what the owner pressed.

use std::fmt::Write as _;

/// One answer to a check question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
    Skip,
}

impl Answer {
    pub const ALL: [Self; 3] = [Self::Yes, Self::No, Self::Skip];

    pub fn word(self) -> &'static str {
        match self {
            Self::Yes => "yes",
            Self::No => "no",
            Self::Skip => "skip",
        }
    }

    /// The button's text.
    pub fn label(self) -> &'static str {
        match self {
            Self::Yes => "Yes",
            Self::No => "No",
            Self::Skip => "Skip",
        }
    }
}

/// One answered question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verdict {
    pub scene: String,
    pub check: String,
    pub question: String,
    pub answer: Answer,
    /// When, as the app gives it (RFC 3339 or seconds since the epoch).
    pub time: String,
}

/// A TOML basic string.
fn quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04X}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl Verdict {
    /// The `[[verdict]]` table.
    pub fn to_toml(&self) -> String {
        format!(
            "[[verdict]]\nscene = {}\ncheck = {}\nquestion = {}\nanswer = {}\ntime = {}\n",
            quoted(&self.scene),
            quoted(&self.check),
            quoted(&self.question),
            quoted(self.answer.word()),
            quoted(&self.time)
        )
    }
}

/// A check's free-text note as a `[[note]]` table.
pub fn note_toml(scene: &str, check: &str, note: &str, time: &str) -> String {
    format!("[[note]]\nscene = {}\ncheck = {}\nnote = {}\ntime = {}\n", quoted(scene), quoted(check), quoted(note), quoted(time))
}

/// `existing` with `entry` appended as its own table (a blank line between tables).
pub fn append_toml(existing: &str, entry: &str) -> String {
    if existing.trim().is_empty() {
        return entry.to_owned();
    }
    let mut out = existing.trim_end().to_owned();
    out.push_str("\n\n");
    out.push_str(entry);
    out
}
