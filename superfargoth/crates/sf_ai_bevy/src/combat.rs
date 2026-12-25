//! Hostility in the app (`AI15a2`; ai-combat.md "Hostility"): who each actor fights and why, fed by the hits it
//! takes, forgotten on the perception clock, saved with the AI section. Nothing here fights yet: the combat drive
//! and its HTN root read [`AiHostilities`] (`AI15b`), the fighter glue presses combat's buttons (`AI15c`).
//!
//! - **Hits** ([`answer_hits`], [`AiCombatSystems`], after [`AiPerceptionSystems::Damage`]): each [`AiDamaged`]
//!   is answered by the victim's temperament through the `attacked` concern row ([`sf_ai::answer_attack`]):
//!   fight back adds or refreshes an `Attacked` hostile (threat += [`AiDamaged::harm`]); flee writes an
//!   [`AiFleeRequest`] ([`crate::flight`] runs it); cower adds nothing (the damage already raised awareness).
//!   A hit from no known source (a trap) makes no one hostile.
//! - **Forgetting** ([`tick_hostilities`]): a hostile the actor's meter placed again (sight, a revealing noise,
//!   another hit) is seen; threat halves every `ai.combat.threat_half_s`; one unplaced for `ai.combat.forget_s`
//!   is dropped. Actors without a body (tier 0) keep their list and its clock runs.
//! - **Concern**: sight and footsteps of a hostile target climb to Alerted ([`crate::concerned`], `MA4g`).
//! - **Store**: by actor key, as [`crate::AiDirectives`], so a hostile NPC that streams out and back is still
//!   hostile; [`crate::ai_save`] / [`crate::ai_load`] carry it (`sf/ai` v6). A load rebases the clock readings
//!   ([`sf_ai::Hostilities::rebase`]: the perception clock is per session).
//! - **The fight** (`AI15b`, [`decide_combat`]): each actor with a hostile it can engage (band Searching or Alerted)
//!   scores it ([`sf_ai::choose_target`], every `ai.combat.retarget_s` or at once when the target is gone), fills the
//!   combat drive's inputs and runs the drive arbiter over [`crate::AiDrives`] (the directive and notice drives
//!   score too). While `combat` wins the actor carries [`AiCombat`] (target, method, its last known position, the
//!   ring radius) and [`AiPin`]`(Pin::Combat)`; the host's movement acts it out (walkers: `mw_walkers_bevy::reaction`;
//!   fighters: `AI15c`). The first engage of a fight cues [`crate::barks::ATTACK`] at `Combat` urgency. When the
//!   drive drops (target forgotten or fallen ([`Fallen`]), band fallen below Searching) both are removed and the host gives the actor back to
//!   its routine.
//! - **Tunables** (`ai.combat.*`, [`COMBAT_TUNABLES`]): bound to [`AiCombatConfig`] by [`crate::AiConcernPlugin`].
//!   The ring and alert values (`ai.ring.*`, `shout_m`) are declared by the rows that read them (`AI36`).

use std::collections::BTreeMap;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use sf_ai::{
    ActorKey, ArbiterState, AttackAnswer, CombatConfig, CombatMethod, CombatTarget, Hostilities, PerceptClock, PerceptTarget, Pin,
    TargetCandidate, answer_attack, arbitrate, choose_target, combat_method, engageable, target_score,
};
use sf_combat_bevy::Combatant;
use sf_controller_bevy::Dormant;
use sf_coords::WorldPos;
use sf_rpg::rules::DialogueTick;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;

use crate::body::AiBody;
use crate::alloc::AiPin;
use crate::chase::AiChase;
use crate::barks::{ATTACK, BarkCue, BarkUrgency, cue};
use crate::damage::source_target;
use crate::discovery::AiDrives;
use crate::discovery::AiRelations;
use crate::perception::{AiAwareness, Perceivable};
use crate::rest::{CombatStage, combat_awake};
use crate::sight::{AiPerceptClock, AiPerceptionSystems};
use crate::{AiActor, AiConcernFeeds, AiConcernRules, AiDamaged, AiDirectives};

/// The concern kind a hit raises for its victim (shipped in `superfargoth/base/framework/records/sf_ai_concerns.ron`).
// tunables: const (a record id, not a trade-off)
pub const ATTACKED_KIND: &str = "attacked";

pub const MAX_HOSTILE: Def<u32> = def!(count "ai.combat.max_hostile" = 8)
    .range(1, 32)
    .unit(Unit::Count)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Hostile targets an NPC keeps at most; past it the weakest (least threat, longest unseen) is dropped");
pub const FORGET_S: Def<f32> = def!(float "ai.combat.forget_s" = 60.0)
    .range(5.0, 600.0)
    .unit(Unit::Seconds)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Seconds a hostile target can stay unseen and unheard before the NPC forgets the fight");
pub const THREAT_HALF_S: Def<f32> = def!(float "ai.combat.threat_half_s" = 20.0)
    .range(1.0, 300.0)
    .unit(Unit::Seconds)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Half-life of the threat a hostile built by hurting the NPC (its share of the NPC's max health)");
pub const THREAT_W: Def<f32> = def!(float "ai.combat.threat_w" = 0.5)
    .range(0.0, 1.0)
    .unit(Unit::None)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Weight of threat in the target score (0: distance and reach alone pick the target)");
pub const TARGET_MAX_M: Def<f32> = def!(float "ai.combat.target_max_m" = 40.0)
    .range(5.0, 200.0)
    .unit(Unit::Meters)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Distance where the target score's distance term reaches its floor");
pub const DIST_FLOOR: Def<f32> = def!(float "ai.combat.dist_floor" = 0.2)
    .range(0.0, 1.0)
    .unit(Unit::None)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("The target score's distance term at ai.combat.target_max_m and beyond");
pub const UNREACHABLE_MUL: Def<f32> = def!(float "ai.combat.unreachable_mul" = 0.3)
    .range(0.0, 1.0)
    .unit(Unit::None)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Target score factor for a hostile the NPC has no path to");
pub const KEEP_BONUS: Def<f32> = def!(float "ai.combat.keep_bonus" = 0.25)
    .range(0.0, 2.0)
    .unit(Unit::None)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Target score bonus of the current target (stickiness)");
pub const SWITCH_MARGIN: Def<f32> = def!(float "ai.combat.switch_margin" = 0.15)
    .range(0.0, 1.0)
    .unit(Unit::None)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("A new target's score must beat the current target's by this to take its place");

pub const RETARGET_S: Def<f32> = def!(float "ai.combat.retarget_s" = 1.0)
    .range(0.1, 10.0)
    .unit(Unit::Seconds)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Seconds between target re-scores in a fight (a lost or dropped target re-scores at once)");
pub const ENGAGE_M: Def<f32> = def!(float "ai.combat.engage_m" = 1.0)
    .range(0.0, 5.0)
    .unit(Unit::Meters)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Ring radius past the NPC's weapon reach: farther it approaches, inside it stands and fights");
pub const REPOSITION_WAIT_S: Def<f32> = def!(float "ai.combat.reposition_wait_s" = 3.0)
    .range(0.5, 20.0)
    .unit(Unit::Seconds)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Seconds an NPC waits facing a target it found no path to before trying again");
pub const CHASE_REPLAN_M: Def<f32> = def!(float "ai.combat.chase_replan_m" = 1.0)
    .range(0.25, 10.0)
    .unit(Unit::Meters)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("How far the target moves before an approaching NPC plans its path again");
pub const CHASE_LOOK_S: Def<f32> = def!(float "ai.combat.chase_look_s" = 0.25)
    .range(0.05, 2.0)
    .unit(Unit::Seconds)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("How often a fighter looks whether it can walk straight to its target or must follow a path");
pub const UNREACHABLE_BACK_M: Def<f32> = def!(float "ai.combat.unreachable_back_m" = 12.0)
    .range(2.0, 60.0)
    .unit(Unit::Meters)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("How far a fighter goes from a target it has no way to, before it stands and waits");

/// The hostility, target-choice and approach tunables (`ai.combat.*`), bound by [`crate::AiConcernPlugin`].
pub const COMBAT_TUNABLES: &[&dyn AnyDef] = &[
    &MAX_HOSTILE,
    &FORGET_S,
    &THREAT_HALF_S,
    &THREAT_W,
    &TARGET_MAX_M,
    &DIST_FLOOR,
    &UNREACHABLE_MUL,
    &KEEP_BONUS,
    &SWITCH_MARGIN,
    &RETARGET_S,
    &ENGAGE_M,
    &REPOSITION_WAIT_S,
    &CHASE_REPLAN_M,
    &CHASE_LOOK_S,
    &UNREACHABLE_BACK_M,
];

/// The combat core's values ([`CombatConfig`]), from the tunables store.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct AiCombatConfig(pub CombatConfig);

/// Every actor's hostilities by key (module docs).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct AiHostilities(BTreeMap<ActorKey, Hostilities>);

impl AiHostilities {
    /// `actor`'s list, if it is hostile to anyone.
    #[must_use]
    pub fn get(&self, actor: ActorKey) -> Option<&Hostilities> {
        self.0.get(&actor)
    }

    /// `actor`'s list, made if absent (an empty one is dropped on the next tick).
    pub fn entry(&mut self, actor: ActorKey) -> &mut Hostilities {
        self.0.entry(actor).or_default()
    }

    /// Whether `actor` is hostile to `target`.
    #[must_use]
    pub fn hostile(&self, actor: ActorKey, target: PerceptTarget) -> bool {
        self.get(actor).is_some_and(|h| h.get(target).is_some())
    }

    /// Drops `actor`'s list (it was deleted from the world, not unloaded).
    pub fn remove(&mut self, actor: ActorKey) -> Option<Hostilities> {
        self.0.remove(&actor)
    }

    /// Every non-empty list, in key order.
    pub fn iter(&self) -> impl Iterator<Item = (ActorKey, &Hostilities)> {
        self.0.iter().filter(|(_, h)| !h.is_empty()).map(|(k, h)| (*k, h))
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.values().all(Hostilities::is_empty)
    }

    /// The actors somebody is hostile to (players left out), one entry per hostility.
    pub(crate) fn actor_targets(&self) -> impl Iterator<Item = ActorKey> + '_ {
        self.0.values().flat_map(Hostilities::iter).filter_map(|h| if let PerceptTarget::Actor(a) = h.target { Some(a) } else { None })
    }

    /// Whether there is no list at all, not even an empty one the next tick drops.
    pub(crate) fn no_lists(&self) -> bool {
        self.0.is_empty()
    }

    /// Replaces every list with a loaded section's, rebased to `now_tick` (module docs).
    pub fn restore<'a>(&mut self, saved: impl IntoIterator<Item = (ActorKey, &'a Hostilities)>, now_tick: u64) {
        self.0.clear();
        for (actor, h) in saved {
            let mut h = h.clone();
            h.rebase(now_tick);
            self.0.insert(actor, h);
        }
    }
}

/// A victim chose to get away from a hit (its temperament answered Flee), or the host has its own reason to run:
/// [`crate::flight`] starts from it.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct AiFleeRequest {
    pub victim: Entity,
    pub actor: ActorKey,
    /// Who hit it, when known.
    pub from: Option<PerceptTarget>,
    /// Where the threat was, for an actor that has not placed it itself (its own awareness counts first).
    pub at: Option<WorldPos>,
}

/// An actor's fight while the combat drive wins (module docs); the host's movement reads it.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct AiCombat {
    pub target: CombatTarget,
    pub method: CombatMethod,
    /// The target's last known position (its feet).
    pub goal: WorldPos,
    /// Stand within this of `goal` (m): the actor's reach plus `ai.combat.engage_m`.
    pub ring_m: f32,
    /// The fight's attack bark was cued.
    pub barked: bool,
}

/// How far the actor's weapon reaches (m), written by the host (a walker without one: 0).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct AiCombatReach(pub f32);

/// The drive arbiter's memory and the next re-score for one actor in a fight (per-tick state, not saved: a load
/// re-scores at once).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct AiCombatDrive {
    pub arbiter: ArbiterState,
    pub next_retarget_tick: u64,
}

/// The hostility step on `FixedUpdate`, after [`AiPerceptionSystems::Damage`] (this tick's hits are perceived).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AiCombatSystems;

/// Adds the store, the steps and the tunables (called by [`crate::AiConcernPlugin`], which needs the sight plugin).
pub(crate) fn add(app: &mut App) {
    type C = AiCombatConfig;
    app.init_resource::<AiCombatConfig>()
        .init_resource::<AiHostilities>()
        .add_message::<AiFleeRequest>()
        .configure_sets(FixedUpdate, AiCombatSystems.in_set(crate::AiThinkSystems).after(AiPerceptionSystems::Damage))
        .configure_sets(FixedUpdate, CombatStage.in_set(AiCombatSystems).run_if(combat_awake))
        .add_systems(FixedUpdate, (answer_hits, tick_hostilities, decide_combat).chain().in_set(CombatStage));
    let _ = app.add_tunable(&MAX_HOSTILE).bind_resource(|c: &mut C, v| c.0.max_hostile = v);
    let _ = app.add_tunable(&FORGET_S).bind_resource(|c: &mut C, v| c.0.forget_s = v);
    let _ = app.add_tunable(&THREAT_HALF_S).bind_resource(|c: &mut C, v| c.0.threat_half_s = v);
    let _ = app.add_tunable(&THREAT_W).bind_resource(|c: &mut C, v| c.0.threat_w = v);
    let _ = app.add_tunable(&TARGET_MAX_M).bind_resource(|c: &mut C, v| c.0.target_max_m = v);
    let _ = app.add_tunable(&DIST_FLOOR).bind_resource(|c: &mut C, v| c.0.dist_floor = v);
    let _ = app.add_tunable(&UNREACHABLE_MUL).bind_resource(|c: &mut C, v| c.0.unreachable_mul = v);
    let _ = app.add_tunable(&KEEP_BONUS).bind_resource(|c: &mut C, v| c.0.keep_bonus = v);
    let _ = app.add_tunable(&SWITCH_MARGIN).bind_resource(|c: &mut C, v| c.0.switch_margin = v);
    let _ = app.add_tunable(&RETARGET_S).bind_resource(|c: &mut C, v| c.0.retarget_s = v);
    let _ = app.add_tunable(&ENGAGE_M).bind_resource(|c: &mut C, v| c.0.engage_m = v);
    let _ = app.add_tunable(&REPOSITION_WAIT_S).bind_resource(|c: &mut C, v| c.0.reposition_wait_s = v);
    let _ = app.add_tunable(&CHASE_REPLAN_M).bind_resource(|c: &mut C, v| c.0.chase_replan_m = v);
    let _ = app.add_tunable(&CHASE_LOOK_S).bind_resource(|c: &mut C, v| c.0.chase_look_s = v);
    let _ = app.add_tunable(&UNREACHABLE_BACK_M).bind_resource(|c: &mut C, v| c.0.unreachable_back_m = v);
}

/// How an actor answers violence, for a host with its own reason to ask (a witnessed crime): what [`answer_hits`] does.
#[derive(bevy_ecs::system::SystemParam)]
pub struct AttackAnswers<'w> {
    feeds: Res<'w, AiConcernFeeds>,
    rules: Res<'w, AiConcernRules>,
    relations: Res<'w, AiRelations>,
}

impl AttackAnswers<'_> {
    /// `None`: the rules have no row for an attack.
    #[must_use]
    pub fn of(&self, actor: ActorKey) -> Option<AttackAnswer> {
        let attacked = self.feeds.table.kind(ATTACKED_KIND)?;
        Some(answer_attack(&self.rules.0, attacked, self.relations.0.temperament(actor)))
    }
}

/// This tick's hits, answered by each victim's temperament (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
pub fn answer_hits(
    cfg: Res<AiCombatConfig>,
    clock: Res<AiPerceptClock>,
    answers: AttackAnswers,
    mut damaged: MessageReader<AiDamaged>,
    victims: Query<&AiActor, With<AiAwareness>>,
    sources: Query<(Option<&Perceivable>, Option<&AiActor>)>,
    mut book: ResMut<AiHostilities>,
    mut flee: MessageWriter<AiFleeRequest>,
) {
    let now = clock.clock();
    for d in damaged.read() {
        let Ok(actor) = victims.get(d.victim) else { continue };
        let from = d.by.filter(|&by| by != d.victim).and_then(|by| sources.get(by).ok()).and_then(|(p, a)| source_target(p, a));
        match answers.of(actor.0) {
            Some(AttackAnswer::FightBack) => {
                if let Some(from) = from {
                    book.entry(actor.0).hit(from, d.harm, now, &cfg.0);
                }
            }
            Some(AttackAnswer::Flee) => {
                flee.write(AiFleeRequest { victim: d.victim, actor: actor.0, from, at: None });
            }
            Some(AttackAnswer::Cower) | None => {}
        }
    }
}

/// Seen hostiles refreshed from the meters, then threat decay and forgetting (module docs).
#[allow(clippy::needless_pass_by_value)]
pub fn tick_hostilities(
    cfg: Res<AiCombatConfig>,
    clock: Res<AiPerceptClock>,
    meters: Query<(&AiActor, &AiAwareness)>,
    mut book: ResMut<AiHostilities>,
) {
    if book.0.is_empty() {
        return;
    }
    let now = clock.clock();
    for (actor, meter) in &meters {
        let Some(h) = book.0.get_mut(&actor.0) else { continue };
        for a in meter.0.entries() {
            h.seen(a.target, PerceptClock::new(a.last_seen.tick, now.tick_s));
        }
    }
    for h in book.0.values_mut() {
        let _ = h.tick(now, &cfg.0);
    }
    book.0.retain(|_, h| !h.is_empty());
}

/// Who has fallen, by the target perception knows it as (BG-323): nobody turns hostile to a dead body or goes on fighting it.
#[derive(bevy_ecs::system::SystemParam)]
pub struct Fallen<'w, 's> {
    bodies: Query<'w, 's, (&'static Combatant, Option<&'static Perceivable>, Option<&'static AiActor>)>,
}

impl Fallen<'_, '_> {
    /// The fallen targets now, few at any time.
    #[must_use]
    pub fn targets(&self) -> Vec<PerceptTarget> {
        self.bodies.iter().filter(|(c, ..)| c.fighter.dead()).filter_map(|(_, p, a)| source_target(p, a)).collect()
    }
}

/// Target, drive and method for every actor with an engageable hostile (module docs).
#[allow(clippy::needless_pass_by_value, clippy::type_complexity, clippy::too_many_arguments)]
pub fn decide_combat(
    cfg: Res<AiCombatConfig>,
    clock: Res<AiPerceptClock>,
    drives: Res<AiDrives>,
    book: Res<AiHostilities>,
    directives: Option<Res<AiDirectives>>,
    tick: Option<Res<DialogueTick>>,
    mut actors: Query<
        (
            Entity,
            &AiActor,
            &AiAwareness,
            AiBody,
            Option<&AiCombatReach>,
            Option<&mut AiCombat>,
            Option<&mut AiCombatDrive>,
            Option<&AiPin>,
            Option<&crate::AiFlight>,
        ),
        Without<Dormant>,
    >,
    chases: Query<&AiChase>,
    fallen: Fallen,
    mut cues: MessageWriter<BarkCue>,
    mut commands: Commands,
    mut values: Local<Vec<f32>>,
) {
    let cfg = &cfg.0;
    let now = clock.clock();
    let retarget_ticks = ticks(cfg.retarget_s, now.tick_s);
    let fallen = if book.is_empty() { Vec::new() } else { fallen.targets() };
    for (entity, actor, meter, body, reach, mut fight, mut drive, pin, flight) in &mut actors {
        let key = actor.0;
        let hostile = book.get(key);
        if hostile.is_none() && fight.is_none() {
            continue;
        }
        let feet = crate::body::loco(body).position;
        let chase = chases.get(entity).ok();
        let candidates: Vec<TargetCandidate> = hostile
            .into_iter()
            .flat_map(Hostilities::iter)
            .filter(|h| !fallen.contains(&h.target))
            .filter_map(|h| {
                let a = meter.0.get(h.target).filter(|a| engageable(a.band))?;
                // Only a target it went for and found no way to is out of reach: nobody asks for a path per candidate.
                let reachable = !chase.is_some_and(|c| c.found_no_way(h.target, a.last_seen.pos, now.tick, cfg.chase_replan_m));
                Some(TargetCandidate { target: h.target, dist_m: feet.delta_f32(a.last_seen.pos).length(), reachable, threat: h.threat })
            })
            .collect();
        let current = fight.as_ref().map(|f| f.target).filter(|t| candidates.iter().any(|c| c.target == t.target));
        let state = drive.as_deref().copied().unwrap_or_default();
        let target = if current.is_none() || now.tick >= state.next_retarget_tick {
            choose_target(&candidates, current, now.tick, cfg)
        } else {
            current
        };
        let score = target
            .and_then(|t| candidates.iter().find(|c| c.target == t.target).map(|c| target_score(c, current.is_some_and(|k| k.target == t.target), cfg)))
            .unwrap_or(0.0);
        // One running away fights nobody, whoever it is still hostile to.
        let fleeing = flight.is_some_and(|f| !f.over);
        let won = drives.drives.as_ref().zip(drives.combat()).filter(|_| !fleeing).is_some_and(|(set, combat)| {
            let has_directive = directives.as_ref().and_then(|d| d.get(key)).is_some_and(|s| s.top().is_some());
            drives.inputs.fill(&mut values, has_directive, None);
            // tunables: const (willing 1 and no flee until the morale ladder, AI37a; a flight never gets here)
            drives.combat_inputs.fill(&mut values, score, 1.0, 0.0);
            let a = arbitrate(set, &values, &state.arbiter, now.tick, None);
            let next = AiCombatDrive {
                arbiter: a.state,
                next_retarget_tick: if target == current && now.tick < state.next_retarget_tick { state.next_retarget_tick } else { now.tick + retarget_ticks },
            };
            match drive.as_deref_mut() {
                Some(d) => *d = next,
                None => {
                    commands.entity(entity).insert(next);
                }
            }
            a.drive == Some(combat)
        });
        let Some(target) = target.filter(|_| won) else {
            if fight.is_some() {
                commands.entity(entity).remove::<(AiCombat, AiCombatDrive)>();
                if pin.is_some_and(|p| p.0 == Pin::Combat) {
                    commands.entity(entity).remove::<AiPin>();
                }
            }
            continue;
        };
        let a = meter.0.get(target.target).expect("a chosen target is a candidate, so the meter holds it");
        let method = combat_method(a.band);
        let ring_m = reach.map_or(0.0, |r| r.0.max(0.0)) + cfg.engage_m.max(0.0);
        // One attack bark per fight, whichever target it moves to.
        let barked = fight.as_ref().is_some_and(|f| f.barked);
        let mut next = AiCombat { target, method, goal: a.last_seen.pos, ring_m, barked };
        if method == CombatMethod::Engage && !next.barked {
            cues.write(cue(key, ATTACK, BarkUrgency::Combat, None, tick.as_deref().copied().unwrap_or_default()));
            next.barked = true;
        }
        match fight.as_deref_mut() {
            Some(f) => {
                if *f != next {
                    *f = next;
                }
            }
            None => {
                commands.entity(entity).insert(next);
            }
        }
        if pin.is_none() {
            commands.entity(entity).insert(AiPin(Pin::Combat));
        }
    }
}

/// `s` seconds in perception ticks (at least 1).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a few seconds at a fixed rate
pub(crate) fn ticks(s: f32, tick_s: f32) -> u64 {
    if tick_s > 0.0 && s.is_finite() { ((s / tick_s).ceil() as u64).max(1) } else { 1 }
}
