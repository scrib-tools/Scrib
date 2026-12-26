//! Synthetic test levels (spec: `docs/specs/test-levels.md`).
//!
//! A level is a small greybox space authored as a RON file: primitives
//! (ground, box, ramp, stairs, cylinder) with a material each, named
//! cameras, and spawn points. This crate is Bevy-free: it parses and
//! validates the file and builds each primitive's flat-shaded triangle mesh
//! (positions, normals, meter UVs, indices), which the host uses for both the
//! render mesh and the static collider, so what you see is what you collide
//! with. The host owns spawning, materials, sky and physics.
//!
//! Part 2 (TS1b): `actors` (a host record id at a spawn, an optional outfit,
//! a scripted path and a periodic action; ids are opaque strings here) and
//! props (`dynamic: Some(mass)` boxes the host simulates; `interact` is a
//! named hook for interaction points, unused until P11). An actor may instead run a
//! step list ([`Step`]: walk to a spawn, play a host clip at a spawn or from where it
//! stands, wait), repeated: the capability scene's daily-life chains (MQ19).
//!
//! Frame: meters, y up, x east, z south (Bevy's). Every primitive's `at` is
//! the center of its footprint at its bottom; ramps and stairs rise toward
//! their local -z (Bevy's forward), turned by `yaw` degrees about +y.

use std::collections::HashSet;

use glam::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};

mod body_part;
mod cloth;
mod cover;
mod descent;
#[cfg(test)]
mod descent_tests;
mod effects;
mod heat;
mod human;
mod ships;
mod volumes;
mod land;
mod law;
#[cfg(test)]
mod land_tests;
mod lights;
mod mesh;
mod movers;
mod prints;
mod repeat;
#[cfg(test)]
mod repeat_tests;
mod scatter;
#[cfg(test)]
mod scatter_tests;
#[cfg(test)]
mod tests;

pub use body_part::{BodyForm, BodyPartPlace};
pub use cloth::{LevelCloth, LevelShelter, LevelWind};
pub use cover::LevelCover;
pub use descent::{Descent, Stones};
pub use effects::{EffectStands, StandingEffect};
pub use heat::HeatPlace;
pub use human::HumanPlace;
pub use ships::LevelShip;
pub use volumes::{LevelVolume, VolumeForm};
pub use land::{CoursePoint, Drain, Land, LandShape, LandWater, Rock, Spring, Wave};
pub use law::{Kept, LevelLaw};
pub use lights::{Interior, LightLayout, LightRig};
pub use mesh::MeshData;
pub use movers::{LevelMover, MoverShape, Points};
pub use prints::{LevelPrints, LevelStep};
pub use repeat::Repeat;
pub use scatter::{Clearing, Scatter, ScatterModel, ScatterSpecies};

/// A level file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Level {
    /// Short kebab-case name (the file stem by convention).
    pub name: String,
    /// One line: what the level is for.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Named viewpoints; the first is the default.
    pub cameras: Vec<CameraDef>,
    /// Where characters start (hosts spawn the player or actors here).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spawns: Vec<Spawn>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<Object>,
    /// Characters the host spawns and drives (see [`Actor`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actors: Vec<Actor>,
    /// Content records the host places as it places them in its own world (see [`Placed`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub placed: Vec<Placed>,
    /// Who keeps the law here (see [`LevelLaw`]); none: the host's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub law: Option<LevelLaw>,
    /// Pieces of the level many times over (see [`Repeat`]). Empty once parsed: the copies are in `objects` and `placed`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repeat: Vec<Repeat>,
    /// Items the player holds equipped in this level (host item ids: a
    /// weapon, a shield), shown when the host draws them. Empty: the
    /// player's own equipment.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub player_held: Vec<String>,
    /// Items (host item id, count) the player's pack holds when the level starts, once (the inventory test
    /// scene's kit). Empty: the player's own pack.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub player_items: Vec<(String, u32)>,
    /// Items the player starts with and wears, put on in this order, once (see [`WornItem`]). Empty: nothing is put on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub player_worn: Vec<WornItem>,
    /// Items (host item id, count) the player starts the level with in the pack and equipped, once; the host's rules choose
    /// the slots. Empty: the player's own equipment.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub player_equipped: Vec<(String, u32)>,
    /// Abilities the player knows on top of their own when the level starts, once (host ids: spells, powers, skills). The
    /// first is the one readied. Empty: the player's own, as they have them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub player_known: Vec<String>,
    /// The view the player's camera starts in (they can still switch it). Left out: the host's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub player_view: Option<PlayerView>,
    /// Parametric point lights (the light-cost lab, see [`LightRig`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lights: Option<LightRig>,
    /// A stand for every particle effect the host has loaded (see [`EffectStands`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effects: Option<EffectStands>,
    /// Effects that burn on in their places (see [`StandingEffect`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub standing: Vec<StandingEffect>,
    /// Cloth that hangs here (see [`LevelCloth`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cloths: Vec<LevelCloth>,
    /// The wind, held fast; `None`: the weather's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wind: Option<LevelWind>,
    /// Boxes with less wind in them (see [`LevelShelter`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shelters: Vec<LevelShelter>,
    /// Things sent on their way when asked (see [`LevelMover`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub movers: Vec<LevelMover>,
    /// Hot air at places of the level (see [`HeatPlace`]). Empty: none.
    #[serde(default)]
    pub heat: Vec<HeatPlace>,
    /// Adjustable people (see [`HumanPlace`]). Empty: none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub humans: Vec<HumanPlace>,
    /// Made-up pieces of a body with a look of the host's (see [`BodyPartPlace`]). Empty: none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub body_parts: Vec<BodyPartPlace>,
    /// Enclosed: no sky, this ambient (see [`Interior`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interior: Option<Interior>,
    /// Time of day in hours the host starts the level at, unless told otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hour: Option<f64>,
    /// The host's weather name (e.g. "clear") it pins, unless told otherwise; opaque here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weather: Option<String>,
    /// The host's name of a drawing of climates that lies under the level instead of the climates of the host's own world, so
    /// that weather can travel over it; opaque here. `None`: the host's own.
    #[serde(default)]
    pub climates: Option<String>,
    /// Snow or ash that lies from the start (see [`LevelCover`]); `None`: what the host's weather leaves. Needs `climates`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<LevelCover>,
    /// Lines of steps already in the snow or ash (see [`LevelPrints`]). Empty: none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub prints: Vec<LevelPrints>,
    /// One still water plane over the whole level (see [`LevelWater`]); `None`: dry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub water: Option<LevelWater>,
    /// Water in closed shapes at any height (see [`LevelVolume`]). Empty: none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub volumes: Vec<LevelVolume>,
    /// Closed shapes with no water in them, whatever water is round them. Empty: none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dry: Vec<LevelVolume>,
    /// Ships afloat in the level's water. Empty: none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ships: Vec<LevelShip>,
    /// An open sea at the level's edge with its swell (see [`LevelSea`]); `None`: no sea. Not with `water`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sea: Option<LevelSea>,
    /// A simulated shore on the sea (see [`LevelShore`]); `None`: the sea's shore is not simulated. Needs `sea`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shore: Option<LevelShore>,
    /// The start camera gets the host's outdoor surface layer (shelter maps and what reads them,
    /// such as sky visibility), as an exterior camera does; off: it does not (the default, so a
    /// level pays for it only when it shows it). Opaque here, like `weather`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub surface_weather: bool,
    /// Formed ground with its rocks and waters (see [`Land`]); `None`: only `objects`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub land: Option<Land>,
    /// How the host draws `land`: greybox meshes (the default, every level stays as before) or through the terrain
    /// (`sf_terrain`); the host decides how a terrain level collides.
    #[serde(default)]
    pub land_draw: LandDraw,
}

/// The view a level's player starts in ([`Level::player_view`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlayerView {
    FirstPerson,
    ThirdPerson,
}

/// How a level's [`Land`] is drawn by the host.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LandDraw {
    /// Greybox meshes (`Land::mesh`, `Land::rock_mesh`), the collider the same triangles.
    #[default]
    Mesh,
    /// Through the host's terrain (`sf_terrain`): heights from `Land::ground` at the canonical tile lattice, ground
    /// layers from the level's named terrain layer records.
    Terrain,
}

/// A still water plane at world Y `level` over the whole level: no waves, no current, no bed of
/// its own (the level's `collide` objects are the basin). The host gives it to its water query
/// and draws it; this crate only carries the number.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelWater {
    /// The surface's height, world Y, metres.
    pub level: f32,
}

/// An open sea: still at world Y `level` under its waves, everywhere the ground is lower, open past the edges of the
/// level's `land` that lie under it. The host raises its swell from `wind` blowing toward `toward` and works its shore out
/// of the land on a grid of `cell`; this crate only carries the numbers.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelSea {
    /// The rest surface's height, world Y, metres.
    pub level: f64,
    /// The wind 10 m over the sea that raises its waves, m/s.
    pub wind: f32,
    /// The way the wind blows and the swell runs, world (x, z); any length but 0.
    pub toward: Vec2,
    /// Spacing of the grid the shore is worked out on, metres.
    pub cell: f64,
}

/// A square of the sea's shore that the host simulates (water running up and down the beach, surf, foam carried by the
/// flow; the shore spec of the host). `at` is the square's middle, world (x, z); `size` its side, metres; `seaward` the
/// way from the beach to the open sea, world (x, z), any length but 0 (default: against the sea's `toward`). This crate
/// only carries the numbers.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelShore {
    /// The square's middle, world (x, z), metres.
    pub at: Vec2,
    /// The square's side, metres.
    #[serde(default = "LevelShore::default_size")]
    pub size: f32,
    /// The way to the open sea, world (x, z); `None`: against the sea's `toward`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seaward: Option<Vec2>,
}

impl LevelShore {
    /// The side when a level gives none: 72 m, the simulated square of the shore's source (Swash `DOMAIN`,
    /// `src/app/contracts.ts:7` at 3ff9796). // tunables: const (a format default; the level file sets its own)
    pub const DEFAULT_SIZE: f32 = 72.0;

    fn default_size() -> f32 {
        Self::DEFAULT_SIZE
    }

    /// The way to the open sea for `sea`: `seaward` when given, else against the sea's `toward`; unit length.
    pub fn seaward_of(&self, sea: &LevelSea) -> Vec2 {
        self.seaward.unwrap_or(-sea.toward).normalize_or_zero()
    }
}

/// A character at a spawn point. `id`, `outfit` and the action's names are
/// the host's (record ids, item ids, animation-graph parameters): this crate
/// only checks they are not empty.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[allow(clippy::struct_excessive_bools)] // independent words of the level file
#[serde(deny_unknown_fields)]
pub struct Actor {
    /// The host's character record id.
    pub id: String,
    /// A spawn name: where it starts and which way it faces.
    pub spawn: String,
    /// Worn items replacing the record's own equipment (host item ids).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outfit: Option<Vec<String>>,
    /// A scripted walk; none stands at the spawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<ActorPath>,
    /// A named animation action fired periodically while standing (at the
    /// spawn, or waiting at a path's stops).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<Action>,
    /// The host's own AI drives it (its schedules, free time, slots and doors), as it drives
    /// any placed character; no `path` or `action` with it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ai: bool,
    /// On watch: every target concerns it, so its awareness climbs the whole stealth ladder (a
    /// sentry; without it a lawful player only gets a look and a greeting, ai.md "Who sight
    /// concerns").
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub watchful: bool,
    /// It attacks the player on sight, whatever its record says.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hostile: bool,
    /// How it bends what it answers (the host's temperament name, `freeze`: struck, it does not hit back); none: its record's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperament: Option<String>,
    /// How gladly it takes cover when it shoots (the host's name of a style); none: its record's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    /// A step list (see [`Step`]): run in order, back to back, then again from the first. No
    /// `path`, `action` or `ai` with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<Vec<Step>>,
    /// Foot placement stays on while a `Play` step holds the body (the host probes the ground
    /// under the feet and carries the foot locks with the clip's root): flat-floor labs whose
    /// clips walk (the creature lab). Off (default) where a clip lies on furniture.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub feet: bool,
}

/// One step of an actor's step list (the capability scene: a daily-life chain joined on shared
/// poses). Clip names are the host's (its animation slot names); spawns are this level's.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Step {
    /// Walk to a spawn, then stand `wait` seconds turning to its facing.
    Walk {
        to: String,
        /// Cruise speed, m/s.
        #[serde(default = "walk_speed")]
        speed: f32,
        /// Run gait instead of walk.
        #[serde(default)]
        run: bool,
        #[serde(default)]
        wait: f32,
    },
    /// Play clip `clip` on the whole body, its root motion moving the actor. `at`: the spawn its
    /// root starts on (the actor is placed there first); none: from where the actor stands (the
    /// previous clip's end). `hold`: loop it for that many seconds, rounded up to whole passes; none: once. A clip the host
    /// lacks shows a marker naming it and logs a warning, never another clip; the actor then
    /// stands `hold` seconds (none: none) and goes on.
    Play {
        clip: String,
        #[serde(default)]
        at: Option<String>,
        #[serde(default)]
        hold: Option<f32>,
    },
    /// Stand `seconds`.
    Wait { seconds: f32 },
}

impl Step {
    /// The spawn the step goes to or starts on, if any.
    #[must_use]
    pub fn spawn(&self) -> Option<&str> {
        match self {
            Self::Walk { to, .. } => Some(to),
            Self::Play { at, .. } => at.as_deref(),
            Self::Wait { .. } => None,
        }
    }

    /// A short label for logs: `walk to <spawn>`, the clip's name, `wait <s> s`.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Walk { to, .. } => format!("walk to {to}"),
            Self::Play { clip, .. } => clip.clone(),
            Self::Wait { seconds } => format!("wait {seconds} s"),
        }
    }

    /// Whether a `Play` step is done after `elapsed` seconds of a clip `duration` seconds long:
    /// a held step after `hold` rounded up to whole passes of the loop (a loop starts and ends
    /// on its pose, so the next piece joins on that pose; BG-201), a once step at the clip's end,
    /// less `lead` (a host starts the next piece that much early, so two pieces join without a
    /// frame of anything else between).
    #[must_use]
    pub fn play_done(hold: Option<f32>, duration: f32, elapsed: f32, lead: f32) -> bool {
        let end = match hold {
            Some(h) if duration > 0.0 => (h / duration).ceil().max(1.0) * duration,
            Some(h) => h,
            None => duration,
        };
        elapsed + lead >= end
    }
}

/// The index of the step after `i` in a list of `n` (the list repeats).
#[must_use]
pub fn next_step(i: usize, n: usize) -> usize {
    if n == 0 { 0 } else { (i + 1) % n }
}

/// A scripted walk: feet positions visited in order (the host steers its
/// mover through them; corners are cut, stops are waited at).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActorPath {
    pub points: Vec<Vec3>,
    #[serde(default)]
    pub mode: PathMode,
    /// Cruise speed, m/s.
    #[serde(default = "walk_speed")]
    pub speed: f32,
    /// Run gait instead of walk (the speed still decides how fast).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub run: bool,
    /// Seconds standing at each stop (the ends of a back-and-forth, the
    /// last point of a one-way walk, the first point of a loop).
    #[serde(default)]
    pub wait: f32,
}

fn walk_speed() -> f32 {
    1.4
}

/// What happens at the last point.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PathMode {
    /// From the last point back to the first, forever.
    #[default]
    Loop,
    /// Back and forth; the ends are stops.
    PingPong,
    /// Walk once and stop at the last point.
    Once,
}

/// A periodic named action: `params` are set, then `trigger` fires, every
/// `every` seconds while the actor stands.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub trigger: String,
    #[serde(default = "action_every")]
    pub every: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<(String, f32)>,
}

fn action_every() -> f32 {
    6.0
}

/// A viewpoint: eye and target in meters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameraDef {
    pub name: String,
    pub eye: Vec3,
    pub target: Vec3,
}

/// A content record placed as is: the host resolves `id` (one of its record ids, opaque here:
/// e.g. a lamp, so the host's own light, its mesh and whatever gameplay reads lights come with
/// it) and places it at `at` (its origin), turned by `yaw` degrees about +y (0 = -z).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placed {
    /// Optional label other data points at (a bed, a door; unique when given).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub id: String,
    pub at: Vec3,
    #[serde(default)]
    pub yaw: f32,
    /// `at` is where it stands: the lowest point of its shape, which only the host knows, not its origin.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stands: bool,
    /// Whose it is and how it is shut (see [`Kept`]); none: nobody's, open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept: Option<Kept>,
}

/// An item the player wears from the start (see [`Level::player_worn`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WornItem {
    /// The host's item id, opaque here.
    pub item: String,
    /// How much use is left in it, in the host's points; `None`: whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<u32>,
}

/// A named start point: feet position and facing (yaw degrees, 0 = -z).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spawn {
    pub name: String,
    pub at: Vec3,
    #[serde(default)]
    pub yaw: f32,
    /// Items (host item id, count) the character the host puts here fights with, the one in its hand first, then what that
    /// shoots. Empty: whatever the host gives it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub carries: Vec<(String, u32)>,
}

/// One primitive.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Object {
    /// Optional label (shown as the entity name; unique when given).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub shape: Shape,
    /// Center of the footprint at the bottom, meters.
    #[serde(default)]
    pub at: Vec3,
    /// Degrees about +y.
    #[serde(default)]
    pub yaw: f32,
    #[serde(default)]
    pub material: Material,
    /// Whether it gets a static collider.
    #[serde(default = "yes", skip_serializing_if = "Clone::clone")]
    pub collide: bool,
    /// What its collider or its body is made of, a word of the host's records ("stone", or any other); `None`: the host's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<String>,
    /// What it is to the host's rules (made of wood, ground that is wet): open words, dots from wide to narrow; none: nothing.
    #[serde(default)]
    pub tags: Vec<String>,
    /// A prop: a dynamic body of this mass (kg) instead of a static
    /// collider (boxes only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dynamic: Option<f32>,
    /// Interaction-point hook (P11: sit, open, pick up). Parsed and kept for
    /// the host; nothing uses it yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interact: Option<String>,
    /// The host's shelter maps (what blocks rain and sky light from above) leave it out: ground
    /// and floors, which would otherwise cover everything. Opaque here.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_shelter: bool,
    /// A thing a character takes into its hands (boxes only, no collider: `collide: false`). It lies where the level puts it until the
    /// host starts the use, and again after.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<Held>,
}

/// Who holds an [`Object`] and how.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Held {
    /// The host's record of the use (which hands, where the thing goes).
    pub use_id: String,
    /// The spawn name of the actor that holds it; `None`: the player.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
}

fn yes() -> bool {
    true
}

impl Object {
    /// What is wrong with `surface`.
    fn surface_problems(&self) -> impl Iterator<Item = &'static str> {
        let empty = self.surface.as_ref().is_some_and(|s| s.trim().is_empty());
        let nowhere = self.surface.is_some() && !self.collide && self.dynamic.is_none();
        [(empty, "empty surface"), (nowhere, "a surface needs a collider")].into_iter().filter_map(|(wrong, what)| wrong.then_some(what))
    }

    /// What is wrong with `tags`.
    fn tag_problems(&self) -> impl Iterator<Item = &'static str> {
        self.tags.iter().filter(|t| t.trim().is_empty()).map(|_| "empty tag")
    }

    /// What is wrong with `held` (its holder: [`Level::problems`]).
    fn held_problems(&self) -> impl Iterator<Item = &'static str> {
        let held = self.held.as_ref();
        let empty = held.is_some_and(|h| h.use_id.trim().is_empty());
        let shape = held.is_some() && !matches!(self.shape, Shape::Box { .. });
        let solid = held.is_some() && (self.collide || self.dynamic.is_some());
        [(empty, "empty held use"), (shape, "only boxes can be held"), (solid, "a held object has no collider and no mass")]
            .into_iter()
            .filter_map(|(wrong, what)| wrong.then_some(what))
    }

    pub fn rotation(&self) -> Quat {
        Quat::from_rotation_y(self.yaw.to_radians())
    }

    /// The local mesh (see [`Shape::mesh`]).
    pub fn mesh(&self) -> MeshData {
        self.shape.mesh()
    }
}

/// Greybox primitives. Sizes in meters, angles in degrees.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    /// A floor slab `size` (x, z) wide whose top is at `at.y` (1 m thick).
    Ground { size: (f32, f32) },
    /// An axis-aligned box (x, y, z).
    Box { size: Vec3 },
    /// A wedge rising `rise` meters at `angle` degrees toward -z; its run is
    /// `rise / tan(angle)`.
    Ramp { width: f32, rise: f32, angle: f32 },
    /// Solid stairs climbing toward -z: `steps` steps of `rise` × `run`.
    Stairs { width: f32, steps: u32, rise: f32, run: f32 },
    /// An upright cylinder (pole, pillar), flat-shaded.
    Cylinder { radius: f32, height: f32 },
    /// An upright cylinder that the light takes for round.
    Rod { radius: f32, height: f32 },
    /// A ball that the light takes for round; it rests on `at`.
    Ball { radius: f32 },
}

impl Shape {
    /// The footprint depth along z (ramps and stairs: their run).
    pub fn length(&self) -> f32 {
        match *self {
            Self::Ground { size } => size.1,
            Self::Box { size } => size.z,
            Self::Ramp { rise, angle, .. } => rise / angle.to_radians().tan(),
            #[allow(clippy::cast_precision_loss)]
            Self::Stairs { steps, run, .. } => steps as f32 * run,
            Self::Cylinder { radius, .. } | Self::Rod { radius, .. } | Self::Ball { radius } => 2.0 * radius,
        }
    }

    /// The footprint (x width, z length) before `yaw`.
    pub fn footprint(&self) -> (f32, f32) {
        let width = match *self {
            Self::Ground { size } => size.0,
            Self::Box { size } => size.x,
            Self::Ramp { width, .. } | Self::Stairs { width, .. } => width,
            Self::Cylinder { radius, .. } | Self::Rod { radius, .. } | Self::Ball { radius } => 2.0 * radius,
        };
        (width, self.length())
    }

    /// Height of the top above `at.y` (ground: 0, it extends below).
    pub fn height(&self) -> f32 {
        match *self {
            Self::Ground { .. } => 0.0,
            Self::Box { size } => size.y,
            Self::Ramp { rise, .. } => rise,
            #[allow(clippy::cast_precision_loss)]
            Self::Stairs { steps, rise, .. } => steps as f32 * rise,
            Self::Cylinder { height, .. } | Self::Rod { height, .. } => height,
            Self::Ball { radius } => 2.0 * radius,
        }
    }

    /// This shape, `by` times as large about the middle of its foot: a ramp keeps its angle, stairs their number of steps.
    #[must_use]
    pub fn scaled(&self, by: f32) -> Self {
        match *self {
            Self::Ground { size } => Self::Ground { size: (size.0 * by, size.1 * by) },
            Self::Box { size } => Self::Box { size: size * by },
            Self::Ramp { width, rise, angle } => Self::Ramp { width: width * by, rise: rise * by, angle },
            Self::Stairs { width, steps, rise, run } => Self::Stairs { width: width * by, steps, rise: rise * by, run: run * by },
            Self::Cylinder { radius, height } => Self::Cylinder { radius: radius * by, height: height * by },
            Self::Rod { radius, height } => Self::Rod { radius: radius * by, height: height * by },
            Self::Ball { radius } => Self::Ball { radius: radius * by },
        }
    }

    /// Triangles in the object's frame (render and collision), flat-shaded but for `Rod` and `Ball`.
    pub fn mesh(&self) -> MeshData {
        mesh::build(self)
    }
}

/// A flat colour on the shared meter grid (prototype-grid style: every
/// surface shows 1 m squares, so scale reads in screenshots).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Material {
    /// Light grey: floors.
    #[default]
    Floor,
    /// Mid grey: walls and generic blocks.
    Grey,
    Dark,
    White,
    Orange,
    Yellow,
    Green,
    Blue,
    Red,
    Purple,
    /// Polished metal, without the grid: it shows the light and the reflections of what stands around.
    Metal,
}

impl Material {
    /// Linear-ish sRGB base colour.
    pub fn srgb(self) -> [f32; 3] {
        match self {
            Self::Floor => [0.62, 0.62, 0.60],
            Self::Grey => [0.42, 0.42, 0.44],
            Self::Dark => [0.16, 0.16, 0.18],
            Self::White => [0.85, 0.85, 0.83],
            Self::Orange => [0.90, 0.45, 0.12],
            Self::Yellow => [0.88, 0.76, 0.18],
            Self::Green => [0.30, 0.62, 0.28],
            Self::Blue => [0.22, 0.42, 0.80],
            Self::Red => [0.75, 0.18, 0.16],
            Self::Purple => [0.52, 0.30, 0.70],
            Self::Metal => [0.92, 0.92, 0.90],
        }
    }

    /// Whether it is bare metal.
    #[must_use]
    pub fn is_metal(self) -> bool {
        matches!(self, Self::Metal)
    }

    /// How rough it is (perceptual, `[0, 1]`).
    #[must_use]
    pub fn roughness(self) -> f32 {
        if self.is_metal() { 0.08 } else { 0.85 }
    }
}

/// A level that failed to parse or validate.
#[derive(Debug, thiserror::Error)]
pub enum LevelError {
    #[error("{0}")]
    Parse(#[from] ron::error::SpannedError),
    #[error("level {level:?}: {problems:?}")]
    Invalid { level: String, problems: Vec<String> },
}

impl Level {
    /// Parses and validates a level file, and writes out what it repeats.
    pub fn parse(text: &str) -> Result<Self, LevelError> {
        let file: Self = ron::Options::default()
            .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
            .from_str(text)?;
        let name = file.name.clone();
        file.built().map_err(|problems| LevelError::Invalid { level: name, problems })
    }

    /// The level as a file that [`Self::parse`] reads back, one line an object; what is at its default is mostly left out.
    ///
    /// # Errors
    /// The format cannot write a value.
    pub fn to_text(&self) -> Result<String, ron::Error> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::new().depth_limit(2))
    }

    /// Everything wrong with the level (empty when valid).
    pub fn problems(&self) -> Vec<String> {
        let mut out = ships::problems(&self.ships);
        if self.name.trim().is_empty() {
            out.push("empty name".to_owned());
        }
        if self.cameras.is_empty() {
            out.push("no cameras".to_owned());
        }
        if self.objects.is_empty() && self.land.is_none() {
            out.push("no objects".to_owned());
        }
        let mut names = HashSet::new();
        for c in &self.cameras {
            if !names.insert(("camera", c.name.to_ascii_lowercase())) {
                out.push(format!("camera {:?} defined twice", c.name));
            }
            if !(c.eye.is_finite() && c.target.is_finite()) || c.eye.distance(c.target) < 1e-3 {
                out.push(format!("camera {:?}: eye and target must be finite and apart", c.name));
            }
        }
        for s in &self.spawns {
            if !names.insert(("spawn", s.name.to_ascii_lowercase())) {
                out.push(format!("spawn {:?} defined twice", s.name));
            }
            if !s.at.is_finite() || !s.yaw.is_finite() {
                out.push(format!("spawn {:?}: not finite", s.name));
            }
        }
        for (i, o) in self.objects.iter().enumerate() {
            let label = o.name.clone().unwrap_or_else(|| format!("#{i}"));
            if let Some(n) = &o.name
                && !names.insert(("object", n.to_ascii_lowercase()))
            {
                out.push(format!("object {n:?} defined twice"));
            }
            if !o.at.is_finite() || !o.yaw.is_finite() {
                out.push(format!("object {label}: position or yaw not finite"));
            }
            if let Some(p) = o.shape.problem() {
                out.push(format!("object {label}: {p}"));
            }
            out.extend(o.surface_problems().chain(o.tag_problems()).chain(o.held_problems()).map(|p| format!("object {label}: {p}")));
            if let Some(by) = o.held.as_ref().and_then(|h| h.by.as_ref())
                && !self.actors.iter().any(|a| a.spawn.eq_ignore_ascii_case(by))
            {
                out.push(format!("object {label}: no actor at spawn {by:?} to hold it"));
            }
            if let Some(mass) = o.dynamic {
                if !matches!(o.shape, Shape::Box { .. }) {
                    out.push(format!("object {label}: only boxes can be dynamic"));
                }
                if !(mass.is_finite() && mass > 0.0) {
                    out.push(format!("object {label}: mass {mass} must be > 0"));
                }
            }
        }
        self.player_problems(&mut out);
        self.actor_problems(&mut out);
        for (i, p) in self.placed.iter().enumerate() {
            if let Some(n) = &p.name
                && !names.insert(("placed", n.to_ascii_lowercase()))
            {
                out.push(format!("placed {n:?} defined twice"));
            }
            if p.id.trim().is_empty() {
                out.push(format!("placed #{i}: empty id"));
            }
            if !p.at.is_finite() || !p.yaw.is_finite() {
                out.push(format!("placed #{i} {:?}: position or yaw not finite", p.id));
            }
        }
        self.law_problems(&mut out);
        out.extend(self.lights.as_ref().and_then(LightRig::problem));
        self.problems_of_what_moves(&mut out);
        if self.interior.as_ref().is_some_and(|i| !i.ambient.is_finite()) {
            out.push("interior: ambient not finite".to_owned());
        }
        if let Some(sea) = self.sea {
            if self.water.is_some() {
                out.push("sea: a level has a sea or a still water, not both".to_owned());
            }
            if !(sea.level.is_finite() && sea.wind.is_finite() && sea.wind >= 0.0 && sea.toward.is_finite() && sea.toward.length() > 0.0 && sea.cell.is_finite() && sea.cell > 0.0) {
                out.push("sea: needs a finite level, a wind >= 0, a way it blows and a cell > 0".to_owned());
            }
        }
        if let Some(shore) = self.shore {
            if self.sea.is_none() {
                out.push("shore: needs a sea".to_owned());
            }
            if !(shore.at.is_finite() && shore.size.is_finite() && shore.size > 0.0 && shore.seaward.is_none_or(|s| s.is_finite() && s.length() > 0.0)) {
                out.push("shore: needs a finite middle, a size > 0 and a way to the sea that is not 0".to_owned());
            }
        }
        out.extend(self.land.iter().flat_map(Land::problems).map(|p| format!("land: {p}")));
        self.draw_problems(&mut out);
        for s in self.spawns.iter().filter(|s| s.carries.iter().any(|(item, count)| item.trim().is_empty() || *count == 0)) {
            out.push(format!("spawn {:?}: empty carries item or zero count", s.name));
        }
        out
    }

    /// What does not stand still: effects, cloth and what is sent through it.
    fn problems_of_what_moves(&self, out: &mut Vec<String>) {
        out.extend(self.effects.as_ref().and_then(EffectStands::problem).into_iter().chain(self.standing.iter().filter_map(StandingEffect::problem)));
        out.extend(self.heat.iter().filter_map(HeatPlace::problem));
        out.extend(self.humans.iter().filter_map(HumanPlace::problem));
        out.extend(self.body_parts.iter().filter_map(BodyPartPlace::problem));
        self.volume_problems(out);
        self.cloth_problems(out);
        self.cover_problems(out);
    }

    /// What is wrong with the snow or ash that lies here, and the steps in it.
    fn cover_problems(&self, out: &mut Vec<String>) {
        out.extend(self.cover.and_then(|c| c.problem(self.climates.is_some())).map(str::to_owned));
        out.extend(self.prints.iter().filter_map(|p| p.problem().map(|why| format!("prints {:?}: {why}", p.shape))));
    }

    /// What is wrong with the still water, the volumes and the dry rooms.
    fn volume_problems(&self, out: &mut Vec<String>) {
        if self.water.is_some_and(|w| !w.level.is_finite()) {
            out.push("water: level not finite".to_owned());
        }
        let mut names = HashSet::new();
        for v in self.volumes.iter().chain(&self.dry) {
            if !names.insert(v.name.to_ascii_lowercase()) {
                out.push(format!("volume {:?} defined twice", v.name));
            }
            out.extend(v.problem().map(|p| format!("volume {:?}: {p}", v.name)));
        }
    }

    /// What is wrong with the cloths, the wind and its shelters, and what is sent through them.
    fn cloth_problems(&self, out: &mut Vec<String>) {
        out.extend(self.cloths.iter().enumerate().filter_map(|(i, c)| c.problem().map(|p| format!("cloth #{i} {:?}: {p}", c.kind))));
        out.extend(self.wind.as_ref().and_then(LevelWind::problem).map(|p| format!("wind: {p}")));
        out.extend(self.shelters.iter().enumerate().filter_map(|(i, s)| s.problem().map(|p| format!("shelter #{i}: {p}"))));
        self.mover_problems(out);
    }

    /// What is wrong with the movers.
    fn mover_problems(&self, out: &mut Vec<String>) {
        let mut names = HashSet::new();
        for m in &self.movers {
            if !names.insert(m.name.to_ascii_lowercase()) {
                out.push(format!("mover {:?} defined twice", m.name));
            }
            out.extend(m.problem().map(|p| format!("mover {:?}: {p}", m.name)));
        }
    }

    /// What is wrong with `land_draw` and its land's layer names.
    fn draw_problems(&self, out: &mut Vec<String>) {
        if self.land_draw == LandDraw::Terrain {
            match &self.land {
                None => out.push("land_draw: Terrain needs a land".to_owned()),
                Some(l) if l.ground_layer.as_deref().is_none_or(|n| n.trim().is_empty()) => {
                    out.push("land_draw: Terrain needs land.ground_layer (a terrain layer record name)".to_owned());
                }
                Some(_) => {}
            }
        }
    }

    /// What the player holds, carries, wears and knows.
    fn player_problems(&self, out: &mut Vec<String>) {
        if self.player_held.iter().any(|item| item.trim().is_empty()) {
            out.push("empty player_held item".to_owned());
        }
        if self.player_items.iter().any(|(item, count)| item.trim().is_empty() || *count == 0) {
            out.push("empty player_items item or zero count".to_owned());
        }
        if self.player_worn.iter().any(|worn| worn.item.trim().is_empty() || worn.condition == Some(0)) {
            out.push("empty player_worn item or zero condition".to_owned());
        }
        if self.player_equipped.iter().any(|(item, count)| item.trim().is_empty() || *count == 0) {
            out.push("empty player_equipped item or zero count".to_owned());
        }
        if self.player_known.iter().any(|ability| ability.trim().is_empty()) {
            out.push("empty player_known ability".to_owned());
        }
    }

    /// The actors' problems ([`Self::problems`]).
    fn actor_problems(&self, out: &mut Vec<String>) {
        for (i, a) in self.actors.iter().enumerate() {
            let label = format!("actor #{i} {:?}", a.id);
            if a.id.trim().is_empty() {
                out.push(format!("{label}: empty id"));
            }
            if self.spawn(&a.spawn).is_none() {
                out.push(format!("{label}: no spawn {:?}", a.spawn));
            }
            if a.outfit.as_ref().is_some_and(|o| o.iter().any(|item| item.trim().is_empty())) {
                out.push(format!("{label}: empty outfit item"));
            }
            if let Some(p) = &a.path {
                if p.points.len() < 2 {
                    out.push(format!("{label}: a path needs at least 2 points"));
                }
                if !p.points.iter().all(|v| v.is_finite()) {
                    out.push(format!("{label}: path point not finite"));
                }
                if !(p.speed.is_finite() && p.speed > 0.0 && p.wait.is_finite() && p.wait >= 0.0) {
                    out.push(format!("{label}: path speed must be > 0 and wait >= 0"));
                }
            }
            if let Some(action) = &a.action
                && (action.trigger.trim().is_empty() || !(action.every.is_finite() && action.every > 0.0))
            {
                out.push(format!("{label}: action needs a trigger and every > 0"));
            }
            if a.ai && (a.path.is_some() || a.action.is_some()) {
                out.push(format!("{label}: an ai actor takes no path or action"));
            }
            if let Some(steps) = &a.steps {
                if a.ai || a.path.is_some() || a.action.is_some() {
                    out.push(format!("{label}: a step list takes no path, action or ai"));
                }
                if steps.is_empty() {
                    out.push(format!("{label}: empty step list"));
                }
                for (j, s) in steps.iter().enumerate() {
                    self.step_problems(&format!("{label} step {j}"), s, out);
                }
            }
        }
    }

    /// One step's problems ([`Self::actor_problems`]).
    fn step_problems(&self, label: &str, step: &Step, out: &mut Vec<String>) {
        if let Some(spawn) = step.spawn()
            && self.spawn(spawn).is_none()
        {
            out.push(format!("{label}: no spawn {spawn:?}"));
        }
        let seconds = |v: f32| v.is_finite() && v > 0.0;
        match step {
            Step::Walk { speed, wait, .. } => {
                if !(seconds(*speed) && wait.is_finite() && *wait >= 0.0) {
                    out.push(format!("{label}: walk speed must be > 0 and wait >= 0"));
                }
            }
            Step::Play { clip, hold, .. } => {
                if clip.trim().is_empty() {
                    out.push(format!("{label}: empty clip"));
                }
                if hold.is_some_and(|h| !seconds(h)) {
                    out.push(format!("{label}: hold must be > 0"));
                }
            }
            Step::Wait { seconds: s } => {
                if !seconds(*s) {
                    out.push(format!("{label}: wait must be > 0"));
                }
            }
        }
    }

    /// A spawn by name (case-insensitive).
    pub fn spawn(&self, name: &str) -> Option<&Spawn> {
        self.spawns.iter().find(|s| s.name.eq_ignore_ascii_case(name))
    }

    /// A named `placed` record's index and entry (case-insensitive).
    pub fn placed_named(&self, name: &str) -> Option<(usize, &Placed)> {
        self.placed.iter().enumerate().find(|(_, p)| p.name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(name)))
    }

    /// The horizontal bounds (min, max) of the land and every object's footprint, a
    /// conservative box (each footprint's circumscribed square); `None`
    /// without either. Hosts use it to cover the level (streaming cells).
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let land = self.land.as_ref().map(|l| {
            let (lo, hi) = l.bounds();
            let at = |p: glam::DVec2| glam::DVec3::new(p.x, l.height, p.y).as_vec3();
            (at(lo), at(hi))
        });
        self.objects.iter().fold(land, |acc, o| {
            let (w, l) = o.shape.footprint();
            let r = 0.5 * w.hypot(l);
            let (lo, hi) = (o.at - Vec3::new(r, 0.0, r), o.at + Vec3::new(r, o.shape.height(), r));
            Some(acc.map_or((lo, hi), |(a, b): (Vec3, Vec3)| (a.min(lo), b.max(hi))))
        })
    }
}

impl Shape {
    fn problem(&self) -> Option<String> {
        let positive = |v: f32| v.is_finite() && v > 0.0;
        match *self {
            Self::Ground { size } if !(positive(size.0) && positive(size.1)) => Some("ground size must be > 0".into()),
            Self::Box { size } if !(positive(size.x) && positive(size.y) && positive(size.z)) => Some("box size must be > 0".into()),
            Self::Ramp { width, rise, angle } => {
                if !(positive(width) && positive(rise)) {
                    Some("ramp width and rise must be > 0".into())
                } else if !(angle.is_finite() && angle > 0.5 && angle < 89.5) {
                    Some(format!("ramp angle {angle}° outside (0.5, 89.5)"))
                } else {
                    None
                }
            }
            Self::Stairs { width, steps, rise, run } => {
                if !(1..=500).contains(&steps) {
                    Some(format!("stairs: {steps} steps outside 1..=500"))
                } else if !(positive(width) && positive(rise) && positive(run)) {
                    Some("stairs width, rise and run must be > 0".into())
                } else {
                    None
                }
            }
            Self::Cylinder { radius, height } | Self::Rod { radius, height } if !(positive(radius) && positive(height)) => {
                Some("cylinder or rod: radius and height must be > 0".into())
            }
            Self::Ball { radius } if !positive(radius) => Some("ball radius must be > 0".into()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests_damage;
