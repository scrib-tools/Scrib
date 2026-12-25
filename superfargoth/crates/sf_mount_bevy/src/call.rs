//! Calling a mount: [`Whistle`] makes the one its caller rode last come and wait beside them (`sf_mount::come`).
//!
//! It goes along the navmesh ([`NavCorridor`]) where there is one; without a way on it, straight, as far as it dares. It stops
//! trying where it gets no further, and as soon as somebody gets on.

use bevy_ecs::prelude::*;
use bevy_math::Vec3Swizzles;
use bevy_time::Time;
use sf_action_bevy::ActionBody;
use sf_controller_bevy::MoveIntent;
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_mount::come as reins_of;
use sf_nav::AgentClassId;
use sf_nav_bevy::{NavBody, NavCorridor, NavMeshes, NavQueries};
use sf_world::Location;
use sf_world_bevy::ActiveWorldspace;

use crate::{Mount, MountSettings, Riding};

/// It got further once it is this far from where it was, and its caller moved once they are, m.
// tunables: const (noise floor of a position, not feel)
const MOVED_M: f32 = 1.0;

/// The mount somebody rode last: the one that hears them.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LastMount(pub Entity);

/// Somebody whistles for their mount.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Whistle {
    pub rider: Entity,
}

/// What came of a [`Whistle`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answered {
    Comes,
    /// They rode none yet, or it is gone.
    NoMount,
    /// It does not hear them, or somebody else rides it.
    TooFar,
    /// It came as near as it could.
    NoWay,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answer {
    pub rider: Entity,
    pub answer: Answered,
}

/// On a mount: on its way to its caller.
#[derive(Component, Clone, Copy, Debug)]
pub struct Comes {
    to: Entity,
    /// Where its path leads.
    goal: WorldPos,
    /// Where it last got further, and how long ago, s.
    at: WorldPos,
    still_s: f32,
}

type OnItsWay = (Comes, NavCorridor, NavBody, MoveIntent);

fn key(mount: &Mount) -> ActorKey {
    ActorKey(mount.placement.0)
}

/// Whistles reach the mounts.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn hear(
    mut commands: Commands,
    (settings, active): (Res<MountSettings>, Option<Res<ActiveWorldspace>>),
    mut whistles: MessageReader<Whistle>,
    riders: Query<(&ActionBody, Option<&LastMount>), Without<Riding>>,
    mounts: Query<&Mount>,
    mut answers: MessageWriter<Answer>,
) {
    let here = active.as_ref().and_then(|a| a.0.as_ref());
    for w in whistles.read() {
        let Ok((body, last)) = riders.get(w.rider) else { continue };
        let mount = last.and_then(|l| Some((l.0, mounts.get(l.0).ok()?)));
        let goal = body.loco.position;
        let answer = match mount {
            None => Answered::NoMount,
            Some((_, m)) if m.rider.is_some() || active.is_some() && here != Some(&m.worldspace) => Answered::TooFar,
            Some((_, m)) if m.loco.position.delta_f32(goal).length() > settings.call_m => Answered::TooFar,
            Some((e, m)) => {
                // The one class of walkers every game's navmesh has; a wide mount may get stuck where only they fit, and gives up.
                let mut way = NavCorridor::new(key(m), AgentClassId(0), m.worldspace.clone(), m.kind.gaits[0].speed);
                way.set_goal(Location::new(m.worldspace.clone(), goal));
                let comes = Comes { to: w.rider, goal, at: m.loco.position, still_s: 0.0 };
                let on: OnItsWay = (comes, way, NavBody { position: m.loco.position, params: m.params }, MoveIntent::default());
                commands.entity(e).try_insert(on);
                Answered::Comes
            }
        };
        answers.write(Answer { rider: w.rider, answer });
    }
}

type Coming<'a> = (Entity, &'a mut Mount, &'a mut Comes, &'a mut NavCorridor, &'a mut NavBody, &'a MoveIntent);

/// One tick of the mounts on their way to a caller: their own hands on the reins.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn come(
    mut commands: Commands,
    (time, settings): (Res<Time>, Res<MountSettings>),
    (meshes, mut queries): (Option<Res<NavMeshes>>, Option<ResMut<NavQueries>>),
    callers: Query<(&ActionBody, Has<Riding>)>,
    mut mounts: Query<Coming>,
    mut answers: MessageWriter<Answer>,
) {
    for (e, mut m, mut c, mut way, mut feet, intent) in &mut mounts {
        let at = m.loco.position;
        let to = callers.get(c.to).ok().filter(|(_, rides)| !rides && settings.enabled && m.rider.is_none()).map(|(b, _)| b.loco.position);
        let left = to.map_or(0.0, |to| at.delta_f32(to).xz().length());
        c.still_s = if at.delta_f32(c.at).length() > MOVED_M { 0.0 } else { c.still_s + time.delta_secs() };
        if c.still_s == 0.0 {
            c.at = at;
        }
        let stuck = c.still_s > settings.give_up_s;
        let Some(to) = to.filter(|_| left > m.kind.waits && !stuck) else {
            if stuck && left > m.kind.waits {
                answers.write(Answer { rider: c.to, answer: Answered::NoWay });
            }
            if let Some(q) = &mut queries {
                q.cancel_actor(key(&m));
            }
            if m.rider.is_none() {
                m.reins = sf_mount::Reins { slower: true, ..sf_mount::Reins::default() };
            }
            commands.entity(e).try_remove::<OnItsWay>();
            continue;
        };
        feet.position = at;
        if c.goal.delta_f32(to).length() > MOVED_M {
            c.goal = to;
            way.move_goal(Location::new(m.worldspace.clone(), to));
        }
        let straight = at.delta_f32(to).xz();
        let on_path = intent.0.desired_velocity.xz();
        let towards = if meshes.is_none() || way.failed.is_some() || way.falls_short().is_some() || way.is_arrived() {
            straight
        } else if way.corridor().is_some() {
            on_path
        } else {
            // Its path is still being looked for.
            continue;
        };
        m.reins = reins_of(&m.kind, m.ride.gait(), m.loco.motion.yaw, towards, left);
    }
}
