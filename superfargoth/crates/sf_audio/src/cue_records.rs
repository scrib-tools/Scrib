//! Cues as data (audio.md "Cues"): record kind [`CUE_KIND`], one per cue. Repeats of one sound differ by the ranges of its volume and
//! pitch; one sound can be several cues (a light and a heavy swing).

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordId};

use crate::{CueBank, SoundBank, SoundGroup, Variant};

/// The record kind of a [`CueDef`].
pub const CUE_KIND: &str = "sf.audio.cue";

fn unchanged() -> [f32; 2] {
    [1.0, 1.0]
}

/// One cue: which sounds, never the same twice in a row where there are several, and how much each play differs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CueDef {
    pub sounds: Vec<String>,
    /// How loud each of `sounds` is beside the others, in their order, times `volume`; one left out: 1.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub levels: Vec<f32>,
    /// How fast each of `sounds` plays, in their order, times `pitch`; one left out: 1.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rates: Vec<f32>,
    /// Least and most, times the sound's own volume.
    #[serde(default = "unchanged")]
    pub volume: [f32; 2],
    /// Least and most playback rate, 1 = as recorded.
    #[serde(default = "unchanged")]
    pub pitch: [f32; 2],
    /// At most this many at once; 0: no limit.
    #[serde(default)]
    pub max_instances: u16,
}

impl CueBank {
    /// Takes every cue record of `db`, over what had its id. Bus and reach are those of its first sound that is there. What is
    /// wrong comes back, a line each: a sound that is not in `bank` is left out, a cue without any plays nothing.
    pub fn load(&mut self, db: &RecordDb, bank: &SoundBank) -> Vec<String> {
        let mut wrong = Vec::new();
        for (id, def) in db.iter::<CueDef>() {
            let own = |list: &[f32], i: usize| list.get(i).copied().unwrap_or(1.0);
            let named = def.sounds.iter().enumerate().map(|(i, s)| Variant { volume: own(&def.levels, i), pitch: own(&def.rates, i), ..Variant::of(RecordId::new(s)) });
            let (there, missing): (Vec<_>, Vec<_>) = named.partition(|v| bank.0.contains_key(&v.sound));
            if !missing.is_empty() || def.sounds.is_empty() {
                let names: Vec<_> = missing.iter().map(|v| v.sound.as_str()).collect();
                wrong.push(format!("{}: no such sound: [{}], {} left", id.as_str(), names.join(", "), there.len()));
            }
            let like = there.iter().filter(|v| v.sound != *id).find_map(|v| self.groups.get(&v.sound)).unwrap_or(&self.default_group);
            let (bus, attenuation) = (like.bus, like.attenuation);
            let group = SoundGroup { bus, attenuation, volume: def.volume, pitch: def.pitch, max_instances: def.max_instances, variants: there, ..SoundGroup::default() };
            self.insert(id.clone(), group);
        }
        wrong
    }
}

#[cfg(test)]
mod tests {
    use sf_records::{RecordFormat, apply_record_file};

    use super::*;
    use crate::{Attenuation, SoundFile};

    #[test]
    fn a_cue_record_varies_its_sounds_and_leaves_out_what_is_missing() {
        let mut db = RecordDb::new();
        crate::register_kinds(&mut db).unwrap();
        let source = db.add_source("zorp", &[]);
        let text = r#"[
            define(kind: "sf.audio.cue", id: "bonk", value: (sounds: ["gone", "thud", "clunk"], pitch: (0.5, 0.75), volume: (0.25, 0.5), max_instances: 3)),
            define(kind: "sf.audio.cue", id: "even", value: (sounds: ["gone", "thud", "clunk"], levels: [9.0, 0.5], rates: [9.0, 1.0, 2.0])),
            define(kind: "sf.audio.cue", id: "lost", value: (sounds: ["gone"])),
        ]"#;
        assert!(apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap().errors.is_empty());
        let mut bank = SoundBank::default();
        let mut cues = CueBank::default();
        let reach = Attenuation { max_m: 7.0, ..Attenuation::default() };
        for s in ["thud", "clunk"].map(RecordId::new) {
            bank.0.insert(s.clone(), SoundFile { path: "a.wav".into(), volume: 1.0 });
            cues.insert(s.clone(), SoundGroup { attenuation: Some(reach), ..SoundGroup::of([s]) });
        }
        let wrong = cues.load(&db, &bank);
        assert_eq!(wrong.len(), 3, "one line each: {wrong:?}");
        let mut last = None;
        for _ in 0..20 {
            let c = cues.resolve(&RecordId::new("bonk")).unwrap();
            assert!((0.5..=0.75).contains(&c.pitch) && (0.25..=0.5).contains(&c.volume));
            assert_eq!((c.attenuation, c.max_instances), (Some(reach), 3));
            assert_ne!(last.replace(c.sound.clone()), Some(c.sound));
        }
        for _ in 0..4 {
            let c = cues.resolve(&RecordId::new("even")).unwrap();
            let own = if c.sound == RecordId::new("thud") { (0.5, 1.0) } else { (1.0, 2.0) };
            assert_eq!((c.volume, c.pitch), own, "{}: its own level and rate, also when one before it is missing", c.sound);
        }
        assert!(cues.resolve(&RecordId::new("lost")).is_none());
    }
}
