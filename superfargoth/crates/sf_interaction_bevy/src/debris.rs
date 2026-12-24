//! Cosmetic break debris (`docs/specs/interaction-destruction.md` "Shell and game", slice `IN1c`;
//! `physics` feature). Every client (host included) runs it on [`Destroyed`]; never gameplay, never
//! saved. The pieces are `sf_physics` bodies; the host gives them a mesh (the framework never loads
//! a model) and a place in its render grid on `Added<DebrisPiece>`.
//!
//! - **Gate**: `debris_lod(distance from PhysicsFocus to the hit, interact.debris.lod_m)`; no focus,
//!   no active physics world or an object that left the registry: no bodies (the stage swap and the
//!   effect are the host's either way).
//! - **Pieces**: for each of the crossed stage's `debris` records, the host's [`DebrisSets`] entry;
//!   each piece is placed at `object * local` (`object` = the placement's body pose when it has one,
//!   so a carried, dropped or thrown object breaks where it is; else its registry frame), inserted awake on `Layer::DEBRIS` with
//!   `ITEM_DAMPING`, and launched away from the hit along `dir` at `interact.debris.speed_mps`, its
//!   direction, speed and spin jittered by `interact.debris.spread` from a stream seeded by the
//!   break's seed and the piece's rank, so every client spawns the same set.
//! - **Cap**: at most `interact.debris.awake_max` pieces not fading; past it the oldest start fading
//!   (the newest break is where the player looks); a tick's breaks past the cap keep their newest
//!   pieces. A break is never refused: the cap only trims its pieces.
//! - **Fade**: a piece starts fading when its body sleeps or `interact.debris.fade_s` after it
//!   spawned, whichever first (or when the cap trims it), leaves the simulation at once (its body
//!   removed, `PhysicsBody` dropped: BG-142, so debris bodies never exceed the cap), then sinks by its own
//!   height into what it lies on over `interact.debris.sink_s` and despawns. It keeps its size (BG-155).
//!   A dither or alpha fade would need a material of its own per piece: they share the broken object's.
//!   A piece whose body is gone (its world dropped) despawns at once.
//!
//! Order: `FixedUpdate`, [`DebrisSystems::Fade`] then [`DebrisSystems::Spawn`], after
//! `DestroySystems::Release` and `PhysicsSystems::Step` (sleep is read after the step; new bodies
//! first move in the next one), only when the app has `Physics` and `PhysicsFocus`. The timing
//! runs on the fixed timestep, as the bodies do.

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time};
use bevy_transform::components::Transform;
use glam::{Mat3, Quat, Vec3};
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction::{Frame, debris_lod, splitmix64};
use sf_physics_bevy::sf_physics::{BodyDesc, BodyKind, ITEM_DAMPING, Layer, ShapeRef};
use sf_physics_bevy::{Physics, PhysicsBody, PhysicsFocus, PhysicsStreaming, PhysicsSystems};
use sf_records::RecordId;
use sf_world::PlacementId;
use sf_world_bevy::transform_to_grid;

use crate::{DestroySystems, Destroyed, Destructibles, InteractionSettings};

/// One piece of a debris set, in the broken object's frame.
#[derive(Clone)]
pub struct DebrisPieceDef {
    pub shape: ShapeRef,
    /// The piece's frame relative to the object's.
    pub local: Frame,
    /// Simulated mass, kg (clamped by the physics params).
    pub mass: f32,
}

/// The host's debris sets: debris record -> its pieces (a per-material generic set or a model's
/// own pre-cut chunks).
#[derive(Resource, Clone, Default)]
pub struct DebrisSets(BTreeMap<RecordId, Arc<[DebrisPieceDef]>>);

impl DebrisSets {
    pub fn insert(&mut self, set: RecordId, pieces: impl Into<Arc<[DebrisPieceDef]>>) {
        self.0.insert(set, pieces.into());
    }

    #[must_use]
    pub fn get(&self, set: &RecordId) -> Option<&[DebrisPieceDef]> {
        self.0.get(set).map(|p| &**p)
    }
}

/// A live debris piece (with its `PhysicsBody`, `CellCoord` and `Transform`).
#[derive(Component, Clone, Debug)]
pub struct DebrisPiece {
    pub set: RecordId,
    /// Index into the set's pieces.
    pub piece: u16,
    /// The broken object.
    pub placement: PlacementId,
    /// Spawn rank on this client: the cap fades the lowest first.
    pub order: u64,
    /// Time since it spawned, s.
    pub age_s: f32,
}

/// A piece sinking out of sight before it despawns.
#[derive(Component, Clone, Copy, Debug)]
pub struct DebrisFading {
    /// Time left, s.
    pub left_s: f32,
    /// The whole way down, s.
    pub total_s: f32,
    /// Its `Transform` height when fading started, m.
    pub from_y: f32,
    /// How far it goes: its own height as it lay, m.
    pub depth_m: f32,
}

/// Debris systems, `FixedUpdate` (module docs).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DebrisSystems {
    /// Ages pieces, starts fades (sleep, `fade_s`), sinks and despawns.
    Fade,
    /// The tick's [`Destroyed`] into pieces, then the cap.
    Spawn,
}

/// Next spawn rank.
#[derive(Resource, Default)]
struct DebrisOrder(u64);

pub(crate) fn build(app: &mut bevy_app::App) {
    use bevy_app::FixedUpdate;
    app.init_resource::<DebrisSets>()
        .init_resource::<DebrisOrder>()
        .configure_sets(
            FixedUpdate,
            (DebrisSystems::Fade, DebrisSystems::Spawn)
                .chain()
                .after(DestroySystems::Release)
                .after(PhysicsSystems::Step)
                // An app without physics (tests, tools) runs the shell without debris.
                .run_if(resource_exists::<Physics>)
                .run_if(resource_exists::<PhysicsFocus>),
        )
        // No piece lies about, nothing broke: neither starts.
        .add_systems(FixedUpdate, fade.in_set(DebrisSystems::Fade).run_if(any_with_component::<DebrisPiece>))
        .add_systems(FixedUpdate, spawn.in_set(DebrisSystems::Spawn).run_if(on_message::<Destroyed>));
}

/// A uniform `f32` in `[-1, 1)` from the stream, advancing it.
#[allow(clippy::cast_precision_loss)]
fn signed(state: &mut u64) -> f32 {
    *state = splitmix64(*state);
    // Top 24 bits: exact in an f32.
    ((*state >> 40) as f32 / (1u64 << 23) as f32) - 1.0
}

/// A piece's launch: linear and angular velocity, from the break's seed and the piece's rank.
fn launch(seed: u64, rank: u64, from_hit: Vec3, dir: Vec3, speed_mps: f32, spread: f32) -> (Vec3, Vec3) {
    let mut s = splitmix64(seed ^ rank);
    let base = (dir.normalize_or_zero() + from_hit.normalize_or_zero()).normalize_or(Vec3::Y);
    let jitter = Vec3::new(signed(&mut s), signed(&mut s), signed(&mut s));
    let way = (base + jitter * spread).normalize_or(base);
    let mps = (speed_mps * (1.0 + spread * signed(&mut s))).max(0.0);
    let spin = Vec3::new(signed(&mut s), signed(&mut s), signed(&mut s)) * (mps * spread * 4.0);
    (way * mps, spin)
}

fn world_pos(v: Vec3) -> WorldPos {
    WorldPos::from_f64(v.as_dvec3())
}

/// A piece as [`fade`] sees it: a fading one has no body (BG-142).
type FadeQuery<'a> = (Entity, &'a mut DebrisPiece, Option<&'a mut DebrisFading>, Option<&'a PhysicsBody>, &'a mut Transform);

/// Ages, fades, sinks and despawns pieces (module docs).
#[allow(clippy::needless_pass_by_value)]
fn fade(
    mut commands: Commands,
    settings: Res<InteractionSettings>,
    time: Res<Time<Fixed>>,
    mut physics: ResMut<Physics>,
    mut pieces: Query<FadeQuery<'_>>,
) {
    let dt = time.timestep().as_secs_f32();
    let p = settings.0;
    for (e, mut piece, fading, body, mut t) in &mut pieces {
        // A fading piece has left the simulation: it sinks where it stopped.
        if let Some(mut f) = fading {
            f.left_s -= dt;
            if f.left_s <= 0.0 {
                commands.entity(e).despawn();
            } else {
                t.translation.y = f.from_y - f.depth_m * (1.0 - f.left_s / f.total_s);
            }
            continue;
        }
        let Some(body) = body else {
            commands.entity(e).despawn();
            continue;
        };
        let Some(sleeping) = physics.world(&body.worldspace).and_then(|w| w.is_sleeping(body.id)) else {
            commands.entity(e).despawn();
            continue;
        };
        piece.age_s += dt;
        if sleeping || piece.age_s >= p.debris_fade_s {
            start_fade(&mut commands, &mut physics, e, body, t.translation.y, p.debris_sink_s);
        }
    }
}

/// `e` starts fading (BG-142, `IN44b`): its body leaves the simulation now (removed this tick, so
/// later fixed ticks of the same frame do not step it; dropping [`PhysicsBody`] keeps the physics
/// plugin's despawn bookkeeping from removing it again), and it sinks from `from_y` over `sink_s`.
fn start_fade(commands: &mut Commands, physics: &mut Physics, e: Entity, body: &PhysicsBody, from_y: f32, sink_s: f32) {
    let mut depth_m = 0.0;
    if let Some(w) = physics.world_mut(&body.worldspace) {
        if let Some((pose, (lo, hi))) = w.pose(body.id).zip(w.local_bounds(body.id)) {
            depth_m = (Mat3::from_quat(pose.rotation).abs() * (hi - lo)).y;
        }
        w.remove(body.id);
    }
    let total_s = sink_s.max(f32::EPSILON);
    commands.entity(e).remove::<PhysicsBody>().insert(DebrisFading { left_s: total_s, total_s, from_y, depth_m });
}

/// One piece to spawn this tick.
struct NewPiece {
    piece: DebrisPiece,
    desc: BodyDesc,
    velocity: (Vec3, Vec3),
}

/// The tick's breaks into pieces, then the cap (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
fn spawn(
    mut commands: Commands,
    settings: Res<InteractionSettings>,
    registry: Res<Destructibles>,
    sets: Res<DebrisSets>,
    focus: Res<PhysicsFocus>,
    streaming: Option<Res<PhysicsStreaming>>,
    mut physics: ResMut<Physics>,
    mut order: ResMut<DebrisOrder>,
    mut breaks: MessageReader<Destroyed>,
    live: Query<(Entity, &DebrisPiece, &PhysicsBody, &Transform), Without<DebrisFading>>,
) {
    let p = settings.0;
    let cap = usize::from(p.debris_awake_max);
    let mut new: Vec<NewPiece> = Vec::new();
    let (Some(view), Some(ws)) = (focus.0, physics.worlds.active().cloned()) else {
        breaks.clear();
        return;
    };
    for Destroyed(b) in breaks.read() {
        // `as f32`: the LOD distance is tens of metres.
        #[allow(clippy::cast_possible_truncation)]
        let distance = view.delta(world_pos(b.point)).length() as f32;
        if !debris_lod(distance, p.debris_lod_m) {
            continue;
        }
        let Some(stage) = registry
            .get(b.placement)
            .and_then(|d| Some((d.object, d.destructible()?.stages.get(usize::from(b.stage))?)))
        else {
            continue;
        };
        let (placed, stage) = stage;
        // BG-139: a carried, dropped or thrown object breaks where its body is, not where it was placed.
        let object = streaming
            .as_deref()
            .and_then(|s| s.body(&ws, b.placement))
            .and_then(|id| physics.world(&ws)?.pose(id))
            // `as_vec3`: interaction frames are f32 world metres (the inverse of `world_pos`).
            .map_or(placed, |pose| Frame { translation: pose.pos.to_f64().as_vec3(), rotation: pose.rotation });
        let mut rank = 0u64;
        for set in &stage.debris {
            let Some(defs) = sets.get(set) else { continue };
            for (i, def) in defs.iter().enumerate() {
                rank += 1;
                let pos = object.translation + object.rotation * def.local.translation;
                let rotation: Quat = object.rotation * def.local.rotation;
                let pose = WorldTransform { pos: world_pos(pos), rotation, scale: Vec3::ONE };
                let desc = BodyDesc {
                    mass: Some(def.mass),
                    damping: ITEM_DAMPING,
                    ..BodyDesc::new(BodyKind::Dynamic { asleep: false }, pose, def.shape.clone(), Layer::DEBRIS)
                };
                let velocity = launch(b.seed, rank, pos - b.point, b.dir, p.debris_speed_mps, p.debris_spread);
                new.push(NewPiece {
                    piece: DebrisPiece {
                        set: set.clone(),
                        piece: u16::try_from(i).unwrap_or(u16::MAX),
                        placement: b.placement,
                        order: 0,
                        age_s: 0.0,
                    },
                    desc,
                    velocity,
                });
            }
        }
    }
    // The newest pieces win: a tick's breaks past the cap keep their last `cap` pieces.
    if new.len() > cap {
        new.drain(..new.len() - cap);
    }
    if new.is_empty() {
        return;
    }
    let mut old: Vec<(u64, Entity, &PhysicsBody, f32)> = live.iter().map(|(e, d, b, t)| (d.order, e, b, t.translation.y)).collect();
    old.sort_unstable_by_key(|o| o.0);
    let excess = (old.len() + new.len()).saturating_sub(cap);
    for (_, e, body, from_y) in old.into_iter().take(excess) {
        start_fade(&mut commands, &mut physics, e, body, from_y, p.debris_sink_s);
    }
    for mut n in new {
        let id = physics.insert(&ws, &n.desc);
        if let Some(w) = physics.world_mut(&ws) {
            w.set_velocity(id, n.velocity.0, n.velocity.1);
        }
        n.piece.order = order.0;
        order.0 += 1;
        let (cell, transform) = transform_to_grid(&n.desc.pose);
        commands.spawn((n.piece, PhysicsBody { worldspace: ws.clone(), id }, cell, transform));
    }
}
