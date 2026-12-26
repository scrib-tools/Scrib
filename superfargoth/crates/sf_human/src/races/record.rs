//! The records: a people ([`Race`]), and how one is found from an old body ([`RaceRule`]).

use std::collections::BTreeMap;
use std::fmt::Write;

use serde::{Deserialize, Serialize};
use sf_records::{FileError, FileOutcome, RecordDb, RecordError, RecordFormat, SourceId, apply_record_file};

use super::tones::light;
use crate::{HumanShape, Pull};
use crate::measures::Sliders;
use crate::measures::solve::normals;

/// The framework's rule, by its path in the VFS and in [`sf_base::FRAMEWORK`].
pub const RACE_RECORDS: &str = "framework/records/human_races.ron";

/// `sf.human.race`, by `<people>.<build>`: the words are the game's own.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Race {
    /// The middle person: weights of sliders or shapes.
    pub shape: BTreeMap<String, f32>,
    /// One standard deviation between persons, by slider.
    #[serde(default)]
    pub spread: BTreeMap<String, f32>,
    #[serde(default)]
    pub skin: Option<SkinTones>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkinTones {
    /// Linear red, green, blue.
    #[serde(deserialize_with = "crate::numbers::color")]
    pub tone: [f32; 3],
    /// Lighter and darker persons: one standard deviation of the logarithm of the light.
    #[serde(default, deserialize_with = "crate::numbers::spread")]
    pub spread: f32,
    /// By region of the rule: its colour over `tone`. One that is not here has the tone.
    #[serde(default, deserialize_with = "crate::numbers::factors")]
    pub regions: BTreeMap<String, [f32; 3]>,
}

/// `sf.human.race_fit`. The last record of the kind counts.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RaceRule {
    /// What is compared, and how far off is no matter (one standard deviation, in the measure's unit).
    pub off: BTreeMap<String, f32>,
    /// The sliders that may change: names or patterns.
    pub sliders: Vec<String>,
    /// How far from the average a slider goes without need, in its own steps.
    pub loose: f32,
    /// What a new race gets as [`Race::spread`].
    pub spread: BTreeMap<String, f32>,
    /// Regions of the skin. A joint in none counts to its parent's.
    pub regions: Vec<Region>,
    /// The region whose colour is the tone; without it the first that was read.
    pub tone: String,
    /// Which part of the texels counts, from the darkest (0) to the lightest (1).
    pub share: (f32, f32),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub name: String,
    /// Joints of the human.
    pub joints: Vec<String>,
}

impl Race {
    /// The person of a number: the same each time, always one that can exist ([`Sliders::limit`]).
    #[must_use]
    pub fn person(&self, seed: u64, sliders: &Sliders) -> HumanShape {
        sliders.limit(&self.drawn(seed))
    }

    /// [`Self::person`] before the limits.
    #[must_use]
    pub fn drawn(&self, seed: u64) -> HumanShape {
        let mut shape = self.shape.clone();
        for ((name, spread), n) in self.spread.iter().zip(normals(seed, self.spread.len())) {
            *shape.entry(name.clone()).or_default() += spread * narrow(n);
        }
        HumanShape(shape.into_iter().collect())
    }

    /// The race as one line of a records file, with what is said about it above.
    ///
    /// # Errors
    /// Never for numbers.
    pub fn to_record(&self, id: &str, said: &[String]) -> Result<String, ron::Error> {
        let mut out = String::new();
        for line in said {
            out.push_str("  // ");
            out.push_str(&line.replace(['\n', '\r'], " "));
            out.push('\n');
        }
        let id = ron::to_string(id)?;
        let _ = writeln!(out, "  define(kind: \"sf.human.race\", id: {id}, value: {}),", ron::to_string(self)?);
        Ok(out)
    }
}

impl SkinTones {
    /// The skin of the person of a number.
    #[must_use]
    pub fn person(&self, seed: u64) -> [f32; 3] {
        // Another number than the build's, or every tall person would be pale.
        let n = normals(!seed, 1).first().map_or(0.0, |n| narrow(*n).clamp(-2.5, 2.5));
        // The lightest channel stops at 1 and the others keep their share, so the hue stays.
        let factor = (n * self.spread).exp().min(1.0 / self.tone.iter().copied().fold(1e-3, f32::max));
        self.tone.map(|c| c * factor)
    }

    /// These tones on the person of a number.
    #[must_use]
    pub fn of(&self, seed: u64) -> Self {
        Self { tone: self.person(seed), ..self.clone() }
    }

    /// How light the tone is, 0 to 1.
    #[must_use]
    pub fn light(&self) -> f32 {
        light(self.tone)
    }
}

#[expect(clippy::cast_possible_truncation, reason = "a normal number")]
fn narrow(n: f64) -> f32 {
    n as f32
}

/// Registers the kinds of [`RACE_RECORDS`].
///
/// # Errors
/// A kind name is taken by another type.
pub fn register_race_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<Race>("sf.human.race")?;
    db.register_serde::<Pull>("sf.human.pull")?;
    db.register_serde::<RaceRule>("sf.human.race_fit")
}

/// Applies the framework's [`RACE_RECORDS`] into `source`; the kinds are registered before.
///
/// # Errors
/// The file is missing or does not parse.
pub fn apply_race_records(db: &mut RecordDb, source: SourceId) -> Result<FileOutcome, FileError> {
    let text = sf_base::FRAMEWORK.read(RACE_RECORDS).map_err(|e| FileError { message: e.to_string(), line: 0, column: 0 })?;
    apply_record_file(db, source, &text, RecordFormat::Ron)
}

/// The last rule.
#[must_use]
pub fn race_rule_of(db: &RecordDb) -> Option<RaceRule> {
    db.iter::<RaceRule>().last().map(|(_, r)| r.clone())
}

/// Someone of a people: always the same build and skin for the same number.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaceMember {
    /// The id of a [`Race`].
    pub race: String,
    pub person: u64,
}

/// The peoples of a game, and the regions their skins name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Races {
    pub rule: RaceRule,
    pub all: BTreeMap<String, Race>,
    /// Features a people may have that no human has, by the name of the shape each becomes.
    pub pulls: BTreeMap<String, Pull>,
}

impl Races {
    #[must_use]
    pub fn from_records(db: &RecordDb) -> Self {
        fn all<T: Clone + Send + Sync + 'static>(db: &RecordDb) -> BTreeMap<String, T> {
            db.iter::<T>().map(|(id, value)| (id.as_str().to_owned(), value.clone())).collect()
        }
        Self { rule: race_rule_of(db).unwrap_or_default(), all: all(db), pulls: all(db) }
    }

    /// The framework's own: a rule and a few pulls, and no people.
    ///
    /// # Errors
    /// [`RACE_RECORDS`] is missing or does not parse.
    pub fn framework() -> Result<Self, String> {
        let mut db = RecordDb::new();
        register_race_kinds(&mut db).map_err(|e| e.to_string())?;
        let source = db.add_source("framework", &[]);
        let done = apply_race_records(&mut db, source).map_err(|e| e.message)?;
        done.errors.first().map_or_else(|| Ok(Self::from_records(&db)), |e| Err(format!("{e:?}")))
    }
}
