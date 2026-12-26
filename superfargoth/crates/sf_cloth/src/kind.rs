//! The record of one kind of cloth: what a file says ([`ClothKind`]) and what is refused ([`ClothKind::check`]).

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError};

/// Record kind of a kind of cloth.
pub const KIND: &str = "sf.cloth.kind";
/// The most single points one cloth is held at.
pub const MAX_POINTS: usize = 8; // tunables: const (capacity: the shader's point slots)

/// Registers [`KIND`] and [`crate::PARTS_KIND`] with `db`.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<ClothKind>(KIND)?;
    db.register_serde::<crate::ClothParts>(crate::PARTS_KIND)
}

/// One kind of cloth (record [`KIND`]). Cloth space: `u` across the width, `v` down the drop, both 0-1, (0, 0) the upper left
/// corner seen from the front.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClothKind {
    /// Width and drop in metres of a made mesh. Left out for cloth that is a piece of a model: its size comes from the model.
    #[serde(default)]
    pub size_m: Option<(f32, f32)>,
    pub held: Held,
    /// Weight per area, kg/m². The wind has to lift it.
    pub weight_kg_m2: f32,
    /// 0 = silk, 1 = a board: longer and lower waves, fewer folds; at 1 no wave is left.
    #[serde(default)]
    pub stiffness: f32,
    /// How the air grips it: its force over `½ · air density · speed² · area` (a drag coefficient). A flat sheet across the wind is
    /// about 1.2, a flag that flies along it far less.
    pub air_grip: f32,
    /// How far a wave turns the cloth out of its line in a strong wind, degrees.
    pub flutter_deg: f32,
    /// Tight cloth only: how deep the wind can press it, as a share of its shorter side.
    #[serde(default)]
    pub billow: f32,
    /// Share of the light that comes through, 0-1.
    #[serde(default)]
    pub light_through: f32,
    /// The part of [`ClothKind::light_through`] that goes straight on between the threads: in it the sun's disc is seen. 0 = none, as in
    /// thick cloth. Little is much: at 0.005 the disc is already white.
    #[serde(default)]
    pub gaps: f32,
    /// Of the other light through it, the share that makes a glow where a light stands behind; the rest is spread evenly.
    #[serde(default)]
    pub glow: f32,
    /// How far from straight on that glow is half as bright, degrees: small in thin cloth, wide in thick.
    #[serde(default = "thirty")]
    pub glow_deg: f32,
    /// How much its fuzz of short fibres shines when it is seen from the side: 0 silk or leather, 1 velvet.
    #[serde(default)]
    pub sheen: f32,
    /// How far the fibres stand up: small gives a thin bright edge, 1 a glow over all of it.
    #[serde(default = "half")]
    pub sheen_roughness: f32,
    /// The colour of that shine: 0 white, 1 the cloth's own.
    #[serde(default)]
    pub sheen_tint: f32,
    /// Whether near the player it is simulated and can be touched.
    #[serde(default)]
    pub touch: bool,
    /// Height above the ground the wind is read at, metres (the wind is weaker near the ground).
    pub wind_height_m: f32,
}

fn half() -> f32 {
    0.5
}

fn thirty() -> f32 {
    30.0
}

/// What holds the cloth: whole edges, single points, or both.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Held {
    #[serde(default)]
    pub edges: Vec<Edge>,
    /// Points `(u, v)` in cloth space, corners or anywhere else; up to [`MAX_POINTS`].
    #[serde(default)]
    pub points: Vec<(f32, f32)>,
}

/// An edge of the cloth seen from the front.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Edge {
    /// `u` = 0.
    Left,
    /// `u` = 1.
    Right,
    /// `v` = 0.
    Top,
    /// `v` = 1.
    Bottom,
}

/// What [`Held`] comes to: which of the three shapes the wind gives the cloth.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hold {
    /// Held along one side (a flag): flies out from it all round, hangs down in a lull.
    Left,
    /// As [`Hold::Left`], from the other side.
    Right,
    /// Held along the top (a banner): swings out as a whole.
    Top,
    /// Held on several sides or corners (a tent wall, a sail): stays, bulges, shivers.
    Tight,
}

impl Held {
    /// The shape these edges and points give. Points that all lie along one side hold it like that side; one lone point is not
    /// enough.
    pub fn hold(&self) -> Result<Hold, String> {
        let along = |edge: Edge| {
            self.edges.iter().all(|e| *e == edge)
                && self.points.iter().all(|p| edge.off(*p).abs() < 1e-4)
                && (!self.edges.is_empty() || self.points.iter().any(|p| edge.along(*p) != edge.along(self.points[0])))
        };
        match (self.edges.len(), self.points.len()) {
            (0, 0) => Err("held by nothing: it needs an edge or at least two points".into()),
            (0, 1) => Err("held at one point only: it needs an edge or at least two points".into()),
            _ if along(Edge::Left) => Ok(Hold::Left),
            _ if along(Edge::Right) => Ok(Hold::Right),
            _ if along(Edge::Top) => Ok(Hold::Top),
            _ if along(Edge::Bottom) => Err("held along its bottom only, it would fall over: turn it round and hold its Top".into()),
            _ => Ok(Hold::Tight),
        }
    }

    /// Where on the cloth the wind that moves all of it is read, in cloth space: in the middle of what holds it at one side, in the
    /// middle of the cloth when it is held all round.
    #[must_use]
    pub fn middle(&self) -> (f32, f32) {
        match self.hold().unwrap_or(Hold::Top) {
            Hold::Left => (0.0, 0.5),
            Hold::Right => (1.0, 0.5),
            Hold::Top => (0.5, 0.0),
            Hold::Tight => (0.5, 0.5),
        }
    }
}

impl Edge {
    /// How far a point is from the edge, in cloth space.
    fn off(self, (u, v): (f32, f32)) -> f32 {
        match self {
            Edge::Left => u,
            Edge::Right => 1.0 - u,
            Edge::Top => v,
            Edge::Bottom => 1.0 - v,
        }
    }

    /// Where along the edge it is; exact bits, to tell one point given twice.
    fn along(self, (u, v): (f32, f32)) -> u32 {
        match self {
            Edge::Left | Edge::Right => v.to_bits(),
            Edge::Top | Edge::Bottom => u.to_bits(),
        }
    }
}

impl ClothKind {
    /// Why this record can't be used, in words for its author.
    pub fn check(&self) -> Result<(), String> {
        let within = |name: &str, value: f32, min: f32, max: f32| {
            if (min..=max).contains(&value) { Ok(()) } else { Err(format!("{name} is {value}: it goes from {min} to {max}")) }
        };
        if let Some((width, drop)) = self.size_m {
            within("size_m, width", width, 0.05, 100.0)?;
            within("size_m, drop", drop, 0.05, 100.0)?;
        }
        if self.held.points.len() > MAX_POINTS {
            return Err(format!("held at {} points: {MAX_POINTS} at most", self.held.points.len()));
        }
        for (u, v) in &self.held.points {
            within("a held point's u", *u, 0.0, 1.0)?;
            within("a held point's v", *v, 0.0, 1.0)?;
        }
        let hold = self.held.hold()?;
        within("weight_kg_m2", self.weight_kg_m2, 0.01, 20.0)?;
        within("stiffness", self.stiffness, 0.0, 1.0)?;
        within("air_grip", self.air_grip, 0.0, 3.0)?;
        within("flutter_deg", self.flutter_deg, 0.0, 45.0)?;
        // Tight cloth gets longer when it bulges: at a tenth of its span by about 3 %.
        within("billow", self.billow, 0.0, 0.1)?;
        within("light_through", self.light_through, 0.0, 1.0)?;
        within("gaps", self.gaps, 0.0, 1.0)?;
        if self.gaps > self.light_through {
            return Err(format!("gaps is {}: it is a part of light_through, {}", self.gaps, self.light_through));
        }
        within("glow", self.glow, 0.0, 1.0)?;
        within("glow_deg", self.glow_deg, 2.0, 90.0)?;
        within("sheen", self.sheen, 0.0, 1.0)?;
        within("sheen_roughness", self.sheen_roughness, 0.05, 1.0)?;
        within("sheen_tint", self.sheen_tint, 0.0, 1.0)?;
        within("wind_height_m", self.wind_height_m, 0.0, 1000.0)?;
        if hold != Hold::Tight && self.billow > 0.0 {
            return Err("billow is for tight cloth (held on several sides or corners); this one hangs free and swings".into());
        }
        Ok(())
    }
}
