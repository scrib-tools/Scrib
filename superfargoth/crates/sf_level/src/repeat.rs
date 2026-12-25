//! A piece of a level many times over (`repeat:` of [`Level`]), so that a big level stays a short file. [`Level::parse`] writes
//! the copies out as `objects` and `placed`, so a host knows nothing of it. The same file gives the same level on every
//! machine: the chances are integers scaled by a power of two, and a turn is a quarter, so there is no sine to round.

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::{Level, Object, Placed};

/// Objects and placed records, laid out again and again in columns and rows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Repeat {
    /// The first part of what its copies are called: `<name>-<copy>-<name of the part>`, copies counted from 0.
    pub name: String,
    /// Columns along x and rows along z.
    pub count: (u32, u32),
    /// Metres from one column, and from one row, to the next.
    pub spacing: (f32, f32),
    /// The middle of them all; `at` of a part is measured from the middle of its copy.
    #[serde(default)]
    pub at: Vec3,
    /// Each copy stands off its place by up to this many metres along x and along z.
    #[serde(default)]
    pub stray: f32,
    /// Each copy is turned by 0, 90, 180 or 270 degrees.
    #[serde(default)]
    pub turned: bool,
    /// Another number: other places and turns.
    #[serde(default)]
    pub seed: u64,
    #[serde(default)]
    pub objects: Vec<Object>,
    #[serde(default)]
    pub placed: Vec<Placed>,
}

/// More parts than this is a slip of the pen, not a level: reading it would only fill the memory.
const MOST_PARTS: u64 = 1_000_000; // tunables: const (a limit of the format)

/// splitmix64's finalizer over the seed, the copy and which of its chances it is.
pub(crate) fn chance(seed: u64, copy: u32, which: u64) -> u64 {
    // tunables: const (maths: splitmix64 constants)
    let mut z = seed.wrapping_add((u64::from(copy) * 4 + which + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// -1 to 1, in steps an `f32` holds exactly.
#[allow(clippy::cast_precision_loss)]
fn either_way(chance: u64) -> f32 {
    (chance >> 40) as f32 / 8_388_608.0 - 1.0 // 2^24 steps over 2^23
}

impl Repeat {
    pub(crate) fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.name.trim().is_empty() {
            out.push("needs a name".to_owned());
        }
        if self.objects.is_empty() && self.placed.is_empty() {
            out.push("needs objects or placed".to_owned());
        }
        if self.count.0 == 0 || self.count.1 == 0 || self.parts() > MOST_PARTS {
            out.push(format!("count {:?}: at least one column and one row, and {MOST_PARTS} parts at most", self.count));
        }
        if ![self.spacing.0, self.spacing.1].iter().all(|s| s.is_finite() && *s > 0.0) {
            out.push("spacing must be > 0".to_owned());
        }
        if !(self.stray.is_finite() && self.stray >= 0.0 && self.at.is_finite()) {
            out.push("needs a finite place and a stray >= 0".to_owned());
        }
        out.iter().map(|p| format!("repeat {:?}: {p}", self.name)).collect()
    }

    /// Objects and placed records of all its copies.
    fn parts(&self) -> u64 {
        u64::from(self.count.0).saturating_mul(u64::from(self.count.1)).saturating_mul((self.objects.len() + self.placed.len()) as u64)
    }

    /// Where copy `i` stands, and by how many quarters it is turned.
    #[allow(clippy::cast_precision_loss)]
    fn copy(&self, i: u32) -> (Vec3, u8) {
        let (columns, rows) = self.count;
        let along = |n: u32, of: u32, spacing: f32| (n as f32 - 0.5 * (of - 1) as f32) * spacing;
        let stray = |which| self.stray * either_way(chance(self.seed, i, which));
        let at = self.at + Vec3::new(along(i % columns, columns, self.spacing.0) + stray(0), 0.0, along(i / columns, rows, self.spacing.1) + stray(1));
        (at, if self.turned { (chance(self.seed, i, 2) >> 62) as u8 } else { 0 })
    }

    /// Writes its copies, the first `most` of them, into `level`.
    fn lay(&self, level: &mut Level, most: u32) {
        for i in 0..(self.count.0 * self.count.1).min(most) {
            let (middle, quarters) = self.copy(i);
            // As `Quat::from_rotation_y` turns: +x to -z.
            let place = |at: Vec3| middle + (0..quarters).fold(at, |p, _| Vec3::new(p.z, p.y, -p.x));
            let yaw = 90.0 * f32::from(quarters);
            let name = |part: &Option<String>| part.as_ref().map(|part| format!("{}-{i}-{part}", self.name));
            level.objects.extend(self.objects.iter().map(|o| Object { name: name(&o.name), at: place(o.at), yaw: o.yaw + yaw, ..o.clone() }));
            level.placed.extend(self.placed.iter().map(|p| Placed { name: name(&p.name), at: place(p.at), yaw: p.yaw + yaw, ..p.clone() }));
        }
    }
}

impl Level {
    /// The level with the first `most` copies of each `repeat` among its own objects and placed records, which come first.
    fn laid_out(&self, most: u32) -> Self {
        let mut level = Self { repeat: Vec::new(), ..self.clone() };
        for repeat in &self.repeat {
            repeat.lay(&mut level, most);
        }
        level
    }

    /// The level as it stands, with the stones of its courses among its rocks, or what is wrong with it.
    pub(crate) fn built(self) -> Result<Self, Vec<String>> {
        let mut level = self.repeated()?;
        if let Some(land) = &mut level.land {
            land.strew();
        }
        Ok(level)
    }

    /// With its copies written out. A part's own mistake is told once, not for every copy.
    fn repeated(self) -> Result<Self, Vec<String>> {
        let sound = |problems: Vec<String>| if problems.is_empty() { Ok(()) } else { Err(problems) };
        if self.repeat.is_empty() {
            return sound(self.problems()).map(|()| self);
        }
        sound(self.repeat.iter().flat_map(Repeat::problems).collect())?;
        // Each may be within the limit and all of them far over it.
        if self.repeat.iter().fold(0, |n: u64, r| n.saturating_add(r.parts())) > MOST_PARTS {
            return Err(vec![format!("repeat: {MOST_PARTS} parts at most, all of them together")]);
        }
        sound(self.laid_out(1).problems())?;
        let level = self.laid_out(u32::MAX);
        sound(level.problems()).map(|()| level)
    }
}
