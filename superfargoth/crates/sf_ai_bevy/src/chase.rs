//! A fighter's way to its target (`NV9a`; nav.md "Links", ai-combat.md "The C6 seam"): straight while the mesh between them is
//! clear, else along its [`NavCorridor`], round walls and over links with its own moves ([`crate::link_cross`]).
//!
//! - **Straight or corridor** ([`AiChase`]): every `ai.combat.chase_look_s` a navmesh ray goes from its feet to the target's.
//!   *Clear* = it gets there, on the target's level (one that passes under a bridge does not). At the first look that is not clear the corridor leads; after [`CLEAR_LOOKS`] clear ones in a row it goes straight
//!   again, never in the middle of a link. Straight, [`crate::fighter`]'s steer stands as it is.
//! - **The goal**: in an `Engage` fight the target's feet where it last stood (a jump is not another place), in a `Search`
//!   the last known place. Past `ai.combat.chase_replan_m` the path is asked again, once a look at most, and the fighter
//!   walks on along the old one meanwhile.
//! - **The steer**: the corridor's velocity as an [`NpcSteer`], and an [`NpcLook`] along it, so a fighter going round a house
//!   does not run sideways. A fighter that waits its turn holds its ring once within it, no storey above or below. From off the
//!   mesh there is no path: it goes straight, as it does without a corridor (a body the host gives none).
//! - **A way counts** ([`Footing::meets`]) when it ends on the target's level within the ring, where the fighter walks on, or
//!   where it stands for good and still hits: one of its openers does ([`NpcBrain::standing`]), by the picker's own rule for
//!   heights ([`Standing::hits`]). So one below a ledge fights whom it reaches at the edge, and does not wait under one farther in.
//! - **A shooter** that stands where it shoots from needs no way: the fight keeps its distance, whatever lies between. Out of its
//!   shot's reach, or with something in the line, it comes closer along the corridor like everyone.
//! - **No way** ([`leads_to`]: the path failed, or its end does not count): the fighter remembers it
//!   ([`AiChase::found_no_way`], which [`crate::combat`] scores the target by), goes `ai.combat.unreachable_back_m` away from the
//!   target, or as far as it can, and stands facing it. There it asks again after `ai.combat.reposition_wait_s` or when the
//!   target moved, and stands on until a path leads there. It keeps looking meanwhile: a clear look ends all this at once.
//! - **In cover** ([`crate::cover`]) a fighter goes and stands where that says; the chase begins anew when it leaves.
//! - **Off** (`ai.nav.link.fighters`), or the fight over: the corridor's goal goes and the fight steers alone. Whoever owns
//!   the body ends a crossing it waits for.

use std::collections::HashMap;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_time::prelude::*;
use glam::Vec3;
use sf_action_bevy::{ActionBody, ActionCharacter, Operated};
use sf_ai::{CombatConfig, CombatMethod, PerceptTarget};
use sf_combat::npc::{NpcIntent, Standing};
use sf_combat_bevy::npc::{FighterIntent, NpcBrain, NpcLook, NpcSteer, NpcTuning, hover_m};
use sf_controller::{Gait, MoverParams};
use sf_controller_bevy::{Dormant, Held, LocomotionIntent};
use sf_coords::WorldPos;
use sf_nav::{DEFAULT_EXTENT, NavBackend, NavError, PathCorridor, PathPriority};
use sf_nav_bevy::{CorridorBody, LinkAnswer, LinkFailure, NavBody, NavCorridor, NavCorridorSettings, NavMeshes, NavQueries, NavSystems, step_corridor};
use sf_world::Location;

use crate::AiActor;
use crate::combat::{AiCombat, AiCombatConfig, ticks};
use crate::cover::AiCover;
use crate::fighter::engage_fighters;
use crate::flight::AiFlight;
use crate::link_cross::{LentBody, LinkCrossSettings, rests};
use crate::perception::Perceivable;
use crate::sight::AiPerceptClock;

/// Clear looks in a row before a fighter leaves its corridor.
// tunables: const (one look may slip past a corner, a second one a step later does not; how long that is, `chase_look_s` says)
const CLEAR_LOOKS: u8 = 2;

/// How near the target's place on the mesh a ray must end to have got there, m.
// tunables: const (rounding of a ray that ends on the mesh's edge; far below a body's width)
const RAY_END_M: f32 = 0.1;

/// How far the navmesh may lie off the ground it was made from, m.
// tunables: const (the bake's rounding: a voxel's height and the detail mesh's error)
const MESH_OFF_M: f32 = 0.2;

/// What the corridor's path was asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Asked {
    #[default]
    Nothing,
    /// To the target, at this place.
    Target(WorldPos),
    /// Away from the target; the corridor's goal as this chase last saw it.
    Away(WorldPos),
}

/// A target this fighter found no way to.
#[derive(Clone, Copy, Debug, PartialEq)]
struct NoWay {
    target: PerceptTarget,
    /// Where the target stood.
    at: WorldPos,
    /// The tick it asks again.
    until: u64,
    /// It is as far from there as it goes.
    backed: bool,
}

/// How a fighter goes after its target (module docs). Not saved: a load looks again.
#[derive(Component, Clone, Debug, Default)]
pub struct AiChase {
    /// The corridor steers it, else it goes straight.
    leads: bool,
    clear_looks: u8,
    next_look: u64,
    asked: Asked,
    no_way: Vec<NoWay>,
    /// Where the target last stood.
    footing: Option<(PerceptTarget, WorldPos)>,
}

/// One fighter's tick: what its chase goes by.
struct Tick<'a> {
    who: PerceptTarget,
    feet: WorldPos,
    goal: WorldPos,
    ring_m: f32,
    footing: Footing<'a>,
    now: u64,
    wait_ticks: u64,
    /// This tick looks at the way.
    looks: bool,
    operated: bool,
    cfg: &'a CombatConfig,
    body: (&'a ActionCharacter, &'a ActionBody),
}

impl Tick<'_> {
    fn moved(&self, from: WorldPos) -> bool {
        from.delta_f32(self.goal).length() > self.cfg.chase_replan_m
    }

    /// Whether it is as near the end of its corridor as a stick brings it (one pushed less than its dead zone moves nobody).
    fn at_end(&self, nav: &NavCorridor) -> bool {
        nav.corridor().is_some_and(|c| self.near(c.target().pos, nav.follower.arrival_radius))
    }

    /// Whether a path answered that it leads to the target (`None`: no answer for where it is now).
    fn leads(&self, nav: &NavCorridor, asked: WorldPos) -> Option<bool> {
        if self.stale(nav, asked) {
            return None;
        }
        leads_to(nav, asked, self.ring_m, &self.footing).map(|leads| leads && !self.misses(nav))
    }

    /// Whether the way asked for to `asked` says nothing about where the target is now.
    fn stale(&self, nav: &NavCorridor, asked: WorldPos) -> bool {
        self.moved(asked) || (asked.delta_f32(self.goal).length() > RAY_END_M && self.misses(nav))
    }

    /// Whether the way ends, or ended, above or below the target and out of reach of it: a step along the ledge is enough.
    fn misses(&self, nav: &NavCorridor) -> bool {
        let (end, arrive_m) = if nav.is_arrived() {
            (self.feet.offset(Vec3::NEG_Y * self.footing.hover_m), 0.0)
        } else if let Some(c) = nav.corridor().filter(|c| !c.needs_replan()) {
            (c.target().pos, nav.follower.arrival_radius)
        } else {
            return false;
        };
        !self.footing.level(end, self.goal, f32::INFINITY) && !self.footing.meets(end, self.goal, self.ring_m, arrive_m)
    }

    /// Whether it stands within `within_m` of a place seen from above, and no storey (its own height) above or below it.
    fn near(&self, at: WorldPos, within_m: f32) -> bool {
        let up = self.feet.delta_f32(at).y + self.footing.hover_m;
        up.abs() <= self.footing.tall_m && flat_m(self.feet, at) <= within_m
    }
}

/// What a fighter does this tick.
enum Way {
    /// Goes by this velocity over its full speed.
    Go(Vec3),
    Stand,
    /// As the fight steers.
    Straight,
    /// Something else moves it.
    Moved,
}

fn flat_m(a: WorldPos, b: WorldPos) -> f32 {
    a.delta_f32(b).with_y(0.0).length()
}

/// What a fighter makes of the place a way ends at.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Footing<'a> {
    /// The step it takes up or down.
    step_m: f32,
    tall_m: f32,
    /// How high it hovers over the place it is at.
    hover_m: f32,
    /// What it hits with from where it stands; none: not known, or a walker.
    strikes: &'a [Standing],
    /// `combat.npc.pick.height_reach_m`, m.
    height_reach_m: f32,
}

impl<'a> Footing<'a> {
    /// A body that only walks up to its target.
    pub(crate) fn walks(params: &MoverParams) -> Self {
        Self { step_m: params.step_up.max(params.step_down), tall_m: params.height, ..Self::default() }
    }

    fn fights(body: &ActionBody, strikes: &'a [Standing], height_reach_m: f32) -> Self {
        Self { hover_m: hover_m(body), strikes, height_reach_m, ..Self::walks(&body.params) }
    }

    /// Whether `end` is on the level of `at` and within `ring_m` of it: it can walk on from there.
    fn level(&self, end: WorldPos, at: WorldPos, ring_m: f32) -> bool {
        end.delta_f32(at).y.abs() <= self.step_m + MESH_OFF_M && flat_m(end, at) <= ring_m
    }

    /// Whether a way that ends within `arrive_m` of `end` is good enough for a fight with someone at `at` (module docs, "A way
    /// counts").
    fn meets(&self, end: WorldPos, at: WorldPos, ring_m: f32, arrive_m: f32) -> bool {
        // From ground to ground, as the picker counts a height ([`hover_m`]).
        let (off_m, height_m) = (flat_m(end, at) + arrive_m, end.delta_f32(at).y);
        self.level(end, at, ring_m) || self.strikes.iter().any(|s| s.hits(off_m, height_m, self.height_reach_m))
    }
}

/// Whether the path `nav` asked for leads to a fight with someone at `at` ([`Footing::meets`] at its end). `None`: no
/// answer yet, or none to be had from off the mesh or beside navmesh still being built ([`NavCorridor::awaits_tiles`]).
pub(crate) fn leads_to(nav: &NavCorridor, at: WorldPos, ring_m: f32, footing: &Footing) -> Option<bool> {
    if nav.pending.is_some() {
        return None;
    }
    if let Some(e) = &nav.failed {
        return (*e != NavError::StartOffMesh).then_some(false);
    }
    if nav.is_arrived() {
        return Some(true);
    }
    let meets = |c: &PathCorridor| footing.meets(c.target().pos, at, ring_m, nav.follower.arrival_radius);
    nav.corridor().filter(|c| !c.needs_replan()).map(meets).filter(|meets| *meets || !nav.awaits_tiles())
}

impl AiChase {
    /// Whether this fighter has no way to `target`, seen at `pos`: forgotten once the target went `replan_m` from there (a
    /// jump up is no other place) or the time is up without another try.
    #[must_use]
    pub fn found_no_way(&self, target: PerceptTarget, pos: WorldPos, now: u64, replan_m: f32) -> bool {
        self.no_way.iter().any(|n| {
            let off = n.at.delta_f32(pos);
            n.target == target && now <= n.until && off.with_y(off.y.min(0.0)).length() <= replan_m
        })
    }

    /// No way to the target where it is now.
    fn refuse(&mut self, t: &Tick) {
        let backed = self.no_way.iter().any(|n| n.target == t.who && n.backed && !t.moved(n.at));
        self.no_way.retain(|n| n.target != t.who);
        self.no_way.push(NoWay { target: t.who, at: t.goal, until: t.now + t.wait_ticks, backed });
    }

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
                // Never seen to stand yet, it comes down in a moment: until then the fight's own steer.
                self.footing.filter(|f| f.0 == who).map(|f| f.1)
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

    /// Sends the corridor to the target, when it has none of ours or the target moved.
    fn ask(&mut self, nav: &mut NavCorridor, t: &Tick) {
        let ours = nav.goal.is_some() && matches!(self.asked, Asked::Target(_));
        if ours && (nav.pending.is_some() || (nav.failed.is_none() && matches!(self.asked, Asked::Target(at) if !t.stale(nav, at)))) {
            return;
        }
        let to = Location::new(nav.worldspace.clone(), t.goal);
        if ours { nav.move_goal(to) } else { nav.set_goal(to) }
        self.asked = Asked::Target(t.goal);
    }

    /// The corridor is its owner's again: a goal this chase gave it goes, another's stays.
    fn release(&mut self, nav: &mut NavCorridor) {
        let asked = std::mem::take(&mut self.asked);
        if let Asked::Target(at) | Asked::Away(at) = asked
            && nav.goal.as_ref().is_some_and(|g| g.pos == at)
        {
            nav.clear_goal();
        }
        self.leads = false;
    }

    /// A tick along the way to the target.
    fn follow(&mut self, nav: &mut NavCorridor, t: &Tick, ways: &mut Ways) -> Way {
        let busy = t.operated || nav.at_link().is_some();
        let v = ways.step(nav, t.body);
        if !busy
            && let Asked::Target(at) = self.asked
            && t.leads(nav, at) == Some(false)
        {
            self.refuse(t);
            self.stop(nav);
            return Way::Stand;
        }
        match v {
            Some(_) if !t.operated && nav.corridor.is_none() && (nav.failed.is_some() || nav.awaits_tiles()) => Way::Straight,
            // A corridor brakes for its goal, not for the end of a part of the way.
            Some(_) if !t.operated && nav.falls_short().is_some() && t.at_end(nav) => Way::Stand,
            Some(v) if !t.operated => Way::Go(v),
            _ => Way::Moved,
        }
    }

    /// Drops the way under way; the corridor stays this chase's. At a link it had just come to, its moves do not begin.
    fn stop(&mut self, nav: &mut NavCorridor) {
        if nav.at_link().is_some() {
            nav.answer_link(LinkAnswer::Failed(LinkFailure::Interrupted));
        }
        self.release(nav);
        self.leads = true;
    }

    /// A tick with no way to the target (module docs, "No way"); `i`: its entry in the memory.
    fn back_off(&mut self, i: usize, nav: &mut NavCorridor, t: &Tick, ways: &mut Ways) -> Way {
        self.leads = true;
        let away = flat_m(t.feet, t.goal) >= t.cfg.unreachable_back_m;
        let busy = t.operated || nav.at_link().is_some();
        match self.asked {
            Asked::Away(goal) if nav.goal.as_ref().is_some_and(|g| g.pos == goal) => {
                let v = ways.step(nav, t.body);
                if let Some(g) = &nav.goal {
                    self.asked = Asked::Away(g.pos);
                }
                if busy {
                    return Way::Moved;
                }
                if away || nav.is_arrived() || nav.failed.is_some() || t.at_end(nav) {
                    self.no_way[i].backed = true;
                    self.stop(nav);
                    return Way::Stand;
                }
                v.map_or(Way::Stand, Way::Go)
            }
            // Asked again: it stands until a path leads there.
            Asked::Target(at) => {
                let _ = ways.step(nav, t.body);
                if busy {
                    return Way::Moved;
                }
                match t.leads(nav, at) {
                    Some(true) => {
                        self.no_way.remove(i);
                    }
                    Some(false) => {
                        self.refuse(t);
                        self.stop(nav);
                    }
                    // Off the mesh: no path, but the straight way.
                    None if nav.failed.is_some() => {
                        self.no_way.remove(i);
                    }
                    None if t.stale(nav, at) && nav.pending.is_none() => self.stop(nav),
                    None => {}
                }
                Way::Stand
            }
            Asked::Nothing | Asked::Away(_) => {
                let no = &mut self.no_way[i];
                no.backed |= away;
                if !no.backed {
                    // Along the ground, however high the target stands, and a little past the line it stops at.
                    let from = t.goal.offset(Vec3::Y * t.goal.delta_f32(t.feet).y);
                    nav.set_away(Location::new(nav.worldspace.clone(), from), t.cfg.unreachable_back_m + nav.follower.arrival_radius);
                    self.asked = Asked::Away(from);
                } else if t.now >= no.until || (t.looks && t.moved(no.at)) {
                    // Remembered until the answer.
                    no.until = t.now + t.wait_ticks;
                    self.asked = Asked::Nothing;
                    self.ask(nav, t);
                }
                Way::Stand
            }
        }
    }
}

/// Adds the chase (called by [`crate::AiConcernPlugin`] after the fighter glue it steers over). Not after all of
/// [`crate::AiFighterSystems`]: a fighter that walks follows the corridors' intents, so that part comes later.
pub(crate) fn add(app: &mut App) {
    app.add_systems(FixedUpdate, chase_targets.in_set(NavSystems::Corridor).after(engage_fighters).run_if(crate::rest::chase_awake));
}

/// Whether the mesh leads straight from `from` to `to`, and ends within `ring_m` of it on its level.
fn clear(backend: &dyn NavBackend, nav: &NavCorridor, from: WorldPos, to: WorldPos, ring_m: f32, footing: &Footing) -> bool {
    let on_mesh = |p| backend.nearest(&Location::new(nav.worldspace.clone(), p), nav.class, DEFAULT_EXTENT, &nav.filter);
    let (Some(start), Some(goal)) = (on_mesh(from), on_mesh(to)) else { return false };
    backend.raycast(&start, &goal.loc, &nav.filter).is_ok_and(|ray| {
        flat_m(ray.end.pos, goal.loc.pos) <= RAY_END_M && footing.level(ray.end.pos, to, ring_m)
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
    pub(crate) fn ready(&self) -> bool {
        self.time.is_some() && self.settings.is_some() && self.meshes.is_some() && self.queries.is_some()
    }

    pub(crate) fn mesh(&self) -> Option<&dyn NavBackend> {
        self.meshes.as_ref().map(|m| &*m.0)
    }

    /// Steps a fighter's corridor by a tick: the velocity it asks for, over the body's full speed. The corridor brakes for
    /// that speed, and is a walker's own again after the tick.
    pub(crate) fn step(&mut self, nav: &mut NavCorridor, (character, body): (&ActionCharacter, &ActionBody)) -> Option<Vec3> {
        let (Some(time), Some(settings), Some(meshes), Some(queries)) = (&self.time, &self.settings, &self.meshes, &mut self.queries) else {
            return None;
        };
        let run = character.params.gaits.get(Gait::Run).forward * character.params.normal.speed_scale;
        let own = (nav.follower.speed, nav.follower.gait, nav.priority);
        (nav.follower.speed, nav.follower.gait, nav.priority) = (run, Gait::Run, PathPriority::Combat);
        let b = CorridorBody { position: body.loco.position, params: &body.params, inactive: false, crosses_links: true };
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
    Option<&'static FighterIntent>,
    Option<&'static NpcBrain>,
    (Has<LentBody>, Has<NavBody>, Option<&'static AiFlight>, Option<&'static AiCover>),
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
    let seen = |b: &ActionBody| (b.loco.position, rests(&b.loco));
    targets.clear();
    if on {
        targets.extend(npcs.iter().map(|(a, b)| (PerceptTarget::Actor(a.0), seen(b))));
        targets.extend(perceivable.iter().map(|(p, b)| (p.target, seen(b))));
    }
    for (entity, mut nav, chase, fight, acts, intent, brain, (lent, walked, flight, cover), operated) in &mut chasers {
        // Lent, walked by its routine, running away or in cover: another owner steps its corridor.
        let own = !lent && !walked && flight.is_none_or(|f| f.over) && !cover.is_some_and(AiCover::steers);
        let (Some(fight), Some(body), true) = (fight, acts, on && own) else {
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
        let feet = body.1.loco.position;
        let who = fight.target.target;
        let target = targets.get(&who).copied();
        let goal = chase.goal(fight, target);
        let strikes = brain.map_or(&[][..], |b| &b.standing);
        let comes = matches!(intent, None | Some(FighterIntent(None | Some(NpcIntent::Close { .. }))));
        let shoots = !comes && goal.is_some_and(|g| strikes.iter().any(|s| s.shoots && flat_m(feet, g) <= s.far_m));
        if shoots && !operated && nav.at_link().is_none() {
            if chase.leads {
                commands.entity(entity).remove::<NpcLook>();
            }
            chase.release(&mut nav);
            chase.no_way.retain(|n| n.target != who);
            continue;
        }
        let footing = Footing::fights(body.1, strikes, height_reach_m);
        let looks = clock.tick >= chase.next_look;
        chase.no_way.retain(|n| n.target == who || clock.tick <= n.until);
        let tick = goal.map(|goal| Tick {
            who,
            feet,
            goal,
            ring_m: fight.ring_m,
            footing,
            now: clock.tick,
            wait_ticks: ticks(cfg.0.reposition_wait_s, clock.tick_s),
            looks,
            operated,
            cfg: &cfg.0,
            body,
        });
        if looks {
            chase.next_look = clock.tick + ticks(cfg.0.chase_look_s, clock.tick_s);
            let led = chase.leads;
            let straight = goal.and_then(|g| ways.meshes.as_ref().map(|m| clear(&*m.0, &nav, feet, g, fight.ring_m, &footing)));
            chase.look(straight, operated || nav.at_link().is_some());
            if straight == Some(true) {
                chase.no_way.retain(|n| n.target != who);
            }
            if led && !chase.leads {
                chase.release(&mut nav);
                commands.entity(entity).remove::<NpcLook>();
            }
        }
        let Some(t) = tick else { continue };
        let refused = chase.no_way.iter().position(|n| n.target == who);
        if refused.is_none() && !chase.leads {
            continue;
        }
        // Its turn has not come: it holds the ring, and goes on the moment it may.
        let waits = matches!(intent, Some(FighterIntent(Some(NpcIntent::Wait { ring_m }))) if t.near(t.goal, *ring_m));
        let way = if let Some(i) = refused {
            chase.back_off(i, &mut nav, &t, &mut ways)
        } else {
            if looks {
                chase.ask(&mut nav, &t);
            }
            if waits && !operated && nav.at_link().is_none() { Way::Stand } else { chase.follow(&mut nav, &t, &mut ways) }
        };
        steer(&mut commands.entity(entity), &way, &t, fight.method, nav.pending.is_some());
    }
}

/// Puts a fighter's way in its [`NpcSteer`] and [`NpcLook`]; `asks`: a path is asked for, so it stands only a moment.
fn steer(e: &mut EntityCommands, way: &Way, t: &Tick, method: CombatMethod, asks: bool) {
    match *way {
        Way::Moved => {}
        Way::Straight => {
            e.remove::<NpcLook>();
        }
        Way::Go(v) if v != Vec3::ZERO => {
            let ahead = t.feet.offset(v.with_y(0.0).normalize_or_zero());
            // tunables: const (a full stick)
            e.insert((NpcSteer { to: ahead, gait: v.length().min(1.0) }, NpcLook(ahead)));
        }
        Way::Go(_) | Way::Stand => {
            e.insert(NpcSteer { to: t.feet, gait: 0.0 });
            if asks && !matches!(way, Way::Stand) {
                // A moment on the way.
            } else if method == CombatMethod::Search {
                // Engaged with nobody, it would look nowhere.
                e.insert(NpcLook(t.goal));
            } else {
                e.remove::<NpcLook>();
            }
        }
    }
}
