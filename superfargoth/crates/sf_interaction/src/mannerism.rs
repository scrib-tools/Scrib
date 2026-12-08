//! Mannerisms: the small everyday gestures of somebody who stands about (a shiver in the rain, a yawn late, hands held
//! out to a fire; interaction-activities.md "Mannerisms"). The records (`sf.interact.mannerism`, and
//! `sf.interact.landmark`: which objects are a fire), their validation, and the choice: which one fits the moment
//! ([`When::fits`]) and which of those this person makes, and when ([`Person`]). Bevy-free: the host gathers the
//! [`Facts`], has the body's performer and plays the clip.
//!
//! **No two people play the same film.** Everything a person draws comes from a seed of its stable key: its taste for each
//! gesture, its pace, its pauses and its order. Nobody makes the same gesture twice in a row.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};

use crate::data::{ClipSettle, DataIssue, Problem, last_source};
use crate::performer::{Channel, Channels};

/// Record kind of a mannerism ([`MannerismData`]).
pub const MANNERISM_KIND: &str = "sf.interact.mannerism";
/// Record kind that says what an object is to people near it ([`LandmarkData`]); its id is the object's record id.
pub const LANDMARK_KIND: &str = "sf.interact.landmark";

/// Registers the kinds (called by [`crate::data::register_kinds`]).
///
/// # Errors
/// A kind name is already registered with another type.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<MannerismData>(MANNERISM_KIND)?;
    db.register_serde::<LandmarkData>(LANDMARK_KIND)
}

/// An object people react to: one row per object, so a mod adds its own.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LandmarkData {
    /// What it is (`fire`), the name [`NearData::landmark`] asks for.
    pub is: String,
}

/// A part of the body in a file ([`Channel`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelData {
    Pose,
    HandL,
    HandR,
    Mouth,
    Gaze,
}

impl ChannelData {
    pub(crate) const fn channel(self) -> Channel {
        match self {
            Self::Pose => Channel::Pose,
            Self::HandL => Channel::HandL,
            Self::HandR => Channel::HandR,
            Self::Mouth => Channel::Mouth,
            Self::Gaze => Channel::Gaze,
        }
    }
}

/// A mannerism in a file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MannerismData {
    /// The clip of the body's graph; a body without it makes another gesture.
    pub clip: String,
    /// What the clip moves. Without `gaze` the head stays free to follow somebody.
    pub channels: Vec<ChannelData>,
    /// How often it is made next to the others that fit, before the person's taste.
    pub weight: f32,
    pub when: When,
    /// Which of the clip's joins settle.
    pub settle: ClipSettle,
}

impl Default for MannerismData {
    fn default() -> Self {
        Self { clip: String::new(), channels: Vec::new(), when: When::default(), settle: ClipSettle::default(), weight: 1.0 } // tunables: const (a row that gives no weight counts once)
    }
}

/// What is over the head.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sky {
    #[default]
    Any,
    Indoors,
    /// Outdoors, under a roof or not.
    Outdoors,
    /// Outdoors with no roof.
    Open,
}

/// A landmark in reach.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NearData {
    /// What it is ([`LandmarkData::is`]).
    pub landmark: String,
    pub within_m: f32,
}

/// When a mannerism fits: all of these at once; what is left out does not matter.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct When {
    pub sky: Sky,
    /// From this hour of the day to that one, over midnight when the first is later.
    pub hours: Option<[f32; 2]>,
    /// One of these falls (the weather's precipitation kinds and tags).
    pub weather: Vec<RecordId>,
    /// Nothing falls.
    pub dry: bool,
    /// This landmark is near; the body turns to it first.
    pub near: Option<NearData>,
    /// At most this long after an occupation ended (a seat, an errand, a round, an activity), seconds.
    pub after_work_s: Option<f32>,
    /// Somebody it just noticed is between these distances; the body turns to them first.
    pub glance_m: Option<[f32; 2]>,
}

impl When {
    /// Whether it belongs to a moment (and is made only then).
    #[must_use]
    pub const fn momentary(&self) -> bool {
        self.after_work_s.is_some() || self.glance_m.is_some()
    }

    /// Whether it fits `facts`.
    #[must_use]
    pub fn fits(&self, facts: &Facts) -> bool {
        let sky = match self.sky {
            Sky::Any => true,
            Sky::Indoors => !facts.outdoors,
            Sky::Outdoors => facts.outdoors,
            Sky::Open => facts.outdoors && !facts.covered,
        };
        let hour = self.hours.is_none_or(|[from, to]| {
            if from <= to { (from..to).contains(&facts.hour) } else { facts.hour >= from || facts.hour < to }
        });
        sky && hour
            && (self.weather.is_empty() || self.weather.iter().any(|w| facts.falling.contains(w)))
            && (!self.dry || facts.falling.is_empty())
            && self.near.as_ref().is_none_or(|n| facts.near.iter().any(|(what, m)| *what == n.landmark && *m <= n.within_m))
            && self.after_work_s.is_none_or(|s| facts.since_work_s.is_some_and(|since| since <= s))
            && self.glance_m.is_none_or(|[from, to]| facts.glance_m.is_some_and(|m| from <= m && m <= to))
    }

    fn problem(&self) -> Option<(&'static str, String)> {
        let range = |r: [f32; 2]| r[0] >= 0.0 && r[0] < r[1] && r[1].is_finite();
        if let Some(h) = self.hours.filter(|h| h.iter().any(|h| !(0.0..=24.0).contains(h)) || h[0].to_bits() == h[1].to_bits()) {
            return Some(("when.hours", format!("{h:?} is no span of the day")));
        }
        if let Some(n) = self.near.as_ref().filter(|n| n.landmark.is_empty() || !(n.within_m > 0.0 && n.within_m.is_finite())) {
            return Some(("when.near", format!("{:?} within {} m is nowhere", n.landmark, n.within_m)));
        }
        if let Some(s) = self.after_work_s.filter(|s| !(*s > 0.0 && s.is_finite())) {
            return Some(("when.after_work_s", format!("{s} s is no time after work")));
        }
        if let Some(r) = self.glance_m.filter(|r| !range(*r)) {
            return Some(("when.glance_m", format!("{r:?} is no range of distances")));
        }
        (self.dry && !self.weather.is_empty()).then(|| ("when.dry", "dry, and a weather that falls".into()))
    }
}

/// What a person stands in, gathered by the host.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub outdoors: bool,
    /// Under a roof (asked only when [`MannerismTable::asks_roof`]).
    pub covered: bool,
    /// Hour of the day, 0 to 24.
    pub hour: f32,
    /// What falls (precipitation kinds, weather tags).
    pub falling: Vec<RecordId>,
    /// The landmarks about, with their distances.
    pub near: Vec<(String, f32)>,
    /// Seconds since its last occupation ended.
    pub since_work_s: Option<f32>,
    /// Distance to who it looks at.
    pub glance_m: Option<f32>,
}

/// A mannerism the host can play.
#[derive(Clone, Debug, PartialEq)]
pub struct Mannerism {
    pub id: RecordId,
    pub clip: String,
    pub channels: Channels,
    pub weight: f32,
    pub when: When,
    pub settle: ClipSettle,
}

/// Every mannerism of the records and what the objects are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MannerismTable {
    rows: Vec<Arc<Mannerism>>,
    landmarks: BTreeMap<RecordId, String>,
}

impl MannerismTable {
    /// The valid rows of `db`; one with a problem is skipped whole, with its issue.
    #[must_use]
    pub fn from_db(db: &RecordDb) -> (Self, Vec<DataIssue>) {
        let (mut table, mut issues) = (Self::default(), Vec::new());
        for (id, d) in db.iter::<MannerismData>() {
            let problem = if d.clip.is_empty() {
                Some(("clip", "no clip".to_owned()))
            } else if !d.channels.contains(&ChannelData::Pose) {
                // The clips stand on their own feet: none is played over a seat or a walk.
                Some(("channels", "no pose (a mannerism is made standing)".to_owned()))
            } else if !(d.weight > 0.0 && d.weight.is_finite()) {
                Some(("weight", format!("{} is no weight above 0", d.weight)))
            } else {
                d.when.problem()
            };
            if let Some((field, message)) = problem {
                let source = last_source::<MannerismData>(db, id);
                issues.push(DataIssue { kind: Problem::BadValue, record_kind: MANNERISM_KIND, record: id.clone(), source, field: field.into(), message });
                continue;
            }
            let channels = d.channels.iter().fold(Channels::NONE, |all, c| all.and(Channels::of(c.channel())));
            table.rows.push(Arc::new(Mannerism { id: id.clone(), clip: d.clip.clone(), channels, weight: d.weight, when: d.when.clone(), settle: d.settle }));
        }
        // The draw walks the rows: the same order whatever the records' own.
        table.rows.sort_by(|a, b| a.id.cmp(&b.id));
        for (id, d) in db.iter::<LandmarkData>().filter(|(_, d)| !d.is.is_empty()) {
            table.landmarks.insert(id.clone(), d.is.clone());
        }
        (table, issues)
    }

    #[must_use]
    pub fn rows(&self) -> &[Arc<Mannerism>] {
        &self.rows
    }

    /// What the object `record` is to people near it.
    #[must_use]
    pub fn landmark(&self, record: &RecordId) -> Option<&str> {
        self.landmarks.get(record).map(String::as_str)
    }

    #[must_use]
    pub fn landmark_count(&self) -> usize {
        self.landmarks.len()
    }

    /// Whether some row asks for a roof.
    #[must_use]
    pub fn asks_roof(&self) -> bool {
        self.rows.iter().any(|m| m.when.sky == Sky::Open)
    }

    /// How far somebody noticed can be for some row, meters (0: no row asks).
    #[must_use]
    pub fn glance_reach_m(&self) -> f32 {
        self.rows.iter().filter_map(|m| m.when.glance_m).fold(0.0, |far, [_, to]| far.max(to))
    }
}

/// How often and how differently (the host's `interact.mannerism.*`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Habits {
    /// Shortest and longest pause between two, seconds.
    pub gap_s: [f32; 2],
    /// Share of the moments (a glance, work done) that are answered.
    pub moment_share: f32,
    /// Longest wait before a moment is answered, seconds.
    pub moment_delay_s: f32,
    /// How far one person's liking for a gesture strays from its weight, 0 to 1.
    pub taste: f32,
    /// How far one person's playing speed strays from the clip's, 0 to 1.
    pub pace: f32,
}

/// One person's habits: what it draws from and what it did last.
#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    /// Of its key alone: its taste and pace.
    seed: u64,
    /// Of its key and when it came: its draws.
    stream: u64,
    /// Of its draws so far.
    draws: u64,
    next_s: Option<f64>,
    /// The next one answers a moment.
    moment: bool,
    /// The last clip made.
    last: Option<String>,
}

/// `SplitMix64`'s finalizer (Steele, Lea, Flood 2014): a well mixed word of `x`.
const fn mix(x: u64) -> u64 {
    let x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// `x` as a share, 0 up to 1.
fn share(x: u64) -> f32 {
    #[expect(clippy::cast_precision_loss, reason = "24 bits fit f32 exactly")]
    let s = (x >> 40) as f32 / (1_u64 << 24) as f32;
    s
}

impl Person {
    /// The person with this stable key, who comes into the loaded world at the game time `at`: the same person has its own
    /// taste and pace for good, and not the same gestures in the same order each time somebody comes by.
    #[must_use]
    pub fn new(key: u128, at: u64) -> Self {
        #[expect(clippy::cast_possible_truncation, reason = "both halves are mixed in")]
        let seed = mix((key >> 64) as u64 ^ mix(key as u64));
        Self { seed, stream: mix(seed ^ mix(at)), draws: 0, next_s: None, moment: false, last: None }
    }

    fn draw(&mut self) -> f32 {
        self.draws += 1;
        share(mix(self.stream ^ mix(self.draws)))
    }

    /// Its own playing speed, 1 = the clip's.
    #[must_use]
    pub fn pace(&self, habits: &Habits) -> f32 {
        1.0 + habits.pace * 2.0f32.mul_add(share(mix(!self.seed)), -1.0)
    }

    /// Its own liking for `row`, 1 = as written.
    fn taste(&self, row: &Mannerism, habits: &Habits) -> f32 {
        let id = row.id.as_str().bytes().fold(self.seed, |h, b| mix(h ^ u64::from(b)));
        1.0 + habits.taste * 2.0f32.mul_add(share(id), -1.0)
    }

    /// The next one comes a pause from `now_s` (one was made, or the person is busy).
    pub fn rest(&mut self, now_s: f64, habits: &Habits) {
        let [from, to] = habits.gap_s;
        let gap = (to - from).max(0.0).mul_add(self.draw(), from);
        (self.next_s, self.moment) = (Some(now_s + f64::from(gap)), false);
    }

    /// A moment worth answering: perhaps it does, soon.
    pub fn moment(&mut self, now_s: f64, habits: &Habits) {
        if self.draw() < habits.moment_share {
            let wait = habits.moment_delay_s * self.draw();
            (self.next_s, self.moment) = (Some(now_s + f64::from(wait)), true);
        }
    }

    /// Whether it is time for one. The first time is anywhere in a pause, so that people seen together don't start together.
    pub fn due(&mut self, now_s: f64, habits: &Habits) -> bool {
        if self.next_s.is_none() {
            self.next_s = Some(now_s + f64::from(habits.gap_s[1] * self.draw()));
        }
        self.next_s.is_some_and(|next| now_s >= next)
    }

    /// The gesture it makes now, of the rows that fit `facts` and that it `can` make: by weight and its own taste, never the
    /// clip it made last; on a moment only one that belongs to it. The host calls [`Self::rest`] when it ended, or when
    /// there was none.
    pub fn choose<'t>(&mut self, table: &'t MannerismTable, facts: &Facts, can: impl Fn(&Mannerism) -> bool, habits: &Habits) -> Option<&'t Arc<Mannerism>> {
        let fitting: Vec<(&Arc<Mannerism>, f32)> = table
            .rows
            .iter()
            .filter(|m| m.when.momentary() == self.moment && self.last.as_ref() != Some(&m.clip) && m.when.fits(facts) && can(m))
            .map(|m| (m, (m.weight * self.taste(m, habits)).max(0.0)))
            .collect();
        let total: f32 = fitting.iter().map(|(_, w)| w).sum();
        let mut left = self.draw() * total;
        let picked = fitting.iter().find(|(_, w)| {
            left -= w;
            left < 0.0
        });
        let picked = picked.or(fitting.last()).map(|(m, _)| *m)?;
        self.last = Some(picked.clip.clone());
        Some(picked)
    }
}

#[cfg(test)]
#[path = "tests_mannerism.rs"]
mod tests;
