//! How a conversation stands on the screen (`docs/specs/talk-layout.md`): plain logic, no engine. A layout is a `ui.talk_layout`
//! record, so one more is a file: where the person is left in the picture, and boxes with the parts of the talk in them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError};

/// Record kind of [`TalkLayoutDef`].
pub const TALK_LAYOUT_KIND: &str = "ui.talk_layout";
/// The list of layouts a choice names in `options_from` ([`crate::SettingsStore::offer_options`]).
pub const TALK_LAYOUTS: &str = "talk.layouts";

/// Registers [`TALK_LAYOUT_KIND`].
pub fn register_talk_layout_kind(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<TalkLayoutDef>(TALK_LAYOUT_KIND)
}

/// What a box may hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TalkPart {
    /// The person's name and how much they like the player.
    Name,
    /// What was said; scrolls.
    Words,
    /// What one can say: services, choices and topics; scrolls.
    Answers,
    Goodbye,
}

impl TalkPart {
    pub const ALL: [Self; 4] = [Self::Name, Self::Words, Self::Answers, Self::Goodbye];
}

/// The ground of a box; a theme draws it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TalkGround {
    /// A frame round a plate.
    #[default]
    Framed,
    /// Dark, without an edge.
    Dark,
    /// Nothing.
    Bare,
}

/// One box. Its place is in percent of the screen above the line of keys.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TalkBox {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub ground: TalkGround,
    /// From the top down.
    pub parts: Vec<TalkPart>,
    /// The room of [`TalkPart::Words`] and [`TalkPart::Answers`] against each other where both are here.
    #[serde(default = "even")]
    pub shares: (f32, f32),
}

fn even() -> (f32, f32) {
    (1.0, 1.0)
}

/// `ui.talk_layout`: one arrangement of the talk screen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TalkLayoutDef {
    /// Its name in the options: a key of `l10n/`, or the words themselves.
    #[serde(default)]
    pub label: String,
    /// Its place among the choices, lowest first; ties by id.
    #[serde(default)]
    pub order: i32,
    /// Where the camera leaves the person: percent of the width, 50 is the middle.
    #[serde(default = "middle")]
    pub person: f32,
    pub boxes: Vec<TalkBox>,
}

fn middle() -> f32 {
    50.0
}

impl Default for TalkLayoutDef {
    /// For a game without a record: everything in one frame at the right.
    fn default() -> Self {
        let all = TalkBox { left: 57.0, top: 5.0, width: 38.0, height: 93.0, ground: TalkGround::Framed, parts: TalkPart::ALL.to_vec(), shares: even() };
        Self { label: String::new(), order: 0, person: 25.0, boxes: vec![all] }
    }
}

impl TalkLayoutDef {
    /// Why it cannot be used: every part stands in one box, and every box on the screen.
    #[must_use]
    pub fn refused(&self) -> Option<String> {
        for part in TalkPart::ALL {
            let count = self.boxes.iter().flat_map(|b| &b.parts).filter(|p| **p == part).count();
            if count != 1 {
                return Some(format!("{part:?} stands in {count} boxes, not in one"));
            }
        }
        let inside = |from: f32, size: f32| from >= 0.0 && size > 0.0 && from + size <= 100.0;
        if let Some(at) = self.boxes.iter().position(|b| !inside(b.left, b.width) || !inside(b.top, b.height)) {
            return Some(format!("box {} is not on the screen", at + 1));
        }
        if let Some(at) = self.boxes.iter().position(|b| !(b.shares.0 > 0.0 && b.shares.1 > 0.0 && (b.shares.0 + b.shares.1).is_finite())) {
            return Some(format!("box {}: shares are above 0", at + 1));
        }
        (!(0.0..=100.0).contains(&self.person)).then(|| "the person is not on the screen".to_owned())
    }
}

/// The usable layouts of `db` by id, and what is wrong with the others.
#[must_use]
pub fn talk_layouts(db: &RecordDb) -> (BTreeMap<String, TalkLayoutDef>, Vec<String>) {
    let (mut good, mut issues) = (BTreeMap::new(), Vec::new());
    for (id, def) in db.iter::<TalkLayoutDef>() {
        match def.refused() {
            Some(why) => issues.push(format!("{id}: {why}")),
            None => {
                good.insert(id.to_string(), def.clone());
            }
        }
    }
    (good, issues)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layout_holds_every_part_once_and_stays_on_the_screen() {
        let good = TalkLayoutDef::default();
        assert_eq!(good.refused(), None);
        let broken = |change: fn(&mut TalkLayoutDef)| {
            let mut def = good.clone();
            change(&mut def);
            def.refused().expect("refused")
        };
        assert!(broken(|d| { d.boxes[0].parts.pop(); }).contains("Goodbye stands in 0"));
        assert!(broken(|d| d.boxes[0].parts.push(TalkPart::Words)).contains("Words stands in 2"));
        assert!(broken(|d| d.boxes[0].width = 80.0).contains("box 1"));
        assert!(broken(|d| d.boxes[0].top = f32::NAN).contains("box 1"));
        assert!(broken(|d| d.boxes[0].shares.0 = 0.0).contains("shares"));
        assert!(broken(|d| d.person = 120.0).contains("person"));
    }
}
