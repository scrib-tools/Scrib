//! The near half (cloth.md "Far to near"): cloths near the camera whose kind allows touch get a slot, in which [`ClothSim`] moves them. The
//! vertex stages mix its points (one buffer, `ClothWind::slots`) with the bend by the slot's weight.
//!
//! - **Slots**: the nearest first, at most `cloth.max_near`. One that has a slot keeps it a little farther out (`cloth.touch_keep_m`). A
//!   slot begins at weight 0 from the bend's place and speed, and is given back at weight 0 only, unless its cloth is gone or was changed.
//! - **Out of view** changes nothing: its shadow may be in view, and it must not have stood still when the camera turns back. The number of
//!   slots bounds the cost.
//! - **Pushers**: their places are kept relative to the origin of their frame, and only ever subtracted from the cloth's corner of the same
//!   frame, so a moving origin is nothing. Ways without an entity come in absolute places ([`ClothPushes`]), each end turned to the origin
//!   of its own frame.
//! - **Nothing near**: one distance a frame for each cloth that can be touched; no simulation, no upload.

use std::collections::HashMap;

use bevy_asset::{Assets, RenderAssetUsages};
use bevy_camera::Camera;
use bevy_camera::primitives::Aabb;
use bevy_camera::visibility::RenderLayers;
use bevy_ecs::prelude::*;
use bevy_math::{Vec2, Vec3, Vec3A};
use bevy_mesh::MeshTag;
use bevy_render::storage::ShaderBuffer;
use bevy_time::Time;
use bevy_transform::components::{GlobalTransform, Transform};
use sf_cloth::{ClothAir, ClothFit, ClothFrame, ClothKind, ClothSim, MAX_PARTICLES, MAX_SLOTS, Pusher};
use sf_coords::WorldPos;
use sf_view_bevy::GameView;
use sf_wind_bevy::{WindField, WindOrigin};

use crate::hang::{Drawn, bounds, sheet};
use crate::{Cloth, ClothLibrary, ClothSettings, Hung};

/// `vec4`s of a slot (`cloth_common.wesl`): points across and down, the weight now and last frame; the points now; last frame's.
pub(crate) const SLOT_VEC4S: usize = 1 + 2 * MAX_PARTICLES;
pub(crate) const SLOTS_BYTES: usize = MAX_SLOTS * SLOT_VEC4S * 16;
/// How far a smooth surface may go beyond its points, as a share of their distance.
const OVER: f32 = 0.25; // tunables: const (maths: twice the 1/8 of a Catmull-Rom curve through points that far apart)

/// Pushes cloth: a ball or a capsule in the entity's own space. The host puts it on whatever should. Its way since the last frame counts;
/// in its first frame, or after a jump (`cloth.push_fastest_mps`), it has none. One with `RenderLayers` pushes only what shares one of them.
/// One that is gone when the cloth moves has no last piece of way either: whoever takes it away hands that to [`ClothPushes`].
#[derive(Component, Clone, Copy, Debug, PartialEq)]
#[require(Transform)]
pub struct ClothPusher {
    /// The ends of its middle line; alike for a ball.
    pub ends: [Vec3; 2],
    pub radius: f32,
    /// 0-1: how firmly ([`Pusher::firmness`]).
    pub firmness: f32,
}

impl ClothPusher {
    /// A firm ball around the entity.
    #[must_use]
    pub fn ball(radius: f32) -> Self {
        Self::capsule(Vec3::ZERO, Vec3::ZERO, radius)
    }

    /// A firm capsule from `a` to `b`.
    #[must_use]
    pub fn capsule(a: Vec3, b: Vec3, radius: f32) -> Self {
        Self { ends: [a, b], radius, firmness: 1.0 }
    }
}

/// The whole way one thing went since the last frame, for what is no entity or is gone by the end of this one ([`ClothPushes`]).
#[derive(Clone, Debug, PartialEq)]
pub struct ClothPush {
    /// The ends of its middle line before and after its way, in absolute places; alike for a ball.
    pub was: [WorldPos; 2],
    pub now: [WorldPos; 2],
    pub radius: f32,
    /// 0-1: how firmly ([`Pusher::firmness`]).
    pub firmness: f32,
    /// Pushes only cloth on one of these; `None`: all.
    pub layers: Option<RenderLayers>,
}

/// Ways of this frame that push cloth, besides the [`ClothPusher`]s. A host adds to it before [`crate::ClothSystems::Near`], each way once and
/// whole: it is taken as told, however fast. Read once and emptied every frame, whether any cloth is near or not.
///
/// **Places** are absolute, so an origin shift in between is nothing; the origin of this frame is [`WindOrigin`]. A host with last frame's
/// `GlobalTransform`s adds last frame's origin to them, not this one's.
#[derive(Resource, Clone, Debug, Default)]
pub struct ClothPushes(pub Vec<ClothPush>);

#[derive(Debug)]
struct Slot {
    cloth: Entity,
    sim: ClothSim,
    /// The points as drawn last frame.
    then: Vec<Vec3>,
    weight: f32,
    weight_then: f32,
    /// The cloth's corner at the last update, around that frame's origin.
    corner: Vec3,
    /// The ball the flat cloth's middle and its reach make, at the last update, around that frame's origin.
    ball: (Vec3, f32),
}

/// The cloths that swing by themselves now.
#[derive(Resource, Debug, Default)]
pub struct NearCloths {
    slots: [Option<Slot>; MAX_SLOTS],
    /// Where each pusher's ends were at the last update, around that frame's origin.
    went: HashMap<Entity, [Vec3; 2]>,
    /// That frame's origin.
    origin: WorldPos,
}

impl NearCloths {
    #[must_use]
    pub fn count(&self) -> usize {
        self.slots.iter().flatten().count()
    }

    /// The simulation of a cloth that has one, and how much of what is drawn it is (0-1).
    #[must_use]
    pub fn of(&self, cloth: Entity) -> Option<(&ClothSim, f32)> {
        self.slots.iter().flatten().find(|s| s.cloth == cloth).map(|s| (&s.sim, s.weight))
    }

    /// Whether a ball of `radius` metres at `at` comes within reach of one of them, as they hung at the last update: for a host that would
    /// rather not tell of what is far from every cloth.
    #[must_use]
    pub fn reached(&self, at: WorldPos, radius: f32) -> bool {
        let at = self.origin.delta_f32(at);
        self.slots.iter().flatten().any(|s| s.ball.0.distance(at) < s.ball.1 + radius)
    }

    fn pack(&self) -> Vec<[f32; 4]> {
        let used = self.slots.iter().rposition(Option::is_some).map_or(0, |last| last + 1);
        let mut out = vec![[0.0; 4]; used * SLOT_VEC4S];
        for (slot, out) in self.slots.iter().zip(&mut *out.as_chunks_mut::<SLOT_VEC4S>().0) {
            let Some(slot) = slot else { continue };
            #[allow(clippy::cast_precision_loss)] // a small count
            let [across, down] = slot.sim.points().map(|n| n as f32);
            out[0] = [across, down, slot.weight, slot.weight_then];
            for (i, (now, then)) in slot.sim.positions().iter().zip(&slot.then).enumerate() {
                out[1 + i] = now.extend(0.0).to_array();
                out[1 + MAX_PARTICLES + i] = then.extend(0.0).to_array();
            }
        }
        out
    }
}

/// The buffer all cloth is drawn with. Its size never changes, so writing it leaves the materials' bind groups alone.
pub(crate) fn buffer() -> ShaderBuffer {
    let mut buffer = ShaderBuffer::with_size(SLOTS_BYTES as u64, RenderAssetUsages::default());
    buffer.label = "sf_cloth near".into();
    buffer
}

/// The flat sheet's middle in the mesh's space, for a cloth that can be touched. A tight one cannot (cloth.md slice 5 "Known").
pub(crate) fn touched_at(kind: &ClothKind, fit: &ClothFit) -> Option<Vec3> {
    let loose = kind.held.hold().is_ok_and(|hold| hold != sf_cloth::Hold::Tight);
    (kind.touch && loose).then(|| fit.corner + (fit.across * fit.size.0 + fit.down * fit.size.1) * 0.5)
}

/// The slot a tag names, none for 0.
fn slot_of(tag: &MeshTag) -> Option<usize> {
    ((tag.value >> 16 & 0xff) as usize).checked_sub(1)
}

fn give(tag: &mut MeshTag, slot: Option<usize>) {
    #[allow(clippy::cast_possible_truncation)] // at most MAX_SLOTS
    let slot = slot.map_or(0, |i| i as u32 + 1);
    tag.value = tag.value & !0x00ff_0000 | slot << 16;
}

/// How a cloth hangs now, as the vertex stages have it (`cloth_place`, `cloth_air_now`).
struct Place {
    corner: Vec3,
    frame: ClothFrame,
    size: (f32, f32),
    air: ClothAir,
}

impl Place {
    fn new(kind: &ClothKind, fit: &ClothFit, scale: f32, at: &GlobalTransform, tag: u32, air: (Option<&WindField>, f32, f32)) -> Self {
        let turned = |axis: Vec3| at.affine().transform_vector3(axis).normalize_or_zero();
        let frame = ClothFrame { across: turned(fit.across), down: turned(fit.down), normal: turned(fit.normal) };
        let (corner, size) = (at.transform_point(fit.corner), (fit.size.0 * scale, fit.size.1 * scale));
        let (u, v) = kind.held.middle();
        let held = corner + frame.across * (u * size.0) + frame.down * (v * size.1);
        let (field, strength, time_s) = air;
        let wind = field.map_or(Vec3::ZERO, |f| f.sample(held, kind.wind_height_m));
        #[allow(clippy::cast_precision_loss)] // 16 bits
        let seed = (tag & 0xffff) as f32 / 65536.0;
        Self { corner, frame, size, air: ClothAir { wind, strength, time_s, seed } }
    }
}

/// What pushes in this frame: the ends of its middle line around this frame's origin, and before around the last one's.
struct Body<'a> {
    entity: Option<Entity>,
    /// None: it has no way.
    was: Option<[Vec3; 2]>,
    now: [Vec3; 2],
    radius_m: f32,
    firmness: f32,
    layers: Option<&'a RenderLayers>,
}

/// Empties the list, also in a frame without [`swing`].
pub(crate) fn forget(mut pushes: ResMut<ClothPushes>) {
    if !pushes.0.is_empty() {
        pushes.0.clear();
    }
}

type Cloths<'w, 's> =
    Query<'w, 's, (Entity, &'static Cloth, &'static Hung, &'static GlobalTransform, &'static mut MeshTag, &'static mut Aabb, Option<&'static RenderLayers>)>;

/// Gives and takes slots, moves what has one, and uploads it.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)] // system parameters; one pass over the slots
pub(crate) fn swing(
    (library, settings, time): (Res<ClothLibrary>, Res<ClothSettings>, Res<Time>),
    field: Option<Res<WindField>>,
    drawn: Res<Drawn>,
    mut near: ResMut<NearCloths>,
    buffers: Option<ResMut<Assets<ShaderBuffer>>>,
    eyes: Query<(&Camera, &GlobalTransform, Option<&RenderLayers>), GameView>,
    mut cloths: Cloths,
    pushers: Query<(Entity, &ClothPusher, &GlobalTransform, Option<&RenderLayers>)>,
    (told, origin): (Res<ClothPushes>, Option<Res<WindOrigin>>),
) {
    let everywhere = RenderLayers::default();
    let on = |a: Option<&RenderLayers>, b: Option<&RenderLayers>| a.unwrap_or(&everywhere).intersects(b.unwrap_or(&everywhere));
    let dt = time.delta_secs();
    // The nearest first; one that has a slot counts as nearer than it is.
    let mut wanted: Vec<(f32, Entity, f32, bool)> = Vec::new();
    let eye = eyes.iter().max_by_key(|(camera, ..)| camera.is_active);
    if let Some((_, eye, sees)) = eye.filter(|_| settings.touch) {
        for (entity, _, hung, at, tag, _, layers) in &cloths {
            let Some(middle) = hung.touched_at.filter(|_| on(layers, sees)) else { continue };
            let away = at.transform_point(middle).distance(eye.translation());
            let has = slot_of(tag).is_some();
            let rank = away - if has { settings.touch_keep_m } else { 0.0 };
            if rank < settings.touch_distance_m {
                wanted.push((rank, entity, away, has));
            }
        }
        wanted.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        wanted.truncate(usize::try_from(settings.max_near).unwrap_or(0).min(MAX_SLOTS));
    }
    if wanted.is_empty() && near.count() == 0 {
        if !near.went.is_empty() {
            near.went.clear();
        }
        return;
    }

    let near = &mut *near;
    let origin = origin.map_or(WorldPos::ORIGIN, |o| o.0);
    let mut bodies: Vec<Body> = Vec::with_capacity(told.0.len());
    bodies.extend(pushers.iter().map(|(entity, p, at, layers)| {
        let m = at.affine().matrix3;
        let scale = m.x_axis.length().max(m.y_axis.length()).max(m.z_axis.length());
        let now = p.ends.map(|end| at.transform_point(end));
        Body { entity: Some(entity), was: near.went.get(&entity).copied(), now, radius_m: p.radius * scale, firmness: p.firmness, layers }
    }));
    bodies.extend(told.0.iter().map(|p| {
        let (was, now) = (p.was.map(|end| near.origin.delta_f32(end)), p.now.map(|end| origin.delta_f32(end)));
        Body { entity: None, was: Some(was), now, radius_m: p.radius, firmness: p.firmness, layers: p.layers.as_ref() }
    }));
    let air = (field.as_deref(), settings.strength, time.elapsed_secs_wrapped());
    let remake = library.is_changed() || settings.is_changed();
    for (i, held) in near.slots.iter_mut().enumerate() {
        let Some(slot) = held else { continue };
        let found = cloths.get_mut(slot.cloth).ok().filter(|(.., tag, _, _)| slot_of(tag) == Some(i));
        let hung = found.and_then(|(_, cloth, hung, at, tag, aabb, layers)| {
            let kind = library.0.get(&cloth.kind)?;
            Some((kind, sheet(cloth, kind)?, hung.scale?, at, tag, aabb, layers))
        });
        // Gone, taken down or hung anew.
        let Some((kind, fit, scale, at, mut tag, mut aabb, layers)) = hung else {
            *held = None;
            continue;
        };
        let away = wanted.iter().find(|w| w.1 == slot.cloth).map(|w| w.2);
        if away.is_none() && slot.weight <= 0.0 && slot.weight_then <= 0.0 {
            give(&mut tag, None);
            aabb.set_if_neq(bounds(kind, &fit, scale, &settings));
            *held = None;
            continue;
        }
        let target = away.map_or(0.0, |away| {
            let inside = settings.touch_distance_m - away;
            if settings.blend_m > 0.0 { (inside / settings.blend_m).clamp(0.0, 1.0) } else { f32::from(u8::from(inside > 0.0)) }
        });
        let step = if settings.blend_s > 0.0 { dt / settings.blend_s } else { 1.0 };
        slot.weight_then = slot.weight;
        slot.weight += (target - slot.weight).clamp(-step, step);

        let place = Place::new(kind, &fit, scale, at, tag.value, air);
        if remake {
            slot.sim.remake(kind, place.size, &settings.bend, &settings.sim, &place.air);
        }
        let ball = bounds(kind, &fit, scale, &settings);
        let (middle, reach) = (at.transform_point(ball.center.into()), ball.half_extents.x * scale);
        let push: Vec<Pusher> = bodies
            .iter()
            .filter(|b| b.layers.is_none() || on(b.layers, layers))
            .filter_map(|b| {
                let now = b.now.map(|p| p - place.corner);
                let was = b.was.map_or(now, |was| was.map(|p| p - slot.corner));
                // An entity may have been put elsewhere; a way that was told is one.
                let jumped = b.entity.is_some() && (0..2).any(|k| was[k].distance(now[k]) > settings.push_fastest_mps * dt);
                let was = if jumped { now } else { was };
                // Its whole way against the ball the cloth never leaves.
                let (low, high) = (was[0].min(was[1]).min(now[0]).min(now[1]), was[0].max(was[1]).max(now[0]).max(now[1]));
                let middle = middle - place.corner;
                let meets = middle.distance(middle.clamp(low, high)) < reach + b.radius_m;
                meets.then_some(Pusher { was, now, radius_m: b.radius_m, firmness: b.firmness })
            })
            .collect();
        slot.then.clear();
        slot.then.extend_from_slice(slot.sim.positions());
        slot.sim.update(dt, &place.frame, &place.air, &push);
        slot.then.resize(slot.sim.positions().len(), Vec3::ZERO);
        slot.corner = place.corner;
        slot.ball = (middle, reach);
        // A push may take it out of that ball by a little.
        #[allow(clippy::cast_precision_loss)] // a small count
        let cell = Vec2::from(place.size) / Vec2::from(slot.sim.points().map(|n| (n - 1) as f32));
        let far = slot.sim.positions().iter().map(|p| (*p + place.corner).distance(middle)).fold(0.0, f32::max);
        let half = ball.half_extents.x.max((far + OVER * cell.max_element()) / scale + fit.off);
        aabb.set_if_neq(Aabb { half_extents: Vec3A::splat(half), ..ball });
    }
    for (_, entity, ..) in wanted.iter().filter(|w| !w.3) {
        let most = usize::try_from(settings.max_near).unwrap_or(0);
        let Some(i) = near.slots.iter().position(Option::is_none).filter(|_| near.count() < most) else { break };
        let Ok((_, cloth, hung, at, mut tag, ..)) = cloths.get_mut(*entity) else { continue };
        let Some((kind, fit, scale)) = library.0.get(&cloth.kind).and_then(|kind| Some((kind, sheet(cloth, kind)?, hung.scale?))) else { continue };
        let place = Place::new(kind, &fit, scale, at, tag.value, air);
        let mut sim = ClothSim::new(kind, place.size, &settings.bend, &settings.sim);
        sim.seed(&place.frame, &place.air);
        let then = sim.positions().to_vec();
        let ball = bounds(kind, &fit, scale, &settings);
        let ball = (at.transform_point(ball.center.into()), ball.half_extents.x * scale);
        give(&mut tag, Some(i));
        near.slots[i] = Some(Slot { cloth: *entity, sim, then, weight: 0.0, weight_then: 0.0, corner: place.corner, ball });
    }
    near.went.clear();
    near.went.extend(bodies.iter().filter_map(|b| Some((b.entity?, b.now))));
    near.origin = origin;
    if near.count() > 0
        && let Some(mut gpu) = drawn.slots.as_ref().zip(buffers).and_then(|(slots, buffers)| buffers.into_inner().get_mut(slots))
    {
        gpu.clear();
        gpu.extend_from_slice(&near.pack());
        // Only what is used is written; the buffer keeps its size.
        gpu.resize_buffer(SLOTS_BYTES as u64);
    }
}
