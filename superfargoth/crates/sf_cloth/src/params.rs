//! What the shader needs of one kind of cloth in one size, packed ([`ClothParams`], WGSL `ClothParams`).

use glam::{Vec2, Vec4};

use crate::bend::held_back;
use crate::{BendSettings, ClothKind, Edge, Hold, MAX_POINTS};

/// Seconds after which the shader clock starts again at 0 (Bevy's `globals.time`).
// tunables: const (the engine's fixed wrap period of its shader clock)
pub const TIME_WRAP_S: f32 = 3600.0;
/// Air's density at sea level and 15 °C, kg/m³.
pub(crate) const AIR_KG_M3: f32 = 1.225; // tunables: const (physics)
/// Gravity, m/s².
pub(crate) const G_MPS2: f32 = 9.81; // tunables: const (physics)

/// `hz` rounded to whole cycles per [`TIME_WRAP_S`], so a wave does not jump when the shader clock starts again.
#[must_use]
pub fn quantise_hz(hz: f32) -> f32 {
    (hz * TIME_WRAP_S).round() / TIME_WRAP_S
}

/// WGSL `ClothParams`: twelve `vec4<f32>`, 192 bytes, std140 and std430 alike.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClothParams {
    /// Width and drop (m), which shape (0 from a side, 1 from the top, 2 tight), the held side's `u`.
    pub size: Vec4,
    /// Air force over weight per (m/s)², sine of the calm folds' angle, billow depth (m), shiver's share of the flutter.
    pub force: Vec4,
    /// Waves over the length in light, middling and strong wind; how far they turn the cloth (rad).
    pub waves: Vec4,
    /// Their frequencies (Hz, whole cycles an hour); calm folds over the length.
    pub hertz: Vec4,
    /// Wind speeds of the three waves (m/s); how far a calm fold turns (rad).
    pub bands: Vec4,
    /// How a wave's phase runs over the cloth: per share of the way out from the hold and per share across it (tight cloth: per `u`
    /// and per `v`); the length the waves are counted on (m); the air's grip along the sheet over its grip across it.
    pub crest: Vec4,
    /// Tight cloth, 1 or 0: held left, right, top, bottom.
    pub edges: Vec4,
    /// Tight cloth: held points, 1 over the most the hold leaves, square of the reach of a point's hold (m²), unused.
    pub tight: Vec4,
    /// Held points in cloth space, two in each.
    pub points: [Vec4; MAX_POINTS / 2],
}

impl ClothParams {
    /// Packs a checked kind ([`ClothKind::check`]) for a cloth of `size_m` (width, drop). What can't be held hangs from its top.
    #[must_use]
    pub fn new(kind: &ClothKind, size_m: (f32, f32), settings: &BendSettings) -> Self {
        let size = Vec2::new(size_m.0, size_m.1).max(Vec2::splat(1e-3));
        let hold = kind.held.hold().unwrap_or(Hold::Top);
        let s = settings;
        let slant = s.crest_slant;
        let (shape, from, length, crest) = match hold {
            Hold::Left => (0.0, 0.0, size.x, Vec2::new(1.0, slant * size.y / size.x)),
            Hold::Right => (0.0, 1.0, size.x, Vec2::new(1.0, slant * size.y / size.x)),
            Hold::Top => (1.0, 0.0, size.y, Vec2::new(1.0, slant * size.x / size.y)),
            // Tight cloth shivers aslant, or a wave would lie along one held edge.
            Hold::Tight => (2.0, 0.0, size.max_element(), size / size.max_element() * std::f32::consts::FRAC_1_SQRT_2),
        };
        let bands = [s.light_wind_mps, (s.light_wind_mps * s.strong_wind_mps).sqrt(), s.strong_wind_mps];
        // A stiff cloth takes longer waves and lower ones.
        let longer = 1.0 - 0.5 * kind.stiffness;
        let waves = [s.light_waves, (s.light_waves * s.strong_waves).sqrt(), s.strong_waves].map(|n| n * longer);
        let hertz = |i: usize| quantise_hz((s.wave_speed * bands[i] * waves[i] / length).min(s.max_hz));
        let span = size.min_element();
        let edge = |edge| if kind.held.edges.contains(&edge) { 1.0 } else { 0.0 };
        let mut points = [Vec4::ZERO; MAX_POINTS / 2];
        for (i, &(u, v)) in kind.held.points.iter().take(MAX_POINTS).enumerate() {
            let pair = &mut points[i / 2];
            *pair = if i % 2 == 0 { Vec4::new(u, v, 0.0, 0.0) } else { Vec4::new(pair.x, pair.y, u, v) };
        }
        #[expect(clippy::cast_precision_loss, reason = "at most MAX_POINTS")]
        let count = kind.held.points.len().min(MAX_POINTS) as f32;
        let mut params = Self {
            size: Vec4::new(size.x, size.y, shape, from),
            force: Vec4::new(
                0.5 * AIR_KG_M3 * kind.air_grip / (kind.weight_kg_m2 * G_MPS2),
                s.fold_deg.to_radians().sin(),
                kind.billow * span,
                s.shiver,
            ),
            waves: Vec4::new(waves[0], waves[1], waves[2], kind.flutter_deg.to_radians() * (1.0 - kind.stiffness)),
            hertz: Vec4::new(hertz(0), hertz(1), hertz(2), s.folds * longer),
            bands: Vec4::new(bands[0], bands[1], bands[2], s.fold_turn_deg.to_radians()),
            crest: Vec4::new(crest.x, crest.y, length, s.along_grip),
            edges: Vec4::new(edge(Edge::Left), edge(Edge::Right), edge(Edge::Top), edge(Edge::Bottom)),
            tight: Vec4::new(count, 1.0, (s.point_hold * span).powi(2), 0.0),
            points,
        };
        if hold == Hold::Tight {
            params.tight.y = 1.0 / most_free(&params);
        }
        params
    }

    /// The floats to upload, in the shader's order.
    #[must_use]
    pub fn to_array(&self) -> [[f32; 4]; 8 + MAX_POINTS / 2] {
        let p = &self.points;
        [self.size, self.force, self.waves, self.hertz, self.bands, self.crest, self.edges, self.tight, p[0], p[1], p[2], p[3]].map(|v| v.to_array())
    }

    /// The deepest a tight cloth moves out of its plane, billow, sag and shiver together (m).
    pub(crate) fn deepest(&self) -> f32 {
        let shiver = self.waves.w * self.force.w * self.crest.z / (std::f32::consts::TAU * self.waves.truncate().min_element());
        self.force.z + shiver
    }

    /// The shortest wave of the cloth (m), the calm folds included.
    pub(crate) fn shortest_wave_m(&self) -> f32 {
        let folds = if self.size.z == 0.0 { self.hertz.w } else { 0.0 };
        self.crest.z / self.waves.truncate().max_element().max(folds)
    }
}

/// The largest [`held_back`] anywhere on a tight cloth, sampled.
fn most_free(params: &ClothParams) -> f32 {
    const STEPS: u16 = 32; // tunables: const (resolution of a maximum search)
    let at = |i: u16| f32::from(i) / f32::from(STEPS);
    let mut most = 0.0f32;
    for i in 0..=STEPS {
        for j in 0..=STEPS {
            most = most.max(held_back(params, Vec2::new(at(i), at(j))));
        }
    }
    most.max(1e-6)
}
