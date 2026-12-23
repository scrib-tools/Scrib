//! A fighter's way to its target (`NV9a`; nav.md "Links", ai-combat.md "The C6 seam"): straight while the mesh between them is
//! clear, else along its [`NavCorridor`], round walls and over links with its own moves ([`crate::link_cross`]).
//!
//! - **Straight or corridor** ([`AiChase`]): every `ai.combat.chase_look_s` a navmesh ray goes from its feet to the target's.
//!   *Clear* = it gets there, at the target's height (`combat.npc.pick.height_reach_m`: one that passes under a bridge does
//!   not). At the first look that is not clear the corridor leads; after [`CLEAR_LOOKS`] clear ones in a row it goes straight
//!   again, never in the middle of a link. Straight, [`crate::fighter`]'s steer stands as it is.
//! - **The goal**: in an `Engage` fight the target's feet where it last stood (a jump is not another place), in a `Search`
//!   the last known place. Past `ai.combat.chase_replan_m` the path is asked again, once a look at most, and the fighter
//!   walks on along the old one meanwhile.
//! - **The steer**: the corridor's velocity as an [`NpcSteer`], and an [`NpcLook`] along it, so a fighter going round a house
//!   does not run sideways. Without any path it goes straight, as it does without a corridor (a body the host gives none).
//! - **Off** (`ai.nav.link.fighters`), or the fight over: the corridor's goal goes and the fight steers alone. Whoever owns
//!   the body ends a crossing it waits for.

use std::collections::HashMap;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_time::prelude::*;
use glam::Vec3;
use sf_action_bevy::{ActionBody, ActionCharacter, Operated};
use sf_ai::{CombatMethod, PerceptTarget};
use sf_combat_bevy::npc::{NpcLook, NpcSteer, NpcTuning};
use sf_controller::Gait;
use sf_controller_bevy::{Dormant, Held, LocomotionIntent};
use sf_coords::WorldPos;
use sf_nav::{DEFAULT_EXTENT, NavBackend, PathPriority};
use sf_nav_bevy::{CorridorBody, NavCorridor, NavCorridorSettings, NavMeshes, NavQueries, NavSystems, step_corridor};
use sf_world::Location;

use crate::AiActor;
use crate::combat::{AiCombat, AiCombatConfig, ticks};
use crate::fighter::AiFighterSystems;
use crate::link_cross::{LentBody, LinkCrossSettings, rests};
use crate::perception::Perceivable;
use crate::sight::AiPerceptClock;

/// Clear looks in a row before a fighter leaves its corridor.
// tunables: const (one look may slip past a corner, a second one a step later does not; how long that is, `chase_look_s` says)
const CLEAR_LOOKS: u8 = 2;

/// How near the target's place on the mesh a ray must end to have got there, m.
// tunables: const (rounding of a ray that ends on the mesh's edge; far below a body's width)
const RAY_END_M: f32 = 0.1;

/// How a fighter goes after its target (module docs). Not saved: a load looks again.
#[derive(Component, Clone, Debug, Default)]
pub struct AiChase {
    /// The corridor steers it, else it goes straight.
    leads: bool,
    clear_looks: u8,
    next_look: u64,
    /// The place the corridor's path was asked to.
    asked: Option<WorldPos>,
    /// Where the target last stood.
    footing: Option<(PerceptTarget, WorldPos)>,
}

impl AiChase {
    /// Where the fight wants it (module docs, "The goal"); `target`: the target's feet, and whether it stands on them.
    fn goal(&mut self, fight: &AiCombat, target: Option<(WorldPos, bool)>) -> Option<WorldPos> {
        let who = fight.target.target;
        match (fight.method, target) {
            (CombatMethod::Hold, _) => None,
            (CombatMethod::Search, _) | (CombatMethod::Engage, None) => Some(fight.goal),
            (CombatMethod::Engage, Some((feet, stands))) => {
                if stands {
                    self.footing = Some((who, feet));
                }
                Some(self.footing.filter(|f| f.0 == who).map_or(feet, |f| f.1))
            }
        }
    }

    /// One look at the way: `clear` straight to the goal, `None` with no goal; `busy` at a link.
    fn look(&mut self, clear: Option<bool>, busy: bool) {
        self.clear_looks = if clear == Some(false) { 0 } else { self.clear_looks.saturating_add(1) };
        match clear {
            Some(false) => self.leads = true,
            Some(true) if self.clear_looks < CLEAR_LOOKS => {}
            _ if busy => {}
            _ => self.leads = false,
        }
    }

    /// Sends the corridor to `goal`, when it has none of ours or the goal moved more than `replan_m`.
    fn ask(&mut self, nav: &mut NavCorridor, goal: WorldPos, replan_m: f32) {
        let ours = nav.goal.is_some() && self.asked.is_some();
        if ours && (nav.pending.is_some() || self.asked.is_some_and(|a| a.delta_f32(goal).length() <= replan_m)) {
            return;
        }
        let to = Location::new(nav.worldspace.clone(), goal);
        if ours { nav.move_goal(to) } else { nav.set_goal(to) }
        self.asked = Some(goal);
    }

    /// The corridor is its owner's again: a goal this chase gave it goes, another's stays.
    fn release(&mut self, nav: &mut NavCorridor) {
        let asked = self.asked.take();
        if nav.goal.as_ref().is_some_and(|g| Some(g.pos) == asked) {
            nav.clear_goal();
        }
        self.leads = false;
    }
}

/// Adds the chase (called by [`crate::AiConcernPlugin`] after the fighter glue it steers over).
pub(crate) fn add(app: &mut App) {
    app.add_systems(FixedUpdate, chase_targets.in_set(NavSystems::Corridor).after(AiFighterSystems));
}

/// Whether the mesh leads straight from `from` to `to`, and ends at its height.
fn clear(backend: &dyn NavBackend, nav: &NavCorridor, from: WorldPos, to: WorldPos, height_reach_m: f32) -> bool {
    let on_mesh = |p| backend.nearest(&Location::new(nav.worldspace.clone(), p), nav.class, DEFAULT_EXTENT, &nav.filter);
    let (Some(start), Some(goal)) = (on_mesh(from), on_mesh(to)) else { return false };
    backend.raycast(&start, &goal.loc, &nav.filter).is_ok_and(|ray| {
        let short = ray.end.pos.delta_f32(goal.loc.pos).with_y(0.0).length();
        short <= RAY_END_M && ray.end.pos.delta_f32(to).y.abs() <= height_reach_m
    })
}

/// The navmesh and what paths on it need.
#[derive(SystemParam)]
pub struct Ways<'w> {
    time: Option<Res<'w, Time>>,
    settings: Option<Res<'w, NavCorridorSettings>>,
    meshes: Option<Res<'w, NavMeshes>>,
    queries: Option<ResMut<'w, NavQueries>>,
}

impl Ways<'_> {
    fn ready(&self) -> bool {
        self.time.is_some() && self.settings.is_some() && self.meshes.is_some() && self.queries.is_some()
    }

    /// Steps a fighter's corridor by a tick: the velocity it asks for, over the body's full speed. The corridor brakes for
    /// that speed, and is a walker's own again after the tick.
    fn step(&mut self, nav: &mut NavCorridor, character: &ActionCharacter, body: &ActionBody) -> Option<Vec3> {
        let (Some(time), Some(settings), Some(meshes), Some(queries)) = (&self.time, &self.settings, &self.meshes, &mut self.queries) else {
            return None;
        };
        let run = character.params.gaits.get(Gait::Run).forward * character.params.normal.speed_scale;
        let own = (nav.follower.speed, nav.follower.gait, nav.priority);
        (nav.follower.speed, nav.follower.gait, nav.priority) = (run, Gait::Run, PathPriority::Combat);
        let b = CorridorBody { position: body.loco.position, params: &body.params, inactive: false };
        let out = step_corridor(&b, nav, time.delta_secs(), settings, &*meshes.0, queries, None);
        (nav.follower.speed, nav.follower.gait, nav.priority) = own;
        Some(out.unwrap_or(LocomotionIntent::IDLE).desired_velocity / run.max(f32::EPSILON))
    }
}

type Chasers = (
    Entity,
    &'static mut NavCorridor,
    Option<&'static mut AiChase>,
    Option<&'static AiCombat>,
    Option<(&'static ActionCharacter, &'static ActionBody)>,
    Has<LentBody>,
    Has<Operated>,
);

/// Every fighter's way to its target (module docs).
#[allow(clippy::needless_pass_by_value, clippy::type_complexity, clippy::too_many_arguments, clippy::implicit_hasher)] // system parameters
pub fn chase_targets(
    links: Option<Res<LinkCrossSettings>>,
    cfg: Res<AiCombatConfig>,
    clock: Res<AiPerceptClock>,
    tuning: Option<Res<NpcTuning>>,
    mut ways: Ways,
    mut chasers: Query<Chasers, (Or<(With<AiCombat>, With<AiChase>)>, Without<Dormant>, Without<Held>)>,
    perceivable: Query<(&Perceivable, &ActionBody), With<ActionCharacter>>,
    npcs: Query<(&AiActor, &ActionBody), With<ActionCharacter>>,
    mut commands: Commands,
    mut targets: Local<HashMap<PerceptTarget, (WorldPos, bool)>>,
) {
    if chasers.is_empty() {
        return;
    }
    let on = links.is_some_and(|l| l.fighters) && ways.ready();
    let height_reach_m = tuning.map_or_else(NpcTuning::default, |t| *t).pick.height_reach_m;
    targets.clear();
    if on {
        targets.extend(npcs.iter().map(|(a, b)| (PerceptTarget::Actor(a.0), (b.loco.position, rests(&b.loco)))));
        targets.extend(perceivable.iter().map(|(p, b)| (p.target, (b.loco.position, rests(&b.loco)))));
    }
    for (entity, mut nav, chase, fight, acts, lent, operated) in &mut chasers {
        let (Some(fight), Some((character, body)), true) = (fight, acts, on && !lent) else {
            if let Some(mut chase) = chase {
                if chase.leads {
                    commands.entity(entity).remove::<NpcLook>();
                }
                chase.release(&mut nav);
                commands.entity(entity).remove::<AiChase>();
            }
            continue;
        };
        let Some(mut chase) = chase else {
            commands.entity(entity).insert(AiChase::default());
            continue;
        };
        let feet = body.loco.position;
        let goal = chase.goal(fight, targets.get(&fight.target.target).copied());
        if clock.tick >= chase.next_look {
            chase.next_look = clock.tick + ticks(cfg.0.chase_look_s, clock.tick_s);
            let led = chase.leads;
            let straight = goal.and_then(|g| ways.meshes.as_ref().map(|m| clear(&*m.0, &nav, feet, g, height_reach_m)));
            chase.look(straight, operated || nav.at_link().is_some());
            match goal {
                Some(goal) if chase.leads => chase.ask(&mut nav, goal, cfg.0.chase_replan_m),
                _ if !chase.leads && led => {
                    chase.release(&mut nav);
                    commands.entity(entity).remove::<NpcLook>();
                }
                _ => {}
            }
        }
        if !chase.leads {
            continue;
        }
        let v = ways.step(&mut nav, character, body);
        let Some(v) = v.filter(|_| !operated) else { continue };
        let mut e = commands.entity(entity);
        if nav.failed.is_some() && nav.corridor.is_none() {
            // No way: straight on, as the fight steers.
            e.remove::<NpcLook>();
        } else if v == Vec3::ZERO {
            e.insert(NpcSteer { to: feet, gait: 0.0 });
            if nav.pending.is_none() {
                e.remove::<NpcLook>();
            }
        } else {
            let ahead = feet.offset(v.with_y(0.0).normalize_or_zero());
            // tunables: const (a full stick)
            e.insert((NpcSteer { to: ahead, gait: v.length().min(1.0) }, NpcLook(ahead)));
        }
    }
}
