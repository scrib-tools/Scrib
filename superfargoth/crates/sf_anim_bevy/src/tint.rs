//! Physics tint, the Bevy layer (`docs/specs/physics-tint.md` "Bevy layer and the provider contract", `AN40a`).
//!
//! A tint's root is the character's animated entity (the one with the [`Animator`]): the request, [`ActiveTint`],
//! [`TintTarget`], the provider's [`PhysicsPose`] and the gate's [`AnimLod`] all live there.
//!
//! - `FixedUpdate`, [`TintSystems`] chained: **Admit** (takeover claims, unloads, off-screen, then this tick's
//!   [`TintRequested`]: gate, cap, preemption; a refusal writes [`TintFallbackPlay`] the same tick, and a refused
//!   blow kicks the graph's `HitReact` springs, [`play_fallback`]), **Provider**
//!   (the game's: readies bodies for an added [`ActiveTint`], steps them toward [`TintTarget`] at
//!   `sample.strength`, writes [`TintFeedback`], [`PhysicsBodies`] and the root's [`PhysicsPose`]; drops them when
//!   `ActiveTint` goes), **Advance** (feedback, envelopes, ends: [`TintEnded`]).
//! - `PostUpdate`, after Evaluate: the animated pose before the physics stage (`GraphOutput::animated`) is copied to
//!   [`TintTarget`] on tinted roots. Root motion keeps running under a tint (the root is never physics).
//! - A takeover (the game's physics layer holding the body) is never refused: the layer writes [`TakeoverStarted`],
//!   which promotes a tint on that root and preempts the lowest-ranked one over the cap.
//! - Tunables `anim.tint.*` ([`sf_anim::tint::TUNABLES`]) are bound to [`TintConfig`] here.
//!
//! The provider is a plugin, not a trait object (it needs ECS queries); hurt volumes and gameplay never read the
//! tinted pose.

use std::collections::BTreeMap;

use bevy_app::{App, FixedUpdate, Plugin, PostUpdate};
use bevy_camera::Camera;
use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec3};
use bevy_time::{Fixed, Time};
use bevy_transform::components::GlobalTransform;
use sf_anim::Trs;
use sf_anim::tint::{
    Admitted, GateInput, KIND_DEFS, TintBook, TintEnd, TintFallback, TintImpulse, TintKind, TintRegions, TintRequest, TintSample, TintSet,
    TintSettings, TintState,
};
use sf_tunables_bevy::TunablesAppExt;

use crate::{AnimLod, AnimSystems, AnimTier, Animator, Hit, PhysicsPose};

/// A host asks for a tint (a hit, an injury, a state).
#[derive(Message, Clone, Copy, Debug)]
pub struct TintRequested {
    pub root: Entity,
    pub request: TintRequest,
}

/// The state behind a state tint cleared (the root's tint of that kind releases).
#[derive(Message, Clone, Copy, Debug)]
pub struct TintEndRequested {
    pub root: Entity,
    pub kind: TintKind,
}

/// A refused tint: the host plays the kind's fallback on this tick.
#[derive(Message, Clone, Debug)]
pub struct TintFallbackPlay {
    pub root: Entity,
    pub kind: TintKind,
    pub fallback: TintFallback,
    pub tick: u64,
    pub intensity: f32,
    /// The request's blow (the `HitReact` kick's direction).
    pub impulse: Option<TintImpulse>,
    pub refusal: sf_anim::tint::Refusal,
}

/// From the provider: the root's bodies step (its envelope clock starts) or blew up.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum TintFeedback {
    Ready(Entity),
    Failed(Entity),
}

/// A tint ended (its bodies are dropped this tick).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct TintEnded {
    pub root: Entity,
    pub why: TintEnd,
}

/// From the game's physics layer: a takeover claimed `root` (never refused; promotes a tint there).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct TakeoverStarted {
    pub root: Entity,
}

/// The provider can tint this character.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct TintCapable;

/// A running tint (inserted by Admit, kept current by Advance, removed when done).
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct ActiveTint {
    pub kind: TintKind,
    pub regions: TintRegions,
    pub intensity: f32,
    pub sample: TintSample,
    /// The latest blow; a new one bumps `impulse_seq` (the provider applies each once).
    pub impulse: Option<TintImpulse>,
    pub impulse_seq: u32,
    pub direction: Vec3,
    /// The provider's bodies step (envelope clock running).
    pub ready: bool,
    pub ending: bool,
    /// The legs' share of the weight and the impulse gain (the kind's profile).
    pub legs_weight: f32,
    pub impulse_gain: f32,
}

/// The animated pose after the ops, before the physics stage: what the provider's bodies follow. Tinted roots only.
#[derive(Component, Clone, Debug, Default)]
pub struct TintTarget(pub Vec<Trs>);

/// Live, stepping, non-corpse takeovers (the provider writes it every tick; the cap counts them).
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct PhysicsBodies {
    pub takeovers: usize,
}

/// The tunables' values (bound from the store).
#[derive(Resource, Clone, Debug, Default)]
pub struct TintConfig {
    pub settings: TintSettings,
    pub set: TintSet,
}

/// Every root's tint (the Bevy-free book) and the fixed tick count.
#[derive(Resource, Default)]
pub struct Tints {
    book: TintBook,
    roots: BTreeMap<u64, Entity>,
    pub tick: u64,
}

impl Tints {
    pub fn book(&self) -> &TintBook {
        &self.book
    }
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TintSystems {
    Admit,
    Provider,
    Advance,
}

/// The tint seam: messages, sets, the book, the tunables. Needs `SfAnimPlugin` (the target copy runs in its sets).
pub struct TintPlugin;

impl Plugin for TintPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<TintRequested>()
            .add_message::<TintEndRequested>()
            .add_message::<TintFallbackPlay>()
            .add_message::<TintFeedback>()
            .add_message::<TintEnded>()
            .add_message::<TakeoverStarted>()
            .init_resource::<PhysicsBodies>()
            .init_resource::<TintConfig>()
            .init_resource::<Tints>()
            .configure_sets(FixedUpdate, (TintSystems::Admit, TintSystems::Provider, TintSystems::Advance).chain())
            .add_systems(FixedUpdate, (admit, play_fallback).chain().in_set(TintSystems::Admit))
            .add_systems(FixedUpdate, advance.in_set(TintSystems::Advance))
            .add_systems(PostUpdate, copy_target.after(AnimSystems::Evaluate).before(AnimSystems::Apply));
        bind_tunables(app);
    }
}

fn bind_tunables(app: &mut App) {
    use sf_anim::tint as t;
    type C = TintConfig;
    let _ = app.add_tunable(&t::ENABLED).bind_resource(|c: &mut C, v| c.settings.enabled = v);
    let _ = app.add_tunable(&t::CAP).bind_resource(|c: &mut C, v| c.settings.cap = v);
    let _ = app.add_tunable(&t::MAX_TIER).bind_resource(|c: &mut C, v| c.settings.max_tier = v);
    let _ = app.add_tunable(&t::MAX_DISTANCE_M).bind_resource(|c: &mut C, v| c.settings.max_distance_m = v);
    let _ = app.add_tunable(&t::DISTANCE_HYSTERESIS_M).bind_resource(|c: &mut C, v| c.settings.distance_hysteresis_m = v);
    let _ = app.add_tunable(&t::COOLDOWN_S).bind_resource(|c: &mut C, v| c.settings.cooldown_s = v);
    let _ = app.add_tunable(&t::PREEMPT_RELEASE_S).bind_resource(|c: &mut C, v| c.settings.preempt_release_s = v);
    let _ = app.add_tunable(&t::ABORT_BLEND_S).bind_resource(|c: &mut C, v| c.settings.abort_blend_s = v);
    let _ = app.add_tunable(&t::MAX_S).bind_resource(|c: &mut C, v| c.settings.max_s = v);
    let _ = app.add_tunable(&t::STEP_DIVISOR).bind_resource(|c: &mut C, v| c.settings.step_divisor = v);
    let _ = app.add_tunable(&t::BAND_MIN_NS).bind_resource(|c: &mut C, v| c.settings.band_min_ns = v);
    let _ = app.add_tunable(&t::BAND_MAX_NS).bind_resource(|c: &mut C, v| c.settings.band_max_ns = v);
    for k in &KIND_DEFS {
        let kind = k.kind;
        let _ = app.add_tunable(&k.attack_s).bind_resource(move |c: &mut C, v| c.set.get_mut(kind).envelope.attack_s = v);
        let _ = app.add_tunable(&k.hold_s).bind_resource(move |c: &mut C, v| c.set.get_mut(kind).envelope.hold_s = v);
        let _ = app.add_tunable(&k.recover_s).bind_resource(move |c: &mut C, v| c.set.get_mut(kind).envelope.recover_s = v);
        let _ = app.add_tunable(&k.release_s).bind_resource(move |c: &mut C, v| c.set.get_mut(kind).envelope.release_s = v);
        let _ = app.add_tunable(&k.weight).bind_resource(move |c: &mut C, v| c.set.get_mut(kind).envelope.weight = v);
        let _ = app.add_tunable(&k.dip).bind_resource(move |c: &mut C, v| c.set.get_mut(kind).envelope.dip = v);
        let _ = app.add_tunable(&k.legs_weight).bind_resource(move |c: &mut C, v| c.set.get_mut(kind).legs_weight = v);
        let _ = app.add_tunable(&k.impulse_gain).bind_resource(move |c: &mut C, v| c.set.get_mut(kind).impulse_gain = v);
    }
}

/// What Admit reads per root.
type Roots = (
    Option<&'static AnimLod>,
    Option<&'static PhysicsPose>,
    Has<TintCapable>,
    Has<ActiveTint>,
    Option<&'static GlobalTransform>,
);

fn camera_at(cameras: &Query<(&Camera, &GlobalTransform), Without<sf_view_bevy::Offscreen>>) -> Option<Vec3> {
    cameras.iter().filter(|(c, _)| c.is_active).max_by_key(|(c, _)| c.order).map(|(_, t)| t.translation())
}

fn distance(camera: Option<Vec3>, at: Option<&GlobalTransform>) -> f32 {
    camera.zip(at).map_or(0.0, |(c, t)| c.distance(t.translation()))
}

fn tier(lod: Option<&AnimLod>) -> AnimTier {
    lod.map_or(AnimTier::A0, |l| l.tier)
}

/// Removes a done tint's components and tells everyone.
fn finish(root: Entity, why: TintEnd, commands: &mut Commands, ended: &mut MessageWriter<TintEnded>) {
    commands.entity(root).try_remove::<(ActiveTint, TintTarget)>();
    ended.write(TintEnded { root, why });
}

/// Applies the book's state changes to the components.
fn apply_changes(changes: Vec<(u64, TintState)>, tints: &mut Tints, active: &mut Query<&mut ActiveTint>, commands: &mut Commands, ended: &mut MessageWriter<TintEnded>) {
    for (key, state) in changes {
        let Some(&root) = tints.roots.get(&key) else { continue };
        match state {
            TintState::Done(why) => {
                tints.roots.remove(&key);
                finish(root, why, commands, ended);
            }
            TintState::Ending { .. } => {
                if let Ok(mut a) = active.get_mut(root) {
                    a.ending = true;
                }
            }
            _ => {}
        }
    }
}

/// Takeover claims, unloads and off-screen ends, then this tick's requests (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
fn admit(
    config: Res<TintConfig>,
    bodies: Res<PhysicsBodies>,
    mut tints: ResMut<Tints>,
    (mut requests, mut end_requests, mut takeovers): (MessageReader<TintRequested>, MessageReader<TintEndRequested>, MessageReader<TakeoverStarted>),
    mut fallbacks: MessageWriter<TintFallbackPlay>,
    mut ended: MessageWriter<TintEnded>,
    roots: Query<Roots, With<Animator>>,
    mut active: Query<&mut ActiveTint>,
    cameras: Query<(&Camera, &GlobalTransform), Without<sf_view_bevy::Offscreen>>,
    mut commands: Commands,
) {
    let s = config.settings;
    tints.tick += 1;
    let tick = tints.tick;
    let tints = &mut *tints;
    for t in takeovers.read() {
        let changes = tints.book.takeover_started(t.root.to_bits(), bodies.takeovers, &s);
        apply_changes(changes, tints, &mut active, &mut commands, &mut ended);
    }
    // Unloaded (despawned, or the animator gone), off-screen, or switched off.
    let camera = camera_at(&cameras);
    let running: Vec<(u64, Entity)> = tints.roots.iter().map(|(k, e)| (*k, *e)).collect();
    for (key, root) in running {
        let why = match roots.get(root) {
            Err(_) => Some(TintEnd::Unloaded),
            Ok(_) if !s.enabled => Some(TintEnd::OffScreen),
            Ok((lod, ..)) if tier(lod) == AnimTier::A3 => Some(TintEnd::OffScreen),
            Ok((lod, _, _, _, at)) => {
                let far = distance(camera, at) > s.max_distance_m + s.distance_hysteresis_m;
                let low = u32::try_from(tier(lod).index()).unwrap_or(u32::MAX) > s.max_tier;
                (far || low).then_some(TintEnd::Time)
            }
        };
        if let Some(why) = why
            && let Some(state) = tints.book.end(key, why, &s)
        {
            apply_changes(vec![(key, state)], tints, &mut active, &mut commands, &mut ended);
        }
    }
    for e in end_requests.read() {
        if tints.book.view(e.root.to_bits()).is_some_and(|v| v.kind == e.kind)
            && let Some(state) = tints.book.end(e.root.to_bits(), TintEnd::Recovered, &s)
        {
            apply_changes(vec![(e.root.to_bits(), state)], tints, &mut active, &mut commands, &mut ended);
        }
    }
    for r in requests.read() {
        if r.request.intensity <= 0.0 {
            continue;
        }
        let Ok((lod, physics, capable, running, at)) = roots.get(r.root) else { continue };
        let profile = config.set.get(r.request.kind);
        let g = GateInput {
            capable,
            held: !running && physics.is_some_and(|p| p.weight > 0.0),
            tier: u8::try_from(tier(lod).index()).unwrap_or(u8::MAX),
            distance_m: distance(camera, at),
            score: lod.map_or(1.0, |l| l.pixels * l.significance),
            takeovers: bodies.takeovers,
        };
        let key = r.root.to_bits();
        match tints.book.request(key, &r.request, profile, &g, &s) {
            Ok(how) => {
                let view = tints.book.view(key).expect("just admitted");
                let fresh = ActiveTint {
                    kind: view.kind,
                    regions: view.regions,
                    intensity: view.intensity,
                    sample: view.sample,
                    impulse: r.request.impulse,
                    impulse_seq: u32::from(r.request.impulse.is_some()),
                    direction: r.request.direction,
                    ready: view.ready,
                    ending: false,
                    legs_weight: profile.legs_weight,
                    impulse_gain: profile.impulse_gain,
                };
                if let (Admitted::Refreshed | Admitted::Switched, Ok(mut a)) = (how, active.get_mut(r.root)) {
                    let seq = a.impulse_seq + u32::from(r.request.impulse.is_some());
                    let impulse = r.request.impulse.or(a.impulse);
                    *a = ActiveTint { impulse, impulse_seq: seq, ..fresh };
                } else {
                    tints.roots.insert(key, r.root);
                    commands.entity(r.root).try_insert((fresh, TintTarget::default()));
                }
            }
            Err(refusal) => {
                fallbacks.write(TintFallbackPlay {
                    root: r.root,
                    kind: r.request.kind,
                    fallback: profile.fallback.clone(),
                    tick,
                    intensity: r.request.intensity,
                    impulse: r.request.impulse,
                    refusal,
                });
            }
        }
    }
}

/// A refused tint's fallback (spec "Hits: bands and combat tiers": refused -> the `HitReact` kick): a request with a
/// blow kicks the root's graph `HitReact` springs at the blow's point and direction (model frame), strength = the
/// request's intensity (x the gain of a `HitReact` fallback). An `Additive` fallback's slot is not mapped to a layer
/// yet (`AN41c`; an unmapped alias plays the kick), so every kind's blow is the kick for now; no blow, no kick.
#[allow(clippy::needless_pass_by_value)]
pub fn play_fallback(mut fallbacks: MessageReader<TintFallbackPlay>, mut roots: Query<(&mut Animator, Option<&GlobalTransform>)>) {
    for f in fallbacks.read() {
        let Some(blow) = f.impulse else { continue };
        let gain = match &f.fallback {
            TintFallback::HitReact { gain } => *gain,
            TintFallback::Additive { .. } => 1.0,
            TintFallback::None => continue,
        };
        if blow.impulse.length_squared() < 1e-12 {
            continue;
        }
        let Ok((mut animator, at)) = roots.get_mut(f.root) else { continue };
        let (scale, rotation) = at.map_or((1.0, Quat::IDENTITY), |t| {
            let (s, r, _) = t.to_scale_rotation_translation();
            (s.y.max(1e-6), r)
        });
        let inverse = rotation.inverse();
        animator.instance.hit(Hit { point: inverse * blow.point / scale, direction: inverse * blow.impulse, strength: f.intensity * gain, joint: blow.joint });
    }
}

/// Provider feedback, then one envelope step; keeps every `ActiveTint` current.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
fn advance(
    fixed: Res<Time<Fixed>>,
    config: Res<TintConfig>,
    mut tints: ResMut<Tints>,
    mut feedback: MessageReader<TintFeedback>,
    mut ended: MessageWriter<TintEnded>,
    mut active: Query<&mut ActiveTint>,
    mut animators: Query<&mut Animator>,
    mut commands: Commands,
) {
    let s = config.settings;
    let tints = &mut *tints;
    for f in feedback.read() {
        match *f {
            TintFeedback::Ready(root) => tints.book.ready(root.to_bits()),
            TintFeedback::Failed(root) => {
                if let Some(state) = tints.book.end(root.to_bits(), TintEnd::Failed, &s) {
                    // Out of the shown pose (the physics share leaves with the component): no pop.
                    if let Ok(mut animator) = animators.get_mut(root) {
                        let shown = animator.output.pose.to_vec();
                        let dt = fixed.delta_secs();
                        animator.instance.inertialize_from(&shown, &shown, dt, s.abort_blend_s);
                    }
                    apply_changes(vec![(root.to_bits(), state)], tints, &mut active, &mut commands, &mut ended);
                }
            }
        }
    }
    let changes = tints.book.advance(fixed.delta_secs(), &s);
    apply_changes(changes, tints, &mut active, &mut commands, &mut ended);
    for (&key, &root) in &tints.roots {
        if let (Some(view), Ok(mut a)) = (tints.book.view(key), active.get_mut(root)) {
            (a.sample, a.ready, a.ending, a.intensity, a.kind, a.regions) = (view.sample, view.ready, view.ending, view.intensity, view.kind, view.regions);
        }
    }
}

/// The animated pose (before the physics stage) to the tinted roots' targets.
fn copy_target(mut chars: Query<(&Animator, &mut TintTarget), With<ActiveTint>>) {
    for (animator, mut target) in &mut chars {
        if !animator.posed {
            continue;
        }
        let out = &animator.output;
        let pose = if out.animated_valid { &out.animated } else { &out.pose };
        target.0.clear();
        target.0.extend((0..pose.len()).map(|j| pose.get(j)));
    }
}
