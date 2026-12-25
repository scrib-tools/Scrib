//! What an event of the game sounds like, as data (event-sounds.md): record kind [`EVENT_KIND`], its id the event's word
//! (`lock.failed`). The words are the host's, as are those of the things it happens to.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordId};

/// The record kind of an [`EventDef`].
pub const EVENT_KIND: &str = "sf.audio.event";

/// The cue that is silence: on one thing, or patched over what another mod said.
const NONE: &str = "none"; // content: code (format word)

/// The sounds of one event (record [`EVENT_KIND`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventDef {
    /// On anything that `on` does not name; none: silent there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cue: Option<RecordId>,
    /// By the word of the thing it happens to, in any case.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub on: BTreeMap<String, RecordId>,
}

/// Every event's sounds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventSounds(BTreeMap<RecordId, EventDef>);

impl EventSounds {
    #[must_use]
    pub fn load(db: &RecordDb) -> Self {
        Self(db.iter::<EventDef>().map(|(id, def)| (id.clone(), def.clone())).collect())
    }

    /// The cue of `event` on a thing called by `words`, its closest name first: the first word that has a sound, else the event's own.
    #[must_use]
    pub fn cue(&self, event: &str, words: &[&str]) -> Option<&RecordId> {
        let def = self.0.get(&RecordId::new(event))?;
        let of = |word: &&str| def.on.iter().find(|(on, _)| on.eq_ignore_ascii_case(word)).map(|(_, cue)| cue);
        words.iter().find_map(of).or(def.cue.as_ref()).filter(|c| c.as_str() != NONE)
    }

    /// Every cue that is named, once each.
    #[must_use]
    pub fn all(&self) -> Vec<&RecordId> {
        let mut all: Vec<&RecordId> = self.0.values().flat_map(|d| d.cue.iter().chain(d.on.values())).filter(|c| c.as_str() != NONE).collect();
        all.sort();
        all.dedup();
        all
    }
}

#[cfg(test)]
mod tests {
    use sf_records::RecordFormat;

    use super::*;

    /// Made-up events, as files write them.
    fn sounds(files: &[&str]) -> EventSounds {
        let mut db = RecordDb::new();
        crate::register_kinds(&mut db).unwrap();
        for (i, text) in files.iter().enumerate() {
            let src = db.add_source(format!("test{i}"), &[]);
            let done = sf_records::apply_record_file(&mut db, src, text, RecordFormat::Ron).unwrap();
            assert!(done.errors.is_empty(), "{:?}", done.errors);
        }
        EventSounds::load(&db)
    }

    const ZORP: &str = r#"[
        define(kind: "sf.audio.event", id: "zorp.opened", value: (cue: "clonk", on: { "Hatch": "whirr", "old_hatch": "creak", "curtain": "none" })),
        define(kind: "sf.audio.event", id: "zorp.shut", value: (on: { "hatch": "clonk" })),
    ]"#;

    #[test]
    fn the_closest_name_with_a_sound_wins() {
        let s = sounds(&[ZORP]);
        let cue = |event, words: &[&str]| s.cue(event, words).map(RecordId::as_str);
        assert_eq!(cue("zorp.opened", &["old_hatch", "hatch"]), Some("creak"));
        assert_eq!(cue("Zorp.Opened", &["new_hatch", "hatch"]), Some("whirr"));
        assert_eq!(cue("zorp.opened", &["lid"]), Some("clonk"));
        assert_eq!(cue("zorp.opened", &["curtain"]), None, "said to be silent");
        assert_eq!((cue("zorp.shut", &[]), cue("zorp.lost", &["hatch"])), (None, None));
        assert_eq!(s.all().iter().map(|c| c.as_str()).collect::<Vec<_>>(), ["clonk", "creak", "whirr"]);
    }

    #[test]
    fn a_later_mod_adds_one_thing() {
        let patch = r#"[patch(kind: "sf.audio.event", id: "zorp.opened", set: { "cue": "none", "on.lid": "pop" })]"#;
        let s = sounds(&[ZORP, patch]);
        assert_eq!(s.cue("zorp.opened", &["lid"]).map(RecordId::as_str), Some("pop"));
        assert_eq!(s.cue("zorp.opened", &["box"]), None);
        assert_eq!(s.cue("zorp.opened", &["hatch"]).map(RecordId::as_str), Some("whirr"));
    }
}
