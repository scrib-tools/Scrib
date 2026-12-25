//! The records: named points, measures, sliders, ready people, and who the people are that we measure.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_records::{
    FileError, FileOutcome, RecordDb, RecordError, RecordFormat, SourceId, apply_record_file,
};

use crate::HumanShape;

/// The framework's records, by their path in the VFS and in [`sf_base::FRAMEWORK`].
pub const HUMAN_RECORDS: &str = "framework/records/human.ron";

/// A named place on the body. A joint needs none: its own name does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Point {
    /// Vertices of a group, by their place in it, with weights that add up to 1.
    On { group: String, at: Vec<(u32, f32)> },
    /// From one joint towards another: 0 is the first, 1 the second.
    Between { from: String, to: String, at: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Axis {
    /// Towards the person's left.
    Left,
    Up,
    Forward,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pick {
    Widest,
    Narrowest,
}

/// One way to read a number off a body. Points are names of [`Point`] records or of joints.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Reading {
    /// Straight from point to point, added up; with an axis only how far the last lies along it from the first, with its sign.
    Path {
        through: Vec<String>,
        #[serde(default)]
        along: Option<Axis>,
    },
    /// From the lowest to the highest vertex along an axis.
    Extent(Axis),
    /// A tape round a part of the body, across the line `from` to `to`, somewhere between two shares of its length. The tape spans
    /// hollows. Only skin that hangs mostly on one of `joints` counts, so an arm beside the chest does not.
    Girth {
        from: String,
        to: String,
        between: (f32, f32),
        pick: Pick,
        joints: Vec<String>,
    },
    /// The volume inside a closed surface, times a density.
    Volume { surface: String, density: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unit {
    Metre,
    Kilogram,
}

/// `sf.human.measure`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Measure {
    /// Averaged: left and right count alike.
    pub of: Vec<Reading>,
    pub unit: Unit,
    /// Where the average person of any sound human model lies. Outside of it the points do not fit the model, and it is not used.
    pub average: (f32, f32),
}

/// `sf.human.slider`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slider {
    /// Where it stands: `body`, `face`, or a word of the game's own. Sliders of one page are limited together.
    pub page: String,
    /// What it changes at 1, in spreads (standard deviations among people) of each measure.
    pub changes: BTreeMap<String, f32>,
    /// Measures that stay as they are: names, or patterns with `*`. All others follow as they do among people.
    #[serde(default)]
    pub holds: Vec<String>,
    /// The numbers of a person it may turn, patterns as in [`Population::numbers`].
    pub uses: Vec<String>,
    pub range: (f32, f32),
}

/// `sf.human.preset`: a person made ahead, weights by slider or shape.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub weights: BTreeMap<String, f32>,
}

impl Preset {
    #[must_use]
    pub fn person(&self) -> HumanShape {
        HumanShape(self.weights.iter().map(|(n, w)| (n.clone(), *w)).collect())
    }
}

/// `sf.human.population`: how a model draws a person at random. The last record of the kind counts.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Population {
    /// Shapes and mixes of the model whose weights are independent standard normal numbers among people; patterns with `*`.
    pub numbers: Vec<String>,
    /// How many bodies to measure; more when the model has more numbers than this can tell apart.
    pub bodies: u32,
    /// How far from the average the sliders of one page may take a person together, in standard deviations.
    pub farthest: f32,
}

/// All records about the human, by id.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Book {
    pub points: BTreeMap<String, Point>,
    pub measures: BTreeMap<String, Measure>,
    pub sliders: BTreeMap<String, Slider>,
    pub presets: BTreeMap<String, Preset>,
    pub population: Population,
}

impl Book {
    #[must_use]
    pub fn from_records(db: &RecordDb) -> Self {
        fn all<T: Clone + Send + Sync + 'static>(db: &RecordDb) -> BTreeMap<String, T> {
            db.iter::<T>()
                .map(|(id, value)| (id.as_str().to_owned(), value.clone()))
                .collect()
        }
        Self {
            points: all(db),
            measures: all(db),
            sliders: all(db),
            presets: all(db),
            population: all::<Population>(db)
                .into_values()
                .next_back()
                .unwrap_or_default(),
        }
    }
}

/// Registers the kinds of [`HUMAN_RECORDS`].
///
/// # Errors
/// A kind name is taken by another type.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<Point>("sf.human.point")?;
    db.register_serde::<Measure>("sf.human.measure")?;
    db.register_serde::<Slider>("sf.human.slider")?;
    db.register_serde::<Preset>("sf.human.preset")?;
    db.register_serde::<Population>("sf.human.population")
}

/// Applies the framework's [`HUMAN_RECORDS`] into `source`; the kinds are registered before.
///
/// # Errors
/// The file is missing or does not parse.
pub fn apply_default_records(
    db: &mut RecordDb,
    source: SourceId,
) -> Result<FileOutcome, FileError> {
    let text = sf_base::FRAMEWORK
        .read(HUMAN_RECORDS)
        .map_err(|e| FileError {
            message: e.to_string(),
            line: 0,
            column: 0,
        })?;
    apply_record_file(db, source, &text, RecordFormat::Ron)
}
