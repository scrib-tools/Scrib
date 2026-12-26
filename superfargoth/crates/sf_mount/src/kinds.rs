//! The kinds of mount: a text file, one more mount needs one more `[[mount]]` there.

use serde::Deserialize;

use crate::saddle::Side;

/// A file of mounts.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MountFile {
    #[serde(rename = "mount")]
    pub mounts: Vec<Mount>,
}

/// One step of a mount's gait ladder, the slowest first.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gait {
    pub name: String,
    /// m/s.
    pub speed: f32,
    /// How fast it turns at this gait, degrees per second.
    pub turn_deg: f32,
}

/// One kind of mount. Meters, seconds; the mount's own frame: y up, z forward, x to its left.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mount {
    pub name: String,
    /// Feet to the top of the head.
    pub height: f32,
    pub length: f32,
    /// Half the width of the body that bumps into things.
    pub radius: f32,
    /// Where the rider's hips are.
    pub saddle: [f32; 3],
    /// Where the hands hold on.
    pub reins: [f32; 3],
    /// Where the feet are, on the left; the right one mirrors it.
    pub stirrup: [f32; 3],
    /// The clip its rider sits in, by the name the game's body has it under; empty: it stands in the saddle.
    #[serde(default)]
    pub sits: String,
    /// The sides one gets on from.
    pub sides: Vec<Side>,
    pub gaits: Vec<Gait>,
    /// The fastest gait it keeps by itself; a faster one lasts while it is urged on.
    pub cruise: String,
    /// Seconds from one gait down to the next, once nobody asks for it.
    pub settle: f32,
    /// Half-life of speeding up, s: its weight.
    pub speed_up: f32,
    /// Half-life of slowing down, s.
    pub slow_down: f32,
    /// How hard it can stop, m/s².
    pub brake: f32,
    /// How high it jumps.
    pub jump: f32,
    /// The slowest gait it jumps from.
    pub jumps_from: String,
    /// The deepest drop it goes down by itself.
    pub drop: f32,
    /// How far before a deeper one it stands still, from its middle.
    pub shy: f32,
    /// Steepest ground it walks on, degrees.
    pub slope_deg: f32,
    /// How long getting on and off takes, against `mounts.climb_s`: a tall one takes longer.
    #[serde(default = "one")]
    pub climb: f32,
    /// How far it lowers its back while somebody gets on or off, m; 0: it stays up.
    #[serde(default)]
    pub kneel: f32,
    /// The fastest gait it comes at when it is called.
    pub comes: String,
    /// How far from its caller it stops and waits, from its middle, m.
    pub waits: f32,
}

fn one() -> f32 {
    1.0
}

/// The shipped mounts, under `superfargoth/base/`.
// tunables: const (file name)
pub const SHIPPED: &str = "framework/mounts/mounts.toml";

impl MountFile {
    /// The mounts the framework ships.
    ///
    /// # Errors
    /// The file is missing or wrong.
    pub fn shipped() -> Result<Self, String> {
        Self::parse(&sf_base::FRAMEWORK.read(SHIPPED).map_err(|e| format!("{SHIPPED}: {e}"))?)
    }

    /// # Errors
    /// The text is no mount file, or a mount in it cannot be ridden; the message names it and what is wrong.
    pub fn parse(text: &str) -> Result<Self, String> {
        let file: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        for (i, m) in file.mounts.iter().enumerate() {
            m.check().map_err(|e| format!("mount \"{}\": {e}", m.name))?;
            if file.mounts[..i].iter().any(|o| o.name == m.name) {
                return Err(format!("mount \"{}\" is there twice", m.name));
            }
        }
        Ok(file)
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Mount> {
        self.mounts.iter().find(|m| m.name == name)
    }
}

impl Mount {
    /// The place of the gait `name` on the ladder.
    #[must_use]
    pub fn gait(&self, name: &str) -> Option<usize> {
        self.gaits.iter().position(|g| g.name == name)
    }

    fn check(&self) -> Result<(), String> {
        let sizes = [
            ("height", self.height),
            ("length", self.length),
            ("radius", self.radius),
            ("settle", self.settle),
            ("speed_up", self.speed_up),
            ("slow_down", self.slow_down),
            ("brake", self.brake),
            ("slope_deg", self.slope_deg),
            ("climb", self.climb),
            ("waits", self.waits),
        ];
        if let Some((name, _)) = sizes.iter().find(|(_, v)| !(v.is_finite() && *v > 0.0)) {
            return Err(format!("`{name}` must be above 0"));
        }
        let least = [("jump", self.jump), ("drop", self.drop), ("shy", self.shy), ("kneel", self.kneel)];
        if let Some((name, _)) = least.iter().find(|(_, v)| !(v.is_finite() && *v >= 0.0)) {
            return Err(format!("`{name}` must be 0 or more"));
        }
        if !self.saddle.iter().chain(&self.reins).chain(&self.stirrup).all(|v| v.is_finite()) {
            return Err("`saddle`, `reins` and `stirrup` must be numbers".to_owned());
        }
        if self.kneel >= self.saddle[1] {
            return Err("`kneel` puts its saddle under the ground".to_owned());
        }
        if self.sides.is_empty() {
            return Err("`sides` names no side to get on from".to_owned());
        }
        if self.gaits.is_empty() || !self.gaits.iter().all(|g| g.speed.is_finite() && g.speed > 0.0 && g.turn_deg.is_finite() && g.turn_deg > 0.0) {
            return Err("it needs gaits, each with a speed and a turn above 0".to_owned());
        }
        if !self.gaits.windows(2).all(|w| w[0].speed < w[1].speed) {
            return Err("its gaits must go from slow to fast".to_owned());
        }
        for (field, name) in [("cruise", &self.cruise), ("jumps_from", &self.jumps_from), ("comes", &self.comes)] {
            if self.gait(name).is_none() {
                return Err(format!("`{field}` names no gait of it: \"{name}\""));
            }
        }
        Ok(())
    }
}
