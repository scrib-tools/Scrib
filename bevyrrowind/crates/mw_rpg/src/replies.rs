//! The pack's quick replies (quick-replies.md "Morrowind content", DQ-39c): the rules (attachers
//! on `replies.bark.greet`, the options of each `reply.<set>`, the outcome lines) and the text of
//! every pack line by its response id (reply labels and outcome lines). A reply's effect is its
//! rule's `effects` (`DialogueEffect`, as an option's answer, DQ-42b), applied by the host on
//! `sf_rpg::replies::ReplyResolved`. Morrowind has no quick replies:
//! these are the modern preset's own lines. Shipped as `bevyrrowind/data/dialogue/replies.ron`
//! (pattern: `mw_ai::lamp_rounds`). The text map is the named scaffold `PackLineText`; removal
//! path: string tables (DQ-37a), then labels are `LineId`s.

use std::collections::BTreeMap;

use serde::Deserialize;
use sf_records::RecordId;
use sf_rpg::rules::RuleDef;

use crate::checks::DialoguePack;

/// The shipped `bevyrrowind/data/dialogue/replies.ron`.
pub const BUILTIN: &str = include_str!("../../../data/dialogue/replies.ron");

/// The data file.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackReplies {
    #[serde(default)]
    pub rules: Vec<RuleDef>,
    /// Line text by response id (`LineRef.response`).
    #[serde(default)]
    pub labels: BTreeMap<RecordId, String>,
}

/// The data file does not parse.
#[derive(Debug, thiserror::Error)]
#[error("quick replies: {0}")]
pub struct PackRepliesError(#[from] ron::error::SpannedError);

impl PackReplies {
    pub fn parse(text: &str) -> Result<Self, PackRepliesError> {
        Ok(ron::from_str(text)?)
    }

    /// The shipped file.
    pub fn builtin() -> Result<Self, PackRepliesError> {
        Self::parse(BUILTIN)
    }

    /// A pack line's text.
    pub fn text(&self, response: &RecordId) -> Option<&str> {
        self.labels.get(response).map(String::as_str)
    }

    /// As a [`DialoguePack`] (rules and text, no checks), to load beside the INFOs.
    pub fn to_pack(&self) -> DialoguePack {
        DialoguePack { rules: self.rules.clone(), checks: Vec::new(), labels: self.labels.clone() }
    }
}
