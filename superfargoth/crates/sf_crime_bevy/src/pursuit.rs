//! What an assessed offence makes people do (`docs/specs/crime.md` "Reactions, arrest, jail"; AI29's notice and walk).
//!
//! - **Reactions** ([`apply_reactions`]): each [`OffenceAssessed`] witness that answers `Fight` becomes hostile to the
//!   offender in [`AiHostilities`], if its temperament would fight back at all ([`AttackAnswers`]; the law always does): a
//!   timid one runs ([`AiFleeRequest`]), one that freezes stands. `Flee` runs. With `ai.flight.enabled` off whoever
//!   would run stands; `Pursue` starts a chase.
//! - **Chase** ([`pursue`]): a [`LawEnforcer`] that sees (Alerted) a player its own jurisdiction wants, or was told to
//!   pursue, walks to it with an `Investigate` directive (origin [`ORIGIN`]), re-planned when the player moved
//!   `crime.pursuit.replan_m`, at `crime.pursuit.hurry` times its walk ([`AiHurry`]). Within `crime.pursuit.reach_m`
//!   it stops and turns to the player ([`AiStandBefore`]); once it faces them (`crime.pursuit.face_deg`) it warns or writes
//!   [`ArrestRequest::Confront`]. A player who walks off is followed again after `crime.pursuit.slack_m` more. It
//!   gives up after `crime.pursuit.give_up_s` without sight, and waits `crime.pursuit.retry_s` before asking again. At
//!   kill on sight, or while another enforcer of that jurisdiction fights the player, it fights instead.
//! - **Looking for the wanted** ([`seek_wanted`]): the players its own jurisdiction wants (Warn and up) are whom an
//!   enforcer [`AiSeeks`], so it notices them sooner; the law owns the player entries of its enforcers' lists. With
//!   `ai.awareness.sought_alertness` at 1 it looks for no player: being sought is also a concern, which would wake an
//!   enforcer to a bounty that is none where the player stands.
//! - **Recognising** ([`pursue`]): an enforcer that sees (Alerted) a player within `crime.recognition.look_m` whose crimes
//!   its law only has a description for writes [`LawCommand::Identify`]: the held sums become bounty.
//! - **Law effects** ([`apply_law_fights`]): `GuardFights` (a resisted arrest) makes that guard hostile; a `Pardon`, and an
//!   open arrest for as long as it is open, calm everyone crime made hostile to that player (the robbed smith stands
//!   back once the guard has the thief).
//! - **Reports on a timer** ([`carry_reports`]): SCAFFOLD, runs only while `crime.report.walk` is off. A witness that is not
//!   the law delivers `crime.report.arrive_s` after the offence unless it died first ([`AiCannotReport`]), with nobody
//!   moving. Delete it with its tunable and the switch once the walk ([`crate::walk_report`]) has passed its look.
//! - Off: `crime.witness.enabled` (the game's assess reads it too). Chases are not saved: a load
//!   drops the directives they left on the saved stacks, and a guard notices again.

use std::collections::{BTreeMap, BTreeSet};
use std::f32::consts::TAU;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time};
use sf_ai::{AttackAnswer, AwarenessBand, DirectiveId, DirectiveKind, DirectiveSource, DirectiveSpec, HostileReason, ModernPolicy, PerceptTarget};
use sf_ai_bevy::{
    AiActor, AiAwareness, AiCannotReport, AiCombatConfig, AiDirectives, AiFleeRequest, AiFlightConfig, AiHostilities, AiPerceptClock,
    AiPerceptionSettings, AiSeeks, AttackAnswers,
};
use sf_ai_bevy::body::{AiHurry, AiStandBefore};
use sf_controller_bevy::{Dormant, Mover};
use sf_coords::WorldPos;
use sf_crime::{CrimeEffect, JurisdictionId, LawStance, Reaction, ReportEvent, ReportTarget};
use sf_ids::{ActorKey, PlayerId};
use sf_interaction_bevy::InteractionTick;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;
use sf_world::Location;

use crate::arrest::{ArrestRequest, CrimeArrests, LawQuery, ticks_of};
use crate::host::{CrimeHostSystems, CrimePlayer, CrimeView};
use crate::rest::{LawStage, ReportStage};
use crate::reports::{CrimeLaw, LawCommand, LawEffect, OffenceAssessed, ReportUpdate};
use crate::walk_report::{drop_saved, reports_walked};

/// The origin of a chase's directive.
pub const ORIGIN: &str = "crime.pursuit";

const fn gp<T: sf_tunables::Type>(d: Def<T>) -> Def<T> {
    d.source(Source::Guess).scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Live)
}

pub const ENABLED: Def<bool> = gp(def!(bool "crime.witness.enabled" = true)
    .help("People who see a crime react: reports, bounty, guards that come to arrest. Off: offences are only logged"));
pub const REACH_M: Def<f32> = gp(def!(float "crime.pursuit.reach_m" = 2.0)
    .range(1.0, 6.0)
    .unit(Unit::Meters)
    .help("A guard this close to a wanted player confronts them (OpenMW's AiPursue: 100 units, 1.4 m)"));
pub const SLACK_M: Def<f32> = gp(def!(float "crime.pursuit.slack_m" = 1.0)
    .range(0.0, 5.0)
    .unit(Unit::Meters)
    .help("A guard who stopped before a wanted player follows again once they are this much farther than its reach"));
pub const FACE_DEG: Def<f32> = gp(def!(float "crime.pursuit.face_deg" = 45.0)
    .range(5.0, 180.0)
    .unit(Unit::Degrees)
    .help("A guard who stopped before a wanted player speaks once it looks within this angle of them"));
pub const REPLAN_M: Def<f32> = gp(def!(float "crime.pursuit.replan_m" = 1.5)
    .range(0.5, 10.0)
    .unit(Unit::Meters)
    .help("A pursuing guard takes a new path when the player moved this far from the last goal"));
pub const GIVE_UP_S: Def<f32> = gp(def!(float "crime.pursuit.give_up_s" = 20.0)
    .range(2.0, 300.0)
    .unit(Unit::Seconds)
    .help("Sim seconds a pursuing guard goes on without seeing or hearing the player"));
pub const RETRY_S: Def<f32> = gp(def!(float "crime.pursuit.retry_s" = 5.0)
    .range(1.0, 60.0)
    .unit(Unit::Seconds)
    .help("Sim seconds before a guard confronts the same player again, and for a pursuit whose report charged nothing"));
pub const HURRY: Def<f32> = gp(def!(float "crime.pursuit.hurry" = 2.0)
    .range(1.0, 4.0)
    .help("A pursuing guard's speed as a multiple of its walk (OpenMW's AiPursue runs)"));
pub const REPORT_ARRIVE_S: Def<f32> = gp(def!(float "crime.report.arrive_s" = 20.0)
    .range(0.0, 600.0)
    .unit(Unit::Seconds)
    .help("While crime.report.walk is off: sim seconds after a crime until a witness who is no guard has told the law; killing it first stops the report"));
pub const LOOK_M: Def<f32> = gp(def!(float "crime.recognition.look_m" = 8.0)
    .range(0.0, 50.0)
    .unit(Unit::Meters)
    .help("A guard who sees a player this close knows them from a description; the described crimes are charged then. 0: never"));

/// The tunables of this module, bound by [`crate::CrimeHostPlugin`].
pub const PURSUIT_TUNABLES: &[&dyn AnyDef] = &[&ENABLED, &REACH_M, &SLACK_M, &FACE_DEG, &REPLAN_M, &GIVE_UP_S, &RETRY_S, &HURRY, &REPORT_ARRIVE_S, &LOOK_M];

/// The values of [`PURSUIT_TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct CrimePursuitSettings {
    pub enabled: bool,
    pub reach_m: f32,
    pub slack_m: f32,
    pub face_deg: f32,
    pub replan_m: f32,
    pub give_up_s: f32,
    pub retry_s: f32,
    pub hurry: f32,
    pub report_arrive_s: f32,
    pub look_m: f32,
}

impl Default for CrimePursuitSettings {
    fn default() -> Self {
        Self {
            enabled: ENABLED.default_value(),
            reach_m: REACH_M.default_value(),
            slack_m: SLACK_M.default_value(),
            face_deg: FACE_DEG.default_value(),
            replan_m: REPLAN_M.default_value(),
            give_up_s: GIVE_UP_S.default_value(),
            retry_s: RETRY_S.default_value(),
            hurry: HURRY.default_value(),
            report_arrive_s: REPORT_ARRIVE_S.default_value(),
            look_m: LOOK_M.default_value(),
        }
    }
}

/// Adds the systems (the witnesses' words too, [`crate::say`]) and binds [`PURSUIT_TUNABLES`]; without the AI's combat and sight only the reports move.
pub(crate) fn add(app: &mut App) {
    type P = CrimePursuitSettings;
    crate::say::add(app);
    app.init_resource::<P>()
        .init_resource::<CrimePursuits>()
        .add_systems(
            FixedUpdate,
            (apply_reactions, apply_law_fights, pursue)
                .chain()
                .in_set(LawStage)
                .after(CrimeHostSystems::Arrest)
                .before(CrimeHostSystems::Concern)
                .run_if(resource_exists::<AiHostilities>)
                .run_if(resource_exists::<AiPerceptClock>),
        )
        .add_systems(FixedUpdate, seek_wanted.in_set(LawStage).after(CrimeHostSystems::Arrest).before(CrimeHostSystems::Concern))
        .add_systems(
            FixedUpdate,
            carry_reports
                .in_set(ReportStage)
                .after(CrimeHostSystems::Assess)
                .before(CrimeHostSystems::Reports)
                .run_if(witnesses_on)
                .run_if(not(reports_walked)),
        );
    let _ = app.add_tunable(&ENABLED).bind_resource(|s: &mut P, v| s.enabled = v);
    let _ = app.add_tunable(&REACH_M).bind_resource(|s: &mut P, v| s.reach_m = v);
    let _ = app.add_tunable(&SLACK_M).bind_resource(|s: &mut P, v| s.slack_m = v);
    let _ = app.add_tunable(&FACE_DEG).bind_resource(|s: &mut P, v| s.face_deg = v);
    let _ = app.add_tunable(&REPLAN_M).bind_resource(|s: &mut P, v| s.replan_m = v);
    let _ = app.add_tunable(&GIVE_UP_S).bind_resource(|s: &mut P, v| s.give_up_s = v);
    let _ = app.add_tunable(&RETRY_S).bind_resource(|s: &mut P, v| s.retry_s = v);
    let _ = app.add_tunable(&HURRY).bind_resource(|s: &mut P, v| s.hurry = v);
    let _ = app.add_tunable(&REPORT_ARRIVE_S).bind_resource(|s: &mut P, v| s.report_arrive_s = v);
    let _ = app.add_tunable(&LOOK_M).bind_resource(|s: &mut P, v| s.look_m = v);
}

/// Whether witnesses react at all (`crime.witness.enabled`).
pub fn witnesses_on(s: Option<Res<CrimePursuitSettings>>) -> bool {
    s.is_some_and(|s| s.enabled)
}

/// An actor that enforces a jurisdiction (the game marks its guards).
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct LawEnforcer(pub JurisdictionId);

#[derive(Clone, Debug, PartialEq)]
struct Chase {
    player: PlayerId,
    started: u64,
    seen: u64,
    walk: Option<(DirectiveId, WorldPos)>,
    /// It stopped before the player.
    stands: bool,
}

/// Guards on their way, and whom crime made hostile (module docs).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct CrimePursuits {
    chases: BTreeMap<ActorKey, Chase>,
    not_before: BTreeMap<ActorKey, u64>,
    fights: BTreeSet<(ActorKey, PlayerId)>,
    /// A save was loaded: the stacks may hold the chases of its session.
    loaded: bool,
}

impl CrimePursuits {
    /// After a load: nobody chases yet, and what the loaded stacks still hold of a chase is dropped on the next tick.
    /// Who fights for the law is the save's ([`Self::restore`]), no longer the last game's.
    pub(crate) fn loaded(&mut self) {
        self.chases.clear();
        self.not_before.clear();
        self.fights.clear();
        self.loaded = true;
    }

    pub(crate) fn at_rest(&self) -> bool {
        self.chases.is_empty() && !self.loaded
    }

    #[must_use]
    pub fn chasing(&self, guard: ActorKey) -> Option<PlayerId> {
        self.chases.get(&guard).map(|c| c.player)
    }

    /// Whether crime (not the actor's own nature) made `actor` hostile to `player`.
    #[must_use]
    pub fn fights(&self, actor: ActorKey, player: PlayerId) -> bool {
        self.fights.contains(&(actor, player))
    }

    /// Who fights `player` for the law's sake, in key order (saved).
    pub(crate) fn fighters(&self, player: PlayerId) -> impl Iterator<Item = ActorKey> + '_ {
        self.fights.iter().filter(move |(_, who)| *who == player).map(|(actor, _)| *actor)
    }

    /// What [`Self::fighters`] saved: a pardon ends these fights too.
    pub(crate) fn restore(&mut self, player: PlayerId, fighters: Vec<ActorKey>) {
        self.fights.extend(fighters.into_iter().map(|actor| (actor, player)));
    }

    fn start(&mut self, guard: ActorKey, player: PlayerId, now: u64) {
        self.chases.entry(guard).or_insert(Chase { player, started: now, seen: now, walk: None, stands: false });
    }
}

fn target_of(view: &CrimeView, player: PlayerId) -> Option<PerceptTarget> {
    view.players.iter().find(|p| p.id == player).map(|p: &CrimePlayer| PerceptTarget::Player(p.key))
}

/// The hostility store with what an entry needs.
#[derive(bevy_ecs::system::SystemParam)]
pub struct Fights<'w> {
    book: ResMut<'w, AiHostilities>,
    clock: Res<'w, AiPerceptClock>,
    cfg: Res<'w, AiCombatConfig>,
}

impl Fights<'_> {
    /// `actor` fights `target` for a reason of its own (its nature, a script): not only as the answer to a blow.
    fn own_quarrel(&self, actor: ActorKey, target: PerceptTarget) -> bool {
        self.book.get(actor).and_then(|h| h.get(target)).is_some_and(|h| h.reason != HostileReason::Attacked)
    }

    fn add(&mut self, pursuits: &mut CrimePursuits, actor: ActorKey, player: PlayerId, target: PerceptTarget) {
        if !self.own_quarrel(actor, target) {
            let _ = self.book.entry(actor).add(target, HostileReason::Host, self.clock.clock(), &self.cfg.0);
            pursuits.fights.insert((actor, player));
        }
    }

    /// Ends every fight crime started with `player`.
    fn calm(&mut self, pursuits: &mut CrimePursuits, player: PlayerId, target: PerceptTarget) {
        for (actor, _) in pursuits.fights.iter().filter(|(_, who)| *who == player) {
            self.book.entry(*actor).drop_target(target);
        }
        pursuits.fights.retain(|(_, who)| *who != player);
    }
}

/// Fights and pursuits of this tick's assessed offences (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub fn apply_reactions(
    mut assessed: MessageReader<OffenceAssessed>,
    view: Res<CrimeView>,
    tick: Res<InteractionTick>,
    mut pursuits: ResMut<CrimePursuits>,
    mut fights: Fights,
    (answers, flight): (AttackAnswers, Res<AiFlightConfig>),
    actors: Query<(Entity, &AiActor, Has<LawEnforcer>)>,
    mut flee: MessageWriter<AiFleeRequest>,
) {
    for OffenceAssessed { attempt, assessment } in assessed.read() {
        let Some(target) = target_of(&view, attempt.offender) else { continue };
        // A struck victim fights back by itself (combat may answer the blow after this), whatever its reaction: that
        // fight is the crime's too.
        if let Some(victim) = attempt.victim
            && !fights.own_quarrel(victim, target)
        {
            pursuits.fights.insert((victim, attempt.offender));
        }
        for r in &assessment.per_witness {
            let body = || actors.iter().find(|(_, a, _)| a.0 == r.witness);
            let answer = match r.response.reaction {
                Reaction::Ignore => continue,
                Reaction::Pursue => {
                    pursuits.start(r.witness, attempt.offender, tick.0.0);
                    continue;
                }
                Reaction::Flee => AttackAnswer::Flee,
                Reaction::Fight if body().is_some_and(|(_, _, law)| law) => AttackAnswer::FightBack,
                Reaction::Fight => answers.of(r.witness).unwrap_or(AttackAnswer::FightBack),
            };
            match answer {
                AttackAnswer::FightBack => fights.add(&mut pursuits, r.witness, attempt.offender, target),
                AttackAnswer::Flee => {
                    if flight.enabled
                        && let Some((victim, ..)) = body()
                    {
                        flee.write(AiFleeRequest { victim, actor: r.witness, from: Some(target), at: Some(attempt.place.pos) });
                    }
                }
                AttackAnswer::Cower => {}
            }
        }
    }
}

/// A resisted arrest's fight, and the calm of a pardon and of an open arrest (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn apply_law_fights(
    mut effects: MessageReader<LawEffect>,
    view: Res<CrimeView>,
    arrests: Res<CrimeArrests>,
    mut pursuits: ResMut<CrimePursuits>,
    mut fights: Fights,
) {
    for p in view.players.iter().filter(|p| arrests.session(p.id).is_some()) {
        if pursuits.fights.iter().any(|(_, who)| *who == p.id) {
            fights.calm(&mut pursuits, p.id, PerceptTarget::Player(p.key));
        }
    }
    for LawEffect(e) in effects.read() {
        match e {
            CrimeEffect::GuardFights { guard, player } => {
                if let Some(target) = target_of(&view, *player) {
                    fights.add(&mut pursuits, *guard, *player, target);
                }
            }
            CrimeEffect::Pardon(p) => {
                let Some(target) = target_of(&view, p.player) else { continue };
                fights.calm(&mut pursuits, p.player, target);
            }
            _ => {}
        }
    }
}

/// What a guard decides from.
#[derive(bevy_ecs::system::SystemParam)]
pub struct PursuitIn<'w> {
    settings: Res<'w, CrimePursuitSettings>,
    law: LawQuery<'w>,
    arrests: Res<'w, CrimeArrests>,
    view: Res<'w, CrimeView>,
    tick: Res<'w, InteractionTick>,
    fixed: Option<Res<'w, Time<Fixed>>>,
}

/// Each enforcer looks for the players its law wants (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn seek_wanted(
    q: PursuitIn,
    perception: Option<Res<AiPerceptionSettings>>,
    mut commands: Commands,
    guards: Query<(Entity, &AiActor, &LawEnforcer, Option<&AiSeeks>), Without<Dormant>>,
) {
    let on = q.settings.enabled && perception.is_none_or(|p| p.awareness.sought_alertness > 1.0);
    for (entity, actor, law, seeks) in &guards {
        let wanted = q.view.players.iter().filter(|p| {
            on && !matches!(q.law.stance(p.id, actor.0, &law.0, true), LawStance::Ignore)
        });
        let others = seeks.into_iter().flat_map(|s| &s.0).filter(|t| !matches!(t, PerceptTarget::Player(_))).copied();
        let list: Vec<PerceptTarget> = others.chain(wanted.map(|p| PerceptTarget::Player(p.key))).collect();
        if seeks.map_or(&[][..], |s| &s.0) == list.as_slice() {
            continue;
        }
        if list.is_empty() {
            commands.entity(entity).try_remove::<AiSeeks>();
        } else {
            commands.entity(entity).try_insert(AiSeeks(list));
        }
    }
}

/// Notice, walk up, confront (module docs).
#[allow(clippy::needless_pass_by_value, clippy::type_complexity, clippy::too_many_arguments, clippy::too_many_lines)] // system parameters
pub fn pursue(
    q: PursuitIn,
    mut commands: Commands,
    guards: Query<(Entity, &AiActor, &LawEnforcer, &Mover, &AiAwareness, Has<AiHurry>, Option<&AiStandBefore>), (Without<Dormant>, Without<AiCannotReport>)>,
    enforcers: Query<(&AiActor, &LawEnforcer), (Without<Dormant>, Without<AiCannotReport>)>,
    mut pursuits: ResMut<CrimePursuits>,
    mut fights: Fights,
    mut stacks: Option<ResMut<AiDirectives>>,
    mut requests: MessageWriter<ArrestRequest>,
    mut law_commands: MessageWriter<LawCommand>,
) {
    let now = q.tick.0.0;
    let ticks = |s: f32| ticks_of(s, q.fixed.as_deref());
    let pursuits = &mut *pursuits;
    if std::mem::take(&mut pursuits.loaded)
        && let Some(stacks) = stacks.as_mut()
    {
        drop_saved(stacks, ORIGIN);
    }
    let mut asked: BTreeSet<PlayerId> = BTreeSet::new();
    let mut known: BTreeSet<(PlayerId, JurisdictionId)> = BTreeSet::new();
    let mut kept: BTreeSet<ActorKey> = BTreeSet::new();
    // A resisted arrest or an attacked guard: the others of that law fight too, nobody opens a talk mid-fight.
    // Who fights already has no `Mover` any more, so not `guards`.
    let brawls: Vec<(JurisdictionId, PlayerId)> = q
        .view
        .players
        .iter()
        .flat_map(|p| enforcers.iter().map(move |g| (g, p)))
        .filter(|((a, _), p)| fights.book.hostile(a.0, PerceptTarget::Player(p.key)))
        .map(|((_, law), p)| (law.0.clone(), p.id))
        .collect();
    for (entity, actor, law, mover, meter, hurried, before) in &guards {
        let guard = actor.0;
        let mut stand = None;
        for p in q.view.players.iter().filter(|_| q.settings.enabled) {
            let target = PerceptTarget::Player(p.key);
            if fights.book.hostile(guard, target) {
                continue;
            }
            let band = meter.0.band(target);
            let sees = band == AwarenessBand::Alerted;
            let off = mover.loco.position.delta_f32(p.place.pos).length();
            if sees && off <= q.settings.look_m && q.law.described(p.id, &law.0) && known.insert((p.id, law.0.clone())) {
                law_commands.write(LawCommand::Identify { player: p.id, jurisdiction: law.0.clone() });
            }
            let stance = q.law.stance(p.id, guard, &law.0, true);
            let wanted = matches!(stance, LawStance::Warn | LawStance::Arrest | LawStance::Pursue);
            let brawl = wanted && stance != LawStance::Warn && brawls.iter().any(|(j, who)| *j == law.0 && *who == p.id);
            if sees && (stance == LawStance::Attack || brawl) {
                fights.add(pursuits, guard, p.id, target);
                continue;
            }
            let free = q.arrests.session(p.id).is_none() && pursuits.not_before.get(&guard).is_none_or(|t| now >= *t);
            if sees && wanted && free {
                pursuits.start(guard, p.id, now);
            }
            let Some(chase) = pursuits.chases.get_mut(&guard).filter(|c| c.player == p.id) else { continue };
            if band >= AwarenessBand::Searching {
                chase.seen = now;
            }
            let innocent = !wanted && now > chase.started + ticks(q.settings.retry_s);
            if !free || innocent || now > chase.seen + ticks(q.settings.give_up_s) {
                continue;
            }
            let reach = q.settings.reach_m + if chase.stands { q.settings.slack_m } else { 0.0 };
            chase.stands = wanted && off <= reach && (sees || (chase.stands && band >= AwarenessBand::Searching));
            let faces = sf_ai::yaw_toward(mover.loco.position, p.place.pos)
                .is_none_or(|to| {
                    let off = (to - mover.loco.motion.yaw).rem_euclid(TAU);
                    off.min(TAU - off) <= q.settings.face_deg.to_radians()
                });
            if chase.stands && sees && faces {
                let (player, jurisdiction) = (p.id, law.0.clone());
                if stance != LawStance::Warn {
                    if asked.insert(player) {
                        requests.write(ArrestRequest::Confront { player, guard, jurisdiction });
                    }
                    pursuits.not_before.insert(guard, now + ticks(q.settings.retry_s));
                    continue;
                }
                if q.arrests.warning(guard, player).is_none() {
                    requests.write(ArrestRequest::Warn { player, guard, jurisdiction });
                }
            }
            kept.insert(guard);
            stand = stand.or_else(|| chase.stands.then_some(AiStandBefore(p.place.pos)));
            if !hurried {
                commands.entity(entity).try_insert(AiHurry(q.settings.hurry));
            }
            let stack = stacks.as_mut().and_then(|s| s.get_mut(guard));
            let (Some(stack), Some(space)) = (stack, p.place.worldspace.clone()) else { continue };
            let stale = chase.walk.is_none_or(|(id, at)| {
                stack.get(id).is_none() || at.delta_f32(p.place.pos).length() > q.settings.replan_m
            });
            if stale {
                let clock = stack.clock();
                let mut events = Vec::new();
                if let Some((old, _)) = chase.walk {
                    stack.cancel(old, clock, &ModernPolicy, &mut events);
                }
                let to = DirectiveKind::Investigate(Location::new(space, p.place.pos));
                let id = stack.push(DirectiveSpec::new(to, DirectiveSource::Reaction).origin(ORIGIN), clock, &ModernPolicy, &mut events);
                chase.walk = Some((id, p.place.pos));
            }
        }
        match stand {
            Some(at) if before != Some(&at) => {
                commands.entity(entity).try_insert(at);
            }
            None if before.is_some() => {
                commands.entity(entity).try_remove::<AiStandBefore>();
            }
            _ => {}
        }
        if hurried && !kept.contains(&guard) {
            commands.entity(entity).try_remove::<AiHurry>();
        }
    }
    // Whoever stopped (gave up, confronted, fights, died, streamed out) goes back to its routine.
    pursuits.chases.retain(|guard, chase| {
        if kept.contains(guard) {
            return true;
        }
        if let (Some((id, _)), Some(stack)) = (chase.walk, stacks.as_mut().and_then(|s| s.get_mut(*guard))) {
            let clock = stack.clock();
            stack.cancel(id, clock, &ModernPolicy, &mut Vec::new());
        }
        false
    });
}

/// SCAFFOLD (module docs): the reports of witnesses that are not the law themselves, delivered by the clock. A walk that
/// was switched off on its way arrives by it too.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn carry_reports(
    settings: Res<CrimePursuitSettings>,
    law: Res<CrimeLaw>,
    tick: Res<InteractionTick>,
    fixed: Option<Res<Time<Fixed>>>,
    silenced: Query<&AiActor, With<AiCannotReport>>,
    mut updates: MessageWriter<ReportUpdate>,
) {
    let arrive = ticks_of(settings.report_arrive_s, fixed.as_deref());
    for r in law.reports().filter(|r| !r.state.is_settled()) {
        let guard = match r.target {
            ReportTarget::Guard(g) if g == r.reporter => continue,
            ReportTarget::Guard(g) => g,
            ReportTarget::Post(_) => r.reporter,
        };
        if silenced.iter().any(|a| a.0 == r.reporter) {
            updates.write(ReportUpdate { report: r.id, event: ReportEvent::ReporterDied });
        } else if tick.0.0 >= r.born + arrive {
            updates.write(ReportUpdate { report: r.id, event: ReportEvent::Arrived { guard } });
        }
    }
}
