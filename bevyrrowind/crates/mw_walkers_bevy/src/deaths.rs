//! Deaths that last (the host of `sf_character_bevy::death`; save.md "Dead actors"): a killed NPC or creature stays
//! dead when its cell loads again and after a save is loaded.
//!
//! - **Remembered** ([`remember_deaths`]): a placement character that becomes [`Dead`] (the console's `kill`, a
//!   combat death, a fighter's [`Kill`]) records its [`DeathFact`] in the world overlay at the game time of the
//!   death (`OverlayReset::now_ms`). Where it lies is the pose every actor keeps ([`crate::poses`]): its cell's
//!   unload, a save, and a crossing into another cell ([`crate::crossing`], through `Streaming::rehome`) write it,
//!   and for a dead body that pose is its rig's, where the ragdoll brought it to rest. Nothing here writes a pose:
//!   a write past the streaming bookkeeping would list the body in a cell that does not own it (a twin, or a
//!   corpse gone with its old cell). Beside the fact goes whether its weapon was out: spawned again it lies there with
//!   the weapon in its hand, not hidden as one put away. The overlay is what the save's `sf/overlay` section writes. Each death kept
//!   sends one [`CharacterDied`]: the quests' kill counts.
//! - **Laid out again** ([`lay_out_dead`]): a dressed character spawned [`DiedBefore`] dies where it stands, with no
//!   blow ([`Kill`], zero impulse): the same death as a living one's (the physics layer's takeover for a human, else
//!   the `dead` clip and the limp ragdoll), so it gets [`Dead`] (no AI, the Search verb, no crime) and a parked mover
//!   (the focus ray finds it). It waits for the ground around it as a walker does (the collision-ready gate,
//!   `walkers::GroundReady`): its ragdoll would fall through a floor still streaming in. Until then it stays a
//!   dormant walker (`processing_range` wakes it on the same gate, in the same frame's `Update`, before it is
//!   killed here and before the next fixed tick could run its AI). `OpenMW` plays a loaded dead actor's saved death
//!   animation from its end (apps/openmw/mwmechanics/character.cpp 2438-2447, commit bbd200cd); here (owner
//!   2026-12-20, BG-343) a body that kept its rest pose comes back exactly as it lay: see "Rest pose".
//! - **Rest pose** ([`remember_death_poses`], [`lay_out_dead`]): once the physics layer marks a corpse's pose
//!   `PoseAtRest` (a ragdoll asleep, Delirium's frozen corpse) its `PhysicsPose` and rig scale go to the overlay as
//!   the placement's [`DeathPose`]; when the body moves again (a drag wakes the ragdoll) it is forgotten. A body
//!   spawned with it ([`RestPoseBefore`]) shows that pose from its first frame (weight 1, `PoseAtRest`), then, once
//!   its ground is in, dies lying still: the takeover hook's [`TakeoverKind::Rest`] (Delirium: its frozen corpse),
//!   else the limp ragdoll spawned asleep in that pose ([`RagdollAtRest`]). No fall replays. Without a kept pose (an
//!   older save, a save taken while it still fell, another skeleton than the pose was taken on: a mod that changed
//!   its joints, their order or count) it crumples once where it lies, as before.
//! - Its store (what was taken from it) is the actor store `mw_rpg_bevy` saves by the same placement key.
//!
//! Needs the physics plugin ([`crate::physics`]: [`Kill`], [`Dead`]); without it nothing dies.

use std::sync::PoisonError;

use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use bevy_math::Vec3;
use bevy_transform::components::Transform;
use sf_anim_bevy::{Animator, PhysicsPose, PoseAtRest};
use sf_character_bevy::death::{CharacterDied, DeathFact, DeathPose, DiedBefore, RestPoseBefore, clear_death_pose, record_death, record_death_pose, record_death_readiness};
use sf_character_bevy::{Character, CharacterBody, CharacterPlacement, CharacterReadiness};
use sf_controller_bevy::{Held, Mover};
use sf_physics_bevy::{Ragdoll, RagdollAtRest, RagdollMode};
use sf_world_bevy::{OverlayReset, WorldOverlay, WorldPosOf};

use crate::physics::{Dead, Kill, PhysicsTakeover, RagdollTakeover, TakeoverKind};
use crate::walkers::GroundReady;

/// A placement character as it died: who it was and what it had out.
type Fallen<'a> = (&'a CharacterPlacement, Option<&'a Character>, Option<&'a CharacterReadiness>);

/// Records every new death of a placement character (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn remember_deaths(
    corpses: Query<Fallen, Added<Dead>>,
    overlay: Option<Res<WorldOverlay>>,
    reset: Option<Res<OverlayReset>>,
    mut died: MessageWriter<CharacterDied>,
) {
    let Some(overlay) = overlay else { return };
    let died_ms = reset.map_or(0, |r| r.now_ms);
    for (placement, character, readiness) in &corpses {
        let id = placement.0;
        let mut overlay = overlay.0.write().unwrap_or_else(PoisonError::into_inner);
        if record_death(&mut overlay, id, DeathFact { died_ms }) {
            record_death_readiness(&mut overlay, id, readiness.map(|r| r.0).unwrap_or_default());
            let record = match character {
                Some(Character::Record { id, .. }) => Some(id.clone()),
                _ => None,
            };
            info!("death kept: {:032x} ({record:?}) at {died_ms} game ms", id.0);
            died.write(CharacterDied { placement: id, record });
        }
    }
}

/// Keeps a dead placement character's rest pose while its physics layer says it lies still, and forgets it when the
/// body moves again (module docs "Rest pose"). A pose whose joint count is not its skeleton's is not kept; a kept one
/// carries its skeleton's identity.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn remember_death_poses(
    corpses: Query<(&CharacterPlacement, &CharacterBody), With<Dead>>,
    still: Query<(&PhysicsPose, &Animator, &Transform), Added<PoseAtRest>>,
    mut moved: RemovedComponents<PoseAtRest>,
    overlay: Option<Res<WorldOverlay>>,
) {
    let Some(overlay) = overlay else { return };
    let moved: Vec<Entity> = moved.read().collect();
    if still.is_empty() && moved.is_empty() {
        return;
    }
    let mut overlay = overlay.0.write().unwrap_or_else(PoisonError::into_inner);
    for (placement, body) in &corpses {
        if let Ok((pose, animator, rig)) = still.get(body.body) {
            let skeleton = &animator.asset.skeleton;
            if pose.pose.len() == skeleton.len() {
                record_death_pose(&mut overlay, placement.0, &DeathPose { skeleton: skeleton.id().0, rig_scale: rig.scale, joints: pose.pose.clone() });
            }
        } else if moved.contains(&body.body) {
            clear_death_pose(&mut overlay, placement.0);
        }
    }
}

/// Dressed bodies spawned dead and not dead yet.
type ToLayOut = (With<DiedBefore>, Without<Dead>);

/// A body spawned dead: its root, body, kept pose, and whether it has a [`Mover`] and is [`Held`].
type LaidOut<'a> = (Entity, &'a CharacterBody, Option<&'a RestPoseBefore>, Has<Mover>, Has<Held>);

/// Dressed characters spawned [`DiedBefore`] die again where they lie once the ground around them is in
/// (module docs); asked every frame until the death lands. One that kept its rest pose shows it from its first
/// frame and dies lying still; the others crumple where they stand ([`Kill`], no blow). Without the walkers' ground
/// (no `GroundReady`) nothing streams, so nothing waits.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub fn lay_out_dead(
    bodies: Query<LaidOut, ToLayOut>,
    mut rigs: Query<(&mut Animator, Has<PhysicsPose>)>,
    pos_of: WorldPosOf,
    ground: Option<GroundReady>,
    takeover: Option<Res<RagdollTakeover>>,
    mut kills: MessageWriter<Kill>,
    mut commands: Commands,
) {
    for (root, body, kept, mover, held) in &bodies {
        let mut lying = false;
        if let Some(RestPoseBefore(pose)) = kept
            && let Ok((mut animator, shown)) = rigs.get_mut(body.body)
            && fits(pose, &animator.asset.skeleton)
        {
            lying = true;
            if !shown {
                let scale = pose.rig_scale;
                // Through a command: the frame queries (`WorldPosOf`) read every `Transform`.
                commands.entity(body.body).entry::<Transform>().and_modify(move |mut rig| rig.scale = scale);
                commands.entity(body.body).try_insert((PhysicsPose { pose: pose.joints.clone(), weight: 1.0, weights: Vec::new() }, PoseAtRest));
            }
            // The graph sits in its dead state under the pose, as after any death.
            animator.set_bool("dead", true);
        }
        let Some(feet) = pos_of.location(root) else { continue };
        if ground.as_ref().is_some_and(|g| g.loading(&feet.worldspace, feet.pos)) {
            continue;
        }
        let point = feet.pos.offset(Vec3::Y);
        if !lying {
            kills.write(Kill { root, point, impulse: Vec3::ZERO });
            continue;
        }
        let request = PhysicsTakeover { root, skeleton: &body.skeleton, placed: mover, held, point, impulse: Vec3::ZERO, joint: None, kind: TakeoverKind::Rest };
        let taken = takeover.as_ref().is_some_and(|t| (t.0)(&request, &mut commands));
        if !taken {
            let ragdoll = Ragdoll { skeleton: body.skeleton.clone(), delay: 0.0, mode: RagdollMode::Death { crumple: false } };
            commands.entity(body.body).try_insert((ragdoll, RagdollAtRest));
        }
        commands.entity(root).try_insert(Dead);
        info!("death: {root} ({}) laid out lying still in its kept pose{}", body.skeleton, if taken { " (physics layer)" } else { " (ragdoll asleep)" });
    }
}

/// A kept pose shows only on the skeleton it was taken on (same joints, order and hierarchy), else the body crumples.
fn fits(pose: &DeathPose, skeleton: &sf_anim::Skeleton) -> bool {
    pose.skeleton == skeleton.id().0 && pose.joints.len() == skeleton.len()
}

#[cfg(test)]
#[path = "deaths_tests.rs"]
mod tests;
