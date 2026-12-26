//! What stands in the world and burns on ([`StandingFx`]). The same emitters near each other sit on the seats of one instance; an
//! instance out of view stands still, one far away or over the budget is given back. Whoever comes (back) into view is born burning, so
//! nothing has to run meanwhile. Entities are looked at only when they change.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bevy_asset::{Assets, Handle};
use bevy_camera::primitives::{Aabb, Frustum, Sphere};
use bevy_camera::visibility::{InheritedVisibility, ViewVisibility, Visibility};
use bevy_ecs::prelude::*;
use bevy_hanabi::{CompiledParticleEffect, EffectAsset, EffectMaterial, EffectProperties, EffectSpawner, SpawnerSettings};
use bevy_image::Image;
use bevy_log::error;
use bevy_math::{I64Vec3, Quat, Vec3, Vec3A, Vec4};
use bevy_time::Time;
use bevy_transform::components::{GlobalTransform, Transform};
use sf_coords::WorldPos;
use sf_fx::{Budget, EffectDef, EmitterDef, FlameSettings, FxSource, Light, Load, Spawn, StandingFx};
use sf_render_order_bevy::DrawBand;
use sf_world_bevy::big_space::grid::cell::CellCoord;
use sf_world_bevy::to_grid;

use crate::FxSettings;
use crate::effects::{Numbers, SEATS, Seats, Variant};
use crate::pool::{Around, Pool, Skin, Weather, around, eye, picture};

/// Farther in one frame it was put there, not moved: what it left goes with it.
const JUMP_M: f32 = 4.0; // tunables: const (error handling: a teleport)
/// Moves smaller than this are none.
const STILL_M: f32 = 1e-3; // tunables: const (maths: rounding)
/// Once shown it stays until it is this much farther than its effect says.
const LEAVE: f32 = 1.1; // tunables: const (maths: no flicker at the edge)
/// How far the view may turn before the frame after is drawn: an instance this near the frustum is in it, metres.
const VIEW_SLACK_M: f32 = 2.0; // tunables: const (maths: latency, the frustum is the last frame's)
/// Frames in which the shader sees that a seat is empty, before another takes it.
const EMPTY_FRAMES: u8 = 2; // tunables: const (maths: latency between the two worlds)

/// How much stands, and what runs of it.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StandingStats {
    /// Emitters that would burn: shown, in the worldspace of the eye.
    pub emitters: usize,
    /// Those of them on an instance.
    pub burning: usize,
    /// Groups of them, instances for those, and how many of these are simulated: in view.
    pub groups: usize,
    pub instances: usize,
    pub simulated: usize,
    /// How often an entity was looked at, and an instance written to, since the start.
    pub looked: u64,
    pub written: u64,
}

/// How long the flame of one that stays ([`Spawn::Stays`]) burns on where it left, until the next instance has it, seconds.
const HAND_OVER_S: f32 = 0.05; // tunables: const (maths: latency, the frames an instance needs)

/// Births on top of the stream's, in the frame it is written: those that already burn.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct Warm(u32);

/// Hanabi's spawner has counted the stream; the ones that already burn come on top.
pub(crate) fn warm(mut instances: Query<(&Warm, &mut EffectSpawner), Changed<Warm>>) {
    for (warm, mut spawner) in &mut instances {
        if warm.0 > 0 {
            spawner.spawn_count += warm.0;
        }
    }
}

/// Where an emitter is.
#[derive(Clone, Copy, Debug)]
struct Place {
    at: WorldPos,
    turn: Quat,
    size: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Seat {
    #[default]
    Free,
    /// It burns; `fresh`: it has yet to be born burning.
    Live { fresh: bool },
    /// Its emitter went on: nothing is born, what is there lives out these seconds.
    Left(f32),
    /// Its emitter is gone: what is there dies. Frames in which the shader could see it.
    Empty(u8),
}

/// The same emitters in one place, on one instance if they are near enough.
struct Group {
    effect: Arc<EffectDef>,
    emitter: usize,
    cube: I64Vec3,
    anchor: WorldPos,
    skin: Skin,
    /// How many may sit here, and the most particles each has.
    room: usize,
    each: u32,
    seats: [Seat; SEATS],
    /// Where they sit; and all of it as the shader was last told.
    told: Seats,
    sent: Seats,
    numbers: Numbers,
    /// Someone came, went or moved: middle and bounds are old.
    moved: bool,
    middle: Vec3,
    bounds: Aabb,
    entity: Option<Entity>,
    stands: (CellCoord, Transform),
    rate: f32,
    shown: bool,
    /// Seats of ones that stay, told to be born in the last frame: whether the view had them then is known now.
    tried: u32,
}

impl Group {
    fn def(&self) -> &EmitterDef {
        &self.effect.emitters[self.emitter]
    }

    fn live(&self) -> usize {
        self.seats.iter().filter(|s| matches!(s, Seat::Live { .. })).count()
    }

    fn mask(&self, which: impl Fn(&Seat) -> bool) -> u32 {
        self.seats.iter().enumerate().filter(|(_, s)| which(s)).fold(0, |all, (i, _)| all | 1 << i)
    }

    /// Its instance is gone: who burns has to begin anew, whoever left is forgotten.
    fn rest(&mut self, commands: &mut Commands) {
        if let Some(entity) = self.entity.take() {
            commands.entity(entity).try_despawn();
        }
        for seat in &mut self.seats {
            *seat = if matches!(seat, Seat::Live { .. }) { Seat::Live { fresh: true } } else { Seat::Free };
        }
        // The next one is told all of it.
        (self.sent, self.numbers) = (Seats::default(), Numbers::of(self.def(), Vec3::Y, Vec3::ONE, 1.0));
        (self.rate, self.shown, self.moved, self.tried) = (0.0, false, true, 0);
    }

    /// Hanabi drops the births of a frame in which the view does not have the instance. A stream comes back by itself; one that stays is
    /// born once, so it tries again.
    fn retry(&mut self, seen: bool) {
        for (i, seat) in self.seats.iter_mut().enumerate() {
            if !seen && (self.tried >> i) & 1 == 1 && *seat == (Seat::Live { fresh: false }) {
                *seat = Seat::Live { fresh: true };
            }
        }
        self.tried = 0;
    }

    /// Where it is in the world, as a number from 0 to 1.
    #[allow(clippy::cast_precision_loss)] // 16 bits
    fn own(&self) -> f32 {
        let I64Vec3 { x, y, z } = self.cube;
        let mixed = [x, y, z].into_iter().fold(0_u64, |h, v| (h ^ v.cast_unsigned()).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29));
        (mixed >> 48) as f32 / 65536.0
    }

    fn put(&mut self, seat: usize, place: Place) {
        let at = self.anchor.delta_f32(place.at).extend(place.size);
        (self.told.at[seat], self.told.turn[seat], self.moved) = (at, Vec4::from(place.turn), true);
    }

    /// Middle and bounds of who sits here.
    fn measure(&mut self, wind: Vec3) {
        let taken = || self.seats.iter().zip(&self.told.at).filter(|(s, _)| matches!(s, Seat::Live { .. } | Seat::Left(_))).map(|(_, at)| *at);
        let (from, to) = taken().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), at| (a.min(at.truncate()), b.max(at.truncate())));
        if from.cmpgt(to).any() {
            return;
        }
        self.middle = from.midpoint(to);
        let size = taken().map(|at| at.w).fold(0.0, f32::max);
        self.bounds = around(self.def(), size, self.def().shape.reach_m() * size, wind, from - self.middle, to - self.middle);
        self.moved = false;
    }
}

/// Where an entity's emitters sit: group, seat.
#[derive(Default)]
struct Sits(Vec<(u32, usize)>);

/// Everything that stands.
#[derive(Resource, Default)]
pub(crate) struct Standing {
    on: HashMap<Entity, Sits>,
    /// Came in the last frame: placed by now.
    came: Vec<Entity>,
    groups: HashMap<u32, Group>,
    next: u32,
    root: Option<Entity>,
    volume: Handle<Image>,
    share_m: f32,
    records: bool,
    looked: u64,
    written: u64,
    said: HashSet<String>,
    /// Effects with flames with depth ([`EffectDef::with_depth`]), as asked for and as drawn; and the settings they were made with.
    deep: Vec<(Arc<EffectDef>, Arc<EffectDef>)>,
    flame: Option<FlameSettings>,
}

/// Why an entity leaves its seats.
#[derive(Clone, Copy, PartialEq)]
enum Leaves {
    Gone,
    Walks,
}

impl Standing {
    /// Something with a soft edge is in view.
    pub(crate) fn soft(&self) -> bool {
        self.groups.values().any(|g| g.shown && g.skin.variant.soft)
    }

    fn clear(&mut self, commands: &mut Commands) {
        for group in self.groups.values().filter_map(|g| g.entity) {
            commands.entity(group).try_despawn();
        }
        self.groups.clear();
        self.on.clear();
        self.came.clear();
        self.deep.clear();
    }

    /// `effect` as it is drawn.
    fn drawn(&mut self, effect: &Arc<EffectDef>, flame: &FlameSettings) -> Arc<EffectDef> {
        if !flame.volume || effect.emitters.iter().all(|e| e.volume.is_none()) {
            return effect.clone();
        }
        if let Some((_, drawn)) = self.deep.iter().find(|(asked, _)| Arc::ptr_eq(asked, effect) || asked == effect) {
            return drawn.clone();
        }
        let drawn = effect.with_depth(flame).map_or_else(|| effect.clone(), Arc::new);
        self.deep.push((effect.clone(), drawn.clone()));
        drawn
    }

    fn leave(&mut self, entity: Entity, how: Leaves) {
        for (id, seat) in self.on.remove(&entity).unwrap_or_default().0 {
            let Some(group) = self.groups.get_mut(&id) else { continue };
            group.seats[seat] = match how {
                _ if group.entity.is_none() => Seat::Free,
                Leaves::Walks if group.def().spawn == Spawn::Stays => Seat::Left(HAND_OVER_S),
                Leaves::Walks if !group.def().clings => Seat::Left(group.def().life_s.1),
                _ => Seat::Empty(0),
            };
            group.moved = true;
        }
    }

    /// Seats for all streams of `effect`, played by `entity`; `fresh`: born burning.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)] // counts of thousands
    fn join(&mut self, entity: Entity, effect: &Arc<EffectDef>, place: Place, fresh: bool, pool: &mut Pool, around: &Around) {
        let settings = *around.settings;
        let mut sits = Sits::default();
        for (emitter, def) in effect.emitters.iter().enumerate().filter(|(_, e)| matches!(e.spawn, Spawn::Rate(_) | Spawn::Stays) && !e.shape.lands() && !e.in_water) {
            let edge = f64::from(settings.share_m);
            let (cube, anchor) = if edge > 0.0 {
                let cube = (place.at.to_f64() / edge).floor();
                (cube.as_i64vec3(), WorldPos::from_f64((cube + 0.5) * edge))
            } else {
                // Nobody else has this one.
                (I64Vec3::new(i64::from_ne_bytes(entity.to_bits().to_ne_bytes()), 0, 0), place.at)
            };
            let same = |g: &Group| g.emitter == emitter && g.cube == cube && (Arc::ptr_eq(&g.effect, effect) || g.effect == *effect);
            let free = |g: &Group| g.seats[..g.room].iter().position(|s| *s == Seat::Free);
            let found = self.groups.iter().filter(|(_, g)| same(g)).filter_map(|(id, g)| free(g).map(|seat| (*id, seat))).min();
            let (id, seat) = found.unwrap_or_else(|| {
                let each = ((def.most() as f32 * settings.amount).ceil() as u32).clamp(1, sf_fx::MAX_CAPACITY);
                let room = if edge > 0.0 { SEATS.min((sf_fx::MAX_CAPACITY / each) as usize) } else { 1 };
                let skin = pool.skin(def, around.server.as_deref());
                let skin = Skin { variant: Variant { textured: skin.variant.textured, ..Variant::shared(def, each * room as u32) }, ..skin };
                self.next = self.next.wrapping_add(1);
                self.groups.insert(self.next, Group {
                    effect: effect.clone(),
                    emitter,
                    cube,
                    anchor,
                    skin,
                    room,
                    each,
                    seats: Default::default(),
                    told: Seats::default(),
                    sent: Seats::default(),
                    numbers: Numbers::of(def, Vec3::Y, Vec3::ONE, 1.0),
                    moved: true,
                    middle: Vec3::ZERO,
                    bounds: Aabb::default(),
                    entity: None,
                    stands: Default::default(),
                    rate: 0.0,
                    shown: false,
                    tried: 0,
                });
                (self.next, 0)
            });
            if let Some(group) = self.groups.get_mut(&id) {
                group.seats[seat] = Seat::Live { fresh: fresh || def.clings };
                group.put(seat, place);
                sits.0.push((id, seat));
            }
        }
        self.on.insert(entity, sits);
    }

    /// `entity` plays `effect` at `place` now. The first look, a move, or another effect.
    fn look(&mut self, entity: Entity, effect: &Arc<EffectDef>, place: Place, pool: &mut Pool, around: &Around) {
        let settings = *around.settings;
        let sat = self.on.get(&entity).and_then(|s| s.0.first()).and_then(|(id, seat)| self.groups.get(id).map(|g| (g, *seat)));
        let Some((group, own)) = sat.filter(|(g, _)| Arc::ptr_eq(&g.effect, effect) || g.effect == *effect) else {
            self.leave(entity, Leaves::Gone);
            self.join(entity, effect, place, true, pool, around);
            return;
        };
        let (at, turn) = (group.anchor.delta_f32(place.at), Vec4::from(place.turn));
        let (was, was_turned) = (group.told.at[own], group.told.turn[own]);
        let way = at.distance(was.truncate());
        if way < STILL_M && (place.size - was.w).abs() < 1e-3 * was.w && turn.abs_diff_eq(was_turned, 1e-4) {
            return;
        }
        // Nothing of it moves on while it is hidden: what it had is where it was.
        let jumped = way > if group.shown { JUMP_M } else { STILL_M };
        let far = if settings.share_m > 0.0 { settings.share_m } else { settings.anchor_reach_m.max(1.0) };
        if jumped || at.abs().max_element() > far {
            self.leave(entity, if jumped { Leaves::Gone } else { Leaves::Walks });
            self.join(entity, effect, place, jumped, pool, around);
            return;
        }
        for (id, seat) in &self.on[&entity].0 {
            if let Some(group) = self.groups.get_mut(id) {
                group.put(*seat, place);
            }
        }
    }
}

/// Whether there is anything to do at all.
pub(crate) fn any(emitters: Query<(), With<StandingFx>>, standing: Res<Standing>) -> bool {
    !emitters.is_empty() || !standing.on.is_empty() || !standing.groups.is_empty()
}

type Emitters<'w, 's> = Query<'w, 's, (&'static StandingFx, &'static GlobalTransform, Option<&'static InheritedVisibility>)>;
type Changes = (With<StandingFx>, Or<(Changed<StandingFx>, Changed<GlobalTransform>, Changed<InheritedVisibility>)>);
type Instances<'w, 's> = Query<
    'w,
    's,
    (&'static mut Warm, &'static mut EffectProperties, &'static mut EffectSpawner, &'static mut Aabb, &'static mut Visibility, (Option<&'static CompiledParticleEffect>, Option<&'static ViewVisibility>)),
    Without<StandingFx>,
>;

/// Seats who comes, moves and goes, then tells the instances what changed.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)] // system parameters; one frame in its order
pub(crate) fn stand(
    mut commands: Commands,
    time: Res<Time>,
    (around, weather): (Around, Weather),
    (mut pool, mut standing, mut stats): (ResMut<Pool>, ResMut<Standing>, ResMut<StandingStats>),
    mut assets: ResMut<Assets<EffectAsset>>,
    emitters: Emitters,
    (all, changed): (Query<Entity, With<StandingFx>>, Query<Entity, Changes>),
    mut removed: RemovedComponents<StandingFx>,
    frusta: Query<(&GlobalTransform, Option<&Frustum>)>,
    mut instances: Instances,
) {
    let (standing, pool) = (&mut *standing, &mut *pool);
    let settings = *around.settings;
    let seen = eye(&around.eyes);
    let at = seen.and_then(|(e, _)| around.at.location(e));
    let home = at.as_ref().and_then(|eye| around.roots.iter().find(|(_, r)| r.id == eye.worldspace));
    let (Some((camera, ambient)), Some(eye), Some((root, world))) = (seen, at, home) else {
        standing.clear(&mut commands);
        // Whoever stands is looked at again once there is an eye.
        standing.root = None;
        stats.set_if_neq(StandingStats { looked: standing.looked, written: standing.written, ..StandingStats::default() });
        return;
    };
    // Another world, way to draw flames, fog volume (hanabi drops a live effect's properties with its material), sharing or set of records: all anew.
    let records = standing.records != settings.enabled || settings.enabled && around.library.is_changed();
    let anew = standing.root != Some(root) || standing.volume != around.fog.volume || standing.flame != Some(settings.flame) || (standing.share_m - settings.share_m).abs() > 0.0;
    let named = records && emitters.iter().any(|(s, ..)| matches!(s.effect, FxSource::Record(_)));
    let mut ripe: Vec<Entity> = std::mem::take(&mut standing.came);
    if anew || named {
        standing.clear(&mut commands);
        ripe = all.iter().collect();
    }
    (standing.root, standing.volume, standing.share_m, standing.records) = (Some(root), around.fog.volume.clone(), settings.share_m, settings.enabled);
    standing.flame = Some(settings.flame);

    for entity in removed.read() {
        standing.leave(entity, Leaves::Gone);
    }
    ripe.retain(|e| emitters.contains(*e));
    for entity in &changed {
        if standing.on.contains_key(&entity) {
            ripe.push(entity);
        } else if !ripe.contains(&entity) {
            // Its transform has yet to go through the hierarchy.
            standing.came.push(entity);
        }
    }
    for entity in ripe {
        standing.looked += 1;
        let Ok((asked, global, shown)) = emitters.get(entity) else { continue };
        let effect = match &asked.effect {
            FxSource::Made(effect) => Some(effect.clone()),
            FxSource::Record(id) => around.library.0.get(id).filter(|_| settings.enabled).cloned(),
        };
        let effect = effect.map(|e| standing.drawn(&e, &settings.flame));
        let (scale, turn, _) = global.to_scale_rotation_translation();
        let place = around
            .at
            .location(entity)
            .filter(|l| l.worldspace == eye.worldspace && shown.is_none_or(|v| v.get()) && scale.is_finite() && turn.is_finite() && scale.max_element() * asked.size > 0.0)
            .map(|l| Place { at: l.pos.offset(turn * (scale * asked.offset)), turn: (turn * asked.turn).normalize(), size: scale.max_element() * asked.size });
        if let Some((effect, place)) = effect.zip(place) {
            standing.look(entity, &effect, place, pool, &around);
        } else {
            standing.leave(entity, Leaves::Gone);
            standing.on.insert(entity, Sits::default());
        }
    }

    // Nobody left: gone at once, with what burnt.
    standing.groups.retain(|_, g| {
        let burns = g.seats.iter().any(|s| matches!(s, Seat::Live { .. } | Seat::Left(_)));
        if !burns {
            g.rest(&mut commands);
        }
        burns
    });
    // Whoever else despawns an instance only makes it rest.
    for group in standing.groups.values_mut().filter(|g| g.entity.is_some_and(|e| !instances.contains(e))) {
        group.rest(&mut commands);
    }

    let wanted = wanted(standing, &weather, eye.pos, &settings, pool.left(settings.budget, settings.amount));
    let lights = weather.lights(Some((camera, ambient)), settings.sky_fill, standing.groups.iter().any(|(id, g)| wanted.contains(id) && g.def().light == Light::Lit));
    let view = frusta.get(camera).ok();
    let now = &mut StandingStats::default();
    for (id, group) in &mut standing.groups {
        now.groups += 1;
        now.emitters += group.live();
        if !wanted.contains(id) {
            if group.entity.is_some() {
                group.rest(&mut commands);
            }
            continue;
        }
        let middle = group.anchor.offset(group.middle);
        let Some(entity) = group.entity else {
            // Seats and light follow in the next frame, when it is there.
            let effect = pool.asset(group.skin.variant, &mut assets);
            let (cell, transform) = to_grid(middle);
            group.stands = (cell, transform);
            let spawned = commands.spawn((
                Warm::default(),
                effect,
                EffectSpawner::new(&stream(0.0)),
                group.sent.properties(&group.numbers),
                EffectMaterial { images: group.skin.variant.images(&around.fog.volume, group.skin.card.as_ref(), &around.depth.image, &around.landing.picture) },
                (cell, transform, Visibility::Hidden, group.bounds),
                DrawBand::Sorted,
                world.layers().content(),
                ChildOf(root),
            ));
            group.entity = Some(spawned.id());
            now.instances += 1;
            continue;
        };
        let Ok((mut warm, mut properties, mut spawner, mut aabb, mut visible, (compiled, had))) = instances.get_mut(entity) else { continue };
        now.instances += 1;
        now.burning += group.live();
        let seen = had.is_none_or(|v| v.get());
        group.retry(seen);
        let sphere = Sphere {
            center: view.map_or(Vec3A::ZERO, |(eye_is, _)| eye_is.translation_vec3a()) + Vec3A::from(eye.pos.delta_f32(middle)) + group.bounds.center,
            radius: group.bounds.half_extents.length() + VIEW_SLACK_M,
        };
        group.shown = view.and_then(|(_, f)| f).is_none_or(|f| f.intersects_sphere(&sphere, true));
        visible.set_if_neq(if group.shown { Visibility::Inherited } else { Visibility::Hidden });
        if !group.shown {
            continue;
        }
        now.simulated += 1;
        let card = picture(&group.skin, around.server.as_deref());
        if card.is_none() && let Some(path) = group.def().texture.clone().filter(|p| !standing.said.contains(p)) {
            error!("particle effects: the picture {path} cannot be read; what needs it is not shown");
            standing.said.insert(path);
        }
        let ready = card == Some(true) && compiled.is_some_and(CompiledParticleEffect::is_ready);
        let mut wrote = false;
        // One that is born only once waits until the view has its instance: it may be long in the slack round it.
        let births = ready && (seen || group.def().spawn != Spawn::Stays);

        // Who is new is born burning, once the instance can take it.
        let fresh = group.mask(|s| *s == Seat::Live { fresh: true });
        let told = Seats {
            live: group.mask(|s| matches!(s, Seat::Live { .. })),
            fresh: if births { fresh } else { 0 },
            kept: group.mask(|s| matches!(s, Seat::Live { .. } | Seat::Left(_))),
            warm: if births { warm_births(group.def(), settings.amount, fresh) } else { 0 },
            ..group.told
        };
        if ready {
            group.tried = if births && group.def().spawn == Spawn::Stays { fresh } else { 0 };
            for seat in &mut group.seats {
                *seat = match *seat {
                    Seat::Live { fresh } => Seat::Live { fresh: fresh && !births },
                    Seat::Left(s) if s > 0.0 => Seat::Left(s - time.delta_secs()),
                    Seat::Empty(n) if n < EMPTY_FRAMES => Seat::Empty(n + 1),
                    Seat::Left(_) | Seat::Empty(_) | Seat::Free => Seat::Free,
                };
            }
        }
        if warm.0 != told.warm || told.warm > 0 {
            warm.0 = told.warm;
            wrote = true;
        }
        let rate = stream_rate(group.def()) * settings.amount.max(0.0) * f32::from(u8::try_from(told.live.count_ones()).unwrap_or(u8::MAX));
        if (rate - group.rate).abs() > 0.0 {
            *spawner = EffectSpawner::new(&stream(rate));
            group.rate = rate;
            wrote = true;
        }

        let wind = weather.wind(group.def(), middle);
        if group.moved || group.def().wind > 0.0 {
            group.measure(wind);
        }
        wrote |= aabb.set_if_neq(group.bounds);
        let stands = to_grid(group.anchor.offset(group.middle));
        if group.stands != stands {
            group.stands = stands;
            commands.entity(entity).insert(stands);
            wrote = true;
        }
        let lit = lights.on(group.def(), middle, 0.5 * group.bounds.half_extents.length(), eye.pos);
        let key = lights.key(group.def(), lit, middle, 0.5 * group.bounds.half_extents.length(), eye.pos);
        let numbers = Numbers { place: group.middle, fog: around.fog.params, ..Numbers::of(group.def(), Vec3::Y, Vec3::ONE, 1.0).among(group.own()).lit(lit).keyed(key).splashing(group.def(), around.settings.coronet).in_wind(group.def(), wind) };
        if numbers != group.numbers {
            numbers.write(properties.reborrow());
            group.numbers = numbers;
            wrote = true;
        }
        if told != group.sent {
            told.write(properties);
            group.sent = told;
            wrote = true;
        }
        standing.written += u64::from(wrote);
    }
    stats.set_if_neq(StandingStats { looked: standing.looked, written: standing.written, ..*now });
}

/// Which groups get an instance: near enough, then the most seen that fit `budget`.
fn wanted(standing: &mut Standing, weather: &Weather, eye: WorldPos, settings: &FxSettings, budget: Budget) -> HashSet<u32> {
    let (mut ids, mut loads) = (Vec::new(), Vec::new());
    for (id, group) in &mut standing.groups {
        if group.moved && group.entity.is_none() {
            let wind = weather.wind(group.def(), group.anchor);
            group.measure(wind);
        }
        let size_m = group.bounds.half_extents.length();
        let distance_m = eye.delta_f32(group.anchor.offset(group.middle)).length();
        let reach = group.effect.max_distance_m * settings.distance_scale * if group.entity.is_some() { LEAVE } else { 1.0 };
        if distance_m - size_m > reach {
            continue;
        }
        ids.push(*id);
        // The one that runs wins over its like.
        let age_s = if group.entity.is_some() { 0.0 } else { 1.0 };
        loads.push(Load { size_m, distance_m, age_s, particles: group.each.saturating_mul(u32::try_from(group.live()).unwrap_or(0)) });
    }
    let over: HashSet<usize> = budget.over(&loads).into_iter().collect();
    ids.into_iter().enumerate().filter(|(i, _)| !over.contains(i)).map(|(_, id)| id).collect()
}

fn stream(per_s: f32) -> SpawnerSettings {
    SpawnerSettings::rate(per_s.into())
}

/// Births a second of one emitter: no more than its capacity has room for, over time.
fn stream_rate(def: &EmitterDef) -> f32 {
    def.steady() / def.mean_s().max(1e-3)
}

/// How many the emitters of `fresh` have alive, had they always burnt: the same for each.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // counts of thousands
fn warm_births(def: &EmitterDef, amount: f32, fresh: u32) -> u32 {
    let each = if def.spawn == Spawn::Stays { 1 } else { (def.steady() * amount.max(0.0)).round() as u32 };
    each * fresh.count_ones()
}
