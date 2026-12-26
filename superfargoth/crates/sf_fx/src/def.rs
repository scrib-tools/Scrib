//! The effect record: what a file says ([`EffectDef`]) and what is refused ([`EffectDef::check`]).

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError};

/// Record kind of an effect; the record id is the name it is asked for by.
pub const KIND: &str = "sf.fx.effect";
/// The most keys `size_m` takes: what one instance's properties hold.
pub const MAX_KEYS: usize = 4; // tunables: const (format: the shader's key slots)
/// The most keys `color` takes.
pub const MAX_COLOR_KEYS: usize = 8; // tunables: const (format: the shader's key slots)
/// The most frames a flipbook has along one side of its picture.
const MAX_FRAMES: u32 = 256; // tunables: const (safety capacity of the format)
/// The most particles one emitter can have alive.
pub const MAX_CAPACITY: u32 = 4096; // tunables: const (capacity: the largest slab an emitter gets)

/// Registers [`KIND`] and who asks for effects ([`crate::SPELL_KIND`]) with `db`.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<EffectDef>(KIND)?;
    db.register_serde::<crate::Shed>(crate::SHED_KIND)?;
    db.register_serde::<crate::SpellFx>(crate::SPELL_KIND)?;
    db.register_serde::<crate::StandInFx>(crate::STAND_IN_KIND)?;
    db.register_serde::<crate::SurfaceFx>(crate::SURFACE_KIND)?;
    db.register_serde::<crate::WaterFx>(crate::WATER_KIND)
}

/// One effect (record [`KIND`]): emitters that play together.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EffectDef {
    /// Asked for farther than this from the eye, it does not start.
    #[serde(default = "default_max_distance_m")]
    pub max_distance_m: f32,
    pub emitters: Vec<EmitterDef>,
}

/// One kind of particle of an effect: how it is born, moves and looks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(clippy::struct_excessive_bools)] // words of the file
pub struct EmitterDef {
    pub spawn: Spawn,
    #[serde(default)]
    pub shape: Shape,
    /// Speed at birth, m/s: from, to; below 0 the other way.
    #[serde(default)]
    pub speed: (f32, f32),
    /// How long a particle lives, seconds: from, to.
    pub life_s: (f32, f32),
    /// Share of gravity; below 0 it rises.
    #[serde(default)]
    pub gravity: f32,
    /// A steady pull along the emitter's own axes, m/s² (+Y its direction); turns with it.
    #[serde(default)]
    pub pull: [f32; 3],
    /// How fast the air takes its speed, 1/s.
    #[serde(default)]
    pub drag: f32,
    /// Share of the wind it goes with (needs `drag`: that is what the wind pulls at).
    #[serde(default)]
    pub wind: f32,
    /// Width over its life: (share of the life 0-1, metres), up to [`MAX_KEYS`].
    pub size_m: Vec<(f32, f32)>,
    /// Seconds in which its card grows from nothing at birth, and shrinks to nothing before its end, on top of `size_m`.
    #[serde(default)]
    pub grow_s: f32,
    #[serde(default)]
    pub fade_s: f32,
    /// Linear RGB and opacity over its life: (share of the life 0-1, colour), up to [`MAX_COLOR_KEYS`].
    pub color: Vec<(f32, [f32; 4])>,
    /// How far its card is turned at birth, from, to, and how fast it turns on, degrees and degrees a second ([`Facing::Camera`]).
    /// [`Facing::Tumble`]: how far it is tipped over from lying flat, and how fast it tips on, about a level axis of its own; each
    /// half to all of `spin_deg_s`, one way or the other.
    #[serde(default)]
    pub start_deg: (f32, f32),
    #[serde(default)]
    pub spin_deg_s: f32,
    /// Its particles go with the emitter when that moves (they do not turn with it). Otherwise they stay where they are.
    #[serde(default)]
    pub clings: bool,
    #[serde(default)]
    pub blend: Blend,
    #[serde(default)]
    pub light: Light,
    #[serde(default)]
    pub facing: Facing,
    /// [`Facing::Velocity`]: how long the streak is, in seconds of its own way.
    #[serde(default)]
    pub stretch_s: f32,
    /// [`Facing::Upright`], [`Facing::Tumble`]: its height in widths (`size_m`).
    #[serde(default = "one")]
    pub tall: f32,
    /// [`Facing::Upright`]: its tip leans as far as the wind blows in this many seconds; bent over, it does not get longer.
    #[serde(default)]
    pub lean: f32,
    /// It swings from side to side on its way, as what is light and flat does in the air.
    #[serde(default)]
    pub sway: Option<Sway>,
    /// It comes to rest on the ground it was asked for over (`PlayFx::ground`) and lies there so many seconds, from, to, flat if it is a
    /// [`Facing::Tumble`]. `size_m` and `color` then stay where they were on its way; `fade_s` still ends it. (0, 0): it knows no ground.
    #[serde(default)]
    pub lies_s: (f32, f32),
    /// It lives under water: it dims with its own depth, the water between it and the eye hides it, and over the surface it is not
    /// drawn. Seen by an eye under water only. Lit, and none of the richer cards (`erode`, `core`, `cover`, `flipbook`). Not for
    /// [`crate::StandingFx`].
    #[serde(default)]
    pub in_water: bool,
    /// A picture on the card instead of the round soft one.
    #[serde(default)]
    pub texture: Option<String>,
    /// Metres before a wall or the ground over which its card fades, instead of being cut by it; 0: it is cut.
    #[serde(default)]
    pub soft_m: f32,
    /// Moving noise bends its card and eats it away as its opacity falls: `color`'s opacity then says how much of the card is left,
    /// not how see-through it is.
    #[serde(default)]
    pub erode: Option<Erode>,
    /// Linear RGB where the card is thick (its middle, where nothing is eaten); `color` stays its edge's.
    #[serde(default)]
    pub core: Option<[f32; 3]>,
    /// How much it covers what is behind it, whatever `blend` says: 0 adds its light, 1 lies over it, between them it does both.
    #[serde(default)]
    pub cover: Option<f32>,
    /// `texture` is a sheet of frames that play on the card ([`Flipbook`]); takes the place of `erode`.
    #[serde(default)]
    pub flipbook: Option<Flipbook>,
    /// A flame with depth, looked through step by step ([`Volume`]). Drawn for what stands ([`crate::StandingFx`]) while `fx.flame.volume`
    /// is on; everywhere else the emitter is what its other words say.
    #[serde(default)]
    pub volume: Option<Volume>,
    /// Each particle is one drop's splash that stands where it was born ([`Coronet`]) instead of a card. Alone with `size_m`, `color`, `light`.
    #[serde(default)]
    pub coronet: Option<Coronet>,
    /// The most particles alive at once.
    #[serde(default = "default_capacity")]
    pub capacity: u32,
    /// Takes the tint, and the size, of what asked for it.
    #[serde(default = "yes")]
    pub inherit_tint: bool,
    #[serde(default = "yes")]
    pub inherit_size: bool,
}

/// When particles are born.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Spawn {
    /// So many at once, when it starts.
    Burst(u32),
    /// So many a second, until it is stopped.
    Rate(f32),
    /// So many a metre of its way, until it is stopped.
    PerMetre(f32),
    /// One, there as long as its emitter stands ([`EffectDef::with_depth`]). No word of the files.
    #[serde(skip)]
    Stays,
}

/// Where particles are born, +Y being the direction the effect was asked for, and which way they leave.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Shape {
    /// At the place itself, to all sides.
    #[default]
    Point,
    /// Within a ball, outward.
    Sphere { radius: f32 },
    /// On a disc across the direction, outward along it.
    Disc { radius: f32 },
    /// On a disc across the direction, along it to within `angle_deg` (0-180).
    Cone {
        #[serde(default)]
        radius: f32,
        angle_deg: f32,
    },
    /// In a box of these half sizes, along the direction.
    Box { half: [f32; 3] },
    /// In a box of these half sizes, leaving at `tilt_deg` from the direction, turned round it by `turn_deg` from +X to -Z; both from,
    /// to, as many to each degree.
    Aimed { half: [f32; 3], tilt_deg: (f32, f32), turn_deg: (f32, f32) },
    /// Where what falls from the sky lands, as many at each distance from the place out to `half_m`; leaving to within `angle_deg`
    /// (0-180) of its way there ([`On`]). Nothing is born while nothing falls. Not for [`crate::StandingFx`].
    Landing {
        half_m: f32,
        on: On,
        #[serde(default)]
        angle_deg: f32,
    },
}

/// What of the world the sky reaches a [`Shape::Landing`] is on, and which way its particles leave.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum On {
    /// The ground, roofs, things: along the surface's normal.
    Ground,
    /// Open water: up.
    Water,
    /// The edge of a roof or a ledge: down. Its life ends where it meets the ground, if gravity takes it there within `life_s`.
    Edge,
    /// The ground, or the water, below such an edge: up.
    UnderEdge,
}

/// How a particle covers what is behind it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Blend {
    /// Over it (smoke, dust, drops).
    #[default]
    Blend,
    /// Added to it (fire, sparks, magic).
    Add,
}

/// Where a particle's light comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Light {
    /// From the sun, the moon and the sky.
    #[default]
    Lit,
    /// Its own (`emitters.md`): on screen `colour × (on_screen + nits × exposure)`.
    Glow {
        nits: f32,
        #[serde(default)]
        on_screen: f32,
    },
}

/// Noise on a card ([`EmitterDef::erode`]), another for each particle; sizes grow with what asked for it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Erode {
    /// How wide its coarse blobs are, metres; finer ones of half the size lie in them.
    pub cell_m: f32,
    /// How fast they run to the card's top, m/s.
    #[serde(default)]
    pub rise_m_s: f32,
    /// How far they push the card's picture aside at its top, in widths of the card; less further down, not at all at its foot.
    #[serde(default)]
    pub bend: f32,
    /// How soft the eaten edge is: the share of its thickness over which the card comes up from nothing.
    #[serde(default)]
    pub feather: f32,
}

/// A sheet of frames, in rows from the top left, as `superfargoth/tools/fluid_sheet` makes them; no colours but numbers. Its upper page:
/// R the light of the flame (`color` where it is weak, `core` where it is strong), G how much it covers, B and A the way to the next
/// frame, right and up (0.5: none). A frame goes over into the next along that way. Half of the cards show it mirrored.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flipbook {
    pub columns: u32,
    pub rows: u32,
    /// Frames a second, round and round, each card from a frame of its own; 0: once through over its life.
    #[serde(default)]
    pub per_s: f32,
    /// The longest way in the sheet, in widths of a frame.
    #[serde(default)]
    pub motion: f32,
    /// It has a lower page: how much light gets through from the right, the left, above and below. With [`Light::Lit`] the sun and the
    /// lamps then light the card from where they stand.
    #[serde(default)]
    pub lit: bool,
}

/// One flame of moving noise in a box that stands on the emitter's place, `size_m` wide (as it is half way through a life) and `tall`
/// times as high; its tip goes with the wind (`lean`). `color` is its cool edge, `core` its hot middle. Each has noise of its own, by its place.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Volume {
    /// In how many steps a pixel looks through it: finer, and dearer ([`FlameSettings::steps`]).
    pub steps: f32,
    /// How fast its noise climbs, in heights of the flame a second.
    pub rise_per_s: f32,
    /// How much it tears and sways: a candle hardly, a fire of logs more than 1.
    #[serde(default = "one")]
    pub calm: f32,
    /// How wide it is in its box; about 1.6 fills it.
    #[serde(default = "one")]
    pub fat: f32,
    /// How much it hides what is behind it.
    pub thick: f32,
    /// Its light where it is hottest, in place of `light` ([`Light::Glow`]); 1 on screen is white before the tone curve.
    pub nits: f32,
    #[serde(default)]
    pub on_screen: f32,
}

/// The crown of water a drop throws up: a thin wall on a round foot `size_m` wide, along the way the particle leaves (on the ground: along
/// its normal), that opens, tears into jets and falls back within its life. Seen from every side, its far wall through its near one.
/// No two are alike.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Coronet {
    /// How high its jets get, in widths of its foot.
    pub tall: f32,
    /// How far its wall leans outward: 0 straight up, 1 by 45 degrees.
    pub flare: f32,
    /// How many jets its rim breaks into.
    pub teeth: u32,
    /// How much the thin wall hides seen from its front, 0 to 1; its rim, its jets and its sides hide more.
    pub film: f32,
}

/// The most jets a [`Coronet`] has.
const MAX_TEETH: u32 = 64; // tunables: const (safety capacity of the format)

/// What the player's settings make of a [`Coronet`]: shares of what each file says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoronetSettings {
    pub size: f32,
    pub opacity: f32,
}

impl Coronet {
    fn wrong(&self, on: &EmitterDef) -> Vec<String> {
        let mut wrong = Vec::new();
        if !(self.tall.is_finite() && self.tall > 0.0) {
            wrong.push(format!("coronet tall {} must be above 0", self.tall));
        }
        if !(self.flare.is_finite() && self.flare >= 0.0) {
            wrong.push(format!("coronet flare {} must be 0 or more", self.flare));
        }
        if !(1..=MAX_TEETH).contains(&self.teeth) {
            wrong.push(format!("coronet teeth {} must be 1 to {MAX_TEETH}", self.teeth));
        }
        if !(0.0..=1.0).contains(&self.film) {
            wrong.push(format!("coronet film {} must be 0 to 1", self.film));
        }
        let others = [
            ("texture", on.texture.is_some()),
            ("erode", on.erode.is_some()),
            ("core", on.core.is_some()),
            ("cover", on.cover.is_some()),
            ("flipbook", on.flipbook.is_some()),
            ("volume", on.volume.is_some()),
            ("sway", on.sway.is_some()),
            ("soft_m", on.soft_m > 0.0),
            ("lies_s", on.lies_s.1 > 0.0),
            ("in_water", on.in_water),
            ("facing", on.facing != Facing::Camera),
        ];
        wrong.extend(others.into_iter().filter(|(_, said)| *said).map(|(name, _)| format!("coronet and {name} are both said, it takes one")));
        wrong
    }
}

/// The fewest and the most steps through a [`Volume`].
pub const VOLUME_STEPS: (f32, f32) = (4.0, 64.0); // tunables: const (safety capacity of the format)

/// What the player's settings make of a [`Volume`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlameSettings {
    /// They are drawn with depth at all.
    pub volume: bool,
    /// Shares of what each file says.
    pub steps: f32,
    pub bright: f32,
}

impl Volume {
    fn wrong(&self, on: &EmitterDef) -> Vec<String> {
        let mut wrong = Vec::new();
        for (name, v) in [("rise_per_s", self.rise_per_s), ("calm", self.calm), ("thick", self.thick), ("nits", self.nits), ("on_screen", self.on_screen)] {
            if !(v.is_finite() && v >= 0.0) {
                wrong.push(format!("volume {name} {v} must be 0 or more"));
            }
        }
        if !(self.fat.is_finite() && self.fat > 0.0) {
            wrong.push(format!("volume fat {} must be above 0", self.fat));
        }
        if !(VOLUME_STEPS.0..=VOLUME_STEPS.1).contains(&self.steps) {
            wrong.push(format!("volume steps {} must be {} to {}", self.steps, VOLUME_STEPS.0, VOLUME_STEPS.1));
        }
        if on.erode.is_some() {
            wrong.push("volume and erode are both said, it takes one".to_owned());
        }
        if on.in_water {
            wrong.push("volume and in_water are both said, it takes one".to_owned());
        }
        wrong
    }
}

/// What keys over a life are half way through it.
fn half_way<const N: usize>(keys: &[(f32, [f32; N])]) -> [f32; N] {
    const HALF: f32 = 0.5; // tunables: const (maths)
    let after = keys.partition_point(|k| k.0 <= HALF);
    let (Some(last), Some(next)) = (after.checked_sub(1).and_then(|i| keys.get(i)), keys.get(after)) else {
        return keys.get(after).or(keys.last()).map_or([0.0; N], |k| k.1);
    };
    let way = (HALF - last.0) / (next.0 - last.0);
    std::array::from_fn(|i| last.1[i] + (next.1[i] - last.1[i]) * way)
}

/// A swing aside ([`EmitterDef::sway`]), each particle its own way and in its own time.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sway {
    /// How far to each side, metres.
    pub aside_m: f32,
    /// Seconds there and back.
    pub every_s: f32,
    /// How far a [`Facing::Tumble`] card tips over with it at the ends, degrees.
    #[serde(default)]
    pub tilt_deg: f32,
}

impl Erode {
    fn wrong(&self) -> Vec<String> {
        let mut wrong = Vec::new();
        for (name, v) in [("rise_m_s", self.rise_m_s), ("bend", self.bend), ("feather", self.feather)] {
            if !(v.is_finite() && v >= 0.0) {
                wrong.push(format!("erode {name} {v} must be 0 or more"));
            }
        }
        if !(self.cell_m.is_finite() && self.cell_m > 0.0) {
            wrong.push(format!("erode cell_m {} must be above 0", self.cell_m));
        }
        wrong
    }
}

impl Sway {
    fn wrong(&self) -> Vec<String> {
        let mut wrong = Vec::new();
        if !(self.aside_m.is_finite() && self.aside_m >= 0.0) {
            wrong.push(format!("sway aside_m {} must be 0 or more", self.aside_m));
        }
        if !(self.every_s.is_finite() && self.every_s > 0.0) {
            wrong.push(format!("sway every_s {} must be above 0", self.every_s));
        }
        if !self.tilt_deg.is_finite() {
            wrong.push(format!("sway tilt_deg {} is no number", self.tilt_deg));
        }
        wrong
    }
}

/// Which way a card is turned.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Facing {
    /// To the eye.
    #[default]
    Camera,
    /// To the eye, drawn out along its way (`stretch_s`).
    Velocity,
    /// Standing on its place, straight up whatever the direction it was asked for (`tall`, `lean`); it turns to the eye only round itself,
    /// so from right above its edge alone is seen. `start_deg` and `spin_deg_s` do nothing.
    Upright,
    /// Any way, not to the eye: a leaf, a shard (`tall`, `start_deg`, `spin_deg_s`, `sway`). From its edge it is not seen.
    Tumble,
}

fn default_max_distance_m() -> f32 {
    60.0 // tunables: const (format default; each effect's value is data)
}

fn default_capacity() -> u32 {
    512 // tunables: const (format default; each emitter's value is data)
}

fn one() -> f32 {
    1.0
}

fn yes() -> bool {
    true
}

impl Spawn {
    /// It ends by itself.
    #[must_use]
    pub fn is_burst(self) -> bool {
        matches!(self, Self::Burst(_))
    }
}

impl Shape {
    /// It is born where falling things land, which the place alone does not say.
    #[must_use]
    pub fn lands(self) -> bool {
        matches!(self, Self::Landing { .. })
    }

    /// How far from the place a particle can be born.
    #[must_use]
    pub fn reach_m(self) -> f32 {
        match self {
            Self::Point => 0.0,
            Self::Sphere { radius } | Self::Disc { radius } | Self::Cone { radius, .. } => radius,
            Self::Landing { half_m, .. } => half_m,
            Self::Box { half: [x, y, z] } | Self::Aimed { half: [x, y, z], .. } => (x * x + y * y + z * z).sqrt(),
        }
    }
}

impl EffectDef {
    /// What makes it unplayable, if anything: every reason, each with its emitter.
    ///
    /// # Errors
    /// The reasons, in one line.
    pub fn check(&self) -> Result<(), String> {
        let mut wrong = Vec::new();
        if !(self.max_distance_m.is_finite() && self.max_distance_m > 0.0) {
            wrong.push(format!("max_distance_m {} must be above 0", self.max_distance_m));
        }
        if self.emitters.is_empty() {
            wrong.push("it has no emitters".to_owned());
        }
        for (i, e) in self.emitters.iter().enumerate() {
            wrong.extend(e.wrong().into_iter().map(|w| format!("emitter {}: {w}", i + 1)));
        }
        if wrong.is_empty() { Ok(()) } else { Err(wrong.join("; ")) }
    }

    /// It ends by itself: nobody has to stop it.
    #[must_use]
    pub fn ends(&self) -> bool {
        self.emitters.iter().all(|e| e.spawn.is_burst())
    }

    /// This one as it is drawn where it stands, if `flame` makes anything else of it: every emitter with a [`Volume`] is one flame with
    /// depth that stays, instead of a stream of cards.
    #[must_use]
    pub fn with_depth(&self, flame: &FlameSettings) -> Option<Self> {
        let any = flame.volume && self.emitters.iter().any(|e| e.volume.is_some());
        any.then(|| Self { emitters: self.emitters.iter().map(|e| e.with_depth(flame)).collect(), ..self.clone() })
    }

    /// All of it lives under water ([`EmitterDef::in_water`]): with the eye over it there is nothing to see.
    #[must_use]
    pub fn below(&self) -> bool {
        self.emitters.iter().all(|e| e.in_water)
    }
}

impl Flipbook {
    /// What is wrong with it on the cards of `on`.
    fn wrong(&self, on: &EmitterDef) -> Vec<String> {
        let mut wrong = Vec::new();
        for (name, v) in [("per_s", self.per_s), ("motion", self.motion)] {
            if !(v.is_finite() && v >= 0.0) {
                wrong.push(format!("flipbook {name} {v} must be 0 or more"));
            }
        }
        if !(1..=MAX_FRAMES).contains(&self.columns) || !(1..=MAX_FRAMES).contains(&self.rows) {
            wrong.push(format!("flipbook of {} x {} frames, 1 to {MAX_FRAMES} each way", self.columns, self.rows));
        }
        if on.texture.is_none() {
            wrong.push("flipbook needs a texture".to_owned());
        }
        if on.erode.is_some() {
            wrong.push("flipbook and erode are both said, it takes one".to_owned());
        }
        wrong
    }
}

impl EmitterDef {
    /// See [`EffectDef::with_depth`].
    fn with_depth(&self, flame: &FlameSettings) -> Self {
        /// Seconds: for ever.
        const EVER_S: f32 = 1e9; // tunables: const (format: no end)
        let Some(volume) = self.volume else { return self.clone() };
        let sizes: Vec<_> = self.size_m.iter().map(|k| (k.0, [k.1])).collect();
        Self {
            spawn: Spawn::Stays,
            shape: Shape::Point,
            life_s: (EVER_S, EVER_S),
            size_m: vec![(0.0, half_way(&sizes)[0])],
            color: vec![(0.0, half_way(&self.color))],
            clings: true,
            facing: Facing::Upright,
            light: Light::Glow { nits: volume.nits * flame.bright.max(0.0), on_screen: volume.on_screen * flame.bright.max(0.0) },
            volume: Some(Volume { steps: (volume.steps * flame.steps).clamp(VOLUME_STEPS.0, VOLUME_STEPS.1), ..volume }),
            core: Some(self.core.unwrap_or_else(|| half_way(&self.color)[..3].try_into().unwrap_or_default())),
            speed: (0.0, 0.0),
            gravity: 0.0,
            pull: [0.0; 3],
            drag: 0.0,
            wind: 0.0,
            grow_s: 0.0,
            fade_s: 0.0,
            soft_m: 0.0,
            sway: None,
            lies_s: (0.0, 0.0),
            texture: None,
            flipbook: None,
            ..self.clone()
        }
    }

    fn wrong(&self) -> Vec<String> {
        let mut wrong = Vec::new();
        let mut at_least_0 = |name: &str, v: f32| {
            if !(v.is_finite() && v >= 0.0) {
                wrong.push(format!("{name} {v} must be 0 or more"));
            }
        };
        for (name, v) in [("drag", self.drag), ("wind", self.wind), ("stretch_s", self.stretch_s), ("grow_s", self.grow_s), ("fade_s", self.fade_s), ("soft_m", self.soft_m), ("lean", self.lean), ("lies_s", self.lies_s.0), ("lies_s", self.lies_s.1)] {
            at_least_0(name, v);
        }
        at_least_0("life_s", self.life_s.0);
        at_least_0("life_s", self.life_s.1);
        match self.shape {
            Shape::Point => {}
            Shape::Sphere { radius } | Shape::Disc { radius } => at_least_0("shape radius", radius),
            Shape::Cone { radius, angle_deg } => {
                at_least_0("shape radius", radius);
                at_least_0("shape angle_deg", angle_deg);
            }
            Shape::Landing { half_m, angle_deg, .. } => {
                at_least_0("shape half_m", half_m);
                at_least_0("shape angle_deg", angle_deg);
            }
            Shape::Box { half } | Shape::Aimed { half, .. } => half.into_iter().for_each(|v| at_least_0("shape half", v)),
        }
        if let Light::Glow { nits, on_screen } = self.light {
            at_least_0("light nits", nits);
            at_least_0("light on_screen", on_screen);
        }
        self.core.iter().flatten().for_each(|v| at_least_0("core", *v));
        self.size_m.iter().for_each(|(_, v)| at_least_0("size_m", *v));
        self.color.iter().flat_map(|(_, c)| c).for_each(|v| at_least_0("color", *v));
        match self.spawn {
            Spawn::Burst(0) => wrong.push("spawn: a burst of 0".to_owned()),
            Spawn::Burst(n) if n > self.capacity => wrong.push(format!("spawn: a burst of {n} does not fit capacity {}", self.capacity)),
            Spawn::Burst(_) | Spawn::Stays => {}
            Spawn::Rate(v) | Spawn::PerMetre(v) => {
                if !(v.is_finite() && v > 0.0) {
                    wrong.push(format!("spawn {v} must be above 0"));
                }
            }
        }
        let mut a_number = |name: &str, values: &[f32]| {
            if let Some(v) = values.iter().find(|v| !v.is_finite()) {
                wrong.push(format!("{name} {v} is no number"));
            }
        };
        a_number("gravity", &[self.gravity]);
        a_number("speed", &[self.speed.0, self.speed.1]);
        a_number("pull", &self.pull);
        a_number("start_deg", &[self.start_deg.0, self.start_deg.1]);
        a_number("spin_deg_s", &[self.spin_deg_s]);
        if let Shape::Aimed { tilt_deg, turn_deg, .. } = self.shape {
            a_number("shape tilt_deg", &[tilt_deg.0, tilt_deg.1]);
            a_number("shape turn_deg", &[turn_deg.0, turn_deg.1]);
        }
        if self.life_s.1 <= 0.0 {
            wrong.push("life_s must be above 0".to_owned());
        }
        for (name, (from, to)) in [("speed", self.speed), ("life_s", self.life_s), ("lies_s", self.lies_s)] {
            if from > to {
                wrong.push(format!("{name} goes from {from} down to {to}"));
            }
        }
        if matches!(self.shape, Shape::Cone { angle_deg, .. } | Shape::Landing { angle_deg, .. } if angle_deg > 180.0) {
            wrong.push("shape angle_deg is over 180".to_owned());
        }
        let (sizes, colors) = (self.size_m.iter().map(|k| k.0).collect::<Vec<_>>(), self.color.iter().map(|k| k.0).collect::<Vec<_>>());
        for (name, times, most) in [("size_m", sizes, MAX_KEYS), ("color", colors, MAX_COLOR_KEYS)] {
            if times.is_empty() || times.len() > most {
                wrong.push(format!("{name} has {} keys, it takes 1 to {most}", times.len()));
            }
            if !times.iter().all(|t| (0.0..=1.0).contains(t)) || !times.is_sorted() {
                wrong.push(format!("{name}: its times must rise from 0 to 1"));
            }
        }
        wrong.extend(self.erode.iter().flat_map(Erode::wrong));
        wrong.extend(self.sway.iter().flat_map(Sway::wrong));
        wrong.extend(self.flipbook.iter().flat_map(|f| f.wrong(self)).chain(self.volume.iter().flat_map(|v| v.wrong(self))).chain(self.coronet.iter().flat_map(|c| c.wrong(self))));
        if self.lies_s.1 > 0.0 && self.clings {
            wrong.push("lies_s and clings are both said: what lies stays, it does not go with who asked".to_owned());
        }
        if self.in_water && self.light != Light::Lit {
            wrong.push("in_water and light: Glow are both said, it takes one".to_owned());
        }
        if self.in_water && (self.erode.is_some() || self.core.is_some() || self.cover.is_some() || self.flipbook.is_some()) {
            wrong.push("in_water goes with none of erode, core, cover and flipbook".to_owned());
        }
        if !(self.tall.is_finite() && self.tall > 0.0) {
            wrong.push(format!("tall {} must be above 0", self.tall));
        }
        if let Some(cover) = self.cover.filter(|v| !(0.0..=1.0).contains(v)) {
            wrong.push(format!("cover {cover} must be 0 to 1"));
        }
        if self.capacity == 0 || self.capacity > MAX_CAPACITY {
            wrong.push(format!("capacity {} must be 1 to {MAX_CAPACITY}", self.capacity));
        }
        if self.texture.as_deref() == Some("") {
            wrong.push("texture is empty".to_owned());
        }
        wrong
    }

    /// The most particles it will have alive.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // saturates, then capped
    pub fn most(&self) -> u32 {
        let wanted = match self.spawn {
            Spawn::Burst(n) => n,
            Spawn::Rate(per_s) => (per_s * self.longest_s()).ceil() as u32,
            // Its speed is not known here.
            Spawn::PerMetre(_) => self.capacity,
            Spawn::Stays => 1,
        };
        wanted.min(self.capacity)
    }

    /// How many of a stream live at once when it has been going for long, on average: 0 for what ends by itself or needs a way.
    #[must_use]
    pub fn steady(&self) -> f32 {
        match self.spawn {
            Spawn::Rate(per_s) => (per_s * self.mean_s()).min(f32::from(u16::try_from(self.capacity).unwrap_or(u16::MAX))),
            Spawn::Burst(_) | Spawn::PerMetre(_) | Spawn::Stays => 0.0,
        }
    }

    /// The longest one can be there, on its way and lying, seconds.
    #[must_use]
    pub fn longest_s(&self) -> f32 {
        self.life_s.1 + self.lies_s.1
    }

    /// How long one is there on average, seconds, if its way ends at the ground no sooner than its life.
    #[must_use]
    pub fn mean_s(&self) -> f32 {
        f32::midpoint(self.life_s.0, self.life_s.1) + f32::midpoint(self.lies_s.0, self.lies_s.1)
    }

    /// The fastest it is born, m/s, whichever way.
    #[must_use]
    pub fn fastest(&self) -> f32 {
        self.speed.0.abs().max(self.speed.1.abs())
    }

    /// The wind does something to it.
    #[must_use]
    pub fn feels_wind(&self) -> bool {
        self.wind > 0.0 || self.facing == Facing::Upright && self.lean > 0.0
    }

    /// The widest a card gets, metres.
    #[must_use]
    pub fn widest_m(&self) -> f32 {
        self.size_m.iter().map(|k| k.1).fold(0.0, f32::max)
    }

    /// How far from its place of birth a particle can get in its life, by itself and by its emitter's pull: gravity and wind apart.
    #[must_use]
    pub fn flies_m(&self) -> f32 {
        let (speed, life) = (self.fastest(), self.life_s.1);
        let pull = self.pull.iter().map(|v| v * v).sum::<f32>().sqrt();
        let flies = if self.drag > 0.0 { speed / self.drag * (1.0 - (-self.drag * life).exp()) } else { speed * life };
        flies + 0.5 * pull * life * life + self.sway.map_or(0.0, |s| s.aside_m)
    }

    /// How far gravity can pull it in its life, metres down.
    #[must_use]
    pub fn falls_m(&self) -> f32 {
        const G: f32 = 9.81; // tunables: const (physics)
        let (g, k, life) = (G * self.gravity, self.drag, self.life_s.1);
        // Under a small drag the exact form divides two tiny numbers.
        if k * life > 1e-2 { g / k * (life - (1.0 - (-k * life).exp()) / k) } else { 0.5 * g * life * life }
    }
}
