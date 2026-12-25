//! Step sounds (step-sounds.md): which cues an event of a body's feet plays, by the ground and by what the feet wear, out of the
//! `sf.audio.step` records ([`StepRow`], [`StepRows`]), and how loud ([`StepParams`]). Events (a clip's `left`, `right`, a stroke; the
//! host's `land`), grounds and footwear are words of the content, never the framework's.
//! `StrideTimer` is the fallback trigger for rigs without step events: one step per stride of
//! travelled distance, the classic distance-based cadence.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordId};

use crate::settings;

/// The record kind of a [`StepRow`].
pub const STEP_KIND: &str = "sf.audio.step";

fn foot() -> String {
    "foot".into() // content: code (format word)
}

/// One line of the table (record [`STEP_KIND`], any id). Words are compared without case.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepRow {
    /// What happens: a clip's word for the step, or `land`.
    pub events: Vec<String>,
    /// Only on this ground (a surface's name; `water` for feet in it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground: Option<String>,
    /// Only for feet in this footwear.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wears: Option<String>,
    /// One row of each layer plays, the one that fits best; the layers sound together.
    #[serde(default = "foot")]
    pub layer: String,
    /// The cues, all of them; none: this layer is silent.
    pub sounds: Vec<RecordId>,
}

impl StepRow {
    /// How well the row fits: `None` not at all, else the ground counts more than the footwear.
    fn fits(&self, event: &str, ground: Option<&str>, wears: Option<&str>) -> Option<u8> {
        let says = |want: &Option<String>, is: Option<&str>, worth: u8| match want {
            None => Some(0),
            Some(w) => is.is_some_and(|i| i.eq_ignore_ascii_case(w)).then_some(worth),
        };
        self.events.iter().any(|e| e.eq_ignore_ascii_case(event)).then_some(())?;
        Some(says(&self.ground, ground, 2)? + says(&self.wears, wears, 1)?)
    }
}

/// The table, in the order of the records' ids.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StepRows(Vec<StepRow>);

impl StepRows {
    pub fn load(db: &RecordDb) -> Self {
        let mut rows: Vec<(&RecordId, &StepRow)> = db.iter::<StepRow>().collect();
        rows.sort_by(|(a, _), (b, _)| a.as_str().cmp(b.as_str()));
        Self(rows.into_iter().map(|(_, r)| r.clone()).collect())
    }

    /// What `event` plays on `ground` (`None`: rows that name a ground are not asked) for feet in `wears`.
    pub fn cues(&self, event: &str, ground: Option<&str>, wears: Option<&str>) -> Vec<&RecordId> {
        let mut best: BTreeMap<&str, (u8, &StepRow)> = BTreeMap::new();
        for row in &self.0 {
            let Some(fit) = row.fits(event, ground, wears) else { continue };
            let at = best.entry(&row.layer).or_insert((fit, row));
            if fit > at.0 {
                *at = (fit, row);
            }
        }
        best.into_values().flat_map(|(_, row)| &row.sounds).collect()
    }

    /// Every cue the table can play, each once.
    pub fn all(&self) -> Vec<&RecordId> {
        let mut all: Vec<&RecordId> = self.0.iter().flat_map(|r| &r.sounds).collect();
        all.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        all.dedup();
        all
    }
}

/// How loud (the `audio.step.*` tunables).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepParams {
    /// Speed of a body whose steps are at `quiet_volume`, and of one at full volume, m/s.
    pub quiet_mps: f32,
    pub loud_mps: f32,
    pub quiet_volume: f32,
    /// A landing slower than this is silent; at `land_full_mps` it is at full volume, m/s.
    pub land_min_mps: f32,
    pub land_full_mps: f32,
    /// Heard this far from the listener, m.
    pub range_m: f32,
}

impl Default for StepParams {
    fn default() -> Self {
        Self {
            quiet_mps: settings::STEP_QUIET_MPS.default_value(),
            loud_mps: settings::STEP_LOUD_MPS.default_value(),
            quiet_volume: settings::STEP_QUIET_VOLUME.default_value(),
            land_min_mps: settings::STEP_LAND_MIN_MPS.default_value(),
            land_full_mps: settings::STEP_LAND_FULL_MPS.default_value(),
            range_m: settings::STEP_RANGE_M.default_value(),
        }
    }
}

impl StepParams {
    fn ramp(&self, v: f32, from: f32, to: f32) -> f32 {
        let t = ((v - from) / (to - from).max(1e-3)).clamp(0.0, 1.0);
        self.quiet_volume + (1.0 - self.quiet_volume) * t
    }

    /// The volume of a step of a body at `mps`.
    pub fn step(&self, mps: f32) -> f32 {
        self.ramp(mps, self.quiet_mps, self.loud_mps)
    }

    /// The volume of a landing at `mps` downward, `None` for one too soft to hear.
    pub fn land(&self, mps: f32) -> Option<f32> {
        (mps >= self.land_min_mps).then(|| self.ramp(mps, self.land_min_mps, self.land_full_mps))
    }
}

/// Which foot a distance-driven step lands on (alternates).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Foot {
    Left,
    Right,
}

/// Distance-based step trigger: fires each `stride_m` of ground travel, the first one after
/// half a stride so a character that starts walking is heard at once.
#[derive(Clone, Debug)]
pub struct StrideTimer {
    travelled_m: f32,
    next: Foot,
}

impl Default for StrideTimer {
    fn default() -> Self {
        Self { travelled_m: f32::NAN, next: Foot::Left }
    }
}

impl StrideTimer {
    /// Adds `distance_m` of ground travel at the current `stride_m` (longer when running);
    /// returns the foot when a step lands. At most one step per call.
    pub fn advance(&mut self, distance_m: f32, stride_m: f32) -> Option<Foot> {
        let stride = stride_m.max(0.05);
        if self.travelled_m.is_nan() {
            self.travelled_m = stride * 0.5;
        }
        self.travelled_m += distance_m.max(0.0);
        if self.travelled_m < stride {
            return None;
        }
        self.travelled_m = (self.travelled_m - stride).min(stride);
        let foot = self.next;
        self.next = if foot == Foot::Left { Foot::Right } else { Foot::Left };
        Some(foot)
    }

    /// Call when airborne or standing still: the next walk starts with a half stride.
    pub fn reset(&mut self) {
        self.travelled_m = f32::NAN;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made-up feet: records as a file writes them.
    #[test]
    fn the_row_that_fits_best_plays_in_each_layer() {
        let mut db = RecordDb::new();
        crate::register_kinds(&mut db).unwrap();
        let src = db.add_source("zorp", &[]);
        let text = r#"[
            define(kind: "sf.audio.step", id: "a", value: (events: ["tip", "tap"], sounds: ["pat"])),
            define(kind: "sf.audio.step", id: "b", value: (events: ["tip"], ground: Some("Jelly"), sounds: ["squish"])),
            define(kind: "sf.audio.step", id: "c", value: (events: ["tip"], wears: Some("clogs"), sounds: ["clop"])),
            define(kind: "sf.audio.step", id: "d", value: (events: ["tip"], ground: Some("gong"), wears: Some("clogs"), sounds: ["bong"])),
            define(kind: "sf.audio.step", id: "e", value: (events: ["tip"], ground: Some("wool"), sounds: [])),
            define(kind: "sf.audio.step", id: "f", value: (events: ["tip"], wears: Some("bells"), layer: "gear", sounds: ["ting"])),
        ]"#;
        let done = sf_records::apply_record_file(&mut db, src, text, sf_records::RecordFormat::Ron).unwrap();
        assert!(done.errors.is_empty(), "{:?}", done.errors);
        let rows = StepRows::load(&db);
        let cues = |e, g, w| rows.cues(e, g, w).into_iter().map(RecordId::as_str).collect::<Vec<_>>().join("+");
        assert_eq!(cues("Tap", Some("jelly"), Some("clogs")), "pat", "no row of its own for this event");
        assert_eq!(cues("tip", Some("jelly"), Some("clogs")), "squish", "the ground before the footwear");
        assert_eq!(cues("tip", Some("gong"), Some("clogs")), "bong", "both before one");
        assert_eq!(cues("tip", Some("gong"), None), "pat");
        assert_eq!(cues("tip", None, Some("CLOGS")), "clop");
        assert_eq!(cues("tip", Some("wool"), None), "", "a silent ground");
        assert_eq!(cues("tip", Some("wool"), Some("bells")), "ting", "but the bells ring");
        assert_eq!(cues("hop", None, None), "");
        assert_eq!(rows.all().len(), 5);
    }

    #[test]
    fn faster_is_louder() {
        let p = StepParams { quiet_mps: 1.0, loud_mps: 5.0, quiet_volume: 0.5, land_min_mps: 2.0, land_full_mps: 6.0, range_m: 9.0 };
        assert!((p.step(0.0) - 0.5).abs() < 1e-6 && (p.step(3.0) - 0.75).abs() < 1e-6 && (p.step(9.0) - 1.0).abs() < 1e-6);
        assert_eq!(p.land(1.9), None);
        assert!((p.land(4.0).unwrap() - 0.75).abs() < 1e-6);
    }

    #[test]
    fn stride_timer_alternates_feet_each_stride() {
        let mut t = StrideTimer::default();
        let mut steps = Vec::new();
        // 10 m at 0.1 m per frame with a 1 m stride: first step at 0.5 m, then every 1 m.
        for i in 0..100 {
            if let Some(f) = t.advance(0.1, 1.0) {
                steps.push((i, f));
            }
        }
        assert_eq!(steps.len(), 10);
        assert!((3..=5).contains(&steps[0].0), "{steps:?}");
        assert!(steps.windows(2).all(|w| w[0].1 != w[1].1));
        t.reset();
        assert!(t.advance(0.3, 1.0).is_none());
        assert!(t.advance(0.3, 1.0).is_some());
    }
}
