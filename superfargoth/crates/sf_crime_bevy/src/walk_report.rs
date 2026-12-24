//! A witness who is no guard walks to one to report the crime (`docs/specs/crime.md` "Reports and recognition"; AI22).
//!
//! - **Who walks:** one witness per crime, the one whose word is worth most (`Identified` before `Description`), then the
//!   nearest to a guard. The others stay `Pending` and take over when it is stopped. A report the law learns nothing from
//!   (the crime is known already or pardoned, the witness saw no face) is not walked.
//! - **To whom:** the nearest guard ([`LawEnforcer`]) of the crime's law, else of another, who is awake in the same
//!   worldspace ([`CrimeSpace`]). Chosen again when that guard dies or leaves, or when the walk has not got on for
//!   `crime.report.stuck_s`; a new path once the guard moved `crime.report.replan_m`. Within `crime.report.reach_m` the
//!   report has arrived.
//! - **No guard here:** the nearest way out the game lists for that worldspace ([`ReportExits`]: indoors); reaching it, the
//!   word gets out. A worldspace without one (outdoors): the report waits for a guard or for `crime.report.timeout_s`.
//! - **Stopped:** a witness who died reports nothing ([`AiCannotReport`]; a game sends `ReporterDowned` for one knocked
//!   out). One who is hostile to anybody or runs from them ([`AiFlight`]), held by physics, or under an order that outranks a reaction (a script's, a
//!   quest's, following, leading, fighting) does not walk, and goes once that is over if nobody else did. A fight with the
//!   offender or a flight counts as setting out: the offender who gets away is reported.
//! - **Nobody there to see it** (the player left; the witness sleeps or streamed out): a walk already begun ends
//!   `crime.report.away_s` later.
//! - **The switch** `crime.report.walk` (off by default, until the walk has passed its look): off, nobody walks and
//!   [`crate::pursuit::carry_reports`] delivers by the clock. Flipped off in mid-walk, the directive and the hurry leave the
//!   witness on that tick; flipped on, the walk takes over every report not yet delivered.
//! - The walk is an `Investigate` directive (source `Reaction`, origin [`ORIGIN`]) at `crime.report.hurry` times the
//!   witness's walk ([`AiHurry`]); it leaves the stack with the walk. A load drops the saved ones and starts again from
//!   the open reports, whose timeout counts from the load (`InteractionTick` is not saved).

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time};
use sf_ai::{DirectiveId, DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, ModernPolicy};
use sf_ai_bevy::body::AiHurry;
use sf_ai_bevy::{AiActor, AiCannotReport, AiDirectives, AiFlight, AiHostilities, AiLogicalBody};
use sf_controller_bevy::{Dormant, Held, Mover};
use sf_coords::WorldPos;
use sf_crime::{CrimeId, JurisdictionId, Recognition, Report, ReportEvent, ReportState, ReportTarget};
use sf_ids::{ActorKey, PlayerId};
use sf_interaction_bevy::InteractionTick;
use sf_records::RecordId;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;
use sf_world::{Location, WorldspaceId};

use crate::arrest::ticks_of;
use crate::host::CrimeHostSystems;
use crate::pursuit::{CrimePursuitSettings, LawEnforcer};
use crate::reports::{CrimeLaw, ReportUpdate};

/// The origin of a walk's directive.
pub const ORIGIN: &str = "crime.report";

const fn gp<T: sf_tunables::Type>(d: Def<T>) -> Def<T> {
    d.source(Source::Guess).scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Live)
}

pub const WALK: Def<bool> = gp(def!(bool "crime.report.walk" = false)
    .help("A witness walks to a guard to report a crime and can be stopped on the way; off: the report arrives by itself after crime.report.arrive_s"));
pub const REACH_M: Def<f32> = gp(def!(float "crime.report.reach_m" = 2.0)
    .range(1.0, 6.0)
    .unit(Unit::Meters)
    .help("A witness this close to a guard has told him (at the way out of a place without guards: is gone to tell)"));
pub const HURRY: Def<f32> = gp(def!(float "crime.report.hurry" = 1.5)
    .range(1.0, 4.0)
    .help("The speed of a witness on the way to a guard, as a multiple of its walk"));
pub const REPLAN_M: Def<f32> = gp(def!(float "crime.report.replan_m" = 1.5)
    .range(0.5, 10.0)
    .unit(Unit::Meters)
    .help("A witness takes a new path when its guard moved this far from the last goal"));
pub const STUCK_S: Def<f32> = gp(def!(float "crime.report.stuck_s" = 8.0)
    .range(2.0, 60.0)
    .unit(Unit::Seconds)
    .help("Sim seconds a witness on the way may get no further before another guard, exit or witness is tried"));
pub const AWAY_S: Def<f32> = gp(def!(float "crime.report.away_s" = 20.0)
    .range(0.0, 600.0)
    .unit(Unit::Seconds)
    .help("Sim seconds a walk already begun takes to its end once the player left the place, so nobody can stop it"));

/// The tunables of this module, bound by [`crate::CrimeHostPlugin`].
pub const WALK_TUNABLES: &[&dyn AnyDef] = &[&WALK, &REACH_M, &HURRY, &REPLAN_M, &STUCK_S, &AWAY_S];

/// The values of [`WALK_TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct CrimeWalkSettings {
    /// The switch (module docs).
    pub walk: bool,
    pub reach_m: f32,
    pub hurry: f32,
    pub replan_m: f32,
    pub stuck_s: f32,
    pub away_s: f32,
}

impl Default for CrimeWalkSettings {
    fn default() -> Self {
        Self {
            walk: WALK.default_value(),
            reach_m: REACH_M.default_value(),
            hurry: HURRY.default_value(),
            replan_m: REPLAN_M.default_value(),
            stuck_s: STUCK_S.default_value(),
            away_s: AWAY_S.default_value(),
        }
    }
}

pub(crate) fn add(app: &mut App) {
    type S = CrimeWalkSettings;
    app.init_resource::<S>()
        .init_resource::<CrimeReportWalks>()
        .init_resource::<ReportExits>()
        .add_systems(FixedUpdate, walk_reports.in_set(crate::rest::ReportStage).after(CrimeHostSystems::Assess).before(CrimeHostSystems::Reports));
    let _ = app.add_tunable(&WALK).bind_resource(|s: &mut S, v| s.walk = v);
    let _ = app.add_tunable(&REACH_M).bind_resource(|s: &mut S, v| s.reach_m = v);
    let _ = app.add_tunable(&HURRY).bind_resource(|s: &mut S, v| s.hurry = v);
    let _ = app.add_tunable(&REPLAN_M).bind_resource(|s: &mut S, v| s.replan_m = v);
    let _ = app.add_tunable(&STUCK_S).bind_resource(|s: &mut S, v| s.stuck_s = v);
    let _ = app.add_tunable(&AWAY_S).bind_resource(|s: &mut S, v| s.away_s = v);
}

/// Whether witnesses walk their reports (`crime.report.walk`), else the clock carries them.
pub fn reports_walked(s: Option<Res<CrimeWalkSettings>>) -> bool {
    s.is_some_and(|s| s.walk)
}

/// The worldspace an actor stands in: the game mirrors its own on every witness and guard. Without it a witness cannot
/// walk (it still reports to a guard it stands next to).
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct CrimeSpace(pub WorldspaceId);

/// Where the word of a crime gets out of a worldspace with no guard in it: its ways out, filled by the game (module docs).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct ReportExits(pub BTreeMap<WorldspaceId, Vec<WorldPos>>);

/// Whom or what a witness walks to: a guard, or a way out by its index in [`ReportExits`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Goal {
    Guard(ActorKey),
    Exit(usize),
}

#[derive(Clone, Debug, PartialEq)]
struct Walk {
    goal: Goal,
    directive: Option<(DirectiveId, WorldPos)>,
    /// Where it last got on, and when.
    moved: (WorldPos, u64),
}

/// The witnesses on their way (module docs). Not saved.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct CrimeReportWalks {
    walks: BTreeMap<ActorKey, Walk>,
    /// Goals a witness did not get to; forgotten once it has no other left.
    failed: BTreeSet<(ActorKey, Goal)>,
    /// Since when nobody is there to see the walk.
    away: BTreeMap<ActorKey, u64>,
    /// A save was loaded: the stacks may hold the walks of its session.
    loaded: bool,
}

impl CrimeReportWalks {
    /// After a load: nobody walks yet, and what the loaded stacks still hold of a walk is dropped on the next tick.
    pub(crate) fn loaded() -> Self {
        Self { loaded: true, ..Self::default() }
    }

    pub(crate) fn at_rest(&self) -> bool {
        self.walks.is_empty() && self.failed.is_empty() && self.away.is_empty() && !self.loaded
    }

    /// The guard `witness` is walking to (`None`: it does not walk, or walks to a way out).
    #[must_use]
    pub fn guard_of(&self, witness: ActorKey) -> Option<ActorKey> {
        match self.walks.get(&witness)?.goal {
            Goal::Guard(g) => Some(g),
            Goal::Exit(_) => None,
        }
    }

    #[must_use]
    pub fn walking(&self, witness: ActorKey) -> bool {
        self.walks.contains_key(&witness)
    }
}

/// One actor's body, as a walk reads it.
#[allow(clippy::struct_excessive_bools)] // the actor's markers
struct Body<'a> {
    entity: Entity,
    at: WorldPos,
    space: Option<&'a WorldspaceId>,
    law: Option<&'a JurisdictionId>,
    /// Simulated here and now, and nothing holds it.
    awake: bool,
    held: bool,
    silent: bool,
    hurried: bool,
    /// Running from somebody, or on its way back from that.
    flees: bool,
}

type Bodies = (
    Entity,
    &'static AiActor,
    &'static Mover,
    Option<&'static CrimeSpace>,
    Option<&'static LawEnforcer>,
    Has<Dormant>,
    Has<Held>,
    Has<AiLogicalBody>,
    Has<AiCannotReport>,
    Has<AiHurry>,
    Has<AiFlight>,
);

/// What the walks are decided from.
#[derive(bevy_ecs::system::SystemParam)]
pub struct WalkIn<'w, 's> {
    settings: Res<'w, CrimeWalkSettings>,
    pursuit: Res<'w, CrimePursuitSettings>,
    law: Res<'w, CrimeLaw>,
    exits: Res<'w, ReportExits>,
    tick: Res<'w, InteractionTick>,
    fixed: Option<Res<'w, Time<Fixed>>>,
    hostile: Option<Res<'w, AiHostilities>>,
    bodies: Query<'w, 's, Bodies>,
}

impl WalkIn<'_, '_> {
    fn bodies(&self) -> BTreeMap<ActorKey, Body<'_>> {
        let mut out = BTreeMap::new();
        for (entity, actor, mover, space, law, dormant, held, logical, silent, hurried, flees) in &self.bodies {
            let body = Body {
                entity,
                at: mover.loco.position,
                space: space.map(|s| &s.0),
                law: law.map(|l| &l.0),
                awake: !dormant && !logical,
                held,
                silent,
                hurried,
                flees,
            };
            out.insert(actor.0, body);
        }
        out
    }

    /// The open reports somebody has to carry and the law would learn from: the others charge nothing (module docs). None
    /// while switched off, which ends every walk.
    fn open(&self) -> Vec<&Report> {
        let worth = |r: &&Report| {
            let ledger = self.law.ledger(r.offender, &r.jurisdiction);
            let told = ledger.into_iter().flat_map(|l| &l.causes).filter(|c| c.crime == r.crime).map(|c| c.recognition).max();
            r.recognition > told.unwrap_or(Recognition::Unknown) && !ledger.is_some_and(|l| l.is_pardoned(r.crime))
        };
        let carried = |r: &&Report| !r.state.is_settled() && r.target != ReportTarget::Guard(r.reporter);
        self.law.reports().filter(|_| self.pursuit.enabled && self.settings.walk).filter(carried).filter(worth).collect()
    }

    /// The position of `goal` for a witness at `from`; `None`: gone, dead, asleep or in another worldspace.
    fn place_of(&self, goal: Goal, from: &Body, bodies: &BTreeMap<ActorKey, Body>) -> Option<WorldPos> {
        match goal {
            Goal::Guard(g) => {
                let guard = bodies.get(&g)?;
                (guard.law.is_some() && guard.awake && !guard.silent && guard.space == from.space).then_some(guard.at)
            }
            Goal::Exit(i) => self.exits.0.get(from.space?)?.get(i).copied(),
        }
    }

    /// The best goal of a witness at `from` for a crime under `law` it has not failed to reach, and its rank (lower is
    /// better): a guard of that law, any other guard, a way out; then the nearest.
    fn goal(&self, who: ActorKey, law: &JurisdictionId, bodies: &BTreeMap<ActorKey, Body>, failed: &BTreeSet<(ActorKey, Goal)>) -> Option<(Goal, (u8, f32))> {
        let from = bodies.get(&who)?;
        let guards = bodies.iter().filter_map(|(g, b)| Some((Goal::Guard(*g), u8::from(b.law? != law))));
        let exits = from.space.and_then(|s| self.exits.0.get(s)).map_or(0, Vec::len);
        guards
            .chain((0..exits).map(|i| (Goal::Exit(i), 2)))
            .filter(|(goal, _)| !failed.contains(&(who, *goal)))
            .filter_map(|(goal, class)| Some((goal, (class, self.place_of(goal, from, bodies)?.delta_f32(from.at).length()))))
            .min_by(|(_, a), (_, b)| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))
    }
}

/// Whether `stack` lets its actor walk off on a reaction: nothing above that rank, no company to keep and no fight
/// ordered. The walk's own directive on top is fine.
fn free(stack: Option<&DirectiveStack>) -> bool {
    stack.and_then(DirectiveStack::top).is_none_or(|d| {
        let bound = matches!(d.spec.kind, DirectiveKind::Follow(_) | DirectiveKind::Escort { .. } | DirectiveKind::Fight(_));
        !bound && d.spec.source.modern_rank() <= DirectiveSource::Reaction.modern_rank()
    })
}

/// Sends the witnesses to the guards and delivers what they tell (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_lines)] // system parameters; one decision over one tick's state
pub fn walk_reports(
    q: WalkIn,
    mut commands: Commands,
    mut walks: ResMut<CrimeReportWalks>,
    mut stacks: Option<ResMut<AiDirectives>>,
    mut updates: MessageWriter<ReportUpdate>,
) {
    if std::mem::take(&mut walks.loaded)
        && let Some(stacks) = stacks.as_mut()
    {
        drop_saved(stacks, ORIGIN);
    }
    let open = q.open();
    if open.is_empty() && walks.walks.is_empty() {
        walks.failed.clear();
        walks.away.clear();
        return;
    }
    let now = q.tick.0.0;
    let ticks = |s: f32| ticks_of(s, q.fixed.as_deref());
    let bodies = q.bodies();
    let walks = &mut *walks;
    let mut tell = |who: ActorKey, event: ReportEvent| {
        for r in open.iter().filter(|r| r.reporter == who) {
            updates.write(ReportUpdate { report: r.id, event });
        }
    };

    let mut crimes: BTreeMap<(PlayerId, &JurisdictionId, CrimeId), Vec<&Report>> = BTreeMap::new();
    let mut silenced = BTreeSet::new();
    for r in &open {
        if bodies.get(&r.reporter).is_some_and(|b| b.silent) {
            if silenced.insert(r.reporter) {
                tell(r.reporter, ReportEvent::ReporterDied);
            }
        } else {
            crimes.entry((r.offender, &r.jurisdiction, r.crime)).or_default().push(r);
        }
    }
    // With the offender or anybody else: at it, or away from it.
    let fights = |who: ActorKey| {
        q.hostile.as_ref().and_then(|h| h.get(who)).is_some_and(|h| !h.is_empty()) || bodies.get(&who).is_some_and(|b| b.flees)
    };
    let up = |who: ActorKey| bodies.get(&who).is_some_and(|b| b.awake && !b.held);
    let able = |who: ActorKey| up(who) && !fights(who) && free(stacks.as_ref().and_then(|s| s.get(who)));
    // Nobody simulates it: not the same as lying there held by physics.
    let unseen = |who: ActorKey| bodies.get(&who).is_none_or(|b| !b.awake && !b.held);

    let mut kept: BTreeSet<ActorKey> = BTreeSet::new();
    let mut away: BTreeSet<ActorKey> = BTreeSet::new();
    for ((_, law, _), reports) in &crimes {
        let on_way = reports.iter().map(|r| r.reporter).find(|who| {
            let Some(walk) = walks.walks.get(who).filter(|_| able(*who)) else { return false };
            let still = q.place_of(walk.goal, &bodies[who], &bodies).is_some();
            // On the way out, and a guard came in: tell him instead.
            let better = matches!(walk.goal, Goal::Exit(_))
                && matches!(q.goal(*who, law, &bodies, &walks.failed), Some((Goal::Guard(_), _)));
            still && !better
        });
        if let Some(who) = on_way {
            kept.insert(who);
            continue;
        }
        if let Some(r) = reports.iter().find(|r| matches!(r.state, ReportState::Walking(_)) && unseen(r.reporter)) {
            let since = *walks.away.entry(r.reporter).or_insert(now);
            if away.insert(r.reporter) && now >= since + ticks(q.settings.away_s) {
                tell(r.reporter, ReportEvent::Arrived { guard: r.reporter });
            }
            continue;
        }
        let best = reports
            .iter()
            .filter(|r| able(r.reporter))
            .filter_map(|r| Some((r, q.goal(r.reporter, law, &bodies, &walks.failed)?)))
            .min_by(|(a, (_, x)), (b, (_, y))| {
                Reverse(a.recognition).cmp(&Reverse(b.recognition)).then(x.0.cmp(&y.0)).then(x.1.total_cmp(&y.1))
            });
        let Some((r, (goal, _))) = best else {
            walks.failed.retain(|(who, _)| !reports.iter().any(|r| r.reporter == *who));
            // Whoever went for the offender or ran instead tells it afterwards, also when the offender got away.
            let fighter = reports.iter().map(|r| r.reporter).find(|w| up(*w) && fights(*w) && q.goal(*w, law, &bodies, &walks.failed).is_some());
            if let Some(who) = fighter.filter(|_| reports.iter().all(|r| r.state == ReportState::Pending)) {
                tell(who, ReportEvent::Started { guard: who });
            }
            continue;
        };
        let walk = walks.walks.entry(r.reporter).or_insert(Walk { goal, directive: None, moved: (bodies[&r.reporter].at, now) });
        if walk.goal != goal {
            walk.goal = goal;
            walk.moved.1 = now;
        }
        kept.insert(r.reporter);
        let guard = if let Goal::Guard(g) = goal { g } else { r.reporter };
        tell(r.reporter, ReportEvent::Started { guard });
    }
    walks.away.retain(|who, _| away.contains(who));

    for (who, walk) in &mut walks.walks {
        let (true, Some(body)) = (kept.contains(who), bodies.get(who)) else { continue };
        let Some(goal_at) = q.place_of(walk.goal, body, &bodies) else { continue };
        if goal_at.delta_f32(body.at).length() <= q.settings.reach_m {
            let guard = if let Goal::Guard(g) = walk.goal { g } else { *who };
            tell(*who, ReportEvent::Arrived { guard });
            kept.remove(who);
            continue;
        }
        if body.at.delta_f32(walk.moved.0).length() >= q.settings.reach_m {
            walk.moved = (body.at, now);
        } else if now >= walk.moved.1 + ticks(q.settings.stuck_s) {
            walks.failed.insert((*who, walk.goal));
            kept.remove(who);
            continue;
        }
        if !body.hurried {
            commands.entity(body.entity).try_insert(AiHurry(q.settings.hurry));
        }
        let stack = stacks.as_mut().and_then(|s| s.get_mut(*who));
        let (Some(stack), Some(space)) = (stack, body.space) else { continue };
        let stale = walk.directive.is_none_or(|(id, at)| {
            stack.get(id).is_none() || at.delta_f32(goal_at).length() > q.settings.replan_m
        });
        if stale {
            end(walk, stack);
            let to = DirectiveKind::Investigate(Location::new(space.clone(), goal_at));
            let spec = DirectiveSpec::new(to, DirectiveSource::Reaction).origin(ORIGIN);
            let clock = stack.clock();
            walk.directive = Some((stack.push(spec, clock, &ModernPolicy, &mut Vec::new()), goal_at));
        }
    }
    // Whoever is done or stopped goes back to its routine.
    walks.walks.retain(|who, walk| {
        if kept.contains(who) {
            return true;
        }
        if let Some(stack) = stacks.as_mut().and_then(|s| s.get_mut(*who)) {
            end(walk, stack);
        }
        if let Some(body) = bodies.get(who) {
            commands.entity(body.entity).try_remove::<AiHurry>();
        }
        false
    });
}

/// Takes every directive of `origin` off the stacks: after a load nobody owns them yet.
pub(crate) fn drop_saved(stacks: &mut AiDirectives, origin: &str) {
    let ours = Some(RecordId::new(origin));
    for stack in stacks.iter_mut() {
        let clock = stack.clock();
        stack.cancel_where(clock, &ModernPolicy, &mut Vec::new(), |d| d.spec.origin == ours);
    }
}

/// Takes the walk's directive off its stack.
fn end(walk: &mut Walk, stack: &mut DirectiveStack) {
    if let Some((id, _)) = walk.directive.take() {
        let clock = stack.clock();
        stack.cancel(id, clock, &ModernPolicy, &mut Vec::new());
    }
}
