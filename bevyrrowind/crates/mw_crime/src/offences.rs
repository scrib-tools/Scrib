//! Offences, `commitCrime` and `reportCrime` (crime-adapter.md "Offences (A2)", "`commitCrime`",
//! "`reportCrime`").
//!
//! - [`MwOffence`] and [`mw_offence_table`]: `OT_Theft` .. `OT_Pickpocket` (+ script and vandalism)
//!   as `OffenceDef` records `mw.crime.<name>`, numbers from [`MwCrimeGmst`] (MM 1236-1309).
//! - [`MwReactionRules`]: the at-sight half of `reportCrime` per witness (MM 1327-1460): disposition
//!   (integer cast, clamped to `[-cur, 100 - cur]`, permanent for victims as `OpenMW`), a guard with
//!   `Alarm >= 100` pursues, others may start a fight (`fight + (50 - disp) x fFightDispMult +
//!   (iFightDistanceBase - fFightDistanceMultiplier x d)`, x alarm, capped at `Fight + fight <= 100`).
//!   The `thief` bark (MM 1180-1182) and the `intruder` bark (MM 1321-1322) ride on the response.
//! - [`MwReportRules`]: a reportable witness with `Alarm >= 100` reports (MM 1316-1325); Classic needs
//!   only someone to have seen it, Modern needs this witness to have observed it; the host routes it
//!   to a guard.
//! - [`mw_assess`]: the framework's `assess` plus `commitCrime`'s endings (MM 1187-1200): an unseen
//!   assault on a guard not pursuing is reported anyway (with no faction), else the victim fights back;
//!   a reported assault makes a victim not yet fighting fight back (MM 1489-1501).
//! - At delivery: [`bounty_on_delivery`] (`max(0, bounty + amount)`, MM 1464-1466) and the expulsion
//!   ([`ExpelRule::VictimElseNamed`], MM 1469-1487). `recordCrimeId` is the framework's
//!   [`sf_crime::CrimeLedger::pardon`]; a script bounty write pardons at 0 ([`script_write_pardons`],
//!   `statsextensions.cpp` 471-476 and 487-492).
//!
//! MM = `apps/openmw/mwmechanics/mechanicsmanagerimp.cpp`, fight biases from
//! `apps/openmw/mwmechanics/combat.cpp` 567-591, both at `OpenMW` commit `ca5e2576`.

use std::collections::BTreeMap;

use sf_crime::{
    Amount, Assessment, BountyRule, DispositionHit, ExpelRule, JurisdictionId, OffenceAttempt, OffenceCtx, OffenceDef,
    OffenceTable, Provocation, Reaction, ReactionIn, ReactionRules, ReportIn, ReportRules, ReportTarget, Response,
    WitnessRule, assess, assess_reported,
};
use sf_ids::ActorKey;
use sf_records::RecordId;

use crate::MwCrimeGmst;

/// The witness bark for a theft or pickpocket (MM 1180-1182): the concept the Voice topic `thief` compiles to
/// (`mw_rpg::VOICE_CONCEPTS`), not the topic's own id.
pub const BARK_THIEF: &str = "bark.thief";
/// The reporter bark for trespass (MM 1321-1322).
pub const BARK_INTRUDER: &str = "bark.intruder";

/// A witness `Alarm` from which it reports, and a guard pursues (MM 1316, 1406).
// tunables: const (Morrowind content rule ported from OpenMW: the AI setting's full scale)
pub const ALARM_REPORTS: i32 = 100;

/// Morrowind's offence types (`mwbase/mechanicsmanager.hpp` `OffenseType`), plus vandalism (owner
/// 2026-11-11, not `OpenMW`: breaking an owned object, as theft by value).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MwOffence {
    Theft,
    Assault,
    Murder,
    Trespass,
    SleepInBed,
    Pickpocket,
    /// A script's crime (`OpenMW`'s fall-through type): bounty = `arg`.
    Script,
    Vandalism,
}

impl MwOffence {
    pub const ALL: [Self; 8] = [
        Self::Theft,
        Self::Assault,
        Self::Murder,
        Self::Trespass,
        Self::SleepInBed,
        Self::Pickpocket,
        Self::Script,
        Self::Vandalism,
    ];

    /// The `OffenceDef` record id.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Theft => "mw.crime.theft",
            Self::Assault => "mw.crime.assault",
            Self::Murder => "mw.crime.murder",
            Self::Trespass => "mw.crime.trespass",
            Self::SleepInBed => "mw.crime.sleep_in_bed",
            Self::Pickpocket => "mw.crime.pickpocket",
            Self::Script => "mw.crime.script",
            Self::Vandalism => "mw.crime.vandalism",
        }
    }

    /// The offence of a def id.
    #[must_use]
    pub fn of(id: &RecordId) -> Option<Self> {
        Self::ALL.into_iter().find(|o| RecordId::new(o.id()) == *id)
    }

    /// Theft by value (`arg` = value): vandalism rides on it.
    const fn by_value(self) -> bool {
        matches!(self, Self::Theft | Self::Vandalism)
    }
}

fn flat(x: f32) -> Amount {
    Amount::Flat(x)
}

#[allow(clippy::cast_precision_loss)] // GMST integers are small
fn flat_i(x: i32) -> Amount {
    Amount::Flat(x as f32)
}

/// One offence's def (crime-adapter.md "Offences (A2)" table).
#[must_use]
#[allow(clippy::cast_precision_loss)] // GMST integers are small
pub fn mw_offence_def(o: MwOffence, g: &MwCrimeGmst) -> OffenceDef {
    let both = |a: Amount| Provocation { witness: a, victim: a };
    let (bounty, witness, provoke, disposition): (BountyRule, WitnessRule, Provocation, DispositionHit) = match o {
        MwOffence::Trespass | MwOffence::SleepInBed => (
            BountyRule::Flat(g.crime_trespass),
            WitnessRule::Seen,
            both(flat_i(g.fight_trespass)),
            both(flat(g.disp_trespass)),
        ),
        MwOffence::Pickpocket => (
            BountyRule::Flat(g.crime_pickpocket),
            WitnessRule::SeenOrVictimAware,
            Provocation { witness: flat_i(g.fight_pickpocket), victim: flat_i(g.fight_pickpocket.saturating_mul(4)) },
            both(flat(g.disp_pickpocket)),
        ),
        MwOffence::Assault => (
            BountyRule::Flat(g.crime_attack),
            WitnessRule::VictimAlwaysAware,
            Provocation { witness: flat_i(g.fight_attack_witness), victim: flat_i(g.fight_attack_victim) },
            DispositionHit { witness: flat(g.disp_attack_witness), victim: flat(g.disp_attack_victim) },
        ),
        MwOffence::Murder => (
            BountyRule::Flat(g.crime_killing),
            WitnessRule::Heard,
            both(flat_i(g.fight_killing)),
            both(flat(g.disp_killing)),
        ),
        MwOffence::Theft | MwOffence::Vandalism => (
            BountyRule::PerValue { mult: g.crime_stealing, min: 1 },
            WitnessRule::Seen,
            both(Amount::PerArg(g.fight_stealing as f32)),
            both(Amount::PerArg(g.disp_stealing)),
        ),
        MwOffence::Script => {
            (BountyRule::FromArg, WitnessRule::Seen, Provocation::default(), DispositionHit::default())
        }
    };
    let say = match o {
        MwOffence::Theft | MwOffence::Pickpocket => Some(RecordId::new(BARK_THIEF)),
        MwOffence::Trespass => Some(RecordId::new(BARK_INTRUDER)),
        _ => None,
    };
    OffenceDef {
        id: RecordId::new(o.id()),
        bounty,
        witness,
        provoke,
        disposition,
        expels: ExpelRule::VictimElseNamed,
        say,
    }
}

/// Every Morrowind offence def.
#[must_use]
pub fn mw_offence_table(g: &MwCrimeGmst) -> OffenceTable {
    let mut t = OffenceTable::default();
    for o in MwOffence::ALL {
        t.insert(mw_offence_def(o, g));
    }
    t
}

/// What the reaction rules read of one witness, per call (the host fills it from stats and AI).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MwWitnessStats {
    /// Base `Alarm`.
    pub alarm: i32,
    /// Base `Fight`.
    pub fight: i32,
    /// Derived disposition toward the offender (`getDerivedDisposition`).
    pub disposition: i32,
    /// Class `guard`.
    pub guard: bool,
    /// `getAggroDistance` to the offender, game units.
    pub distance: f32,
}

/// Morrowind's at-sight reactions (module docs). `classic`: every reportable candidate reacts once
/// anyone saw it (`OpenMW`); else only witnesses that observed it.
#[derive(Clone, Copy, Debug)]
pub struct MwReactionRules<'a> {
    pub gmst: &'a MwCrimeGmst,
    pub stats: &'a BTreeMap<ActorKey, MwWitnessStats>,
    pub classic: bool,
}

/// `int(x)`: `static_cast<int>` truncation.
#[allow(clippy::cast_possible_truncation)]
fn trunc(x: f32) -> i32 {
    x as i32
}

/// The disposition change of one witness (MM 1343-1390): `(modifier, permanent, only if hostile)`.
fn disposition(o: MwOffence, disp: f32, alarm: i32, is_victim: bool, guard: bool) -> (i32, bool, bool) {
    let alarm_term = 0.01 * to_f32(alarm);
    let reports = alarm >= ALARM_REPORTS;
    match o {
        _ if o.by_value() => (trunc(disp * alarm_term), false, false),
        MwOffence::Pickpocket if reports && guard => (trunc(disp), false, false),
        MwOffence::Pickpocket if is_victim && guard => (trunc(disp * alarm_term), true, false),
        MwOffence::Pickpocket if is_victim => (trunc(disp), true, false),
        MwOffence::Assault if is_victim && !guard => (trunc(disp), true, false),
        MwOffence::Assault if reports => (trunc(disp), false, false),
        MwOffence::Assault if is_victim && guard => (trunc(disp * alarm_term), true, false),
        MwOffence::Assault => (trunc(disp * alarm_term), false, true),
        // Murder, trespass, beds and scripts leave disposition alone (MM 1343).
        _ => (0, false, false),
    }
}

#[allow(clippy::cast_precision_loss)] // AI settings are 0..=100
const fn to_f32(x: i32) -> f32 {
    x as f32
}

impl ReactionRules for MwReactionRules<'_> {
    fn react(&self, q: &ReactionIn<'_>) -> Option<Response> {
        let wit = &q.witness.witness;
        let st = self.stats.get(&wit.actor)?;
        let kind = MwOffence::of(&q.def.id)?;
        if !wit.can_report {
            return None;
        }
        let thief = (q.observed && matches!(kind, MwOffence::Theft | MwOffence::Pickpocket)).then(|| RecordId::new(BARK_THIEF));
        if !(if self.classic { q.seen } else { q.observed }) {
            return thief.map(|say| Response { say: Some(say), ..Response::default() });
        }
        let gm = self.gmst;
        let arg = q.attempt.arg;
        let disp = q.def.disposition.of(wit.is_victim, arg);
        let (modifier, permanent, only_if_hostile) = disposition(kind, disp, st.alarm, wit.is_victim, st.guard);
        let clamp = |change: i32| change.clamp(-st.disposition, 100 - st.disposition);
        let mut resp = Response { say: thief, ..Response::default() };
        if modifier != 0 && !only_if_hostile {
            resp.disposition_delta = clamp(modifier);
            resp.permanent = permanent;
        }
        if kind == MwOffence::Trespass && st.alarm >= ALARM_REPORTS {
            resp.say = Some(RecordId::new(BARK_INTRUDER));
        }
        if st.guard && st.alarm >= ALARM_REPORTS {
            resp.reaction = Reaction::Pursue;
        } else {
            let mut alarm_term = 0.01 * to_f32(st.alarm);
            if kind == MwOffence::Pickpocket && wit.is_victim && alarm_term == 0.0 {
                alarm_term = 1.0;
            } else if kind == MwOffence::Pickpocket && !wit.is_victim {
                alarm_term = 0.0;
            }
            let mut fight = q.def.provoke.of(wit.is_victim, arg);
            fight += (50.0 - disp) * gm.fight_disp_mult;
            fight += to_f32(gm.fight_distance_base) - gm.fight_distance_mult * st.distance;
            fight *= alarm_term;
            let rating = to_f32(st.fight);
            if rating + fight > 100.0 {
                fight = 100.0 - rating;
            }
            let fight = fight.max(0.0);
            if rating + fight >= 100.0 {
                if modifier != 0 && only_if_hostile {
                    resp.disposition_delta = clamp(modifier);
                }
                resp.reaction = Reaction::Fight;
                resp.fight_delta = trunc(fight);
            }
        }
        let nothing = resp.reaction == Reaction::Ignore && resp.disposition_delta == 0 && resp.say.is_none();
        (!nothing).then_some(resp)
    }
}

/// Where a reporter takes its report: the nearest guard of the crime's jurisdiction by nav distance,
/// through doors, else the nearest guard (the host's nav; `None`: nobody to tell).
pub type ReportRoute<'a> = &'a (dyn Fn(ActorKey, &JurisdictionId) -> Option<ReportTarget> + Sync);

/// Morrowind's reporters (module docs).
#[derive(Clone, Copy)]
pub struct MwReportRules<'a> {
    pub stats: &'a BTreeMap<ActorKey, MwWitnessStats>,
    pub classic: bool,
    pub route: ReportRoute<'a>,
}

impl ReportRules for MwReportRules<'_> {
    fn target(&self, q: &ReportIn<'_>) -> Option<ReportTarget> {
        let s = self.stats.get(&q.witness.witness.actor)?;
        if s.alarm < ALARM_REPORTS || !(self.classic || q.observed) {
            return None;
        }
        (self.route)(q.witness.witness.actor, q.jurisdiction)
    }
}

/// What the host knows of the victim at sight (`commitCrime`'s endings).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // independent facts of the victim
pub struct MwVictim {
    pub actor: ActorKey,
    /// An NPC (only NPCs fight back on a reported assault, MM 1491).
    pub npc: bool,
    /// Class `guard`.
    pub guard: bool,
    /// Has a pursue package.
    pub pursuing: bool,
    /// Already fighting the offender.
    pub fighting: bool,
}

/// [`mw_assess`]'s answer.
#[derive(Clone, Debug, PartialEq)]
pub struct MwAssessment {
    pub assessment: Assessment,
    /// Reported (someone files a report: `reportCrime`'s `reported`).
    pub reported: bool,
    /// The victim starts combat with the offender (no bounty of its own).
    pub victim_fights: Option<ActorKey>,
}

/// `commitCrime` (MM 1137-1202) over the framework's `assess`. For the unseen assault on a guard, the
/// attempt is re-assessed as reported with no faction.
#[must_use]
pub fn mw_assess(ctx: &OffenceCtx<'_>, victim: Option<&MwVictim>) -> MwAssessment {
    let assault = MwOffence::of(&ctx.def.id) == Some(MwOffence::Assault);
    let a = assess(ctx);
    if a.seen {
        let reported = !a.reports.0.is_empty();
        let victim_fights = victim.filter(|v| assault && reported && fights_back(v, &a)).map(|v| v.actor);
        return MwAssessment { assessment: a, reported, victim_fights };
    }
    let Some(v) = victim.filter(|_| assault) else {
        return MwAssessment { assessment: a, reported: false, victim_fights: None };
    };
    if v.guard && !v.pursuing {
        let attempt = OffenceAttempt { faction: None, ..ctx.attempt.clone() };
        let r = assess_reported(&OffenceCtx { attempt: &attempt, ..*ctx });
        if !r.reports.0.is_empty() {
            let victim_fights = fights_back(v, &r).then_some(v.actor);
            return MwAssessment { assessment: r, reported: true, victim_fights };
        }
    }
    let victim_fights = (!v.fighting).then_some(v.actor);
    MwAssessment { assessment: a, reported: false, victim_fights }
}

/// A reported assault's victim fights back (MM 1489-1501): an NPC not already fighting nor pursuing
/// (including a pursuit its own reaction just started).
fn fights_back(v: &MwVictim, a: &Assessment) -> bool {
    let pursues_now = a.per_witness.iter().any(|r| r.witness == v.actor && r.response.reaction == Reaction::Pursue);
    v.npc && !v.fighting && !v.pursuing && !pursues_now
}

/// The bounty after a delivered report (MM 1464-1466): `max(0, bounty + amount)`, the amount from
/// the def at delivery.
#[must_use]
pub fn bounty_on_delivery(def: &OffenceDef, arg: i32, bounty: i32) -> i32 {
    bounty.saturating_add(def.bounty.amount(arg)).max(0)
}

/// A script's `SetPCCrimeLevel` / `ModPCCrimeLevel` result pardons (`recordCrimeId`) when it is 0.
#[must_use]
pub const fn script_write_pardons(bounty: i32) -> bool {
    bounty == 0
}
