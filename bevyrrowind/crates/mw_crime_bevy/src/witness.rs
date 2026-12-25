//! Morrowind's crimes in front of people (`LW9` game assess; crime-adapter.md "`commitCrime`", "`reportCrime`").
//!
//! - **Who** ([`mark_people`], [`silence_dead`]): each spawned NPC gets [`MwPerson`] (record `Alarm`, class `guard`); a guard
//!   also `LawEnforcer` of its jurisdiction (`MwJurisdictionMap::of_law`); the dead report nothing (`AiCannotReport`).
//! - **Violence** ([`file_violence`]): a player's harm to an NPC (`AiDamaged`, blow or spell) files one assault per fight,
//!   none when the NPC was hostile first (`actorAttacked`, MM 1509-1568); its death after that player's last blow files a
//!   murder when it was assaulted, or when crime itself made it hostile (`actorKilled`, MM 1570-1601). Each player answers
//!   for their own blows: who struck is the body's `Perceivable` target, the key others know it by.
//! - **Assess** ([`assess_offences`]): `AiWitnesses` and `mw_assess` turn each `OffenceAttempted` into `OffenceAssessed`, with
//!   one `crime: assessed ...` line. Seeing the act itself alerts, so a seer's recognition reads the band `Alerted`.
//!   A witness tells the nearest guard who is awake in the same worldspace (each has its own origin: distances across them
//!   mean nothing), else the word gets out from the place (`ReportTarget::Post`).
//! - **The walk to the guard** is the framework's (`sf_crime_bevy::walk_report`). It gets everybody's worldspace
//!   ([`mirror_space`]) and an interior's doors ([`mirror_exits`]: with no guard inside, a witness who reaches one gets the
//!   word out); one knocked to the ground tells nobody ([`silence_downed`]). Off until its look has passed
//!   (`crime.report.walk`): then the report arrives by the clock, also from one who was knocked down. One `crime: report ...` line per step.
//! - **Feedback** ([`tell_bounty`]): a toast when a crime reaches the law.
//! - Not applied yet: disposition changes, the `thief` / `intruder` barks, flight. MM = `mechanicsmanagerimp.cpp`, `ca5e2576`.

use std::collections::{BTreeMap, BTreeSet};

use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use mw_ai::settings::aggro_distance_units;
use mw_crime::{MwOffence, MwReactionRules, MwReportRules, MwVictim, MwWitnessStats, clean, mw_assess};
use mw_game_core::player::{HOST_KEY, PlayerBody, PlayerCharacter};
use mw_walkers_bevy::fight_sight::FightSetting;
use mw_walkers_bevy::physics::{Dead, KnockedDown};
use mw_walkers_bevy::walkers::ActorSpace;
use sf_action_bevy::ActionBody;
use sf_ai::{AwarenessBand, HostileReason, PerceptTarget};
use sf_ai_bevy::{AiActor, AiCannotReport, AiDamaged, AiHostilities, AiPerceptionSettings, AiWitnesses, Perceivable};
use sf_character_bevy::Character;
use sf_controller::GroundProbe;
use sf_controller_bevy::{Dormant, Mover};
use sf_crime::{
    JurisdictionId, JurisdictionRules, LawActorView, OffenceAttempt, OffenceCtx, PlaceView, Reaction, ReportEvent, ReportTarget,
    WitnessQuery, WitnessRequest, WitnessView,
};
use sf_crime_bevy::{
    CrimeLaw, CrimeLawRules, CrimePlayer, CrimePursuits, CrimeReportSettings, CrimeSpace, CrimeView, LawEnforcer, OffenceAssessed,
    OffenceAttempted, OffenceCommitted, ReportExits, ReportStateChanged, ReportUpdate,
};
use sf_ids::{ActorKey, PlayerId};
use sf_interaction_bevy::InteractionTick;
use sf_nav_bevy::NavWorldGraph;
use sf_records::RecordId;
use sf_ui::{FluentArgs, FluentValue};
use sf_ui_bevy::{Toasts, UiLocalizer};
use sf_world_bevy::ActiveWorldspace;
use tes3::esp::Npc;

use crate::MwCrimeRecords;
use crate::arrest::MwLaw;
use crate::bounty::MwJurisdictions;

/// What crime reads of an NPC's record.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MwPerson {
    pub alarm: i32,
    pub guard: bool,
}

/// A body whose record is no NPC's: looked at once, and again when its character or the records change.
#[derive(Component, Clone, Copy, Debug, Default)]
#[component(storage = "SparseSet")]
pub struct NoPerson;

/// Marks spawned NPCs (module docs), and the others so nobody asks again.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub fn mark_people(
    mut commands: Commands,
    records: Res<MwCrimeRecords>,
    map: Res<MwJurisdictions>,
    new: Query<(Entity, &AiActor, Ref<Character>, &Mover, &ActorSpace, Has<NoPerson>), Without<MwPerson>>,
) {
    for (e, actor, character, mover, space, other) in &new {
        if other && !character.is_changed() && !records.is_changed() {
            continue;
        }
        let npc = if let Character::Record { id, .. } = &*character { records.0.get::<Npc>(id) } else { None };
        let Some(npc) = npc else {
            commands.entity(e).try_insert(NoPerson);
            continue;
        };
        let law = map.0.of_law(&LawActorView {
            actor: actor.0,
            class: Some(RecordId::new(&clean(&npc.class))),
            groups: vec![RecordId::new(&clean(&npc.faction))],
            post: PlaceView { worldspace: Some(space.0.clone()), pos: mover.loco.position },
        });
        let person = MwPerson { alarm: i32::from(npc.ai_data.alarm), guard: law.is_some() };
        let mut entity = commands.entity(e);
        entity.try_insert(person);
        if let Some(j) = law {
            entity.try_insert(LawEnforcer(j));
        }
    }
}

/// The dead report nothing (module docs).
pub fn silence_dead(mut commands: Commands, dead: Query<Entity, (With<Dead>, Without<AiCannotReport>)>) {
    for e in &dead {
        commands.entity(e).try_insert(AiCannotReport);
    }
}

/// Everybody's worldspace, for the walk of a report (module docs).
pub fn mirror_space(mut commands: Commands, moved: Query<(Entity, &ActorSpace), Changed<ActorSpace>>) {
    for (e, space) in &moved {
        commands.entity(e).try_insert(CrimeSpace(space.0.clone()));
    }
}

/// The doors out of the interior the player is in (module docs); the exterior has none: there a witness needs a guard.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn mirror_exits(active: Option<Res<ActiveWorldspace>>, graph: Option<Res<NavWorldGraph>>, mut exits: ResMut<ReportExits>) {
    let (Some(active), Some(graph)) = (active, graph) else { return };
    if !active.is_changed() && !graph.is_changed() {
        return;
    }
    let inside = active.0.iter().filter(|ws| **ws != mw_world::ids::exterior());
    exits.0 = inside.map(|ws| (ws.clone(), graph.0.exits_from(ws).map(|e| e.depart.pos).collect())).collect();
}

/// A witness knocked to the ground forgets what it saw (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn silence_downed(down: Query<&AiActor, With<KnockedDown>>, law: Res<CrimeLaw>, mut out: MessageWriter<ReportUpdate>) {
    for actor in &down {
        for r in law.reports().filter(|r| r.reporter == actor.0) {
            out.write(ReportUpdate { report: r.id, event: ReportEvent::ReporterDowned });
        }
    }
}

/// One line per step of a report (module docs).
pub fn log_reports(mut changed: MessageReader<ReportStateChanged>) {
    for ReportStateChanged(c) in changed.read() {
        info!("crime: report {} is {:?}", c.report.0, c.state);
    }
}

/// One player's fight with one NPC: whether its death is murder, and whether this player struck it last.
#[derive(Clone, Copy, Debug)]
pub struct Fight {
    murder: bool,
    struck_last: bool,
    last: u64,
}

/// The NPCs the players fight, each player's fight on its own.
#[derive(Resource, Clone, Debug, Default)]
pub struct Fights(pub(crate) BTreeMap<(ActorKey, PlayerId), Fight>);

type PlayerParts = (Option<&'static Perceivable>, Option<&'static PlayerCharacter>);

/// Files assaults and murders (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::type_complexity)] // system parameters
pub fn file_violence(
    mut damaged: MessageReader<AiDamaged>,
    people: Query<&AiActor, With<MwPerson>>,
    died: Query<&AiActor, (Added<Dead>, With<MwPerson>)>,
    players: Query<PlayerParts, Or<(With<PlayerBody>, With<PlayerCharacter>)>>,
    hostilities: Res<AiHostilities>,
    pursuits: Res<CrimePursuits>,
    view: Res<CrimeView>,
    tick: Res<InteractionTick>,
    cfg: Res<sf_ai_bevy::AiCombatConfig>,
    fixed: Option<Res<bevy_time::Time<bevy_time::Fixed>>>,
    mut fights: ResMut<Fights>,
    mut out: MessageWriter<OffenceAttempted>,
) {
    if view.players.is_empty() {
        damaged.clear();
        return;
    }
    let fights = &mut fights.0;
    let now = tick.0.0;
    // Whose body struck. One that nobody can see yet has no key of its own: the host's.
    let striker = |by: Entity| {
        let (seen, character) = players.get(by).ok()?;
        let key = match (seen.map(|p| p.target), character) {
            (Some(PerceptTarget::Player(key)), _) => key,
            (_, Some(character)) => character.key,
            _ => HOST_KEY,
        };
        view.players.iter().find(|p| p.key == key)
    };
    let mut file = |kind: MwOffence, player: &CrimePlayer, victim: ActorKey| {
        out.write(OffenceAttempted(OffenceAttempt {
            offender: player.id,
            kind: RecordId::new(kind.id()),
            victim: Some(victim),
            subject: None,
            item: None,
            arg: 0,
            faction: None,
            victim_aware: true,
            place: player.place.clone(),
            tick: now,
        }));
    };
    for d in damaged.read() {
        let Ok(actor) = people.get(d.victim) else { continue };
        for (_, f) in fights.iter_mut().filter(|((a, _), _)| *a == actor.0) {
            f.struck_last = false;
        }
        let Some(player) = d.by.and_then(&striker) else { continue };
        let fight = fights.entry((actor.0, player.id)).or_insert_with(|| {
            // `Attacked` is this very blow's answer (combat may have read it first): not hostile before.
            let target = PerceptTarget::Player(player.key);
            let first = hostilities.get(actor.0).and_then(|h| h.get(target)).is_some_and(|h| h.reason != HostileReason::Attacked);
            if !first {
                file(MwOffence::Assault, player, actor.0);
            }
            Fight { murder: !first || pursuits.fights(actor.0, player.id), struck_last: true, last: now }
        });
        fight.struck_last = true;
        fight.last = now;
    }
    for actor in &died {
        for player in &view.players {
            if fights.get(&(actor.0, player.id)).is_some_and(|f| f.murder && f.struck_last) {
                file(MwOffence::Murder, player, actor.0);
            }
        }
        fights.retain(|(a, _), _| *a != actor.0);
    }
    // The fight is over once its hostility is forgotten and as long passed since the last blow.
    let hz = fixed.map_or(64.0, |f| 1.0 / f.timestep().as_secs_f32().max(1e-6)); // tunables: const (Bevy's default fixed rate)
    fights.retain(|(a, id), f| {
        let key = view.players.iter().find(|p| p.id == *id).map(|p| p.key);
        key.is_some_and(|k| hostilities.hostile(*a, PerceptTarget::Player(k))) || to_f32(now.saturating_sub(f.last)) < cfg.0.forget_s * hz
    });
}

#[allow(clippy::cast_precision_loss)] // ticks of one fight
const fn to_f32(x: u64) -> f32 {
    x as f32
}

/// The content an assessment reads.
#[derive(bevy_ecs::system::SystemParam)]
pub struct AssessIn<'w> {
    rules: Res<'w, CrimeLawRules>,
    law: Res<'w, MwLaw>,
    map: Res<'w, MwJurisdictions>,
    reports: Res<'w, CrimeReportSettings>,
    perception: Res<'w, AiPerceptionSettings>,
    view: Res<'w, CrimeView>,
    pursuits: Res<'w, CrimePursuits>,
    hostilities: Res<'w, AiHostilities>,
}

/// Judges this tick's offences (module docs).
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub fn assess_offences<G: GroundProbe + Resource>(
    mut attempted: MessageReader<OffenceAttempted>,
    c: AssessIn,
    witnesses: AiWitnesses<G>,
    people: Query<(&AiActor, &MwPerson, AnyOf<(&Mover, &ActionBody)>, Option<&FightSetting>, Option<&LawEnforcer>, Has<AiCannotReport>)>,
    asleep: Query<&AiActor, With<Dormant>>,
    spaces: Query<(&AiActor, &ActorSpace)>,
    mut out: MessageWriter<OffenceAssessed>,
) {
    for OffenceAttempted(attempt) in attempted.read() {
        let def = match c.rules.offences.get(&attempt.kind) {
            Ok(def) => def,
            Err(e) => {
                warn!("crime: {e}");
                continue;
            }
        };
        let at = attempt.place.pos;
        let mut stats = BTreeMap::new();
        let mut laws: BTreeMap<ActorKey, (JurisdictionId, f32)> = BTreeMap::new();
        for (actor, p, (walker, fighter), fight, law, silent) in &people {
            let Some(feet) = walker.map(|m| m.loco.position).or(fighter.map(|f| f.loco.position)) else { continue };
            let off = feet.delta_f32(at);
            stats.insert(
                actor.0,
                MwWitnessStats {
                    alarm: p.alarm,
                    fight: fight.map_or(0, |f| f.fight),
                    disposition: fight.map_or(0, |f| f.disposition),
                    guard: p.guard,
                    distance: aggro_distance_units(glam::Vec3::ZERO, off, false),
                },
            );
            if let Some(l) = law.filter(|_| !silent) {
                laws.insert(actor.0, (l.0.clone(), off.length()));
            }
        }
        // Whom a witness can walk to: never someone in another cell or too far off to be simulated.
        let elsewhere: BTreeSet<ActorKey> = spaces
            .iter()
            .filter(|(_, s)| attempt.place.worldspace.as_ref().is_some_and(|here| *here != s.0))
            .map(|(a, _)| a.0)
            .chain(asleep.iter().map(|a| a.0))
            .collect();
        let key = |id: PlayerId| c.view.players.iter().find(|p| p.id == id).map(|p| p.key);
        let query = WitnessRequest::for_attempt(attempt, def, c.perception.witness.radius_m);
        let views: Vec<WitnessView> = witnesses
            .crime(key)
            .witnesses(&query)
            .into_iter()
            .filter(|w| stats.contains_key(&w.actor))
            .map(|mut w| {
                if w.saw {
                    w.band = AwarenessBand::Alerted;
                }
                WitnessView { law: laws.get(&w.actor).map(|l| l.0.clone()), knows_offender: false, witness: w }
            })
            .collect();
        let route = |reporter: ActorKey, j: &JurisdictionId| {
            if laws.contains_key(&reporter) {
                return Some(ReportTarget::Guard(reporter));
            }
            let reachable = laws.iter().filter(|(g, _)| !elsewhere.contains(g));
            let nearest = reachable.min_by(|(_, a), (_, b)| (a.0 != *j).cmp(&(b.0 != *j)).then(a.1.total_cmp(&b.1)));
            Some(nearest.map_or_else(|| ReportTarget::Post(attempt.place.clone()), |(g, _)| ReportTarget::Guard(*g)))
        };
        let classic = c.map.0.classic;
        let victim = attempt.victim.and_then(|v| {
            Some(MwVictim {
                actor: v,
                npc: true,
                guard: stats.get(&v)?.guard,
                pursuing: c.pursuits.chasing(v).is_some(),
                fighting: key(attempt.offender).is_some_and(|k| c.hostilities.hostile(v, PerceptTarget::Player(k))),
            })
        });
        let answer = mw_assess(
            &OffenceCtx {
                attempt,
                def,
                witnesses: &views,
                disguise: 0.0,
                jurisdictions: &*c.map.0,
                reactions: &MwReactionRules { gmst: &c.law.gmst, stats: &stats, classic },
                reports: &MwReportRules { stats: &stats, classic, route: &route },
                recognition: &c.reports.recognition,
            },
            victim.as_ref(),
        );
        // An assault's victim fights or flees by its temperament (`sf_ai_bevy::answer_hits`), which read the same blow.
        let a = answer.assessment;
        let count = |r: Reaction| a.per_witness.iter().filter(|w| w.response.reaction == r).count();
        let saw: Vec<ActorKey> = views.iter().filter(|w| w.witness.saw).map(|w| w.witness.actor).collect();
        info!(
            "crime: assessed {} in {}: {} near, saw {saw:?}, seen {}, reports {:?}, fight {}, pursue {}",
            attempt.kind.as_str(),
            a.jurisdiction.0.as_str(),
            views.len(),
            a.seen,
            a.reports.0.iter().map(|r| (r.reporter, r.recognition)).collect::<Vec<_>>(),
            count(Reaction::Fight),
            count(Reaction::Pursue),
        );
        out.write(OffenceAssessed { attempt: attempt.clone(), assessment: a });
    }
}

/// A toast when a crime reaches the law (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn tell_bounty(mut committed: MessageReader<OffenceCommitted>, l: Option<Res<UiLocalizer>>, mut toasts: Option<ResMut<Toasts>>) {
    for c in committed.read().filter(|c| c.player == PlayerId::HOST && c.bounty_added > 0) {
        let mut args = FluentArgs::new();
        args.set("amount", FluentValue::from(c.bounty_added));
        let key = "crime-reported";
        if let Some(toasts) = toasts.as_mut() {
            toasts.push(l.as_ref().map_or_else(|| key.to_owned(), |l| l.0.format(key, Some(&args)).into_owned()));
        }
    }
}
