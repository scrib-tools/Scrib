//! The physics tint provider on Delirium's partial ragdoll (`superfargoth/docs/specs/physics-tint.md`, `AN40b`; core
//! `mw_delirium::tint`). It fills the framework's `TintSystems::Provider` contract (`sf_anim_bevy::tint`):
//!
//! - **Capable**: human skeletons ([`crate::HUMAN_SKELETONS`]) except the player (owner 2026-11-26: no tint on the
//!   player's own body before `AN42`) get `TintCapable` on their animated body; dummies and NPC fighters are in.
//!   A body breaks on Delirium's own rule (`partial::HARD_HIT`, a drift off the clip), but never one that fights: combat's
//!   gauge alone knocks a fighter down (owner 2026-12-26, BG-645; before, a push did it without combat knowing).
//! - **Hits** are Delirium's `applyImpulse` on the partial ragdoll (`TintAgent::hit`: the push at the struck part,
//!   then `Partial::hit`), at Delirium's own upper-body hold: a `Stagger` never dips it (other kinds may).
//! - **Promotion** (`Knocked`/`Stumbled`/`Fell`) carries the last blow into the takeover as a melee hit
//!   (`DeliriumReaction::melee`): the takeover pushes it again from the shown pose (the partial agent's momentum does
//!   not cross over) and answers with Delirium's melee response.
//! - **Pool**: `anim.tint.cap` agents per skeleton, built on `AsyncComputeTaskPool` (the 8 m floor keeps it cheap; never on the frame
//!   a tint starts) when the skeleton is first seen and whenever the pool is short; a finished agent is dropped on a
//!   worker (0.3 ms) and the pool refills. An empty pool fails the tint (`TintFeedback::Failed`, logged).
//! - **Step** (`FixedUpdate`, every `anim.tint.step_divisor` ticks): each tinted agent follows the root's
//!   `TintTarget` (the clip after the ops, unscaled model pose placed at the root's world frame: root motion included),
//!   at the envelope's strength, takes each new blow once (`impulse_gain`), and steps: one agent inline, several as one
//!   task each on `ComputeTaskPool` (spec "Performance": the fan-out, no `step_group`). `Ready` after its first step;
//!   `Failed` on the agent's own check (NaN, runaway, under the floor); a fall (`Knocked`/`Stumbled`/`Fell`) is a
//!   promotion: `TakeoverStarted` and a Delirium takeover request on the character.
//! - **Show** (`PostUpdate`, before Evaluate): the parts (interpolated by the fixed overstep) become the root's
//!   `PhysicsPose`: weight = the envelope's, per joint by region (pelvis 0, legs `legs_weight`, upper body 1 inside the
//!   tint's regions).
//! - **World** (D4, `crate::ground`): each tint asks for the static triangles around the body at its start and again
//!   once root motion carries it half a patch on; the pool's flat floor at the feet until the patch is adopted.
//! - `PhysicsBodies.takeovers` = live, stepping takeovers, every tick.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_app::{App, FixedUpdate, PostUpdate, Update};
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use bevy_math::Vec3;
use bevy_tasks::futures::check_ready;
use bevy_tasks::{AsyncComputeTaskPool, ComputeTaskPool, Task};
use bevy_time::{Fixed, Time};
use mw_delirium::delirium::prelude::Transform as Part;
use mw_delirium::tint::{TintAgent, TintStep, part_region};
use mw_delirium::{bones_to_parts, pose_to_bones};
use mw_game_core::player::PlayerAvatar;
use sf_action_bevy::ActionBody;
use sf_anim::tint::{TintKind, TintRegions};
use sf_anim_bevy::tint::{ActiveTint, PhysicsBodies, TakeoverStarted, TintCapable, TintConfig, TintFeedback, TintPlugin, TintSystems, TintTarget};
use sf_anim_bevy::{AnimSystems, Animator, PhysicsPose};
use sf_character_bevy::CharacterBody;
use sf_physics_bevy::{FrameQuery, Physics, world_frame};
use sf_world_bevy::WorldspaceRoot;

use crate::ground::GroundFeed;
use crate::{DeliriumHit, DeliriumReaction, DeliriumStats, HUMAN_SKELETONS, Rig, SimFrame, Takeovers, lerp_parts, nearest_part, request};

/// Adds the provider (and the framework's `TintPlugin` when missing).
pub(crate) fn add(app: &mut App) {
    if !app.is_plugin_added::<TintPlugin>() {
        app.add_plugins(TintPlugin);
    }
    app.init_resource::<TintPool>()
        .init_resource::<LiveTints>()
        .add_systems(Update, (mark_capable, fill_pool).chain())
        .add_systems(FixedUpdate, provide.in_set(TintSystems::Provider))
        .add_systems(PostUpdate, show.before(AnimSystems::Evaluate));
}

/// A tint-capable body: its rig, its character root and whether it may break into a fall.
#[derive(Component, Clone)]
pub struct TintBody {
    rig: Arc<Rig>,
    subject: String,
    /// The `CharacterBody` entity (the takeover's root).
    root: Entity,
    breaks: bool,
}

#[derive(Default)]
struct RigPool {
    rig: Option<Arc<Rig>>,
    ready: Vec<TintAgent>,
    building: Vec<Task<TintAgent>>,
}

/// Pre-built agents per skeleton (module docs).
#[derive(Resource, Default)]
pub struct TintPool {
    rigs: HashMap<String, RigPool>,
    seed: u32,
}

impl TintPool {
    /// Agents ready for `subject`.
    pub fn ready(&self, subject: &str) -> usize {
        self.rigs.get(subject).map_or(0, |p| p.ready.len())
    }

    /// Agents being built (all skeletons).
    pub fn building(&self) -> usize {
        self.rigs.values().map(|p| p.building.len()).sum()
    }
}

struct LiveTint {
    agent: TintAgent,
    body: TintBody,
    sim: SimFrame,
    frames: [Vec<Part>; 2],
    seq: u32,
    /// The last blow taken (world point, world N s, part): a promotion carries it into the takeover.
    blow: Option<DeliriumHit>,
    /// The real world around it (D4).
    ground: GroundFeed,
}

/// Tints being stepped, per animated body.
#[derive(Resource, Default)]
pub struct LiveTints {
    live: HashMap<Entity, LiveTint>,
    tick: u64,
    /// Agents taken from the pool (a start never builds one: the count test reads it).
    pub taken: usize,
}

impl LiveTints {
    pub fn live(&self) -> usize {
        self.live.len()
    }
}

/// Marks the capable bodies (module docs) and makes their skeleton's rig.
#[allow(clippy::needless_pass_by_value)]
fn mark_capable(
    mut takeovers: ResMut<Takeovers>,
    mut pool: ResMut<TintPool>,
    chars: Query<(Entity, &CharacterBody, Has<PlayerAvatar>)>,
    bodies: Query<&Animator, Without<TintCapable>>,
    mut commands: Commands,
) {
    for (root, cb, player) in &chars {
        if player || !HUMAN_SKELETONS.contains(&cb.skeleton.as_str()) {
            continue;
        }
        let Ok(animator) = bodies.get(cb.body) else { continue };
        let Some(rig) = takeovers.rig(&cb.skeleton, &animator.asset.skeleton) else { continue };
        pool.rigs.entry(cb.skeleton.clone()).or_default().rig.get_or_insert_with(|| rig.clone());
        commands.entity(cb.body).try_insert((TintCapable, TintBody { rig, subject: cb.skeleton.clone(), root, breaks: true }));
    }
}

/// Keeps `anim.tint.cap` agents per seen skeleton, built off the frame.
#[allow(clippy::needless_pass_by_value)]
fn fill_pool(config: Res<TintConfig>, mut pool: ResMut<TintPool>) {
    let want = config.settings.cap as usize;
    let TintPool { rigs, seed } = &mut *pool;
    for (subject, p) in rigs.iter_mut() {
        p.building.retain_mut(|task| match check_ready(task) {
            Some(agent) => {
                p.ready.push(agent);
                false
            }
            None => true,
        });
        let Some(rig) = p.rig.clone() else { continue };
        while p.ready.len() + p.building.len() < want {
            *seed = seed.wrapping_add(1);
            #[allow(clippy::cast_precision_loss)]
            let s = (*seed % 1000) as f32 / 1000.0;
            let rig = rig.clone();
            p.building.push(AsyncComputeTaskPool::get().spawn(async move { TintAgent::new(&rig.body, s) }));
            if p.building.len() == 1 && p.ready.is_empty() {
                info!("delirium: building {want} tint agents for {subject} off the frame");
            }
        }
        p.ready.truncate(want);
    }
}

/// The unscaled model pose of a tinted root at its world frame, as parts (sim space of `sim`).
fn target_parts(rig: &Rig, animator: &Animator, target: &[sf_anim::Trs], sim: &SimFrame, frame: &sf_coords::WorldTransform) -> Vec<Part> {
    bones_to_parts(&rig.body.table, &animator.asset.skeleton, target, &sim.sim_from_model(frame, 1.0))
}

/// Drop finished tints, start new ones from the pool, step them (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::too_many_lines)]
fn provide(
    fixed: Res<Time<Fixed>>,
    config: Res<TintConfig>,
    (mut pool, mut lives, takeovers): (ResMut<TintPool>, ResMut<LiveTints>, Res<Takeovers>),
    (physics, mut stats): (Option<Res<Physics>>, ResMut<DeliriumStats>),
    mut bodies: ResMut<PhysicsBodies>,
    tints: Query<(Entity, &ActiveTint, &TintTarget, &Animator, &TintBody)>,
    (frames, roots): (FrameQuery, Query<&WorldspaceRoot>),
    (fighters, parents): (Query<(), With<ActionBody>>, Query<&ChildOf>),
    (mut feedback, mut claims): (MessageWriter<TintFeedback>, MessageWriter<TakeoverStarted>),
    mut commands: Commands,
) {
    bodies.takeovers = takeovers.live.values().filter(|l| l.hand_back.is_none() && !l.takeover.settled()).count();
    let lives = &mut *lives;
    lives.tick += 1;
    // Done: drop the agent on a worker, give the body back to the animation (unless a takeover has it now).
    let gone: Vec<Entity> = lives.live.keys().copied().filter(|e| !tints.contains(*e)).collect();
    for e in gone {
        let l = lives.live.remove(&e).expect("listed");
        if !takeovers.live.contains_key(&l.body.root) {
            commands.entity(e).try_remove::<PhysicsPose>();
        }
        AsyncComputeTaskPool::get().spawn(async move { drop(l) }).detach();
    }
    // New: take an agent and pose it on the clip.
    for (e, _, target, animator, body) in &tints {
        if lives.live.contains_key(&e) || target.0.is_empty() {
            continue;
        }
        let Some((_, frame, _)) = world_frame(e, &frames, &roots) else { continue };
        let Some(mut agent) = pool.rigs.get_mut(&body.subject).and_then(|p| p.ready.pop()) else {
            info!("delirium: tint on {e} failed: no pooled agent ready for {}", body.subject);
            feedback.write(TintFeedback::Failed(e));
            continue;
        };
        let sim = SimFrame::at(&frame);
        let parts = target_parts(&body.rig, animator, &target.0, &sim, &frame);
        // The action body is on the root or, of a dressed avatar, its parent.
        let fights = fighters.contains(body.root) || parents.get(body.root).is_ok_and(|p| fighters.contains(p.parent()));
        agent.start(&parts, None, body.breaks && !fights);
        lives.taken += 1;
        // The real world around it, built off the frame (D4): the pool's flat floor at the feet until then.
        let mut ground = GroundFeed::default();
        ground.ask(physics.as_deref(), &sim, parts[0].translation, None, &mut stats);
        lives.live.insert(e, LiveTint { agent, body: body.clone(), sim, frames: [parts.clone(), parts], seq: 0, blow: None, ground });
    }
    let divisor = u64::from(config.settings.step_divisor.max(1));
    if lives.tick % divisor != 0 {
        return;
    }
    #[allow(clippy::cast_precision_loss)]
    let dt = fixed.delta_secs() * divisor as f32;
    // Feed each agent this tick's clip, strength and blow.
    let mut stepping: Vec<(Entity, &mut LiveTint, Option<TintStep>)> = Vec::new();
    for (e, l) in &mut lives.live {
        let Ok((_, tint, target, animator, _)) = tints.get(*e) else { continue };
        let Some((_, frame, _)) = world_frame(*e, &frames, &roots) else { continue };
        if let Some((world, ground)) = l.ground.poll() {
            l.agent.adopt_ground(world, ground);
            stats.ground_adopted += 1;
        }
        let parts = target_parts(&l.body.rig, animator, &target.0, &l.sim, &frame);
        l.ground.ask(physics.as_deref(), &l.sim, parts[0].translation, l.agent.ground_wanted(), &mut stats);
        l.agent.follow(&parts);
        if tint.kind != TintKind::Stagger {
            l.agent.set_strength(tint.sample.strength);
        }
        let mut early = None;
        if tint.impulse_seq != l.seq {
            l.seq = tint.impulse_seq;
            if let Some(i) = tint.impulse {
                let at = l.sim.sim_point(frame.pos.offset(i.point));
                let part = nearest_part(&l.frames[1], at);
                let impulse = i.impulse * tint.impulse_gain;
                l.blow = Some(DeliriumHit { point: frame.pos.offset(i.point), impulse, part: Some(part), joint: None });
                info!("delirium: tint on {e} took {:.0} N·s on {}", impulse.length(), mw_delirium::body::NAMES[part]);
                early = l.agent.hit(part, at, l.sim.sim_dir(impulse));
            }
        }
        stepping.push((*e, l, early));
    }
    // One task per agent (one agent inline): agents share nothing, so the result is the same on any worker.
    if stepping.len() == 1 {
        let (_, l, early) = &mut stepping[0];
        if early.is_none() {
            *early = l.agent.step(dt);
        }
    } else if !stepping.is_empty() {
        ComputeTaskPool::get().scope(|s| {
            for (_, l, early) in &mut stepping {
                if early.is_none() {
                    s.spawn(async move {
                        *early = l.agent.step(dt);
                    });
                }
            }
        });
    }
    for (e, l, outcome) in stepping {
        let now = l.agent.frames();
        l.frames = [std::mem::replace(&mut l.frames[1], now.clone()), now];
        let ready = tints.get(e).is_ok_and(|t| t.1.ready);
        match outcome {
            None if !ready => {
                feedback.write(TintFeedback::Ready(e));
            }
            None => {}
            Some(TintStep::Failed) => {
                warn!("delirium: tint on {e} failed (the agent's check: NaN, runaway or under the floor)");
                feedback.write(TintFeedback::Failed(e));
            }
            Some(TintStep::Fell(event)) => {
                info!("delirium: tint on {e} broke ({event:?}): promoted to the takeover");
                claims.write(TakeoverStarted { root: e });
                // The takeover starts from the shown pose with the blow that broke it, then Delirium's melee response.
                let pelvis = l.sim.world_point(l.frames[1][0].translation);
                let hit = l.blow.unwrap_or(DeliriumHit { point: pelvis, impulse: Vec3::ZERO, part: Some(0), joint: None });
                request(&mut commands, l.body.root, DeliriumReaction { hit: Some(hit), melee: true, ..DeliriumReaction::default() });
            }
        }
    }
}

/// The parts as the root's physics pose (module docs).
#[allow(clippy::needless_pass_by_value)]
fn show(fixed: Res<Time<Fixed>>, lives: Res<LiveTints>, mut tints: Query<(&ActiveTint, &TintTarget, &Animator, Option<&mut PhysicsPose>)>, (frames, roots): (FrameQuery, Query<&WorldspaceRoot>), mut commands: Commands) {
    let alpha = fixed.overstep_fraction();
    for (&e, l) in &lives.live {
        let Ok((tint, target, animator, physics)) = tints.get_mut(e) else { continue };
        if target.0.is_empty() || !tint.ready {
            continue;
        }
        let Some((_, frame, _)) = world_frame(e, &frames, &roots) else { continue };
        let skeleton = &animator.asset.skeleton;
        let parts = lerp_parts(&l.frames[0], &l.frames[1], alpha);
        let mut pose = target.0.clone();
        pose_to_bones(&l.body.rig.body.table, skeleton, &parts, &l.sim.sim_from_model(&frame, 1.0).inverse(), &mut pose);
        let weights: Vec<f32> = l
            .body
            .rig
            .body
            .table
            .writers(skeleton.len())
            .into_iter()
            .map(|w| match w.map(part_region) {
                Some(r) if r.intersects(TintRegions::LEGS) => tint.legs_weight,
                Some(r) if tint.regions.intersects(r) => 1.0,
                _ => 0.0,
            })
            .collect();
        match physics {
            Some(mut p) => {
                (p.pose, p.weight, p.weights) = (pose, tint.sample.weight, weights);
            }
            None => {
                commands.entity(e).try_insert(PhysicsPose { pose, weight: tint.sample.weight, weights });
            }
        }
    }
}
