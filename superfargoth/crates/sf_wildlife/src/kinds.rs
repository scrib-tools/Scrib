//! The wildlife file (TOML). One more kind needs: one more `[[kind]]`.

use serde::Deserialize;

/// Format version of the file.
// tunables: const (format version)
pub const FORMAT: u32 = 1;

/// Suitability over one driver: `[none below, full from, full to, none above]`, as in a species file.
pub type Hat = [f64; 4];

#[derive(Debug, thiserror::Error)]
pub enum FileError {
    #[error("wildlife file: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("wildlife file: {0}")]
    Invalid(String),
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WildlifeFile {
    pub format: u32,
    #[serde(default, rename = "kind")]
    pub kinds: Vec<Kind>,
    /// Herds put down by hand (a test level); a world leaves this out.
    #[serde(default, rename = "herd")]
    pub herds: Vec<PlacedHerd>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlacedHerd {
    pub kind: String,
    /// World x and z, m.
    pub at: [f64; 2],
    pub count: u32,
}

/// One kind of animal. Lengths in m, speeds in m/s, hours of the world's day.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kind {
    pub name: String,
    /// The compound task of `minds.ron` it lives by.
    pub mind: String,
    /// What others may fear or hunt it as.
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub fears: Vec<String>,
    #[serde(default)]
    pub hunts: Vec<String>,
    /// Whom it stands up to: it warns them once they are within `guard_m`, and charges if they stay.
    #[serde(default)]
    pub guards: Vec<String>,
    #[serde(default)]
    pub guard_m: f64,
    /// What it can take before it dies.
    pub health: f64,
    /// How it hurts; without one it only ever runs.
    #[serde(default)]
    pub bite: Option<Bite>,
    /// Hours a meal keeps a hunter from the next hunt.
    #[serde(default)]
    pub hunger_h: f64,

    /// Herds per km2 where everything suits it.
    #[serde(default)]
    pub herds_per_km2: f64,
    /// Fewest and most in a herd.
    pub herd: [u32; 2],
    /// Climate classes it lives in; empty: any.
    #[serde(default)]
    pub classes: Vec<String>,
    #[serde(default)]
    pub hat_temperature_c: Option<Hat>,
    #[serde(default)]
    pub hat_slope_deg: Option<Hat>,
    #[serde(default)]
    pub hat_altitude_m: Option<Hat>,
    #[serde(default)]
    pub hat_water_distance_m: Option<Hat>,
    /// Over the share of ground under trees, 0 to 1.
    #[serde(default)]
    pub hat_woods: Option<Hat>,

    /// Awake from, to; from > to: over midnight; equal: always.
    pub awake: [f64; 2],
    pub walk_mps: f64,
    pub run_mps: f64,
    /// Sees what it fears or hunts this near.
    pub notice_m: f64,
    /// Calm again once what it fears is this far.
    pub safe_m: f64,
    /// Wanders this far from home, and drinks no farther than this from it.
    pub roam_m: f64,
    /// Gives up a hunt this far from home.
    pub leash_m: f64,
    /// Room the herd takes: members stay this near its middle.
    pub spread_m: f64,
    /// Hours from one drink to the next.
    pub thirst_h: f64,
    /// Steepest ground it walks on, degrees.
    pub climb_deg: f64,
    /// The plain stand-in until it has a model.
    pub look: Look,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Look {
    pub height_m: f64,
    pub length_m: f64,
    pub color: [f32; 3],
}

/// A bite, a kick, a gore.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bite {
    pub damage: f64,
    pub reach_m: f64,
    /// Seconds from one to the next.
    pub every_s: f64,
    /// Struck, it fights back while more than this share of its health is left, and runs below it.
    pub flees_below: f64,
}

/// Above 0 and below `most`; a NaN is not.
fn within(v: f64, most: f64) -> bool {
    v > 0.0 && v < most
}

impl Kind {
    #[must_use]
    pub fn awake_at(&self, hour: f64) -> bool {
        let [from, to] = self.awake;
        if from < to { (from..to).contains(&hour) } else { from <= to || hour >= from || hour < to }
    }

    fn check(&self) -> Result<(), String> {
        let positive = [
            ("walk_mps", self.walk_mps), ("run_mps", self.run_mps), ("notice_m", self.notice_m), ("safe_m", self.safe_m),
            ("roam_m", self.roam_m), ("leash_m", self.leash_m), ("spread_m", self.spread_m), ("thirst_h", self.thirst_h),
            ("climb_deg", self.climb_deg), ("health", self.health), ("look.height_m", self.look.height_m), ("look.length_m", self.look.length_m),
        ];
        if let Some((name, v)) = positive.iter().find(|(_, v)| !(v.is_finite() && *v > 0.0)) {
            return Err(format!("{name} = {v} is not above 0"));
        }
        if !(self.herds_per_km2.is_finite() && self.herds_per_km2 >= 0.0) {
            return Err("herds_per_km2 is below 0".into());
        }
        if self.herd[0] == 0 || self.herd[0] > self.herd[1] {
            return Err("herd: fewest and most, from 1 up".into());
        }
        if self.awake.iter().any(|h| !(0.0..=24.0).contains(h)) {
            return Err("awake: hours from 0 to 24".into());
        }
        if let Some(b) = self.bite {
            if [b.damage, b.reach_m, b.every_s].iter().any(|v| !(v.is_finite() && *v > 0.0)) || !(0.0..=1.0).contains(&b.flees_below) {
                return Err("bite: damage, reach_m and every_s above 0, flees_below from 0 to 1".into());
            }
        } else if !(self.hunts.is_empty() && self.guards.is_empty()) {
            return Err("it hunts or guards and has no bite".into());
        }
        if !self.guards.is_empty() && !within(self.guard_m, self.safe_m) {
            return Err("guard_m must be above 0 and less than safe_m".into());
        }
        if !self.hunts.is_empty() && !within(self.hunger_h, f64::INFINITY) {
            return Err("it hunts: hunger_h must be above 0".into());
        }
        if let Some(t) = self.guards.iter().find(|t| self.fears.contains(t)) {
            return Err(format!("it both fears and guards against \"{t}\""));
        }
        if self.safe_m <= self.notice_m {
            return Err("safe_m must be more than notice_m, or it flees and calms down in turn".into());
        }
        let hats = [self.hat_temperature_c, self.hat_slope_deg, self.hat_altitude_m, self.hat_water_distance_m, self.hat_woods];
        // Written so that a NaN fails too.
        if hats.iter().flatten().any(|h| !h.windows(2).all(|w| w[0] <= w[1])) {
            return Err("a hat's four values must not fall".into());
        }
        Ok(())
    }
}

impl WildlifeFile {
    /// Reads and checks a file; that its minds exist is [`crate::mind::Minds::check`]'s.
    pub fn parse(text: &str) -> Result<Self, FileError> {
        let file: Self = toml::from_str(text)?;
        if file.format != FORMAT {
            return Err(FileError::Invalid(format!("format {} (this build reads {FORMAT})", file.format)));
        }
        for (i, k) in file.kinds.iter().enumerate() {
            k.check().map_err(|e| FileError::Invalid(format!("{}: {e}", k.name)))?;
            if file.kinds[..i].iter().any(|o| o.name == k.name) {
                return Err(FileError::Invalid(format!("{} is there twice", k.name)));
            }
        }
        if let Some(h) = file.herds.iter().find(|h| file.kind(&h.kind).is_none() || h.count == 0) {
            return Err(FileError::Invalid(format!("a herd of {} \"{}\": no such kind, or nobody in it", h.count, h.kind)));
        }
        Ok(file)
    }

    #[must_use]
    pub fn kind(&self, name: &str) -> Option<usize> {
        self.kinds.iter().position(|k| k.name == name)
    }
}
