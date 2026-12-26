//! What runs, on which instance, and what each instance is told this frame.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bevy_asset::{AssetId, AssetServer, Assets, Handle};
use bevy_camera::Camera;
use bevy_camera::primitives::Aabb;
use bevy_camera::visibility::{InheritedVisibility, ViewVisibility, Visibility};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_hanabi::{CompiledParticleEffect, EffectAsset, EffectMaterial, EffectProperties, EffectSpawner, ParticleEffect, SpawnerSettings};
use bevy_image::{Image, ImageLoaderSettings};
use bevy_light::{AmbientLight, GlobalAmbientLight, PointLight};
use bevy_log::{error, warn};
use bevy_math::{Mat4, Vec3};
use bevy_time::Time;
use bevy_transform::components::{GlobalTransform, Transform};
use sf_coords::WorldPos;
use sf_fx::{Budget, EffectDef, Emission, EmitterDef, Facing, Light, Load, Shape, Spawn};
use sf_render_order_bevy::{DrawBand, EyeMedium, Lamp, Landing, LightItem, SceneDepth, SkyIrradiance, TranslucentFog, lamp_light, light_of, light_pairs, strongest, view_ambient};
use sf_view_bevy::{GameView, Offscreen};
use sf_wind_bevy::{WindField, WindOrigin};
use sf_world_bevy::big_space::grid::cell::CellCoord;
use sf_world_bevy::{WorldPosOf, WorldspaceRoot, to_grid};

use crate::effects::{Key, LAMPS, Lamps, Lands, Numbers, Variant};
use crate::ready::Compiling;
use crate::{FxKey, FxLibrary, FxPlace, FxRequest, FxSettings, PlayFx};

/// How high over the ground particles are, for the wind: nobody asks the ground.
const OVER_GROUND_M: f32 = 2.0; // tunables: const (physics: the wind's profile at a man's height)
/// Frames without a compiling pipeline before a new shader counts as drawn: one to ask for it, one for a render world a frame behind,
/// one to hear of it.
const CALM_FRAMES: u32 = 3; // tunables: const (maths: latency between the two worlds)

/// A shader that takes longer than this is broken: what waits for it goes.
const GIVE_UP_S: f32 = 30.0; // tunables: const (error handling, not tuning)

/// Frames for which the map of where things land must have been the same before anything is born from it: its picture is drawn after
/// the births of the frame that asks for it, and copied after that.
const MAP_FRAMES: u32 = 2; // tunables: const (maths: latency between the two worlds)

/// How much runs now.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FxStats {
    /// Emitters running, those whose last particles still live among them.
    pub running: usize,
    /// Instances that wait for the next one.
    pub idle: usize,
    /// Particles that may be alive.
    pub particles: u32,
}

/// An instance of the pool: how many particles it gives birth to this frame.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct Births(u32);

/// What an instance is made for: only the same can use it again.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Skin {
    pub(crate) variant: Variant,
    pub(crate) card: Option<Handle<Image>>,
}

/// One running emitter.
#[derive(Clone, Debug)]
struct Run {
    /// The request it came with: one for all emitters of an effect.
    play: u64,
    asked: Arc<PlayFx>,
    effect: Arc<EffectDef>,
    emitter: usize,
    skin: Skin,
    entity: Option<Entity>,
    /// Nothing more is born.
    stopped: bool,
    emission: Emission,
    anchor: WorldPos,
    last: WorldPos,
    place: WorldPos,
    age_s: f32,
    /// Where it was while what lives now was born, from the anchor: the span before, the span now, and how long that is.
    spans: [(Vec3, Vec3); 2],
    span_s: f32,
    /// What its file and the request say, without light and place.
    numbers: Numbers,
    /// Times what its file and the settings say ([`FxRequest::Amount`]).
    amount: f32,
    calm: u32,
    /// Its instance can simulate; how long it could not.
    simulates: bool,
    waited_s: f32,
}

impl Run {
    fn def(&self) -> &EmitterDef {
        &self.effect.emitters[self.emitter]
    }

    /// Its size against its file's.
    fn size(&self) -> f32 {
        scale(self.def(), &self.asked)
    }

    fn born_all(&self) -> bool {
        self.stopped || self.emission.is_over(self.def().spawn)
    }

    /// How far from its place its particles get, by themselves, metres.
    fn reach_m(&self) -> f32 {
        let def = self.def();
        self.born_m() + (def.flies_m() + def.widest_m()) * self.size()
    }

    /// How far from its place its particles are born, metres.
    fn born_m(&self) -> f32 {
        match (self.asked.spread, self.def().shape) {
            (Some(half), Shape::Sphere { .. } | Shape::Box { .. }) => half.length(),
            (_, shape) => shape.reach_m() * self.size(),
        }
    }

    /// The most it still has alive.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)] // counts of thousands
    fn particles(&self, amount: f32) -> u32 {
        let def = self.def();
        if self.born_all() { self.emission.alive() } else { ((def.most() as f32 * amount * self.amount).ceil() as u32).min(def.capacity) }
    }

    fn load(&self, eye: WorldPos, amount: f32) -> Load {
        Load { size_m: self.reach_m(), distance_m: eye.delta_f32(self.place).length(), age_s: self.age_s, particles: self.particles(amount) }
    }

    /// From now on it counts from `anchor`, on another instance. What it leaves behind lives on, if there is any.
    fn part(&mut self, anchor: WorldPos) -> Option<Self> {
        let left = Self { stopped: true, ..self.clone() };
        self.entity = None;
        self.emission = Emission::default();
        self.anchor = anchor;
        self.spans = Default::default();
        self.span_s = 0.0;
        (self.calm, self.simulates, self.waited_s) = (0, false, 0.0);
        (left.entity.is_some()).then_some(left)
    }

    /// Its shader draws by now: no pipeline has been compiling for a few frames.
    fn drawn(&mut self, busy: bool) -> bool {
        self.calm = if busy { 0 } else { self.calm + 1 };
        self.calm > CALM_FRAMES
    }

    fn go(&mut self, to: WorldPos) {
        self.last = self.place;
        self.place = to;
    }

    /// The box its particles are in, from its place.
    fn bounds(&self, wind: Vec3) -> Aabb {
        let here = self.anchor.delta_f32(self.place);
        let (from, to) = (self.spans[0].0.min(self.spans[1].0) - here, self.spans[0].1.max(self.spans[1].1) - here);
        around(self.def(), self.size(), self.born_m(), wind, from, to)
    }

    fn remember(&mut self, dt: f32) {
        let here = self.anchor.delta_f32(self.place);
        let before = self.anchor.delta_f32(self.last);
        self.span_s += dt;
        if self.span_s > self.def().longest_s() {
            self.spans = [self.spans[1], (before, here)];
            self.span_s = 0.0;
        }
        let now = &mut self.spans[1];
        *now = (now.0.min(before).min(here), now.1.max(before).max(here));
    }
}

/// The box that holds the particles of `def`, `size` times as large, born up to `born_m` from a place between `from` and `to`.
/// `wind`: how fast the air there moves.
pub(crate) fn around(def: &EmitterDef, size: f32, born_m: f32, wind: Vec3, from: Vec3, to: Vec3) -> Aabb {
    let streak = if def.facing == Facing::Velocity { def.stretch_s * def.fastest() * size } else { 0.0 };
    // It takes the wind up only as fast as its drag; at most it goes with it all its life.
    let carried = if def.drag > 0.0 { wind * def.wind * def.life_s.1 } else { Vec3::ZERO };
    let falls = Vec3::new(0.0, -def.falls_m(), 0.0);
    // An upright one stands on its place, leaning any way.
    let card = def.widest_m() * if matches!(def.facing, Facing::Upright | Facing::Tumble) { def.tall + 0.5 } else { 1.0 };
    let card = def.coronet.map_or(card, |c| def.widest_m() * (1.0 + 1.5 * c.tall * (1.0 + c.flare)));
    let around = Vec3::splat(born_m + (def.flies_m() + card) * size + streak);
    Aabb::from_min_max(from + carried.min(Vec3::ZERO) + falls.min(Vec3::ZERO) - around, to + carried.max(Vec3::ZERO) + falls.max(Vec3::ZERO) + around)
}

/// Whether the picture it needs is there; `None`: it cannot be read.
pub(crate) fn picture(skin: &Skin, server: Option<&AssetServer>) -> Option<bool> {
    // The noise is made here, no file.
    let (Some(card), Some(server), false) = (&skin.card, server, skin.variant.volume) else { return Some(true) };
    (!server.load_state(card).is_failed()).then(|| server.is_loaded(card))
}

fn scale(def: &EmitterDef, asked: &PlayFx) -> f32 {
    if def.inherit_size && asked.size.is_finite() { asked.size.max(0.0) } else { 1.0 }
}

fn numbers(def: &EmitterDef, asked: &PlayFx) -> Numbers {
    let tint = if def.inherit_tint && asked.tint.is_finite() { asked.tint.max(Vec3::ZERO) } else { Vec3::ONE };
    let spread = asked.spread.filter(|half| half.is_finite()).map(Vec3::abs);
    Numbers::of(def, asked.dir, tint, scale(def, asked)).spread(def, spread)
}

/// Everything that runs, and the instances that wait.
#[derive(Resource, Default)]
pub(crate) struct Pool {
    runs: Vec<Run>,
    idle: Vec<(Skin, Entity)>,
    assets: HashMap<Variant, Handle<EffectAsset>>,
    cards: HashMap<String, Handle<Image>>,
    /// What flames with depth are made of ([`crate::noise`]).
    pub(crate) noise: Handle<Image>,
    /// Those of `cards` that are sheets of frames, and how they are divided.
    pub(crate) sheets: HashMap<AssetId<Image>, crate::levels::Grid>,
    /// Shaders that have drawn.
    warm: HashSet<Variant>,
    /// Where the instances are.
    root: Option<Entity>,
    volume: Handle<Image>,
    depth: Handle<Image>,
    landing: Handle<Image>,
    map: HeldMap,
    /// What has been said once.
    said: HashSet<String>,
    plays: u64,
    made: u32,
}

/// The map of where things land, as births have it, and for how many frames it has been this one.
#[derive(Clone, Copy, Debug, Default)]
struct HeldMap {
    now: Option<(Mat4, WorldPos)>,
    frames: u32,
}

impl HeldMap {
    /// This frame's: its matrix, and where the render space's origin is.
    fn hold(&mut self, now: Option<(Mat4, WorldPos)>) {
        self.frames = if self.now == now { self.frames.saturating_add(1) } else { 0 };
        self.now = now;
    }

    /// It can be read, from `anchor`; the water at the render-space height `floor`.
    fn lands(&self, anchor: WorldPos, floor: Option<f32>) -> Option<Lands> {
        let (clip_from_render, origin) = self.now.filter(|_| self.frames >= MAP_FRAMES)?;
        let at = origin.delta_f32(anchor);
        Some(Lands { clip_from_anchor: clip_from_render * Mat4::from_translation(at), floor: floor.map(|y| y - at.y) })
    }
}

impl Pool {
    pub(crate) fn say(&mut self, what: String) {
        if self.said.insert(what.clone()) {
            warn!("particle effects: {what}");
        }
    }

    /// The asset for `variant`, and a seed of its own.
    pub(crate) fn asset(&mut self, variant: Variant, assets: &mut Assets<EffectAsset>) -> ParticleEffect {
        let handle = self.assets.entry(variant).or_insert_with(|| assets.add(variant.asset())).clone();
        self.made = self.made.wrapping_add(1);
        // Two bursts at once must not be the same burst twice.
        ParticleEffect { handle, prng_seed: Some(self.made.wrapping_mul(0x9E37_79B9)) }
    }

    /// Something with a soft edge runs.
    pub(crate) fn soft(&self) -> bool {
        self.runs.iter().any(|r| r.skin.variant.soft)
    }

    /// Something born where things land runs.
    pub(crate) fn lands(&self) -> bool {
        self.runs.iter().any(|r| r.skin.variant.lands && !r.born_all())
    }

    /// What the effects asked for leave of `budget`.
    pub(crate) fn left(&self, budget: Budget, amount: f32) -> Budget {
        let particles = self.runs.iter().map(|r| r.particles(amount)).fold(0, u32::saturating_add);
        Budget { instances: budget.instances.saturating_sub(self.runs.len()), particles: budget.particles.saturating_sub(particles) }
    }

    /// Everything stops at once and is gone.
    fn clear(&mut self, commands: &mut Commands) {
        for entity in self.runs.drain(..).filter_map(|r| r.entity).chain(self.idle.drain(..).map(|i| i.1)) {
            commands.entity(entity).try_despawn();
        }
    }

    fn stop(&mut self, key: FxKey) {
        for run in self.runs.iter_mut().filter(|r| r.asked.key == Some(key)) {
            run.stopped = true;
        }
    }

    pub(crate) fn skin(&mut self, def: &EmitterDef, server: Option<&AssetServer>) -> Skin {
        let variant = Variant::of(def);
        if variant.volume {
            return Skin { variant, card: Some(self.noise.clone()) };
        }
        let card = def.texture.as_ref().zip(server).map(|(path, server)| self.cards.entry(path.clone()).or_insert_with(|| {
            // A sheet holds numbers, not colours.
            let numbers = def.flipbook.is_some();
            if numbers { server.load_builder().with_settings(|s: &mut ImageLoaderSettings| s.is_srgb = false).load(path.clone()) } else { server.load(path.clone()) }
        }).clone());
        if let (Some(card), Some(book)) = (&card, &def.flipbook) {
            self.sheets.entry(card.id()).or_insert_with(|| crate::levels::Grid::of(book));
        }
        Skin { variant: Variant { textured: card.is_some(), ..variant }, card }
    }

    /// The emitters `which` of `effect`, asked for as `asked`, at `place`; without an instance yet.
    fn start(&mut self, play: u64, asked: &Arc<PlayFx>, effect: &Arc<EffectDef>, which: std::ops::Range<usize>, place: WorldPos, server: Option<&AssetServer>) {
        for emitter in which {
            let def = &effect.emitters[emitter];
            let run = Run {
                play,
                asked: asked.clone(),
                effect: effect.clone(),
                emitter,
                skin: self.skin(def, server),
                entity: None,
                stopped: false,
                emission: Emission::default(),
                anchor: place,
                last: place,
                place,
                age_s: 0.0,
                spans: Default::default(),
                span_s: 0.0,
                numbers: numbers(def, asked),
                amount: 1.0,
                calm: 0,
                simulates: false,
                waited_s: 0.0,
            };
            self.runs.push(run);
        }
    }

    /// What runs takes the new numbers. A shader or a card of another kind means another instance; the particles of the old one stay.
    fn reload(&mut self, library: &sf_fx::Library, server: Option<&AssetServer>) {
        self.said.clear();
        let mut grown: HashMap<u64, (Arc<PlayFx>, Arc<EffectDef>, usize, WorldPos)> = HashMap::new();
        for i in 0..self.runs.len() {
            let run = &self.runs[i];
            if run.stopped {
                continue;
            }
            let Some(new) = library.get(&run.asked.effect).cloned() else {
                self.runs[i].stopped = true;
                continue;
            };
            if Arc::ptr_eq(&new, &run.effect) {
                continue;
            }
            if !run.born_all() {
                grown.entry(run.play).or_insert_with(|| (run.asked.clone(), new.clone(), run.effect.emitters.len(), run.place));
            }
            let Some(def) = new.emitters.get(run.emitter) else {
                self.runs[i].stopped = true;
                continue;
            };
            let skin = self.skin(def, server);
            let run = &mut self.runs[i];
            let over = run.emission.is_over(run.def().spawn);
            let left = if skin == run.skin {
                None
            } else if over {
                // A burst that is out stays as it is.
                continue;
            } else {
                run.part(run.place)
            };
            run.skin = skin;
            run.numbers = numbers(def, &run.asked);
            run.effect = new;
            // A burst that became a stream keeps to what it was asked as.
            run.stopped |= over;
            self.runs.extend(left);
        }
        for (play, (asked, new, had, place)) in grown {
            if new.emitters.len() > had {
                self.start(play, &asked, &new, had..new.emitters.len(), place, server);
            }
        }
    }

    /// The most seen fit `settings`, the others are gone.
    fn cut(&mut self, commands: &mut Commands, settings: &FxSettings, eye: WorldPos) {
        let loads: Vec<Load> = self.runs.iter().map(|r| r.load(eye, settings.amount)).collect();
        let mut over = settings.budget.over(&loads);
        over.sort_unstable();
        for i in over.into_iter().rev() {
            if let Some(entity) = self.runs.swap_remove(i).entity {
                commands.entity(entity).try_despawn();
            }
        }
        let idle = settings.budget.instances.saturating_sub(self.runs.len());
        for (_, entity) in self.idle.drain(idle.min(self.idle.len())..) {
            commands.entity(entity).try_despawn();
        }
    }

    /// An instance for each that has none: one that waits, or a new one.
    fn fit(&mut self, commands: &mut Commands, assets: &mut Assets<EffectAsset>, layers: &bevy_camera::visibility::RenderLayers) {
        let Some(root) = self.root else { return };
        for i in 0..self.runs.len() {
            let run = &mut self.runs[i];
            if run.entity.is_some() {
                continue;
            }
            if let Some(i) = self.idle.iter().position(|(skin, _)| *skin == run.skin) {
                run.entity = Some(self.idle.swap_remove(i).1);
                continue;
            }
            let variant = run.skin.variant;
            let effect = self.asset(variant, assets);
            let run = &mut self.runs[i];
            let (cell, transform) = to_grid(run.place);
            let entity = commands.spawn((
                Births::default(),
                effect,
                EffectSpawner::new(&SpawnerSettings::rate(0.0.into()).with_starts_active(false)),
                if variant.lands { Lands::default().properties(&run.numbers) } else { run.numbers.properties() },
                EffectMaterial { images: variant.images(&self.volume, run.skin.card.as_ref(), &self.depth, &self.landing) },
                (cell, transform, Visibility::Inherited, run.bounds(Vec3::ZERO)),
                DrawBand::Sorted,
                layers.clone(),
                ChildOf(root),
            ));
            run.entity = Some(entity.id());
        }
    }
}

pub(crate) type Eyes<'w, 's> = Query<'w, 's, (Entity, &'static Camera, Option<&'static AmbientLight>), GameView>;

/// The camera that looks at the game: an active one before others.
pub(crate) fn eye<'a>(eyes: &'a Eyes) -> Option<(Entity, Option<&'a AmbientLight>)> {
    eyes.iter().max_by_key(|(_, camera, _)| camera.is_active).map(|(e, _, ambient)| (e, ambient))
}

/// Whether [`take`] has something to do: a request, something that runs, or a setting (switched off, everything goes).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn asked(mut requests: MessageReader<FxRequest>, pool: Res<Pool>, settings: Res<FxSettings>) -> bool {
    requests.read().count() > 0 || !pool.runs.is_empty() || settings.is_changed()
}

/// Whether [`show`] has something to do: something that runs, or a count that is no longer true.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn runs(pool: Res<Pool>, stats: Res<FxStats>) -> bool {
    !pool.runs.is_empty() || (stats.running, stats.idle) != (0, pool.idle.len())
}

/// What the requests are answered from.
#[derive(SystemParam)]
pub(crate) struct Around<'w, 's> {
    pub(crate) settings: Res<'w, FxSettings>,
    pub(crate) library: Res<'w, FxLibrary>,
    pub(crate) fog: Res<'w, TranslucentFog>,
    pub(crate) depth: Res<'w, SceneDepth>,
    pub(crate) landing: Res<'w, Landing>,
    pub(crate) server: Option<Res<'w, AssetServer>>,
    medium: Option<Res<'w, EyeMedium>>,
    pub(crate) eyes: Eyes<'w, 's>,
    pub(crate) at: WorldPosOf<'w, 's>,
    pub(crate) roots: Query<'w, 's, (Entity, &'static WorldspaceRoot)>,
    instances: Query<'w, 's, (), With<Births>>,
}

/// Takes the requests, moves what follows, and gives everything that fits the budget an instance.
pub(crate) fn take(
    mut commands: Commands,
    around: Around,
    mut requests: MessageReader<FxRequest>,
    mut pool: ResMut<Pool>,
    mut assets: ResMut<Assets<EffectAsset>>,
) {
    let pool = &mut *pool;
    let settings = *around.settings;
    let server = around.server.as_deref();
    let eye = eye(&around.eyes).and_then(|(e, _)| around.at.location(e));
    let home = eye.as_ref().and_then(|eye| around.roots.iter().find(|(_, r)| r.id == eye.worldspace));
    let (Some(eye), Some((root, world)), true) = (eye, home, settings.enabled) else {
        pool.clear(&mut commands);
        requests.clear();
        return;
    };
    if pool.root != Some(root) {
        pool.clear(&mut commands);
        pool.root = Some(root);
    }
    pool.depth.clone_from(&around.depth.image);
    pool.landing.clone_from(&around.landing.picture);
    // Another fog volume (its grid changed): hanabi drops a live effect's properties with its material. New instances, the
    // particles that were are lost.
    if pool.volume != around.fog.volume {
        pool.volume = around.fog.volume.clone();
        let mut runs = std::mem::take(&mut pool.runs);
        pool.clear(&mut commands);
        for run in &mut runs {
            if let Some(entity) = run.entity.take() {
                commands.entity(entity).try_despawn();
            }
        }
        runs.retain(|r| !r.born_all());
        for run in &mut runs {
            run.part(run.place);
        }
        pool.runs = runs;
    }
    // Whoever else despawns an instance ends what ran on it.
    pool.runs.retain(|r| r.entity.is_none_or(|e| around.instances.contains(e)));
    pool.idle.retain(|(_, e)| around.instances.contains(*e));
    if around.library.is_changed() {
        pool.reload(&around.library.0, server);
    }

    let there = |at: FxPlace| match at {
        FxPlace::World(pos) => Some(pos),
        FxPlace::Follow { entity, offset } => around.at.location(entity).filter(|l| l.worldspace == eye.worldspace).map(|l| l.pos.offset(offset)),
    };
    for run in pool.runs.iter_mut().filter(|r| !r.born_all()) {
        let Some(place) = there(run.asked.at) else {
            run.stopped = true;
            continue;
        };
        run.go(place);
    }
    // Far from its anchor its numbers get coarse.
    for i in 0..pool.runs.len() {
        let (run, reach) = (&mut pool.runs[i], settings.anchor_reach_m.max(1.0));
        if run.born_all() || run.anchor.delta_f32(run.place).length() <= reach {
            continue;
        }
        if run.last.delta_f32(run.place).length() > reach {
            // It jumped: nothing is born on the way.
            run.last = run.place;
        }
        let left = run.part(run.last);
        pool.runs.extend(left);
    }

    for request in requests.read() {
        let play = match request {
            FxRequest::Play(play) => play,
            FxRequest::Stop(key) => {
                pool.stop(*key);
                continue;
            }
            FxRequest::Amount(key, amount) => {
                if amount.is_finite() {
                    pool.runs.iter_mut().filter(|r| r.asked.key == Some(*key)).for_each(|r| r.amount = amount.max(0.0));
                }
                continue;
            }
        };
        let Some(effect) = around.library.0.get(&play.effect).cloned() else {
            pool.say(format!("there is no {} {}", sf_fx::KIND, play.effect.as_str()));
            continue;
        };
        if play.key.is_none() && !effect.ends() && matches!(play.at, FxPlace::World(_)) {
            pool.say(format!("{} never ends, follows nothing and has no key to stop it by: not started", play.effect.as_str()));
            continue;
        }
        if let Some(key) = play.key {
            pool.stop(key);
        }
        if effect.below() && around.medium.is_none() {
            continue;
        }
        let Some(place) = there(play.at) else { continue };
        if eye.pos.delta_f32(place).length() > effect.max_distance_m * settings.distance_scale {
            continue;
        }
        pool.plays += 1;
        pool.start(pool.plays, &Arc::new(play.clone()), &effect, 0..effect.emitters.len(), place, server);
    }
    // Stopped before it had anything to show.
    pool.runs.retain(|r| !(r.stopped && r.entity.is_none()));
    pool.cut(&mut commands, &settings, eye.pos);
    pool.fit(&mut commands, &mut assets, &world.layers().content());
}

/// What reaches the particles of the world: its light, its air.
#[derive(SystemParam)]
pub(crate) struct Weather<'w, 's> {
    lights: Query<'w, 's, LightItem, Without<Offscreen>>,
    global: Option<Res<'w, GlobalAmbientLight>>,
    sky: Option<Res<'w, SkyIrradiance>>,
    wind: Option<Res<'w, WindField>>,
    origin: Option<Res<'w, WindOrigin>>,
    fog: Res<'w, TranslucentFog>,
    medium: Option<Res<'w, EyeMedium>>,
    landing: Res<'w, Landing>,
    lamps: Query<'w, 's, (&'static PointLight, &'static GlobalTransform, Option<&'static InheritedVisibility>), Without<Offscreen>>,
    placed: Query<'w, 's, &'static GlobalTransform>,
}

/// The light of this frame, for all particles.
pub(crate) struct Lights {
    pairs: Vec<(Vec3, Vec3)>,
    ambient: Vec3,
    sky_fill: f32,
    /// Places from the eye.
    lamps: Vec<Lamp>,
}

impl Lights {
    /// What reaches particles of `def` at `place`, spread `spread_m` to each side, seen from `from`.
    pub(crate) fn on(&self, def: &EmitterDef, place: WorldPos, spread_m: f32, from: WorldPos) -> Vec3 {
        if def.light != Light::Lit {
            return Vec3::ONE;
        }
        let at = from.delta_f32(place);
        let to_eye = (-at).normalize_or(Vec3::Y);
        light_of(&self.pairs, &[], self.ambient, self.sky_fill, to_eye) + lamp_light(&self.lamps, at, spread_m, to_eye)
    }

    /// For what is spread wide round `place`, from `anchor`: the far light, and the lamps that light its middle most.
    pub(crate) fn round(&self, anchor: WorldPos, place: WorldPos, from: WorldPos) -> Lamps {
        let middle = from.delta_f32(place);
        let eye = anchor.delta_f32(from);
        let mut round = Lamps { far: light_of(&self.pairs, &[], self.ambient, self.sky_fill, (-middle).normalize_or(Vec3::Y)), eye, ..Lamps::default() };
        for (i, lamp) in strongest(&self.lamps, middle, LAMPS).into_iter().enumerate() {
            round.at[i] = (eye + lamp.at).extend(lamp.range_m);
            round.candela[i] = lamp.candela;
        }
        round
    }

    /// What of `all` ([`Self::on`]) comes from one side: lights that stand together count together, those that face each other cancel.
    pub(crate) fn key(&self, def: &EmitterDef, all: Vec3, place: WorldPos, spread_m: f32, from: WorldPos) -> Key {
        if !Variant::of(def).lit_book() {
            return Key::default();
        }
        let at = from.delta_f32(place);
        let to_eye = (-at).normalize_or(Vec3::Y);
        let far = self.pairs.iter().map(|pair| (light_of(std::slice::from_ref(pair), &[], Vec3::ZERO, 0.0, to_eye), pair.1));
        let near = self.lamps.iter().map(|lamp| (lamp_light(std::slice::from_ref(lamp), at, spread_m, to_eye), (lamp.at - at).normalize_or(Vec3::Y)));
        let (mut light, mut way, mut bright) = (Vec3::ZERO, Vec3::ZERO, 0.0);
        for (l, w) in far.chain(near) {
            light += l;
            way += w * l.element_sum();
            bright += l.element_sum();
        }
        if bright <= 0.0 {
            return Key::default();
        }
        Key { way: way.normalize_or_zero(), share: (light / all.max(Vec3::splat(1e-9)) * (way.length() / bright)).clamp(Vec3::ZERO, Vec3::ONE) }
    }
}

impl Weather<'_, '_> {
    /// The sun, the moon, the sky and the lamps, as the eye has them; nothing is looked up unless something is `lit` by them.
    pub(crate) fn lights(&self, eye: Option<(Entity, Option<&AmbientLight>)>, sky_fill: f32, lit: bool) -> Lights {
        if !lit {
            return Lights { pairs: Vec::new(), ambient: Vec3::ZERO, sky_fill, lamps: Vec::new() };
        }
        // Lamps and eye both as they were drawn last.
        let from = eye.and_then(|(e, _)| self.placed.get(e).ok()).map(GlobalTransform::translation);
        let shown = self.lamps.iter().filter(|(.., shown)| shown.is_none_or(|v| v.get()));
        let lamps = from.map(|from| shown.filter_map(|(light, at, _)| Lamp::of(light, at.translation() - from)).collect()).unwrap_or_default();
        let (ambient, sky_fill) = SkyIrradiance::or_share(self.sky.as_deref(), view_ambient(eye.and_then(|e| e.1), self.global.as_deref()), sky_fill);
        Lights { pairs: light_pairs(self.lights.iter()), ambient, sky_fill, lamps }
    }

    /// How the air moves there; not at all for what does not feel it.
    pub(crate) fn wind(&self, def: &EmitterDef, place: WorldPos) -> Vec3 {
        match (&self.wind, &self.origin) {
            (Some(field), Some(origin)) if def.feels_wind() => field.sample(origin.0.delta_f32(place), OVER_GROUND_M),
            _ => Vec3::ZERO,
        }
    }
}

type Instances<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Births,
        &'static mut EffectProperties,
        &'static mut Aabb,
        &'static mut Visibility,
        (&'static CellCoord, &'static Transform),
        (Option<&'static CompiledParticleEffect>, Option<&'static ViewVisibility>),
    ),
>;

/// Tells each instance what to do this frame, and puts those that are done aside.
#[allow(clippy::too_many_arguments)] // system parameters
pub(crate) fn show(
    time: Res<Time>,
    settings: Res<FxSettings>,
    server: Option<Res<AssetServer>>,
    compiling: Res<Compiling>,
    (eyes, at): (Eyes, WorldPosOf),
    weather: Weather,
    mut pool: ResMut<Pool>,
    (mut stats, mut commands): (ResMut<FxStats>, Commands),
    mut instances: Instances,
) {
    let pool = &mut *pool;
    let dt = time.delta_secs();
    let eye = eye(&eyes);
    let from = eye.and_then(|(e, _)| at.get(e)).unwrap_or_default();
    let lights = weather.lights(eye, settings.sky_fill, pool.runs.iter().any(|r| r.def().light == Light::Lit));
    let landing = &*weather.landing;
    // Nobody asked in the last frame: the picture may be older than its map.
    let map = landing.map.as_ref().filter(|_| landing.seen_by.is_some());
    pool.map.hold(map.zip(weather.origin.as_deref()).map(|(map, origin)| (map.clip_from_render, origin.0)));
    let map = pool.map;
    let mut waits = false;
    let (mut failed, mut late) = (Vec::new(), Vec::new());
    for run in &mut pool.runs {
        let Some(entity) = run.entity else { continue };
        let Ok((mut births, mut properties, mut aabb, mut visible, stands, (compiled, seen))) = instances.get_mut(entity) else { continue };
        run.age_s += dt;
        // Out of the water nobody sees it.
        run.stopped |= weather.medium.is_none() && run.effect.below();
        let card = picture(&run.skin, server.as_deref());
        if card.is_none() {
            failed.push(run.def().texture.clone().unwrap_or_default());
            run.stopped = true;
        }
        if !run.simulates {
            run.waited_s += dt;
            if run.waited_s > GIVE_UP_S && !run.stopped {
                run.stopped = true;
                late.push(run.asked.effect.as_str().to_owned());
            }
        }
        run.simulates = card == Some(true) && compiled.is_some_and(CompiledParticleEffect::is_ready);
        let cold = !pool.warm.contains(&run.skin.variant);
        waits |= cold;
        if cold && run.simulates && run.drawn(compiling.busy()) && seen.is_some_and(|v| v.get()) {
            pool.warm.insert(run.skin.variant);
        }
        // The first burst of a shader waits until it can be drawn too.
        let ready = run.simulates && (!cold || run.calm > CALM_FRAMES || !matches!(run.def().spawn, Spawn::Burst(_)));
        let lands = run.skin.variant.lands.then(|| map.lands(run.anchor, landing.floor));
        births.0 = if run.born_all() || lands == Some(None) {
            run.emission.age(dt);
            0
        } else if ready {
            let moved = run.last.delta_f32(run.place).length();
            let def = &run.effect.emitters[run.emitter];
            run.emission.tick(def, settings.amount * run.amount, dt, moved)
        } else {
            run.last = run.place;
            0
        };
        run.remember(dt);

        let def = run.def();
        let each = run.skin.variant.lamps;
        let lit = if each { Vec3::ONE } else { lights.on(def, run.place, 0.5 * run.reach_m(), from) };
        let lamps = if each { lights.round(run.anchor, run.place, from) } else { Lamps::default() };
        let key = lights.key(def, lit, run.place, 0.5 * run.reach_m(), from);
        let wind = weather.wind(def, run.place);
        let ground = run.asked.ground.and_then(|(at, up)| Some((run.anchor.delta_f32(at), up.try_normalize()?)));
        let told = Numbers {
            last: run.anchor.delta_f32(run.last),
            place: run.anchor.delta_f32(run.place),
            ..run.numbers.lit(lit).among_lamps(lamps).splashing(def, settings.coronet).keyed(key).in_wind(def, wind).over(def, ground).seen_through(weather.medium.as_deref(), run.anchor.delta_f32(from), weather.fog.params)
        };
        told.write(properties.reborrow());
        if let Some(Some(lands)) = lands {
            lands.write(properties);
        }
        aabb.set_if_neq(run.bounds(wind));
        visible.set_if_neq(Visibility::Inherited);
        let (cell, transform) = to_grid(run.place);
        if (&cell, &transform) != stands {
            commands.entity(entity).insert((cell, transform));
        }
    }
    for path in failed {
        if pool.said.insert(path.clone()) {
            error!("particle effects: the picture {path} cannot be read; what needs it is not shown");
        }
    }
    for effect in late {
        if pool.said.insert(format!("late {effect}")) {
            error!("particle effects: {effect} still cannot be simulated after {GIVE_UP_S} s (a shader or a picture): dropped");
        }
    }
    let mut done = Vec::new();
    pool.runs.retain(|r| {
        let ended = r.born_all() && r.emission.alive() == 0;
        if ended && let Some(entity) = r.entity {
            done.push((r.skin.clone(), entity));
        }
        !ended
    });
    for (_, entity) in &done {
        if let Ok((mut births, _, _, mut visible, ..)) = instances.get_mut(*entity) {
            births.0 = 0;
            visible.set_if_neq(Visibility::Hidden);
        }
    }
    pool.idle.extend(done);
    // Nothing left: this rests, and nobody would take the question back.
    compiling.ask(waits && !pool.runs.is_empty());
    stats.set_if_neq(FxStats { running: pool.runs.len(), idle: pool.idle.len(), particles: pool.runs.iter().map(|r| r.emission.alive()).sum() });
}

/// Hanabi's own count is off (an inactive spawner writes 0): ours goes in after it.
pub(crate) fn births(mut instances: Query<(&Births, &mut EffectSpawner)>) {
    for (births, mut spawner) in &mut instances {
        if spawner.spawn_count != births.0 {
            spawner.spawn_count = births.0;
        }
    }
}

/// Whether somebody looks at a soft edge: only then the scene's depth is copied for it.
pub(crate) fn soft(pool: Res<Pool>, standing: Res<crate::standing::Standing>, eyes: Eyes, mut depth: ResMut<SceneDepth>) {
    let seen_by = if pool.soft() || standing.soft() { eye(&eyes).map(|(e, _)| e) } else { None };
    if depth.seen_by != seen_by {
        depth.seen_by = seen_by;
    }
}

/// Whether something is born where things land: only then their map is copied for it.
pub(crate) fn lands(pool: Res<Pool>, eyes: Eyes, mut landing: ResMut<Landing>) {
    let seen_by = if pool.lands() { eye(&eyes).map(|(e, _)| e) } else { None };
    if landing.seen_by != seen_by {
        landing.seen_by = seen_by;
    }
}
