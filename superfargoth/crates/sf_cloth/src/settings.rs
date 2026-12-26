//! What the host binds: the tunables of the far shape with their read-out [`BendSettings`], and those of the drawing
//! ([`DRAWING_TUNABLES`]).

use sf_tunables::{AnyDef, Def, Group, Source, Tunables, Unit, def};

/// `cloth.bend.light_wind_mps`.
pub const LIGHT_WIND_MPS: Def<f32> = def!(float "cloth.bend.light_wind_mps" = 3.0)
    .range(0.5, 10.0)
    .help("Cloth: up to this wind speed (m/s) only the long slow wave runs through it")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.bend.strong_wind_mps`.
pub const STRONG_WIND_MPS: Def<f32> = def!(float "cloth.bend.strong_wind_mps" = 18.0)
    .range(11.0, 40.0)
    .help("Cloth: from this wind speed (m/s) on only the short quick wave runs through it")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.bend.light_waves`.
pub const LIGHT_WAVES: Def<f32> = def!(float "cloth.bend.light_waves" = 0.7)
    .range(0.2, 4.0)
    .unit(Unit::Count)
    .help("Cloth: waves over its length in light wind")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.bend.strong_waves`.
pub const STRONG_WAVES: Def<f32> = def!(float "cloth.bend.strong_waves" = 1.5)
    .range(0.2, 4.0)
    .unit(Unit::Count)
    .help("Cloth: waves over its length in strong wind")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.bend.wave_speed`.
pub const WAVE_SPEED: Def<f32> = def!(float "cloth.bend.wave_speed" = 0.5)
    .range(0.05, 1.5)
    .unit(Unit::Ratio)
    .help("Cloth: how fast a wave runs along it, as a share of the wind's speed")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.bend.max_hz`.
pub const MAX_HZ: Def<f32> = def!(float "cloth.bend.max_hz" = 6.0)
    .range(0.5, 15.0)
    .help("Cloth: the quickest wave, per second (small cloth would else flicker between frames)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.bend.crest_slant`.
pub const CREST_SLANT: Def<f32> = def!(float "cloth.bend.crest_slant" = 0.25)
    .range(0.0, 0.5)
    .unit(Unit::Ratio)
    .help("Cloth: how far the crests of its waves lean over (0 = straight across; more also stretches it a little)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.bend.folds`.
pub const FOLDS: Def<f32> = def!(float "cloth.bend.folds" = 2.5)
    .range(0.5, 6.0)
    .unit(Unit::Count)
    .help("Cloth held at its side: folds it hangs in when the air is still")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.bend.fold_deg`.
pub const FOLD_DEG: Def<f32> = def!(float "cloth.bend.fold_deg" = 30.0)
    .range(5.0, 45.0)
    .unit(Unit::Degrees)
    .help("Cloth held at its side: how far from straight down it hangs when the air is still (its folds are as deep)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.bend.fold_turn_deg`.
pub const FOLD_TURN_DEG: Def<f32> = def!(float "cloth.bend.fold_turn_deg" = 105.0)
    .range(0.0, 135.0)
    .unit(Unit::Degrees)
    .help("Cloth held at its side: how far each fold turns back on itself (0 = no folds)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.bend.shiver`.
pub const SHIVER: Def<f32> = def!(float "cloth.bend.shiver" = 0.2)
    .range(0.0, 0.3)
    .unit(Unit::Ratio)
    .help("Tight cloth: how much of its flutter is left as a shiver")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.bend.point_hold`.
pub const POINT_HOLD: Def<f32> = def!(float "cloth.bend.point_hold" = 0.35)
    .range(0.1, 1.0)
    .unit(Unit::Ratio)
    .help("Tight cloth: how far around a single held point it is held back, as a share of its shorter side")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.bend.along_grip`.
pub const ALONG_GRIP: Def<f32> = def!(float "cloth.bend.along_grip" = 0.17)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Cloth not held at its side: how the air grips it along the sheet, as a share of its grip across (near and far alike)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.mesh.cells_per_wave`.
pub const CELLS_PER_WAVE: Def<f32> = def!(float "cloth.mesh.cells_per_wave" = 12.0)
    .range(3.0, 24.0)
    .unit(Unit::Count)
    .help("Cloth: mesh cells along its shortest wave (made meshes)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.mesh.max_cells`.
pub const MAX_CELLS: Def<i64> = def!(int "cloth.mesh.max_cells" = 64)
    .range(8, 255)
    .unit(Unit::Count)
    .help("Cloth: the most mesh cells along one side (made meshes)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.enabled`.
pub const ENABLED: Def<bool> = def!(bool "cloth.enabled" = false)
    .help("Cloth that moves in the wind (flags, banners, tents, sails); off = none is drawn")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.strength`.
pub const STRENGTH: Def<f32> = def!(float "cloth.strength" = 1.0)
    .range(0.0, 3.0)
    .unit(Unit::Ratio)
    .help("Cloth: how strongly it answers the wind (1 = as in life, 0 = it hangs still)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.roughness`.
pub const ROUGHNESS: Def<f32> = def!(float "cloth.roughness" = 0.9)
    .range(0.1, 1.0)
    .unit(Unit::Ratio)
    .help("Cloth: how dull it is (1 = no shine at all)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.thickness_m`.
pub const THICKNESS_M: Def<f32> = def!(float "cloth.thickness_m" = 0.03)
    .range(0.0, 0.3)
    .help("Cloth: how far (m) behind it the light through it is looked up (too little: it shades itself; too much: light leaks past its holder)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.sheen.enabled`.
// spec: superfargoth/docs/specs/cloth.md
pub const SHEEN: Def<bool> = def!(bool "cloth.sheen.enabled" = false)
    .help("Cloth has the soft bright edge of woven stuff when it is seen from the side, each kind its own; off = it is plain and matt")
    .source(Source::Industry("https://tizianzeltner.com/projects/Zeltner2022Practical/sheen.pdf"))
    .group(Group::Effects);

/// `cloth.sheen.strength`.
pub const SHEEN_STRENGTH: Def<f32> = def!(float "cloth.sheen.strength" = 1.0)
    .range(0.0, 3.0)
    .unit(Unit::Ratio)
    .help("Cloth: how bright that edge is (1 = as its kind says)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.through.enabled`.
// spec: superfargoth/docs/specs/cloth.md
pub const THROUGH: Def<bool> = def!(bool "cloth.through.enabled" = false)
    .help("A light behind cloth shows in it: a glow where it stands, and in thin cloth the sun's disc, each kind its own; off = the cloth is lit evenly")
    .source(Source::Industry("https://sites.cs.ucsb.edu/~lingqi/publications/paper_sig23cloth.pdf"))
    .group(Group::Effects);

/// `cloth.through.glow`.
pub const THROUGH_GLOW: Def<f32> = def!(float "cloth.through.glow" = 1.0)
    .range(0.0, 3.0)
    .unit(Unit::Ratio)
    .help("Cloth: how strong the glow of a light behind it is (1 = as its kind says)")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.through.width`.
pub const THROUGH_WIDTH: Def<f32> = def!(float "cloth.through.width" = 1.0)
    .range(0.2, 2.0)
    .unit(Unit::Ratio)
    .help("Cloth: how wide that glow is (1 = as its kind says); narrower is brighter")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.through.sun`.
pub const THROUGH_SUN: Def<f32> = def!(float "cloth.through.sun" = 1.0)
    .range(0.0, 3.0)
    .unit(Unit::Ratio)
    .help("Cloth: how much of the sun's disc shows through thin cloth (1 = as its kind says, 0 = none)")
    .source(Source::Guess)
    .group(Group::Effects);

/// The tunables of the drawing, bound by `sf_cloth_bevy`.
pub const DRAWING_TUNABLES: &[&dyn AnyDef] = &[
    &ENABLED,
    &STRENGTH,
    &ROUGHNESS,
    &THICKNESS_M,
    &SHEEN,
    &SHEEN_STRENGTH,
    &THROUGH,
    &THROUGH_GLOW,
    &THROUGH_WIDTH,
    &THROUGH_SUN,
];

/// `cloth.touch`.
pub const TOUCH: Def<bool> = def!(bool "cloth.touch" = true)
    .help("Cloth near the camera swings by itself and can be pushed; off = it only follows the wind, as it does far away")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.touch_distance_m`.
pub const TOUCH_DISTANCE_M: Def<f32> = def!(float "cloth.touch_distance_m" = 10.0)
    .range(0.0, 60.0)
    .unit(Unit::Meters)
    .help("Near cloth: how near the camera its middle must be to swing by itself")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.touch_keep_m`.
pub const TOUCH_KEEP_M: Def<f32> = def!(float "cloth.touch_keep_m" = 1.0)
    .range(0.0, 10.0)
    .unit(Unit::Meters)
    .help("Near cloth: how much farther away one goes on, so that none starts and stops at the edge, nor two take turns")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.blend_m`.
pub const BLEND_M: Def<f32> = def!(float "cloth.blend_m" = 3.0)
    .range(0.0, 20.0)
    .unit(Unit::Meters)
    .help("Near cloth: over how many metres inside the distance the far shape passes into the near one")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.blend_s`.
pub const BLEND_S: Def<f32> = def!(float "cloth.blend_s" = 0.5)
    .range(0.0, 5.0)
    .unit(Unit::Seconds)
    .help("Near cloth: the shortest time in which the far shape passes into the near one, or back")
    .source(Source::Guess)
    .group(Group::Effects);

/// The most cloths [`MAX_NEAR`] allows.
pub const MAX_SLOTS: usize = 16; // tunables: const (capacity: what a renderer keeps room for)

/// `cloth.max_near`.
pub const MAX_NEAR: Def<i64> = def!(int "cloth.max_near" = 6)
    .range(0, 16)
    .unit(Unit::Count)
    .help("Near cloth: the most that swing by themselves at once, the nearest first")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.push_fastest_mps`.
pub const PUSH_FASTEST_MPS: Def<f32> = def!(float "cloth.push_fastest_mps" = 200.0)
    .range(10.0, 3000.0)
    .help("Near cloth: a thing that gets on faster than this (m/s) was put there, and pushes nothing on its way")
    .source(Source::Guess)
    .group(Group::Effects);

/// Which cloths are simulated and how that begins and ends, bound by `sf_cloth_bevy`. The simulation's own are
/// [`crate::SIM_TUNABLES`].
pub const NEAR_TUNABLES: &[&dyn AnyDef] =
    &[&TOUCH, &TOUCH_DISTANCE_M, &TOUCH_KEEP_M, &BLEND_M, &BLEND_S, &MAX_NEAR, &PUSH_FASTEST_MPS];

/// `cloth.push.bodies`.
pub const PUSH_BODIES: Def<f32> = def!(float "cloth.push.bodies" = 1.0)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("How firmly people and creatures push cloth near the camera; 0 = they pass through")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.push.flying`.
pub const PUSH_FLYING: Def<f32> = def!(float "cloth.push.flying" = 1.0)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("How firmly what is shot or thrown in a fight pushes cloth near the camera; 0 = it passes through")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.push.blades`.
pub const PUSH_BLADES: Def<f32> = def!(float "cloth.push.blades" = 1.0)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("How firmly a blow pushes cloth near the camera; 0 = it passes through")
    .source(Source::Guess)
    .group(Group::Effects);

/// `cloth.push.loose`.
pub const PUSH_LOOSE: Def<f32> = def!(float "cloth.push.loose" = 1.0)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("How firmly loose things that move (thrown by hand, knocked over, a falling body) push cloth near the camera; 0 = they pass through")
    .source(Source::Guess)
    .group(Group::Effects);

/// What of a fight and of the physics pushes, bound by `sf_cloth_push_bevy`.
pub const PUSH_TUNABLES: &[&dyn AnyDef] = &[&PUSH_BODIES, &PUSH_FLYING, &PUSH_BLADES, &PUSH_LOOSE];

/// `cloth.parts.smallest_m`.
pub const PARTS_SMALLEST_M: Def<f32> = def!(float "cloth.parts.smallest_m" = 0.15)
    .range(0.02, 2.0)
    .unit(Unit::Meters)
    .help("Cloth in models: a piece whose shorter side is under this stays as the model draws it")
    .source(Source::Guess)
    .group(Group::Effects);

/// Which parts of the world's models become cloth (`sf_cloth_world_bevy`).
pub const PARTS_TUNABLES: &[&dyn AnyDef] = &[&PARTS_SMALLEST_M];

/// The tunables of the shape and the made mesh.
pub const TUNABLES: &[&dyn AnyDef] = &[
    &LIGHT_WIND_MPS,
    &STRONG_WIND_MPS,
    &LIGHT_WAVES,
    &STRONG_WAVES,
    &WAVE_SPEED,
    &MAX_HZ,
    &CREST_SLANT,
    &FOLDS,
    &FOLD_DEG,
    &FOLD_TURN_DEG,
    &SHIVER,
    &POINT_HOLD,
    &ALONG_GRIP,
    &CELLS_PER_WAVE,
    &MAX_CELLS,
];

/// The tunables' values, as [`crate::ClothParams::new`] and [`crate::ClothMesh::new`] take them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BendSettings {
    pub light_wind_mps: f32,
    pub strong_wind_mps: f32,
    pub light_waves: f32,
    pub strong_waves: f32,
    pub wave_speed: f32,
    pub max_hz: f32,
    pub crest_slant: f32,
    pub folds: f32,
    pub fold_deg: f32,
    pub fold_turn_deg: f32,
    pub shiver: f32,
    pub point_hold: f32,
    pub along_grip: f32,
    pub cells_per_wave: f32,
    pub max_cells: i64,
}

impl BendSettings {
    /// The values `store` holds now; the default of what isn't registered there.
    #[must_use]
    pub fn read(store: &Tunables) -> Self {
        let float = |def: &Def<f32>| store.id_of(def).map_or(def.default_value(), |id| store.read(id));
        Self {
            light_wind_mps: float(&LIGHT_WIND_MPS),
            strong_wind_mps: float(&STRONG_WIND_MPS),
            light_waves: float(&LIGHT_WAVES),
            strong_waves: float(&STRONG_WAVES),
            wave_speed: float(&WAVE_SPEED),
            max_hz: float(&MAX_HZ),
            crest_slant: float(&CREST_SLANT),
            folds: float(&FOLDS),
            fold_deg: float(&FOLD_DEG),
            fold_turn_deg: float(&FOLD_TURN_DEG),
            shiver: float(&SHIVER),
            point_hold: float(&POINT_HOLD),
            along_grip: float(&ALONG_GRIP),
            cells_per_wave: float(&CELLS_PER_WAVE),
            max_cells: store.id_of(&MAX_CELLS).map_or(MAX_CELLS.default_value(), |id| store.read(id)),
        }
    }
}

impl Default for BendSettings {
    fn default() -> Self {
        Self::read(&Tunables::default())
    }
}
