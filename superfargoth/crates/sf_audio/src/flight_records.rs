//! What a projectile sounds like, as data (audio.md "Flights"): record kind [`FLIGHT_KIND`]. Which record a flight uses is the
//! host's (its ammunition, a spell); `sf_audio_bevy`'s projectile bridge plays it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_records::RecordId;

/// Record kind of a projectile's sounds; the record id is whatever the host names its projectiles by.
pub const FLIGHT_KIND: &str = "sf.audio.flight";

/// The entry of [`FlightSounds::world`] that speaks for every surface without one.
const ANY: &str = "default"; // content: code (format word)

/// The cue that is silence: over `default` on one surface, or patched over what another mod said.
const NONE: &str = "none"; // content: code (format word)

/// The cues of a projectile (record [`FLIGHT_KIND`]); what is left out, or `none`, is silent.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlightSounds {
    /// Once on whoever lets it go.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<RecordId>,
    /// In a loop on the projectile, as long as it flies.
    #[serde(default, rename = "loop", skip_serializing_if = "Option::is_none")]
    pub looping: Option<RecordId>,
    /// Once where the world stops it, by the name of the surface it struck (in any case), whatever becomes of it there.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub world: BTreeMap<String, RecordId>,
}

fn heard(cue: Option<&RecordId>) -> Option<&RecordId> {
    cue.filter(|c| c.as_str() != NONE)
}

impl FlightSounds {
    /// The cue of its release.
    #[must_use]
    pub fn at_release(&self) -> Option<&RecordId> {
        heard(self.release.as_ref())
    }

    /// The cue that loops while it flies.
    #[must_use]
    pub fn in_flight(&self) -> Option<&RecordId> {
        heard(self.looping.as_ref())
    }

    /// The cue of a hit on `surface`: its own, else that of `default`.
    #[must_use]
    pub fn on(&self, surface: &str) -> Option<&RecordId> {
        let of = |name: &str| self.world.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, cue)| cue);
        heard(of(surface).or_else(|| of(ANY)))
    }

    /// Nothing of it is ever heard.
    #[must_use]
    pub fn is_silent(&self) -> bool {
        self.at_release().is_none() && self.in_flight().is_none() && self.world.values().all(|cue| heard(Some(cue)).is_none())
    }
}

#[cfg(test)]
mod tests {
    use sf_records::{RecordDb, RecordFormat};

    use super::*;
    use crate::register_kinds;

    /// Made-up projectiles, as a file writes them.
    const RECORDS: &str = r#"[
        define(kind: "sf.audio.flight", id: "Zing", value: (release: "Twang", loop: "whirr", world: { "default": "tock", "Zorpstuff": "zorp_clack", "felt": "none" })),
        define(kind: "sf.audio.flight", id: "mute", value: (release: "none", world: { "default": "none" })),
        define(kind: "sf.audio.flight", id: "bare", value: ()),
    ]"#;

    fn db(files: &[&str]) -> RecordDb {
        let mut db = RecordDb::new();
        register_kinds(&mut db).unwrap();
        for (i, text) in files.iter().enumerate() {
            let src = db.add_source(&format!("test{i}"), &[]);
            let outcome = sf_records::apply_record_file(&mut db, src, text, RecordFormat::Ron).unwrap();
            assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        }
        db
    }

    fn sounds(db: &RecordDb, id: &str) -> FlightSounds {
        db.get::<FlightSounds>(&RecordId::new(id)).unwrap().clone()
    }

    #[test]
    fn a_record_says_when_it_sounds_and_on_what() {
        let db = db(&[RECORDS]);
        let zing = sounds(&db, "zing");
        let on = |surface| zing.on(surface).map(RecordId::as_str);
        assert_eq!(zing.at_release().map(RecordId::as_str), Some("twang"));
        assert_eq!(zing.in_flight().map(RecordId::as_str), Some("whirr"));
        assert_eq!((on("zorpStuff"), on("wax"), on("default")), (Some("zorp_clack"), Some("tock"), Some("tock")));
        assert_eq!(on("felt"), None, "said to be silent there");
        assert!(!zing.is_silent());
        for id in ["mute", "bare"] {
            let s = sounds(&db, id);
            assert_eq!((s.at_release(), s.in_flight(), s.on("zorpstuff")), (None, None, None), "{id}");
            assert!(s.is_silent(), "{id}");
        }
    }

    #[test]
    fn a_later_mod_changes_one_word() {
        let patch = r#"[patch(kind: "sf.audio.flight", id: "zing", set: { "release": "none", "loop": "hum", "world.felt": "pff" })]"#;
        let zing = sounds(&db(&[RECORDS, patch]), "zing");
        assert_eq!((zing.at_release(), zing.in_flight().map(RecordId::as_str)), (None, Some("hum")));
        assert_eq!(["felt", "zorpstuff"].map(|s| zing.on(s).map(RecordId::as_str)), [Some("pff"), Some("zorp_clack")]);
    }

    #[test]
    fn a_word_nobody_knows_is_an_error() {
        let mut db = db(&[]);
        let src = db.add_source("test", &[]);
        let text = r#"[define(kind: "sf.audio.flight", id: "zing", value: (whistle: "twang"))]"#;
        let refused = sf_records::apply_record_file(&mut db, src, text, RecordFormat::Ron).map_or(true, |o| !o.errors.is_empty());
        assert!(refused && db.get::<FlightSounds>(&RecordId::new("zing")).is_none());
    }
}
