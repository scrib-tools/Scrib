//! Scenarios: warm up, then measure for a time, a frame count, or along a
//! camera path.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::DiagError;
use crate::gate::Gate;
use crate::path::{CameraPath, Keyframe, Pose};
use crate::report::Tolerance;

/// Warm-up before measuring: both minimums must pass (and the app's hold,
/// if any, must be released). Shaders compile and caches fill here.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Warmup {
    pub seconds: f64,
    pub frames: u32,
}

impl Default for Warmup {
    fn default() -> Self {
        Self {
            seconds: 2.0,
            frames: 30,
        }
    }
}

/// What is measured after the warm-up.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Measure {
    /// A fixed amount of real time.
    Duration { seconds: f64 },
    /// A fixed number of frames.
    Frames { count: u32 },
    /// Travel a camera path at `speed` units per second, in real time: a
    /// slow frame means a longer jump, as for a player.
    Path {
        keyframes: Vec<Keyframe>,
        speed: f64,
    },
}

/// A benchmark scenario, usually loaded from a data file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scenario {
    pub name: String,
    #[serde(default)]
    pub warmup: Warmup,
    pub measure: Measure,
    #[serde(default)]
    pub gates: Vec<Gate>,
    /// A spike is a frame longer than this × the median frame.
    #[serde(default = "default_spike_factor")]
    pub spike_factor: f64,
    #[serde(default)]
    pub tolerance: Tolerance,
    /// In-process A/B: flip one setting A B A B ... during the measurement ([`crate::flip_ab`]).
    /// The app resolves it ([`crate::flip_ab::AbSchedule`]) and sets the measured duration to the
    /// whole schedule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ab: Option<crate::flip_ab::AbSpec>,
    /// The frame budget per quality level: the level's name to a [`LevelBudget`] file beside this one, so several
    /// scenarios share it. [`Scenario::load`] reads them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub budgets: BTreeMap<String, PathBuf>,
    /// The gates of the files in `budgets`.
    #[serde(skip)]
    pub level_gates: BTreeMap<String, Vec<Gate>>,
}

/// A file of [`Scenario::budgets`]: what a frame may cost at one quality level.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelBudget {
    /// Where the numbers come from.
    pub source: String,
    pub gates: Vec<Gate>,
}

fn positive(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

fn default_spike_factor() -> f64 {
    1.5
}

impl Scenario {
    pub fn from_json(text: &str) -> Result<Self, DiagError> {
        Ok(serde_json::from_str(text)?)
    }

    /// Reads a scenario file and the budgets it names.
    pub fn load(path: &Path) -> Result<Self, DiagError> {
        let mut scenario = Self::from_json(&std::fs::read_to_string(path)?)?;
        for (level, file) in &scenario.budgets {
            let file = path.with_file_name(file);
            let invalid = |e: &dyn std::fmt::Display| DiagError::Scenario(format!("`{}`: budget {}: {e}", scenario.name, file.display()));
            let text = std::fs::read_to_string(&file).map_err(|e| invalid(&e))?;
            let budget: LevelBudget = serde_json::from_str(&text).map_err(|e| invalid(&e))?;
            scenario.level_gates.insert(level.clone(), budget.gates);
        }
        Ok(scenario)
    }

    /// The gates of a run at quality level `level`: the scenario's own and that level's budget, if it has one.
    pub fn gates_at(&self, level: Option<&str>) -> Vec<Gate> {
        let budget = level.and_then(|l| self.level_gates.get(l));
        self.gates.iter().chain(budget.into_iter().flatten()).cloned().collect()
    }

    /// Measures `seconds` of the scenario: a duration is replaced; a path ends at the first keyframe that is at least
    /// that far along (straight-line lengths), or at its own end. Refuses a frame count.
    pub fn measure_seconds(&mut self, seconds: f64) -> Result<(), DiagError> {
        match &mut self.measure {
            Measure::Duration { seconds: s } => *s = seconds,
            Measure::Path { keyframes, speed } => {
                let mut left = seconds * *speed;
                let hops = keyframes.windows(2).take_while(|k| {
                    let go = left > 0.0;
                    left -= k[0].position.distance(k[1].position);
                    go
                });
                let keep = hops.count().max(1) + 1;
                keyframes.truncate(keep);
            }
            Measure::Frames { .. } => return Err(DiagError::Scenario(format!("`{}`: it measures a number of frames, not seconds", self.name))),
        }
        Ok(())
    }
}

/// Where a scenario is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    Warmup,
    Measure,
    Done,
}

/// What to do with the frame that just ended, and the camera pose for the
/// next one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    /// Phase for the next frame.
    pub phase: Phase,
    /// Whether the frame that just ended was measured (commit it to the
    /// recorder) or not (discard its counters).
    pub record: bool,
    /// Camera pose for the next frame, for path scenarios.
    pub pose: Option<Pose>,
    /// True exactly once, on the step that ends measurement: build and
    /// write the report now.
    pub just_finished: bool,
}

/// A running scenario: a small state machine driven once per frame.
#[derive(Clone, Debug)]
pub struct ScenarioRun {
    scenario: Scenario,
    path: Option<(CameraPath, f64)>,
    phase: Phase,
    warm_frames: u32,
    warm_s: f64,
    frames: u32,
    measured_s: f64,
    /// Path distance shown in the frame that is running now.
    shown: f64,
}

impl ScenarioRun {
    pub fn new(scenario: Scenario) -> Result<Self, DiagError> {
        let invalid = |msg: &str| Err(DiagError::Scenario(format!("`{}`: {msg}", scenario.name)));
        if !(scenario.spike_factor.is_finite() && scenario.spike_factor > 1.0) {
            return invalid("spike_factor must be > 1");
        }
        let path = match &scenario.measure {
            Measure::Duration { seconds } if !positive(*seconds) => {
                return invalid("duration must be > 0");
            }
            Measure::Frames { count: 0 } => return invalid("frame count must be > 0"),
            Measure::Path { keyframes, speed } => {
                if !positive(*speed) {
                    return invalid("speed must be > 0");
                }
                Some((CameraPath::new(keyframes.clone())?, *speed))
            }
            _ => None,
        };
        Ok(Self {
            scenario,
            path,
            phase: Phase::Warmup,
            warm_frames: 0,
            warm_s: 0.0,
            frames: 0,
            measured_s: 0.0,
            shown: 0.0,
        })
    }

    pub fn scenario(&self) -> &Scenario {
        &self.scenario
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Real seconds measured so far: the start time of the frame that runs now.
    pub fn measured_s(&self) -> f64 {
        self.measured_s
    }

    /// The camera path, if this is a path scenario.
    pub fn path(&self) -> Option<&CameraPath> {
        self.path.as_ref().map(|(p, _)| p)
    }

    /// Warm-up frames counted so far.
    pub fn warm_frames(&self) -> u32 {
        self.warm_frames
    }

    /// The pose to hold during warm-up (the path's start).
    pub fn start_pose(&self) -> Option<Pose> {
        self.path().map(|p| p.pose_at_distance(0.0))
    }

    /// Advances by the frame that just ended (`frame_ms` of real time).
    /// `hold` keeps the warm-up going (e.g. until streaming is idle).
    pub fn advance(&mut self, frame_ms: f64, hold: bool) -> Step {
        let dt = frame_ms / 1000.0;
        match self.phase {
            Phase::Warmup => {
                self.warm_frames += 1;
                self.warm_s += dt;
                let warm = &self.scenario.warmup;
                if !hold && self.warm_frames >= warm.frames && self.warm_s >= warm.seconds {
                    self.phase = Phase::Measure;
                }
                Step {
                    phase: self.phase,
                    record: false,
                    pose: self.start_pose(),
                    just_finished: false,
                }
            }
            Phase::Measure => {
                self.frames += 1;
                self.measured_s += dt;
                let (finished, pose) = match (&self.scenario.measure, &self.path) {
                    (_, Some((path, speed))) => {
                        // Finish after the frame that showed the path's end.
                        // (Tolerates arc-length rounding at the end.)
                        let end = path.length() * (1.0 - 1e-12);
                        let finished = self.shown >= end;
                        self.shown = (self.measured_s * speed).min(path.length());
                        (finished, Some(path.pose_at_distance(self.shown)))
                    }
                    (Measure::Duration { seconds }, None) => (self.measured_s >= *seconds, None),
                    (Measure::Frames { count }, None) => (self.frames >= *count, None),
                    (Measure::Path { .. }, None) => unreachable!("path scenarios have a path"),
                };
                if finished {
                    self.phase = Phase::Done;
                }
                Step {
                    phase: self.phase,
                    record: true,
                    pose,
                    just_finished: finished,
                }
            }
            Phase::Done => Step {
                phase: Phase::Done,
                record: false,
                pose: None,
                just_finished: false,
            },
        }
    }
}
