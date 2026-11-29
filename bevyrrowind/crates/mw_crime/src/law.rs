//! Guards, pay and jail (crime-adapter.md "Guards, pay and jail (A3)", "Sleeping in a bed (A3)").
//!
//! - [`mw_jurisdiction`]: a jurisdiction record as the framework's [`Jurisdiction`]. Classic is
//!   `OpenMW`'s sight rule (`ACT::updateCrimePursuit`, `actors.cpp` 1177-1198): `Arrest` from
//!   `iCrimeThreshold`, `Attack` from `iCrimeThreshold x iCrimeThresholdMultiplier` with no murder test,
//!   no decay. Modern is the framework ladder from the host-bound `crime.law.*` tunables ([`MwModernLaw`]).
//! - [`mw_law`]: fine = bounty, `max(1, bounty / iDaysinPrisonMod)` days (`World::goToJail`,
//!   `worldimp.cpp` 3540-3573).
//! - [`MwDialogueGlobals`]: what `World::updateDialogueGlobals` (`worldimp.cpp` 3486-3512) writes before
//!   each dialogue opens, from the current jurisdiction's bounty.
//! - [`run_crime_script`]: `PayFine`, `PayFineThief`, `GoToJail` (`mwscript/miscextensions.cpp`
//!   1351-1382) on the current jurisdiction: an open arrest settles through its option, else the
//!   script's own effects.
//! - [`MwClassicJail`]: one uniformly random skill per day at `Penalty` (`files/data-mw/scripts/omw/
//!   playerskillhandlers.lua` 119-136; `mw_stats` applies -1, Sneak and Security +1, bounded 0-100).
//!   Modern keeps the framework's `StandardJail` (owner Q4 2026-11-26).
//! - [`sleep_in_bed`] / [`after_bed_crime`]: `MechanicsManager::sleepInBed` (MM 927-952).
//!
//! `OpenMW` (GPL-3.0) at commit `ca5e2576`; MM = `apps/openmw/mwmechanics/mechanicsmanagerimp.cpp`.

use sf_crime::{
    ArrestKind, ArrestOptionDef, ArrestSession, CrimeEffect, CrimeLedger, JailClock, JailIn, JailRules,
    Jurisdiction, LadderStep, LawRules, LawStance, PlaceView, Sentence, StandardLaw, splitmix64,
};
use sf_ids::PlayerId;
use sf_records::RecordId;
use sf_stats::{IncreaseSource, StatKey};

use crate::{GUARD_CLASS, MwAssessment, MwCrimeGmst, MwJurisdictionDef};

/// Arrest option records (`crime.arrest_option`): the arrest dialogue's choices.
pub const ARREST_PAY: &str = "mw.crime.arrest.pay";
/// `PayFineThief`: pay, keep the goods (a Thieves Guild savant, not a guard's choice).
pub const ARREST_PAY_THIEF: &str = "mw.crime.arrest.pay_thief";
pub const ARREST_JAIL: &str = "mw.crime.arrest.jail";
/// The refusal: the guard fights.
pub const ARREST_RESIST: &str = "mw.crime.arrest.resist";
/// Modern only: run (heat).
pub const ARREST_FLEE: &str = "mw.crime.arrest.flee";

/// The arrest option records.
#[must_use]
pub fn mw_arrest_options() -> Vec<ArrestOptionDef> {
    [
        (ARREST_PAY, ArrestKind::Pay),
        (ARREST_PAY_THIEF, ArrestKind::PayKeepGoods),
        (ARREST_JAIL, ArrestKind::Jail),
        (ARREST_RESIST, ArrestKind::Resist),
        (ARREST_FLEE, ArrestKind::Flee),
    ]
    .map(|(id, kind)| ArrestOptionDef { id: RecordId::new(id), kind })
    .to_vec()
}

/// The Modern ladder, bound by the host from the `crime.law.*` tunables (crime.md "Crime tunables").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MwModernLaw {
    pub warn_from: i32,
    pub arrest_from: i32,
    pub pursue_from: i32,
    pub kill_on_sight: i32,
    pub murder_floor: i32,
    pub decay_per_day: i32,
}

/// A jurisdiction record as the framework's [`Jurisdiction`] (module docs). `jail` is its prison marker
/// (`MwJurisdictionMap::jail_for`): the player waits and is released there, as `OpenMW`.
#[must_use]
pub fn mw_jurisdiction(
    def: &MwJurisdictionDef,
    classic: bool,
    g: &MwCrimeGmst,
    modern: &MwModernLaw,
    jail: PlaceView,
) -> Jurisdiction {
    let step = |from, stance| LadderStep { from, stance };
    let ids = |ids: &[&str]| ids.iter().map(|i| RecordId::new(i)).collect();
    let (ladder, kill_on_sight, kill_needs_murder, decay_per_day, murder_floor, options) = if classic {
        (
            vec![step(g.crime_threshold, LawStance::Arrest)],
            g.attack_threshold(),
            false,
            0,
            0,
            ids(&[ARREST_PAY, ARREST_JAIL, ARREST_RESIST]),
        )
    } else {
        (
            vec![
                step(modern.warn_from, LawStance::Warn),
                step(modern.arrest_from, LawStance::Arrest),
                step(modern.pursue_from, LawStance::Pursue),
            ],
            modern.kill_on_sight,
            true,
            modern.decay_per_day,
            modern.murder_floor,
            ids(&[ARREST_PAY, ARREST_JAIL, ARREST_RESIST, ARREST_FLEE]),
        )
    };
    Jurisdiction {
        id: def.id.clone(),
        bounty_stat: StatKey::new(&def.bounty_stat(classic)),
        ladder,
        kill_on_sight: Some(kill_on_sight),
        kill_needs_murder,
        decay_per_day,
        murder_floor,
        options,
        jail_place: jail.clone(),
        release_place: jail,
        guard_class: RecordId::new(GUARD_CLASS),
    }
}

/// Morrowind's fine and jail days (module docs).
#[must_use]
pub const fn mw_law(g: &MwCrimeGmst) -> StandardLaw {
    StandardLaw { bounty_per_day: g.days_in_prison_mod }
}

/// The dialogue globals (module docs); names in [`MwDialogueGlobals::NAMES`] order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MwDialogueGlobals {
    pub pc_has_crime_gold: i32,
    pub pc_has_gold_discount: i32,
    pub crime_gold_discount: i32,
    pub crime_gold_turn_in: i32,
    pub pc_has_turn_in: i32,
}

impl MwDialogueGlobals {
    /// The global ids, in field order.
    pub const NAMES: [&'static str; 5] =
        ["PCHasCrimeGold", "PCHasGoldDiscount", "CrimeGoldDiscount", "CrimeGoldTurnIn", "PCHasTurnIn"];

    /// `discount = int(bounty x fCrimeGoldDiscountMult)`, `turnIn = int(bounty x fCrimeGoldTurnInMult)`, each
    /// at least 1 while `bounty > 0`; the `PCHas*` flags compare with the gold carried.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // OpenMW: int x float in f32, static_cast<int>
    pub fn compute(bounty: i32, gold: i32, g: &MwCrimeGmst) -> Self {
        let scaled = |m: f32| {
            let v = (bounty as f32 * m) as i32;
            if bounty > 0 { v.max(1) } else { v }
        };
        let (discount, turn_in) = (scaled(g.crime_gold_discount_mult), scaled(g.crime_gold_turn_in_mult));
        Self {
            pc_has_crime_gold: i32::from(bounty <= gold),
            pc_has_gold_discount: i32::from(discount <= gold),
            crime_gold_discount: discount,
            crime_gold_turn_in: turn_in,
            pc_has_turn_in: i32::from(turn_in <= gold),
        }
    }

    /// `(global id, value)` pairs, [`Self::NAMES`] order.
    #[must_use]
    pub const fn pairs(&self) -> [(&'static str, i32); 5] {
        [
            (Self::NAMES[0], self.pc_has_crime_gold),
            (Self::NAMES[1], self.pc_has_gold_discount),
            (Self::NAMES[2], self.crime_gold_discount),
            (Self::NAMES[3], self.crime_gold_turn_in),
            (Self::NAMES[4], self.pc_has_turn_in),
        ]
    }
}

/// The crime script functions (`miscextensions.cpp`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MwCrimeScript {
    PayFine,
    PayFineThief,
    GoToJail,
}

impl MwCrimeScript {
    /// The arrest option it settles in an open session.
    #[must_use]
    pub fn option(self) -> RecordId {
        RecordId::new(match self {
            Self::PayFine => ARREST_PAY,
            Self::PayFineThief => ARREST_PAY_THIEF,
            Self::GoToJail => ARREST_JAIL,
        })
    }
}

/// What [`run_crime_script`] reads: the current jurisdiction ([`crate::current_jurisdiction`]) and the
/// player's state there.
pub struct MwScriptIn<'a> {
    pub player: PlayerId,
    pub jurisdiction: &'a Jurisdiction,
    pub bounty: i32,
    pub ledger: &'a mut CrimeLedger,
    pub rules: &'a dyn LawRules,
    pub clock: JailClock,
    pub tick: u64,
}

/// A crime script on the current jurisdiction, its effects in `OpenMW` order (no gold: the opcodes take
/// none, the dialogue's result script does):
///
/// - `PayFine`: bounty 0, confiscate, `recordCrimeId`, holster;
/// - `PayFineThief`: bounty 0, `recordCrimeId`;
/// - `GoToJail`: bounty 0, `recordCrimeId`, confiscate, then (its second frame) holster and the jail: a
///   [`Sentence`] of `rules.jail_days(bounty)` at the jurisdiction's prison.
///
/// The content settled it, so an open arrest in that jurisdiction closes (a second settle is `Closed`).
pub fn run_crime_script(script: MwCrimeScript, session: Option<&mut ArrestSession>, q: MwScriptIn<'_>) -> Vec<CrimeEffect> {
    if let Some(s) = session.filter(|s| s.jurisdiction == q.jurisdiction.id) {
        s.open = false;
    }
    let (player, j) = (q.player, q.jurisdiction.id.clone());
    let bounty0 = CrimeEffect::SetBounty { player, jurisdiction: j.clone(), value: 0 };
    let confiscate = CrimeEffect::Confiscate { player, jurisdiction: j.clone() };
    let pardon = CrimeEffect::Pardon(q.ledger.pardon(player, j.clone(), q.tick));
    match script {
        MwCrimeScript::PayFine => vec![bounty0, confiscate, pardon, CrimeEffect::Holster { player }],
        MwCrimeScript::PayFineThief => vec![bounty0, pardon],
        MwCrimeScript::GoToJail => vec![
            bounty0,
            pardon,
            confiscate,
            CrimeEffect::Holster { player },
            CrimeEffect::MoveTo { player, place: q.jurisdiction.jail_place.clone() },
            CrimeEffect::SentenceStarted(Sentence {
                player,
                jurisdiction: j,
                days: q.rules.jail_days(q.bounty),
                release_place: q.jurisdiction.release_place.clone(),
                clock: q.clock,
                served: false,
            }),
        ],
    }
}

/// Classic jail (module docs): `seed` per sentence (the host's, e.g. `roll_seed` of the player and the
/// sentence's tick), `skills` the player's skill stats in table order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MwClassicJail {
    pub skills: Vec<StatKey>,
    pub seed: u64,
}

impl JailRules for MwClassicJail {
    #[allow(clippy::cast_possible_truncation)] // the modulo fits the skill count
    fn served(&self, q: &JailIn<'_>) -> Vec<CrimeEffect> {
        if self.skills.is_empty() {
            return Vec::new();
        }
        let n = self.skills.len() as u64;
        (0..u64::from(q.days))
            .map(|day| CrimeEffect::RaiseSkill {
                player: q.player,
                skill: self.skills[(splitmix64(self.seed ^ day) % n) as usize].clone(),
                source: IncreaseSource::Penalty,
            })
            .collect()
    }
}

/// What [`sleep_in_bed`] reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MwSleepIn {
    pub werewolf: bool,
    pub enemies_nearby: bool,
    /// `is_allowed_to_use` of the bed (`A1`).
    pub allowed: bool,
}

/// The bed's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MwSleep {
    /// No sleep; the message (a GMST id).
    Refused(&'static str),
    /// The rest menu opens.
    Sleep,
    /// Commit `SleepInBed` ([`crate::MwOffence::SleepInBed`], the bed's faction), then [`after_bed_crime`].
    CommitCrime,
}

/// `sleepInBed` (MM 927-952), first hit wins: a werewolf, enemies nearby, a bed the player may use.
#[must_use]
pub const fn sleep_in_bed(q: MwSleepIn) -> MwSleep {
    if q.werewolf {
        MwSleep::Refused("sWerewolfRefusal")
    } else if q.enemies_nearby {
        MwSleep::Refused("sNotifyMessage2")
    } else if q.allowed {
        MwSleep::Sleep
    } else {
        MwSleep::CommitCrime
    }
}

/// After the bed crime: seen (`commitCrime` returns `crimeSeen`, MM 1167-1201) = no sleep and
/// `sNotifyMessage64`; unseen = sleep.
#[must_use]
pub const fn after_bed_crime(a: &MwAssessment) -> MwSleep {
    if a.assessment.seen { MwSleep::Refused("sNotifyMessage64") } else { MwSleep::Sleep }
}
