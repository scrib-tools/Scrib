//! The spray of a fall (RF-6): what a sheet's numbers say about the drops it throws and the mist that stands over its foot.
//! Maths only, one [`Spray`] a sheet; what draws the particles turns the rates into its own settings. All of it grows with the
//! flow per metre of lip and with the drop, and is nothing without either.

use glam::{DVec2, DVec3};

use super::FallSheet;

/// Flow per metre under which a sheet makes no spray, m²/s: a wet rock.
const DRY: f64 = 0.005; // tunables: const (maths: a film is not a fall)
const GRAVITY: f64 = 9.81; // tunables: const (physics)
/// Share of the landing's own height (speed² / 2g) the mist rises to.
const RISE: f64 = 0.5; // tunables: const (maths: scaled by the look's own height setting)

/// What one sheet sprays with, means weighted by the flow. World XZ around the sheet's origin, heights in metres.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spray {
    /// Middle of the foot line, on the water or ground it lands on.
    pub at: DVec3,
    /// The way the water leaves the lip (XZ), unit.
    pub along: DVec2,
    /// Lip that belongs to it, metres.
    pub width: f64,
    /// From the lip to the foot, metres: down, and along [`Self::along`].
    pub drop: f64,
    pub run: f64,
    /// m³/s for each metre of lip.
    pub unit: f64,
    /// Speed at the foot, m/s, and the seconds of fall.
    pub speed: f64,
    pub time: f64,
}

impl Spray {
    /// The spray of `sheet`; `None` where nothing (or a film) falls.
    #[must_use]
    pub fn of(sheet: &FallSheet) -> Option<Self> {
        let width: f64 = sheet.columns.iter().map(|c| c.width.max(0.0)).sum();
        let flow: f64 = sheet.columns.iter().map(|c| c.width.max(0.0) * c.unit_discharge.max(0.0)).sum();
        if width <= 0.0 || flow / width < DRY {
            return None;
        }
        let mean = |f: &dyn Fn(&super::FallColumn) -> f64| sheet.columns.iter().map(|c| f(c) * c.width.max(0.0) * c.unit_discharge.max(0.0)).sum::<f64>() / flow;
        let at = DVec3::new(mean(&|c| c.foot.x), mean(&|c| c.foot.y), mean(&|c| c.foot.z));
        let lip = DVec3::new(mean(&|c| c.lip.x), mean(&|c| c.lip.y), mean(&|c| c.lip.z));
        let out = DVec2::new(at.x - lip.x, at.z - lip.z);
        let drop = lip.y - at.y;
        (drop > 0.0).then(|| Self {
            at,
            along: out.normalize_or(DVec2::Y),
            width,
            drop,
            run: out.length(),
            unit: flow / width,
            speed: mean(&|c| c.landing.length()),
            time: mean(&|c| c.time),
        })
    }

    /// How hard each metre of lip churns, `sqrt(flow per metre * drop)`: the foot's foam goes by the same number.
    #[must_use]
    pub fn churn(&self) -> f64 {
        (self.unit.max(0.0) * self.drop.max(0.0)).sqrt()
    }

    /// Particles born each second along the whole lip, `per_m` of them for each metre at a churn of 1.
    #[must_use]
    pub fn rate(&self, per_m: f64) -> f64 {
        per_m.max(0.0) * self.width * self.churn()
    }

    /// How high over the foot the mist stands, metres: half the height the landing speed would climb back to.
    #[must_use]
    pub fn rise(&self) -> f64 {
        RISE * self.speed * self.speed / (2.0 * GRAVITY)
    }
}

/// The at most `n` sprays within `reach` metres of `eye`, nearest first, as indices. `eye` is in the sprays' own frame.
#[must_use]
pub fn nearest(sprays: &[Spray], eye: DVec3, reach: f64, n: usize) -> Vec<usize> {
    let mut near: Vec<(f64, usize)> = sprays.iter().enumerate().map(|(i, s)| (s.at.distance(eye), i)).filter(|(d, _)| *d < reach).collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.truncate(n);
    near.into_iter().map(|(_, i)| i).collect()
}

/// What every rate is multiplied by so that `alive` particles in all (rate times life, summed) stay within `cap`.
#[must_use]
pub fn share_of_cap(alive: f64, cap: f64) -> f64 {
    if alive > cap.max(0.0) { cap.max(0.0) / alive } else { 1.0 }
}
