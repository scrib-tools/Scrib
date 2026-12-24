//! What runs, on which instance, and what each instance is told this frame.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bevy_asset::{AssetServer, Assets, Handle};
use bevy_camera::Camera;
use bevy_camera::primitives::Aabb;
use bevy_camera::visibility::{ViewVisibility, Visibility};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_hanabi::{CompiledParticleEffect, EffectAsset, EffectMaterial, EffectProperties, EffectSpawner, ParticleEffect, SpawnerSettings};
use bevy_image::Image;
use bevy_light::{AmbientLight, GlobalAmbientLight};
use bevy_log::{error, warn};
use bevy_math::Vec3;
use bevy_time::Time;
use bevy_transform::components::Transform;
use sf_coords::WorldPos;
use sf_fx::{EffectDef, Emission, EmitterDef, Facing, Light, Load, Spawn};
use sf_render_order_bevy::{DrawBand, LightItem, TranslucentFog, light_of, light_pairs, view_ambient};
use sf_view_bevy::{GameView, Offscreen};
use sf_wind_bevy::{WindField, WindOrigin};
use sf_world_bevy::big_space::grid::cell::CellCoord;
use sf_world_bevy::{WorldPosOf, WorldspaceRoot, to_grid};

use crate::effects::{Numbers, Variant};
use crate::ready::Compiling;
use crate::{FxKey, FxLibrary, FxPlace, FxRequest, FxSettings, PlayFx};

/// How high over the ground particles are, for the wind: nobody asks the ground.
const OVER_GROUND_M: f32 = 2.0; // tunables: const (physics: the wind's profile at a man's height)
/// Frames without a compiling pipeline before a new shader counts as drawn: one to ask for it, one for a render world a frame behind,
/// one to hear of it.
const CALM_FRAMES: u32 = 3; // tunables: const (maths: latency between the two worlds)

/// A shader that takes longer than this is broken: what waits for it goes.
const GIVE_UP_S: f32 = 30.0; // tunables: const (error handling, not tuning)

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
struct Skin {
    variant: Variant,
    card: Option<Handle<Image>>,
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
        (def.shape.reach_m() + def.flies_m() + def.widest_m()) * self.size()
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)] // counts of thousands
    fn load(&self, eye: WorldPos, amount: f32) -> Load {
        let def = self.def();
        let particles = if self.born_all() { self.emission.alive() } else { ((def.most() as f32 * amount).ceil() as u32).min(def.capacity) };
        Load { size_m: self.reach_m(), distance_m: eye.delta_f32(self.place).length(), age_s: self.age_s, particles }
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
        let def = self.def();
        let here = self.anchor.delta_f32(self.place);
        let (from, to) = (self.spans[0].0.min(self.spans[1].0) - here, self.spans[0].1.max(self.spans[1].1) - here);
        let streak = if def.facing == Facing::Velocity { def.stretch_s * def.speed.1 * self.size() } else { 0.0 };
        // It takes the wind up only as fast as its drag; at most it goes with it all its life.
        let carried = if def.drag > 0.0 { wind * def.life_s.1 } else { Vec3::ZERO };
        let falls = Vec3::new(0.0, -def.falls_m(), 0.0);
        let around = Vec3::splat(self.reach_m() + streak);
        Aabb::from_min_max(from + carried.min(Vec3::ZERO) + falls.min(Vec3::ZERO) - around, to + carried.max(Vec3::ZERO) + falls.max(Vec3::ZERO) + around)
    }

    fn remember(&mut self, dt: f32) {
        let here = self.anchor.delta_f32(self.place);
        let before = self.anchor.delta_f32(self.last);
        self.span_s += dt;
        if self.span_s > self.def().life_s.1 {
            self.spans = [self.spans[1], (before, here)];
            self.span_s = 0.0;
        }
        let now = &mut self.spans[1];
        *now = (now.0.min(before).min(here), now.1.max(before).max(here));
    }
}

/// Whether the picture it needs is there; `None`: it cannot be read.
fn picture(skin: &Skin, server: Option<&AssetServer>) -> Option<bool> {
    let (Some(card), Some(server)) = (&skin.card, server) else { return Some(true) };
    (!server.load_state(card).is_failed()).then(|| server.is_loaded(card))
}

fn scale(def: &EmitterDef, asked: &PlayFx) -> f32 {
    if def.inherit_size && asked.size.is_finite() { asked.size.max(0.0) } else { 1.0 }
}

fn numbers(def: &EmitterDef, asked: &PlayFx) -> Numbers {
    let tint = if def.inherit_tint && asked.tint.is_finite() { asked.tint.max(Vec3::ZERO) } else { Vec3::ONE };
    Numbers::of(def, asked.dir, tint, scale(def, asked))
}

/// Everything that runs, and the instances that wait.
#[derive(Resource, Default)]
pub(crate) struct Pool {
    runs: Vec<Run>,
    idle: Vec<(Skin, Entity)>,
    assets: HashMap<Variant, Handle<EffectAsset>>,
    cards: HashMap<String, Handle<Image>>,
    /// Shaders that have drawn.
    warm: HashSet<Variant>,
    /// Where the instances are.
    root: Option<Entity>,
    volume: Handle<Image>,
    /// What has been said once.
    said: HashSet<String>,
    plays: u64,
    made: u32,
}

impl Pool {
    fn say(&mut self, what: String) {
        if self.said.insert(what.clone()) {
            warn!("particle effects: {what}");
        }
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

    fn skin(&mut self, def: &EmitterDef, server: Option<&AssetServer>) -> Skin {
        let card = def.texture.as_ref().zip(server).map(|(path, server)| self.cards.entry(path.clone()).or_insert_with(|| server.load(path.clone())).clone());
        Skin { variant: Variant { textured: card.is_some(), ..Variant::of(def) }, card }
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
        for run in self.runs.iter_mut().filter(|r| r.entity.is_none()) {
            if let Some(i) = self.idle.iter().position(|(skin, _)| *skin == run.skin) {
                run.entity = Some(self.idle.swap_remove(i).1);
                continue;
            }
            let asset = self.assets.entry(run.skin.variant).or_insert_with(|| assets.add(run.skin.variant.asset())).clone();
            self.made = self.made.wrapping_add(1);
            let (cell, transform) = to_grid(run.place);
            let entity = commands.spawn((
                Births::default(),
                // Two bursts at once must not be the same burst twice.
                ParticleEffect { handle: asset, prng_seed: Some(self.made.wrapping_mul(0x9E37_79B9)) },
                EffectSpawner::new(&SpawnerSettings::rate(0.0.into()).with_starts_active(false)),
                run.numbers.properties(),
                EffectMaterial { images: Variant::images(&self.volume, run.skin.card.as_ref()) },
                (cell, transform, Visibility::Inherited, run.bounds(Vec3::ZERO)),
                DrawBand::Sorted,
                layers.clone(),
                ChildOf(root),
            ));
            run.entity = Some(entity.id());
        }
    }
}

type Eyes<'w, 's> = Query<'w, 's, (Entity, &'static Camera, Option<&'static AmbientLight>), GameView>;

/// The camera that looks at the game: an active one before others.
fn eye<'a>(eyes: &'a Eyes) -> Option<(Entity, Option<&'a AmbientLight>)> {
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
    settings: Res<'w, FxSettings>,
    library: Res<'w, FxLibrary>,
    fog: Res<'w, TranslucentFog>,
    server: Option<Res<'w, AssetServer>>,
    eyes: Eyes<'w, 's>,
    at: WorldPosOf<'w, 's>,
    roots: Query<'w, 's, (Entity, &'static WorldspaceRoot)>,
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
    wind: Option<Res<'w, WindField>>,
    origin: Option<Res<'w, WindOrigin>>,
    fog: Res<'w, TranslucentFog>,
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
    let pairs = light_pairs(weather.lights.iter());
    let ambient = view_ambient(eye.and_then(|e| e.1), weather.global.as_deref());
    let mut waits = false;
    let (mut failed, mut late) = (Vec::new(), Vec::new());
    for run in &mut pool.runs {
        let Some(entity) = run.entity else { continue };
        let Ok((mut births, properties, mut aabb, mut visible, stands, (compiled, seen))) = instances.get_mut(entity) else { continue };
        run.age_s += dt;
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
        births.0 = if run.born_all() {
            run.emission.age(dt);
            0
        } else if ready {
            let moved = run.last.delta_f32(run.place).length();
            let def = &run.effect.emitters[run.emitter];
            run.emission.tick(def, settings.amount, dt, moved)
        } else {
            run.last = run.place;
            0
        };
        run.remember(dt);

        let def = run.def();
        let to_eye = run.place.delta_f32(from).normalize_or(Vec3::Y);
        let light = if def.light == Light::Lit { light_of(&pairs, &[], ambient, settings.sky_fill, to_eye) } else { Vec3::ONE };
        let wind = match (&weather.wind, &weather.origin) {
            (Some(field), Some(origin)) if def.wind > 0.0 => field.sample(origin.0.delta_f32(run.place), OVER_GROUND_M) * def.wind,
            _ => Vec3::ZERO,
        };
        let told = Numbers {
            last: run.anchor.delta_f32(run.last),
            place: run.anchor.delta_f32(run.place),
            air: wind.extend(def.drag),
            fog: weather.fog.params,
            ..run.numbers.lit(light)
        };
        told.write(properties);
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
