//! Where a fall lands (RF-6, the foot): a sheet's columns grouped into a few [`Foot`] pieces along the foot line, and the two things
//! a host makes of each: foam born at the foot ([`Foot::foam_rate`], [`Foot::radius`]) and the pool's water pushed down in pulses
//! ([`Foot::plunges`]). Maths only: the host passes the pieces on to the foam field and the reacting water.

use glam::{DVec3, Vec2};

use super::FallSheet;

/// Depth under which the water at a foot counts as dry ground.
const WET_M: f64 = 0.02; // tunables: const (maths: a film is not a pool)
/// Columns one piece takes at most: a lip of 13 gives 4 pieces.
const GROUP: usize = 4; // tunables: const (capacity: pieces per sheet)
/// Plunging bodies a piece sends at most.
const PER_PIECE: usize = 3; // tunables: const (capacity)
/// Flow per metre at which a plunge has half its strength, m²/s: a trickle lands softly.
const HALF_FLOW: f64 = 0.5; // tunables: const (maths: the saturation of flow into force)
/// Golden ratio's fraction: phases that never line up.
const PHI: f64 = 0.618_033_988_749_895; // tunables: const (maths)
/// Marks a body key as a fall's.
const KEY: u64 = 0xFA11 << 48; // tunables: const (format)

/// One piece of a fall's foot: a few neighbouring columns that land on water.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Foot {
    /// The ends of the foot line, on the receiving water's surface.
    pub from: DVec3,
    pub to: DVec3,
    /// Lip that belongs to it, metres.
    pub width: f64,
    /// m³/s for each metre of lip, mean.
    pub unit: f64,
    /// From the lip to the water, metres, mean.
    pub drop: f64,
    /// Speed at the foot, m/s, mean.
    pub speed: f64,
    /// Thickness of the water as it lands, metres.
    pub thickness: f64,
    /// Depth of the pool under it, mean.
    pub depth: f64,
}

/// A body that pushes the pool down: for `WaterBody`. Y is up; `velocity_y` is zero or negative.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Plunge {
    pub key: u64,
    pub at: DVec3,
    /// Long axis on the water (XZ), unit.
    pub axis: Vec2,
    /// Half length along the axis, half width, metres.
    pub half: Vec2,
    pub velocity_y: f32,
}

/// The feet of one sheet: its columns that land on water (deeper than a film), in runs of at most [`GROUP`] columns, evenly. A dry
/// foot gives none.
#[must_use]
#[allow(clippy::cast_precision_loss)] // counts of a few columns
pub fn feet(sheet: &FallSheet) -> Vec<Foot> {
    let wet = |i: usize| sheet.columns[i].foot_depth > WET_M;
    let mut out = Vec::new();
    let mut i = 0;
    while i < sheet.columns.len() {
        if !wet(i) {
            i += 1;
            continue;
        }
        let start = i;
        while i < sheet.columns.len() && wet(i) {
            i += 1;
        }
        let n = i - start;
        let pieces = n.div_ceil(GROUP);
        for k in 0..pieces {
            let part = &sheet.columns[start + k * n / pieces..start + (k + 1) * n / pieces];
            let weight = |w: f64| w.max(0.01);
            let total: f64 = part.iter().map(|c| weight(c.width)).sum();
            let mean = |f: &dyn Fn(&super::FallColumn) -> f64| part.iter().map(|c| f(c) * weight(c.width)).sum::<f64>() / total;
            let (unit, speed) = (mean(&|c| c.unit_discharge), mean(&|c| c.landing.length()));
            let level = mean(&|c| c.foot.y);
            let (a, b) = (part[0].foot, part[part.len() - 1].foot);
            out.push(Foot {
                from: DVec3::new(a.x, level, a.z),
                to: DVec3::new(b.x, level, b.z),
                width: part.iter().map(|c| c.width).sum(),
                unit,
                drop: mean(&|c| c.lip.y - c.foot.y),
                speed,
                thickness: unit / speed.max(0.05),
                depth: mean(&|c| c.foot_depth),
            });
        }
    }
    out
}

impl Foot {
    /// Middle of the foot line.
    #[must_use]
    pub fn middle(&self) -> DVec3 {
        self.from.midpoint(self.to)
    }

    /// Length of the foot line, metres.
    #[must_use]
    pub fn length(&self) -> f64 {
        self.from.distance(self.to)
    }

    /// Foam births per second, about `scale` * sqrt(flow per metre * drop): more water and a longer fall churn more.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn foam_rate(&self, scale: f64) -> f32 {
        (scale.max(0.0) * (self.unit.max(0.0) * self.drop.max(0.0)).sqrt()) as f32
    }

    /// Half width of the foam band, metres: wider for thicker water and a longer fall.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn radius(&self) -> f32 {
        (2.0 * self.thickness + 0.2 * self.drop.max(0.0).sqrt()).clamp(0.25, 3.0) as f32 // tunables: const (maths: a spray width)
    }

    /// Top speed of the pulses, m/s: the landing speed, scaled by `plunge`, of the share of it a trickle or a flood makes.
    #[must_use]
    pub fn strength(&self, plunge: f64) -> f64 {
        plunge.max(0.0) * self.speed * self.unit / (self.unit + HALF_FLOW)
    }

    /// The bodies that push the pool down at `time` (seconds, the water's own clock), appended to `out`: a few along the foot line,
    /// each pulsing between rest and [`Foot::strength`] downward every `pulse_s`, each a different phase. `id` tells this piece
    /// from the others (stable: the same bodies every frame).
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss, clippy::cast_sign_loss)]
    pub fn plunges(&self, id: u32, time: f64, plunge: f64, pulse_s: f64, out: &mut Vec<Plunge>) {
        let r = f64::from(self.radius());
        let n = ((self.length() / (2.0 * r)).ceil() as usize).clamp(1, PER_PIECE);
        let line = self.to - self.from;
        let axis = Vec2::new(line.x as f32, line.z as f32).normalize_or(Vec2::X);
        let top = self.strength(plunge);
        for k in 0..n {
            let phase = ((u64::from(id) * PER_PIECE as u64 + k as u64) as f64 * PHI).fract();
            let wave = 0.5 - 0.5 * (std::f64::consts::TAU * (time / pulse_s.max(0.05) + phase)).cos();
            out.push(Plunge {
                key: KEY | (u64::from(id) << 8) | k as u64,
                at: self.from + line * ((k as f64 + 0.5) / n as f64),
                axis,
                half: Vec2::new((self.length() / (2.0 * n as f64)).max(r) as f32, r as f32),
                velocity_y: (-top * wave) as f32,
            });
        }
    }
}
