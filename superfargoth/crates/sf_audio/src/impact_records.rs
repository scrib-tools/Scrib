//! What a surface sounds like when it is hit, as data (audio.md "Impacts"): record kind [`IMPACT_KIND`], one per surface, by its
//! name. [`ImpactMap::load`] makes the map of them; the host says which id a name has in its collision world.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordId};

use crate::{ImpactCues, ImpactMap};

/// Record kind of a surface's sounds; the record id is the surface's name.
pub const IMPACT_KIND: &str = "sf.audio.impact";

/// The record that speaks for every surface without one.
const ANY: &str = "default"; // content: code (format word)

/// The sounds of one surface, against one other or against anything.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImpactSet {
    /// `(from this impulse in N·s, cue)`: a hit plays the highest one it reaches, none when it reaches none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hits: Vec<(f32, RecordId)>,
    /// A loop while it slides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slide: Option<RecordId>,
}

/// The sounds of a surface (record [`IMPACT_KIND`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImpactSounds {
    /// See [`ImpactSet::hits`]; none: the other surface's, then those of `default`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hits: Vec<(f32, RecordId)>,
    /// See [`ImpactSet::slide`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slide: Option<RecordId>,
    /// Others against one surface, by its name. Said on either side of a pair; said on both, the later name's counts.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub against: BTreeMap<String, ImpactSet>,
}

fn cues(hits: &[(f32, RecordId)], slide: Option<&RecordId>) -> ImpactCues {
    ImpactCues { bands: hits.to_vec(), slide: slide.cloned() }
}

impl ImpactMap {
    /// The map of the records of `db`; `surface` gives a name's id (0: a thing without a surface of its own).
    pub fn load(db: &RecordDb, mut surface: impl FnMut(&str) -> u16) -> Self {
        let mut records: Vec<(&RecordId, &ImpactSounds)> = db.iter::<ImpactSounds>().collect();
        records.sort_by(|(a, _), (b, _)| a.as_str().cmp(b.as_str()));
        let mut map = Self::default();
        for (name, sounds) in records {
            let own = surface(name.as_str());
            let mover = (name.as_str() != ANY).then_some(own);
            map.insert(mover, None, cues(&sounds.hits, sounds.slide.as_ref()));
            for (other, set) in &sounds.against {
                map.insert(Some(own), Some(surface(other)), cues(&set.hits, set.slide.as_ref()));
            }
        }
        map
    }

    /// Every cue the map can play, each once.
    pub fn cues(&self) -> Vec<&RecordId> {
        let mut all: Vec<&RecordId> = self.sets().flat_map(|c| c.bands.iter().map(|(_, cue)| cue).chain(&c.slide)).collect();
        all.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        all.dedup();
        all
    }
}

#[cfg(test)]
mod tests {
    use sf_records::RecordFormat;

    use super::*;
    use crate::register_kinds;

    /// Made-up surfaces, as a file writes them.
    const RECORDS: &str = r#"[
        define(kind: "sf.audio.impact", id: "default", value: (hits: [(0.0, "thud")])),
        define(kind: "sf.audio.impact", id: "gong", value: (hits: [(5.0, "Boom"), (1.0, "ding")], slide: Some("hum"), against: { "Felt": (hits: [(0.0, "hush")]) })),
        define(kind: "sf.audio.impact", id: "felt", value: ()),
    ]"#;

    #[test]
    fn records_make_the_impact_map() {
        let mut db = RecordDb::new();
        register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        let outcome = sf_records::apply_record_file(&mut db, src, RECORDS, RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        let id = |name: &str| (0..).zip(["default", "gong", "felt", "wax"]).find(|(_, n)| n.eq_ignore_ascii_case(name)).unwrap().0;
        let map = ImpactMap::load(&db, id);
        let hit = |a, b, impulse| map.impact(id(a), id(b), impulse).map(RecordId::as_str);
        assert_eq!(hit("gong", "default", 0.5), None, "under its lowest band: not the catch-all's");
        assert_eq!(hit("gong", "default", 1.0), Some("ding"));
        assert_eq!(hit("default", "gong", 9.0), Some("boom"), "a nameless thing sounds like what it hits");
        assert_eq!(hit("gong", "felt", 9.0), Some("hush"), "the pair before the surface");
        assert_eq!(hit("felt", "gong", 9.0), Some("hush"), "either way round");
        assert_eq!(hit("felt", "default", 9.0), Some("thud"), "a record that says nothing leaves it to default");
        assert_eq!(hit("wax", "default", 9.0), Some("thud"), "as does a surface without one");
        assert_eq!(map.slide(id("gong"), id("felt")).map(RecordId::as_str), Some("hum"));
        assert_eq!(map.cues().into_iter().map(RecordId::as_str).collect::<Vec<_>>(), ["boom", "ding", "hum", "hush", "thud"]);
    }
}
