//! Law: jurisdictions' ladders, the guard stance, decay, warnings, arrest sessions, sentences and
//! jail rules (crime.md "Jurisdictions, bounty and heat", "Reactions, arrest, jail"; `LW5`).
//!
//! [`LawRules::stance`] reads only the bounty of the guard's own jurisdiction (no bounty spreads,
//! Skyrim, RDR2): the highest ladder step reached, `Attack` at `kill_on_sight` (and, while
//! `kill_needs_murder`, only with a murder on record). A `Warn` becomes `Arrest` once its window
//! passes ([`Warning::stance_at`]). Fleeing and resisting raise heat, never the stance.
//!
//! An [`ArrestSession`] offers the jurisdiction's [`ArrestOptionDef`] records (decision 13, KCD2);
//! [`ArrestSession::choose`] settles one, once (a second choice is refused, so goods are
//! confiscated once), as [`CrimeEffect`] data the host applies: pay (fine, bounty to 0,
//! confiscation, [`Pardon`]), jail (a [`Sentence`]), resist or flee (heat). A [`Sentence`] is saved
//! and resumes; [`Sentence::serve`] passes the days (`JailClock::PassTime`, solo) or credits them
//! (`Credit`, co-op: the shared clock never moves), then [`JailRules::served`] and release.

use serde::{Deserialize, Serialize};
use sf_ids::{ActorKey, PlayerId};
use sf_records::RecordId;
use sf_stats::{IncreaseSource, StatKey};

use crate::{CrimeLedger, HeatCause, HeatConfig, HeatRaise, JurisdictionId, Pardon, PlaceView};

/// Hours in a game day.
const HOURS_PER_DAY: u32 = 24; // tunables: const (unit conversion)

/// What a guard does about a player, lowest first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum LawStance {
    #[default]
    Ignore,
    /// Comply within the warn window, else `Arrest`.
    Warn,
    Arrest,
    /// Guards chase on sight.
    Pursue,
    /// No arrest offered.
    Attack,
}

/// One rung: from this bounty up, this stance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LadderStep {
    pub from: i32,
    pub stance: LawStance,
}

/// A jurisdiction (a record, kind `crime.jurisdiction`; a game without records gets one default
/// from the `crime.law.*` tunables).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Jurisdiction {
    pub id: JurisdictionId,
    /// Counter stat per player: `bounty` for the default, `bounty.<id>` otherwise (stats.md).
    pub bounty_stat: StatKey,
    /// Ascending by `from`.
    pub ladder: Vec<LadderStep>,
    /// `bounty >= this`: `Attack`, no arrest offered.
    pub kill_on_sight: Option<i32>,
    /// `Attack` also needs a murder on record (Modern, owner); Classic false.
    pub kill_needs_murder: bool,
    /// 0 = no decay (Classic).
    pub decay_per_day: i32,
    /// Decay stops here while a murder is on record.
    pub murder_floor: i32,
    /// `ArrestOptionDef` ids offered here, in order.
    pub options: Vec<RecordId>,
    pub jail_place: PlaceView,
    pub release_place: PlaceView,
    pub guard_class: RecordId,
}

/// The default jurisdiction's ladder and decay (the host's `crime.law.*` tunables): `Warn`,
/// `Arrest`, `Pursue` from these bounties, `Attack` from `kill_on_sight` with a murder on record;
/// `decay_per_day` forgotten each game day, never below `murder_floor` with a murder on record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StandardLadder {
    pub warn_from: i32,
    pub arrest_from: i32,
    pub pursue_from: i32,
    pub kill_on_sight: i32,
    pub decay_per_day: i32,
    pub murder_floor: i32,
}

/// The default jurisdiction's bounty stat (stats.md: `bounty` for the default).
pub const DEFAULT_BOUNTY_STAT: &str = "bounty"; // tunables: const (stat key name)
/// The default jurisdiction's guard class record.
pub const DEFAULT_GUARD_CLASS: &str = "crime.guard"; // tunables: const (record id)

impl Jurisdiction {
    /// The jurisdiction a game without jurisdiction records gets (module docs): the ladder, kill on
    /// sight only with a murder on record (Modern, owner), the ladder's decay and murder floor, jail
    /// and release at the origin until the game names a place.
    #[must_use]
    pub fn standard(id: JurisdictionId, ladder: &StandardLadder, options: Vec<RecordId>) -> Self {
        let step = |from, stance| LadderStep { from, stance };
        let origin = PlaceView { worldspace: None, pos: sf_coords::WorldPos::ORIGIN };
        Self {
            id,
            bounty_stat: StatKey::new(DEFAULT_BOUNTY_STAT),
            ladder: vec![
                step(ladder.warn_from, LawStance::Warn),
                step(ladder.arrest_from, LawStance::Arrest),
                step(ladder.pursue_from, LawStance::Pursue),
            ],
            kill_on_sight: Some(ladder.kill_on_sight),
            kill_needs_murder: true,
            decay_per_day: ladder.decay_per_day,
            murder_floor: ladder.murder_floor,
            options,
            jail_place: origin.clone(),
            release_place: origin,
            guard_class: RecordId::new(DEFAULT_GUARD_CLASS),
        }
    }
}

/// What [`LawRules::stance`] reads: one guard's view of one player.
#[derive(Clone, Copy, Debug)]
pub struct LawCtx<'a> {
    /// The bounty in the guard's own jurisdiction.
    pub bounty: i32,
    pub murder_on_record: bool,
    /// The guard holds a `Wanted` fact (ai-memory.md); `SeenWanted` heat needs it ([`crate::seen_wanted`]).
    pub wanted_known: bool,
    /// The guard's jurisdiction (`JurisdictionRules::of_law`).
    pub jurisdiction: &'a Jurisdiction,
}

/// The law's numbers (adapter, pure).
pub trait LawRules: Send + Sync {
    fn stance(&self, ctx: &LawCtx<'_>) -> LawStance;
    /// Gold to pay off `bounty`.
    fn fine(&self, bounty: i32) -> i32;
    /// Days in jail for `bounty`.
    fn jail_days(&self, bounty: i32) -> u32;
}

/// The jurisdiction's ladder: the highest step with `from <= bounty` (else `Ignore`), `Attack` at
/// `kill_on_sight` unless it needs a murder that is not on record.
#[must_use]
pub fn ladder_stance(j: &Jurisdiction, bounty: i32, murder_on_record: bool) -> LawStance {
    let kill = j.kill_on_sight.is_some_and(|k| bounty >= k) && (murder_on_record || !j.kill_needs_murder);
    if kill {
        return LawStance::Attack;
    }
    j.ladder.iter().filter(|s| s.from <= bounty).map(|s| s.stance).max().unwrap_or_default()
}

/// The framework's law: the ladder, the fine is the bounty, `max(1, bounty / bounty_per_day)` days
/// (`crime.jail.bounty_per_day`, bound by the host; Morrowind's `iDaysinPrisonMod` rule).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StandardLaw {
    pub bounty_per_day: i32,
}

impl LawRules for StandardLaw {
    fn stance(&self, ctx: &LawCtx<'_>) -> LawStance {
        ladder_stance(ctx.jurisdiction, ctx.bounty, ctx.murder_on_record)
    }

    fn fine(&self, bounty: i32) -> i32 {
        bounty.max(0)
    }

    #[allow(clippy::cast_sign_loss)] // both operands positive
    fn jail_days(&self, bounty: i32) -> u32 {
        if bounty <= 0 { 0 } else { (bounty / self.bounty_per_day.max(1)).max(1) as u32 }
    }
}

/// Daily decay: `bounty - decay_per_day x days`, never below 0, and never below `murder_floor`
/// while a murder is on record (a bounty already under the floor stays). Classic: no decay.
#[must_use]
pub fn decay(j: &Jurisdiction, bounty: i32, days: u32, murder_on_record: bool) -> i32 {
    if j.decay_per_day <= 0 || bounty <= 0 {
        return bounty;
    }
    let days = i32::try_from(days).unwrap_or(i32::MAX);
    let floor = if murder_on_record { j.murder_floor.min(bounty) } else { 0 };
    bounty.saturating_sub(j.decay_per_day.saturating_mul(days)).max(floor)
}

/// A guard's warning: `crime.law.warn_window_s` (in fixed ticks) to comply, then `Arrest`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Warning {
    pub guard: ActorKey,
    pub player: PlayerId,
    pub jurisdiction: JurisdictionId,
    pub started: u64,
}

impl Warning {
    /// The stance now: a `Warn` whose window has passed is `Arrest`; any other stance stands.
    #[must_use]
    pub fn stance_at(&self, base: LawStance, now: u64, window_ticks: u64) -> LawStance {
        if base == LawStance::Warn && now.saturating_sub(self.started) >= window_ticks {
            LawStance::Arrest
        } else {
            base
        }
    }
}

/// What an arrest option does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ArrestKind {
    /// Pay the fine; goods confiscated.
    Pay,
    /// Pay the fine, keep the goods (Morrowind `PayFineThief`).
    PayKeepGoods,
    Jail,
    /// Heat up; the guard fights.
    Resist,
    /// Heat up.
    Flee,
}

/// An arrest option (a record, kind `crime.arrest_option`; `Persuade`, `Bribe` later: LW21).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArrestOptionDef {
    pub id: RecordId,
    pub kind: ArrestKind,
}

/// One option as the dialogue shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfferedOption {
    pub id: RecordId,
    pub kind: ArrestKind,
    /// Pay: the player has the gold.
    pub available: bool,
}

/// How a session's sentence passes time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JailClock {
    /// Solo: the days pass as a rest does (owner 2026-11-25).
    PassTime,
    /// Co-op: the shared clock never moves; the days count for the jailed player only.
    Credit,
}

/// Why an arrest could not open or an option not settle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArrestRefusal {
    /// Kill on sight: no arrest, no surrender.
    KillOnSight,
    NoBounty,
    /// Already settled (a second `Pay`/`Jail` is refused).
    Closed,
    UnknownOption,
    /// Not enough gold to pay.
    NotAvailable,
    /// The host: this player already has an open session, or the guard holds another player's
    /// (crime.md "Co-op" 5: the session claims the guard).
    Busy,
    /// The host: the guard's stance doesn't allow the request (a `Warn` still in its window
    /// confronts nobody; only a `Warn` stance warns).
    Stance(LawStance),
}

/// What opens a session: a guard at `Arrest`/`Pursue`/an expired `Warn` reaching the player, or
/// the player surrendering (both go through [`ArrestSession::open`]).
#[derive(Clone, Copy, Debug)]
pub struct ArrestIn<'a> {
    pub player: PlayerId,
    pub guard: ActorKey,
    pub jurisdiction: &'a Jurisdiction,
    pub bounty: i32,
    pub murder_on_record: bool,
    pub gold: i32,
    pub clock: JailClock,
    /// The option records; the jurisdiction's `options` pick from them.
    pub defs: &'a [ArrestOptionDef],
}

/// A host-owned arrest (not saved: the guard re-offers on sight).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArrestSession {
    pub player: PlayerId,
    pub guard: ActorKey,
    /// The guard's.
    pub jurisdiction: JurisdictionId,
    pub bounty: i32,
    pub fine: i32,
    pub clock: JailClock,
    pub options: Vec<OfferedOption>,
    pub open: bool,
}

/// What settling crime asks the host to do (it maps them onto stats, inventory, AI, time).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CrimeEffect {
    TakeGold { player: PlayerId, amount: i32 },
    /// The jurisdiction's bounty stat, via `StatOp::CounterSet`.
    SetBounty { player: PlayerId, jurisdiction: JurisdictionId, value: i32 },
    /// `StolenLedger::confiscate` into the jurisdiction's evidence store.
    Confiscate { player: PlayerId, jurisdiction: JurisdictionId },
    Pardon(Pardon),
    /// Holster a drawn weapon.
    Holster { player: PlayerId },
    Heat(HeatRaise),
    GuardFights { guard: ActorKey, player: PlayerId },
    /// Fade and move (jail scene, release).
    MoveTo { player: PlayerId, place: PlaceView },
    /// The host keeps (and saves) this sentence; the local scene runs `crime.jail.scene_s`.
    SentenceStarted(Sentence),
    /// Solo: the world clock passes, as a rest does.
    AdvanceTime { hours: u32 },
    /// Co-op: the days count for this player only.
    CreditDays { player: PlayerId, days: u32 },
    /// Reputation: a `Jailed` fact (ai-memory.md).
    Jailed { player: PlayerId, jurisdiction: JurisdictionId, days: u32 },
    /// A stat change by key (Classic jail skill loss).
    StatDelta { player: PlayerId, stat: StatKey, delta: f32 },
    SentenceServed { player: PlayerId, jurisdiction: JurisdictionId, days: u32 },
    /// One skill level through the stats rules (`StatOp::RaiseSkill`): Classic jail sends `Penalty`
    /// once per day, whose sign and bounds the game's rules decide.
    RaiseSkill { player: PlayerId, skill: StatKey, source: IncreaseSource },
}

impl ArrestSession {
    /// Opens a session, or refuses under kill on sight or with no bounty.
    ///
    /// # Errors
    /// [`ArrestRefusal::KillOnSight`], [`ArrestRefusal::NoBounty`].
    pub fn open(q: &ArrestIn<'_>, rules: &dyn LawRules) -> Result<Self, ArrestRefusal> {
        let ctx = LawCtx {
            bounty: q.bounty,
            murder_on_record: q.murder_on_record,
            wanted_known: true,
            jurisdiction: q.jurisdiction,
        };
        if rules.stance(&ctx) == LawStance::Attack {
            return Err(ArrestRefusal::KillOnSight);
        }
        if q.bounty <= 0 {
            return Err(ArrestRefusal::NoBounty);
        }
        let fine = rules.fine(q.bounty);
        let options = q
            .jurisdiction
            .options
            .iter()
            .filter_map(|id| q.defs.iter().find(|d| d.id == *id))
            .map(|d| OfferedOption {
                id: d.id.clone(),
                kind: d.kind,
                available: !matches!(d.kind, ArrestKind::Pay | ArrestKind::PayKeepGoods) || q.gold >= fine,
            })
            .collect();
        Ok(Self {
            player: q.player,
            guard: q.guard,
            jurisdiction: q.jurisdiction.id.clone(),
            bounty: q.bounty,
            fine,
            clock: q.clock,
            options,
            open: true,
        })
    }

    /// Settles one option, once: the session closes whatever is chosen.
    ///
    /// # Errors
    /// [`ArrestRefusal::Closed`], [`ArrestRefusal::UnknownOption`], [`ArrestRefusal::NotAvailable`].
    pub fn choose(&mut self, option: &RecordId, s: &mut Settle<'_>) -> Result<Vec<CrimeEffect>, ArrestRefusal> {
        if !self.open {
            return Err(ArrestRefusal::Closed);
        }
        let chosen = self.options.iter().find(|o| o.id == *option).ok_or(ArrestRefusal::UnknownOption)?;
        if !chosen.available {
            return Err(ArrestRefusal::NotAvailable);
        }
        let kind = chosen.kind;
        self.open = false;
        let (player, jurisdiction) = (self.player, self.jurisdiction.clone());
        let clear = |s: &mut Settle<'_>, confiscate: bool| {
            let mut out = vec![CrimeEffect::SetBounty { player, jurisdiction: jurisdiction.clone(), value: 0 }];
            if confiscate {
                out.push(CrimeEffect::Confiscate { player, jurisdiction: jurisdiction.clone() });
            }
            out.push(CrimeEffect::Pardon(s.ledger.pardon(player, jurisdiction.clone(), s.tick)));
            out
        };
        Ok(match kind {
            ArrestKind::Pay | ArrestKind::PayKeepGoods => {
                let mut out = vec![CrimeEffect::TakeGold { player, amount: self.fine }];
                out.extend(clear(s, kind == ArrestKind::Pay));
                out.push(CrimeEffect::Holster { player });
                out
            }
            ArrestKind::Jail => {
                let sentence = Sentence {
                    player,
                    jurisdiction: jurisdiction.clone(),
                    days: s.rules.jail_days(self.bounty),
                    release_place: s.jurisdiction.release_place.clone(),
                    clock: self.clock,
                    served: false,
                };
                let mut out = clear(s, true);
                out.push(CrimeEffect::Holster { player });
                out.push(CrimeEffect::MoveTo { player, place: s.jurisdiction.jail_place.clone() });
                out.push(CrimeEffect::SentenceStarted(sentence));
                out
            }
            ArrestKind::Resist => vec![
                CrimeEffect::Heat(HeatRaise::new(player, jurisdiction, HeatCause::Resisted, s.heat, s.tick)),
                CrimeEffect::GuardFights { guard: self.guard, player },
            ],
            ArrestKind::Flee => {
                vec![CrimeEffect::Heat(HeatRaise::new(player, jurisdiction, HeatCause::Fled, s.heat, s.tick))]
            }
        })
    }
}

/// What [`ArrestSession::choose`] settles against.
pub struct Settle<'a> {
    pub jurisdiction: &'a Jurisdiction,
    /// The player's ledger in the session's jurisdiction (pardoned on pay or jail).
    pub ledger: &'a mut CrimeLedger,
    pub rules: &'a dyn LawRules,
    pub heat: &'a HeatConfig,
    pub tick: u64,
}

/// A jail sentence, saved (crime.md "Saves"); the bounty, goods and pardon were settled when it
/// started, so a resumed sentence never settles them again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sentence {
    pub player: PlayerId,
    pub jurisdiction: JurisdictionId,
    pub days: u32,
    pub release_place: PlaceView,
    pub clock: JailClock,
    pub served: bool,
}

/// The [`JailRules::served`] input.
#[derive(Clone, Copy, Debug)]
pub struct JailIn<'a> {
    pub player: PlayerId,
    pub jurisdiction: &'a JurisdictionId,
    pub days: u32,
}

/// What serving a sentence costs (adapter, pure). Classic keeps Morrowind's skill loss.
pub trait JailRules: Send + Sync {
    fn served(&self, q: &JailIn<'_>) -> Vec<CrimeEffect>;
}

/// Modern (owner Q4 2026-11-26): a reputation hit (a `Jailed` fact), no skill loss.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StandardJail;

impl JailRules for StandardJail {
    fn served(&self, q: &JailIn<'_>) -> Vec<CrimeEffect> {
        vec![CrimeEffect::Jailed { player: q.player, jurisdiction: q.jurisdiction.clone(), days: q.days }]
    }
}

impl Sentence {
    /// After the local scene: the days pass (`PassTime`) or are credited (`Credit`), the jail
    /// rules apply, the player is released. `None` once served.
    pub fn serve(&mut self, rules: &dyn JailRules) -> Option<Vec<CrimeEffect>> {
        if self.served {
            return None;
        }
        self.served = true;
        let player = self.player;
        let mut out = vec![match self.clock {
            JailClock::PassTime => CrimeEffect::AdvanceTime { hours: self.days.saturating_mul(HOURS_PER_DAY) },
            JailClock::Credit => CrimeEffect::CreditDays { player, days: self.days },
        }];
        out.extend(rules.served(&JailIn { player, jurisdiction: &self.jurisdiction, days: self.days }));
        out.push(CrimeEffect::MoveTo { player, place: self.release_place.clone() });
        out.push(CrimeEffect::SentenceServed { player, jurisdiction: self.jurisdiction.clone(), days: self.days });
        Some(out)
    }
}

impl CrimeLedger {
    /// Whether an unpardoned cause of this kind is on record (a murder: kill on sight, the floor).
    #[must_use]
    pub fn on_record(&self, kind: &RecordId) -> bool {
        self.causes.iter().any(|c| c.kind == *kind && !self.is_pardoned(c.crime))
    }
}
