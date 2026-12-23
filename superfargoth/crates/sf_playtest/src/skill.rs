//! How well someone plays, as a file (`playtests/skill/<name>.ron`).

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use serde::{Deserialize, Serialize};
use sf_action::{TICK_HZ, ViewDir};
use sf_vfs::Vfs;

use crate::Doing;
use crate::file::{FileError, read};

/// How one person plays. A win rate says nothing without the name of the skill it was won with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skill {
    /// From the moment another's move changes until this player acts on it, ticks (60 a second).
    pub reaction_ticks: u32,
    /// How much sooner or later than that, ticks, drawn anew each time.
    #[serde(default)]
    pub reaction_spread_ticks: u32,
    /// How far they make someone out, m.
    pub sees_m: f32,
    /// How far beside the middle of the view, degrees.
    pub sees_deg: f32,
    /// How fast they turn the view, degrees a second.
    pub turns_deg_s: f32,
    /// How far ahead they look for what stands in their way, m.
    pub looks_ahead_m: f32,
    /// They lock on, where the game has it.
    #[serde(default)]
    pub locks_on: bool,
    /// How near they come while they wait, and how far they back off from a blow: the air between the bodies, m.
    pub stands_m: f32,
    pub defends: Defence,
    pub swings: Swings,
}

/// What they do about an attack they see coming.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Defence {
    pub how: How,
    /// How often, 0 to 1, rolled once per attack.
    pub chance: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum How {
    /// Backs off to `stands_m` until the blow is over.
    StepBack,
    /// Holds the guard until the blow is over.
    Guard,
}

/// When and how they attack.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Swings {
    /// The air between the bodies from which they swing, m.
    pub at_m: f32,
    /// They go in while the other is seen doing one of these.
    pub into: Vec<Doing>,
    /// Swings each time, then they wait for the other's next move.
    pub most: u32,
    /// From one press to the next, ticks.
    pub every_ticks: u32,
    #[serde(default)]
    pub spread_ticks: u32,
    /// How far beside the other they aim, degrees, drawn anew for each swing.
    #[serde(default)]
    pub aim_error_deg: f32,
}

impl Skill {
    /// Reads `playtests/skill/<name>.ron`.
    ///
    /// # Errors
    /// It is not there, or wrong; the message names the file.
    pub fn read(vfs: &Vfs, name: &str) -> Result<Self, FileError> {
        let path = format!("playtests/skill/{name}.ron");
        Self::parse(&path, &read(vfs, &path)?)
    }

    /// # Errors
    /// The text is no skill; the message names `path`.
    pub fn parse(path: &str, text: &str) -> Result<Self, FileError> {
        let skill: Self = ron::from_str(text).map_err(|e| FileError::new(path, e))?;
        skill.check().map_err(|e| FileError::new(path, e))?;
        Ok(skill)
    }

    /// The view after one tick of turning towards `yaw`.
    #[must_use]
    pub fn turned(&self, view: ViewDir, yaw: f32) -> ViewDir {
        #[allow(clippy::cast_precision_loss)] // a tick rate
        let most = self.turns_deg_s.to_radians() / TICK_HZ as f32;
        ViewDir { yaw: view.yaw + around(yaw - view.yaw).clamp(-most, most), pitch: view.pitch }
    }

    /// The view after one tick of looking round, always on to the same side: half a turn away both sides are as near, and rounding would
    /// send the view to and fro.
    #[must_use]
    pub fn turned_round(&self, view: ViewDir) -> ViewDir {
        self.turned(view, view.yaw + FRAC_PI_2)
    }

    fn check(&self) -> Result<(), String> {
        let lengths = [
            ("sees_m", self.sees_m),
            ("sees_deg", self.sees_deg),
            ("turns_deg_s", self.turns_deg_s),
            ("looks_ahead_m", self.looks_ahead_m),
            ("stands_m", self.stands_m),
            ("swings.at_m", self.swings.at_m),
            ("swings.aim_error_deg", self.swings.aim_error_deg),
        ];
        if let Some((name, value)) = lengths.iter().find(|(_, v)| !(v.is_finite() && *v >= 0.0)) {
            return Err(format!("{name}: {value} is no such number"));
        }
        if !(0.0..=1.0).contains(&self.defends.chance) {
            return Err(format!("defends.chance: {} is not from 0 to 1", self.defends.chance));
        }
        Ok(())
    }
}

/// The same angle within half a turn either way.
pub(crate) fn around(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}
