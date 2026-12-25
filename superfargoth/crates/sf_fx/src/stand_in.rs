//! Which effect stands in for an emitter that came inside a model: record kind [`STAND_IN_KIND`], one record per kind of flame or
//! smoke. It knows an emitter by its picture and by how high it reaches, so one picture on a candle and on a bonfire can be two effects.

use serde::{Deserialize, Deserializer, Serialize};
use sf_records::{RecordDb, RecordId, glob};

use crate::NOTHING;

/// Record kind of the stand-ins.
pub const STAND_IN_KIND: &str = "sf.fx.stand_in";

/// What plays instead of a model's own emitters with one of these pictures (record [`STAND_IN_KIND`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StandInFx {
    /// Paths of pictures, `*` and `?` allowed.
    pub pictures: Vec<String>,
    /// In any order: the one with the highest `from_m` the emitter reaches plays; below all of them its own does.
    pub play: Vec<StandInStep>,
}

/// One effect and the emitters it takes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StandInStep {
    /// Emitters at least this high, metres.
    #[serde(default, deserialize_with = "not_below_0")]
    pub from_m: f32,
    /// The id of a `sf.fx.effect` record, or [`NOTHING`]: the emitter is not seen at all.
    pub effect: RecordId,
    /// How high the effect is as its file says; it is played as high as the emitter was.
    #[serde(deserialize_with = "above_0")]
    pub height_m: f32,
}

/// A wrong number is an error at its line, not a flame that never shows.
fn above_0<'de, D: Deserializer<'de>>(from: D) -> Result<f32, D::Error> {
    let v = f32::deserialize(from)?;
    if v.is_finite() && v > 0.0 { Ok(v) } else { Err(serde::de::Error::custom(format!("{v} must be above 0"))) }
}

fn not_below_0<'de, D: Deserializer<'de>>(from: D) -> Result<f32, D::Error> {
    let v = f32::deserialize(from)?;
    if v.is_finite() && v >= 0.0 { Ok(v) } else { Err(serde::de::Error::custom(format!("{v} must not be below 0"))) }
}

/// What is seen where a model has an emitter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StandIn<'a> {
    /// The model's own.
    Own,
    Nothing,
    /// This effect, so many times as large as its file says.
    Effect(&'a RecordId, f32),
}

/// The stand-ins of a record DB, in the order of their ids.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StandIns(Vec<(RecordId, StandInFx)>);

impl StandIns {
    #[must_use]
    pub fn of(db: &RecordDb) -> Self {
        let mut all: Vec<_> = db.iter::<StandInFx>().map(|(id, r)| (id.clone(), r.clone())).collect();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        Self(all)
    }

    /// What an emitter with this `picture` that reaches `height_m` high shows: the first record that names the picture decides.
    #[must_use]
    pub fn pick(&self, picture: &str, height_m: f32) -> StandIn<'_> {
        let named = self.0.iter().map(|(_, r)| r).find(|r| r.pictures.iter().any(|p| glob(p, picture)));
        if !(height_m.is_finite() && height_m > 0.0) {
            return StandIn::Own;
        }
        let reached = named.into_iter().flat_map(|r| &r.play).filter(|s| s.from_m <= height_m);
        // Of two steps at one height the effect's name decides, not their place in the file.
        match reached.max_by(|a, b| a.from_m.total_cmp(&b.from_m).then_with(|| a.effect.cmp(&b.effect))) {
            None => StandIn::Own,
            Some(s) if s.effect.as_str() == NOTHING => StandIn::Nothing,
            Some(s) => StandIn::Effect(&s.effect, height_m / s.height_m),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
