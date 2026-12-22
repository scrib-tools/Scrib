//! Offences, `assess`, the per-jurisdiction [`CrimeLedger`] and [`Pardon`], the [`WitnessQuery`]
//! seam (crime.md "Offences as data", "Jurisdictions, bounty and heat", "Witnesses (the AI seam)",
//! "Reports and recognition"; `LW2`).
//!
//! An [`OffenceAttempt`] is the one input. The host looks its kind up in the [`OffenceTable`] (an
//! unknown kind is an error), asks the AI lane's [`WitnessQuery`] who observed it, and calls
//! [`assess`], which is pure and adds **no bounty** (decision 2): bounty lands only when a report is
//! delivered. [`assess`] returns each witness's reaction (data the host forwards to AI and stats),
//! the [`ReportPlan`] (who walks a report to which law, with what recognition) and the crime's
//! jurisdiction (the place's, fixed at sight). A batch that anyone saw gets its [`CrimeId`] from
//! [`CrimeLedger::open`]; paying files a [`Pardon`] that calms every witness of an id at or below
//! it (`OpenMW` `player.cpp` 414-426, `actors.cpp` 1203-1223 at `ca5e2576`, made data).

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use sf_ai::AwarenessBand;
use sf_coords::WorldPos;
use sf_ids::{ActorKey, PlayerId};
use sf_records::RecordId;
use sf_world::{PlacementId, WorldspaceId};

/// A jurisdiction: the id of its `crime.jurisdiction` record (or the game's one default).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct JurisdictionId(pub RecordId);

/// One offence batch, increasing per (player, jurisdiction) [`CrimeLedger`]. `0` is
/// [`CrimeId::NONE`]: no crime (`OpenMW`'s `-1`); the first opened id is `1`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CrimeId(pub u64);

impl CrimeId {
    /// No crime: never opened, never pardoned.
    pub const NONE: Self = Self(0);
}

/// Where something happens: the input of [`JurisdictionRules::at`], a report post, a cause's place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlaceView {
    /// `None` for an interior cell.
    pub worldspace: Option<WorldspaceId>,
    pub pos: WorldPos,
}

/// What [`JurisdictionRules::of_law`] reads of an actor.
#[derive(Clone, Debug, PartialEq)]
pub struct LawActorView {
    pub actor: ActorKey,
    pub class: Option<RecordId>,
    /// Faction memberships (stats.md).
    pub groups: Vec<RecordId>,
    /// The actor's placed position.
    pub post: PlaceView,
}

/// Whose law holds where, and who enforces it (adapter, pure, event rate: `LW0f`).
pub trait JurisdictionRules: Send + Sync {
    /// Whose law holds at a place.
    fn at(&self, p: &PlaceView) -> JurisdictionId;
    /// Whose law this actor enforces; `None` = not law.
    fn of_law(&self, a: &LawActorView) -> Option<JurisdictionId>;
}

/// How much bounty an offence is worth, computed at delivery (never at [`assess`]).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum BountyRule {
    /// A fixed sum.
    Flat(i32),
    /// `max(min, trunc(arg x mult))`: theft by value (`OpenMW` `max(1, int(arg x fCrimeStealing))`).
    PerValue { mult: f32, min: i32 },
    /// The attempt's `arg` as is (a script's own sum).
    FromArg,
}

impl BountyRule {
    /// The sum for an attempt's `arg`.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // values far below 2^24; trunc is the rule
    pub fn amount(&self, arg: i32) -> i32 {
        match *self {
            Self::Flat(n) => n,
            Self::PerValue { mult, min } => ((arg as f32 * mult).trunc() as i32).max(min),
            Self::FromArg => arg,
        }
    }
}

/// Who counts as having observed an offence, from a [`Witness`]'s sight and hearing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WitnessRule {
    /// Only sight (theft in view).
    Seen,
    /// Sight, or the victim when the attempt says it is aware (a pickpocket caught).
    SeenOrVictimAware,
    /// Sight, or the victim always (assault: `OpenMW` forces `victimAware`).
    VictimAlwaysAware,
    /// Sight or hearing (murder: `OpenMW` "hearing suffices").
    Heard,
}

impl WitnessRule {
    /// Whether this witness observed the attempt.
    #[must_use]
    pub fn observed(self, w: &Witness, victim_aware: bool) -> bool {
        w.saw
            || match self {
                Self::Seen => false,
                Self::SeenOrVictimAware => w.is_victim && victim_aware,
                Self::VictimAlwaysAware => w.is_victim,
                Self::Heard => w.heard,
            }
    }
}

/// An amount for one role: a flat number, or one per unit of the attempt's `arg` (value).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Amount {
    #[default]
    Zero,
    Flat(f32),
    PerArg(f32),
}

impl Amount {
    /// The amount for an attempt's `arg`.
    #[must_use]
    #[allow(clippy::cast_precision_loss)] // values far below 2^24
    pub fn of(self, arg: i32) -> f32 {
        match self {
            Self::Zero => 0.0,
            Self::Flat(x) => x,
            Self::PerArg(x) => x * arg as f32,
        }
    }
}

/// One rules input per role: witnesses, and the victim.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RoleAmounts {
    pub witness: Amount,
    pub victim: Amount,
}

impl RoleAmounts {
    /// The amount for this role.
    #[must_use]
    pub fn of(&self, is_victim: bool, arg: i32) -> f32 {
        if is_victim { self.victim.of(arg) } else { self.witness.of(arg) }
    }
}

/// Fight added to witnesses and victim (a [`ReactionRules`] input).
pub type Provocation = RoleAmounts;
/// Disposition lost by witnesses and victim (a [`ReactionRules`] input).
pub type DispositionHit = RoleAmounts;

/// Whom a delivered report expels from a faction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExpelRule {
    #[default]
    None,
    /// The victim's faction, when the offender is in it.
    VictimFaction,
    /// The attempt's `faction` (an owning faction).
    NamedFaction,
    /// With a victim that can hold faction ranks (Morrowind: an NPC, not a creature), its primary
    /// faction (none: no expulsion); otherwise the attempt's `faction` (`OpenMW` `reportCrime`,
    /// `mechanicsmanagerimp.cpp` 1469-1487 at `ca5e2576`).
    VictimElseNamed,
}

impl ExpelRule {
    /// The faction a delivered report expels from, before the host checks the offender is in it.
    /// `victim` is set for a victim that holds faction ranks, with its primary faction; `named` is
    /// the attempt's `faction`.
    #[must_use]
    pub fn faction(self, victim: Option<Option<&RecordId>>, named: Option<&RecordId>) -> Option<RecordId> {
        match self {
            Self::None => None,
            Self::VictimFaction => victim.flatten().cloned(),
            Self::NamedFaction => named.cloned(),
            Self::VictimElseNamed => match victim {
                Some(primary) => primary.cloned(),
                None => named.cloned(),
            },
        }
    }
}

/// An offence, a record of kind `crime.offence` (theft, pickpocket, trespass, assault, murder, ...:
/// an open set, filled by the adapter).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OffenceDef {
    pub id: RecordId,
    pub bounty: BountyRule,
    pub witness: WitnessRule,
    pub provoke: Provocation,
    pub disposition: DispositionHit,
    #[serde(default)]
    pub expels: ExpelRule,
    /// Witness bark concept (`BarkCue`, dialogue-rules.md "Barks").
    #[serde(default)]
    pub say: Option<RecordId>,
}

/// An attempt whose kind is not in the [`OffenceTable`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownOffence(pub RecordId);

impl fmt::Display for UnknownOffence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown offence kind `{}`", self.0)
    }
}

impl std::error::Error for UnknownOffence {}

/// The offence defs by id (the adapter's records).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OffenceTable(pub BTreeMap<RecordId, OffenceDef>);

impl OffenceTable {
    /// Adds or replaces a def (later mods win).
    pub fn insert(&mut self, def: OffenceDef) {
        self.0.insert(def.id.clone(), def);
    }

    /// The def of an attempt's kind.
    ///
    /// # Errors
    /// [`UnknownOffence`] when no def has that id.
    pub fn get(&self, kind: &RecordId) -> Result<&OffenceDef, UnknownOffence> {
        self.0.get(kind).ok_or_else(|| UnknownOffence(kind.clone()))
    }
}

/// The one offence input, emitted by gameplay code (takes, doors, hits, kills, beds, forced
/// locks, spells; scripts through `CrimeCommand`). A follower acting on its leader's command
/// files it with the leader as `offender`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OffenceAttempt {
    pub offender: PlayerId,
    pub kind: RecordId,
    pub victim: Option<ActorKey>,
    /// The object it was done to (taken from, forced, broken).
    pub subject: Option<PlacementId>,
    /// The item taken or destroyed (a theft's [`BountyCause::item`]).
    pub item: Option<RecordId>,
    /// Value or sum (theft: the item value; script: the bounty).
    pub arg: i32,
    /// An owning faction (expulsion, `ExpelRule::NamedFaction`).
    pub faction: Option<RecordId>,
    /// The victim knows, seen or not (a pickpocket caught: [`WitnessRule::SeenOrVictimAware`]).
    pub victim_aware: bool,
    /// Where it happened: the crime's jurisdiction and the witness query's centre.
    pub place: PlaceView,
    pub tick: u64,
}

/// The [`WitnessQuery`] input (event time, tier-independent: ai.md "Perception and stimuli").
#[derive(Clone, Debug, PartialEq)]
pub struct WitnessRequest {
    pub offender: PlayerId,
    pub at: WorldPos,
    pub kind: RecordId,
    pub victim: Option<ActorKey>,
    pub rule: WitnessRule,
    pub radius_m: f32,
    pub tick: u64,
}

impl WitnessRequest {
    /// The request for an attempt of this def, within `radius_m` (a tunable of the host).
    #[must_use]
    pub fn for_attempt(attempt: &OffenceAttempt, def: &OffenceDef, radius_m: f32) -> Self {
        Self {
            offender: attempt.offender,
            at: attempt.place.pos,
            kind: attempt.kind.clone(),
            victim: attempt.victim,
            rule: def.witness,
            radius_m,
            tick: attempt.tick,
        }
    }
}

/// One actor the AI lane says was there.
#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::struct_excessive_bools)] // independent facts of the AI query (crime.md "Witnesses")
pub struct Witness {
    pub actor: ActorKey,
    pub saw: bool,
    pub heard: bool,
    pub is_victim: bool,
    /// False for the offender's allies and followers, another player, the dead, the `Downed` and
    /// actors already fighting the victim.
    pub can_report: bool,
    pub band: AwarenessBand,
    /// Sight visibility in [0, 1] (recognition).
    pub visibility: f32,
}

/// Who observed an offence, now. One implementation, `sf_ai_bevy`'s event-time query (`AI8b`,
/// `LW9`); tests use a fake; no stand-in (decision 7).
pub trait WitnessQuery {
    fn witnesses(&self, q: &WitnessRequest) -> Vec<Witness>;
}

/// A [`Witness`] plus what the host knows of it: whose law it enforces
/// ([`JurisdictionRules::of_law`]) and whether it knows the offender (the adapter says).
#[derive(Clone, Debug, PartialEq)]
pub struct WitnessView {
    pub witness: Witness,
    pub law: Option<JurisdictionId>,
    pub knows_offender: bool,
}

/// What a witness does at sight. A bark rides beside it ([`Response::say`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reaction {
    #[default]
    Ignore,
    Flee,
    Fight,
    Pursue,
}

/// A [`ReactionRules`] answer for one witness.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub reaction: Reaction,
    pub disposition_delta: i32,
    /// Base Fight added (Classic: `int(fight)` at `Fight + fight >= 100`).
    pub fight_delta: i32,
    /// The disposition change edits the base; otherwise it lasts until a [`Pardon`].
    pub permanent: bool,
    /// Bark concept (`BarkCue`).
    pub say: Option<RecordId>,
}

/// One witness's reaction, forwarded by the host (`Pursue`/`Fight`/`Flee` to the AI lane as
/// directive requests, deltas to stats).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WitnessReaction {
    pub witness: ActorKey,
    pub response: Response,
}

/// The [`ReactionRules`] input for one witness.
#[derive(Clone, Copy, Debug)]
pub struct ReactionIn<'a> {
    pub def: &'a OffenceDef,
    pub attempt: &'a OffenceAttempt,
    pub witness: &'a WitnessView,
    /// This witness observed it ([`WitnessRule::observed`]).
    pub observed: bool,
    /// Anyone observed it (Classic reacts with every candidate once seen).
    pub seen: bool,
}

/// Witness reactions from the witness's data (alarm, fight, guard flag) and the offence def
/// (adapter, pure; the impl may hold borrowed per-call views of its actors).
pub trait ReactionRules: Send + Sync {
    /// `None`: this witness does nothing.
    fn react(&self, q: &ReactionIn<'_>) -> Option<Response>;
}

/// Where a report goes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ReportTarget {
    Guard(ActorKey),
    Post(PlaceView),
}

/// How well a witness knows who did it (decision 4), fixed at sight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Recognition {
    /// Charges nothing; feeds AI23 suspicion only.
    #[default]
    Unknown,
    /// The guard learns the look; the sum waits in [`CrimeLedger::held`] until identified.
    Description,
    /// Charges the bounty at delivery.
    Identified,
}

/// The [`RecognitionRules`] input.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RecognitionIn {
    pub band: AwarenessBand,
    pub visibility: f32,
    /// Highest `Disguise` the offender wears, in [0, 1].
    pub disguise: f32,
    pub is_law: bool,
    pub knows_offender: bool,
}

/// The recognition tier at sight (pure; standard and classic rules: `LW2b`).
pub trait RecognitionRules: Send + Sync {
    fn tier(&self, q: &RecognitionIn) -> Recognition;
}

/// The [`ReportRules`] input for one reporting candidate.
#[derive(Clone, Copy, Debug)]
pub struct ReportIn<'a> {
    pub def: &'a OffenceDef,
    pub attempt: &'a OffenceAttempt,
    pub witness: &'a WitnessView,
    pub observed: bool,
    /// The crime's jurisdiction (prefer its law).
    pub jurisdiction: &'a JurisdictionId,
}

/// Who reports and where to (adapter, pure: nav distance to the crime's law, Classic's alarm).
pub trait ReportRules: Send + Sync {
    /// `None`: this witness files no report.
    fn target(&self, q: &ReportIn<'_>) -> Option<ReportTarget>;

    /// Whether a bribe or threat stops a report on its way (pure; the impl seeds any roll from
    /// [`StopIn::seed`](crate::StopIn::seed)). Default: never (Classic: Morrowind has no such
    /// dialogue, crime-adapter.md "Open questions" 1).
    fn stop(&self, q: &crate::StopIn<'_>) -> bool {
        let _ = q;
        false
    }
}

/// One report a witness will walk.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlannedReport {
    pub reporter: ActorKey,
    pub target: ReportTarget,
    pub recognition: Recognition,
}

/// The reports of one offence: at most one per witness with `can_report`, in actor order.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ReportPlan(pub Vec<PlannedReport>);

/// Everything [`assess`] reads. The host resolves the def ([`OffenceTable::get`]) and the
/// witnesses ([`WitnessQuery`] + [`WitnessView`]).
#[derive(Clone, Copy)]
pub struct OffenceCtx<'a> {
    pub attempt: &'a OffenceAttempt,
    pub def: &'a OffenceDef,
    pub witnesses: &'a [WitnessView],
    /// Highest `Disguise` the offender wears, in [0, 1].
    pub disguise: f32,
    pub jurisdictions: &'a dyn JurisdictionRules,
    pub reactions: &'a dyn ReactionRules,
    pub reports: &'a dyn ReportRules,
    pub recognition: &'a dyn RecognitionRules,
}

/// What [`assess`] answers. No bounty: it lands only at delivery.
#[derive(Clone, Debug, PartialEq)]
pub struct Assessment {
    /// The crime's jurisdiction: the place's, fixed at sight, copied into each report.
    pub jurisdiction: JurisdictionId,
    /// Anyone observed it; only then does the host open a [`CrimeId`] and file reports.
    pub seen: bool,
    /// In actor order.
    pub per_witness: Vec<WitnessReaction>,
    pub reports: ReportPlan,
}

/// Assess an offence at sight: reactions, reports, jurisdiction (pure, total over any witness
/// list, never touches bounty). Witnesses are walked in [`ActorKey`] order, a repeated actor once,
/// so the answer does not depend on the query's order. It is seen only when a witness with
/// `can_report` observed it (an ally or a corpse that saw counts for nothing: `OpenMW`
/// `commitCrime` skips actors failing `canReportCrime`, MM 1167-1170). Reports need it seen and
/// the reporter's `can_report`; a law witness is its own target (it delivers next tick).
#[must_use]
pub fn assess(ctx: &OffenceCtx<'_>) -> Assessment {
    assess_inner(ctx, false)
}

/// [`assess`] of an offence reported though nobody saw it (`OpenMW`: an unseen assault on a guard
/// runs `reportCrime` anyway, MM 1188-1196): `seen` is set, so the rules react and report as for
/// a seen one (each witness's own `observed` unchanged).
#[must_use]
pub fn assess_reported(ctx: &OffenceCtx<'_>) -> Assessment {
    assess_inner(ctx, true)
}

fn assess_inner(ctx: &OffenceCtx<'_>, reported: bool) -> Assessment {
    let attempt = ctx.attempt;
    let def = ctx.def;
    let jurisdiction = ctx.jurisdictions.at(&attempt.place);

    let mut order: Vec<&WitnessView> = ctx.witnesses.iter().collect();
    order.sort_by_key(|w| w.witness.actor);
    order.dedup_by_key(|w| w.witness.actor);

    let observed: Vec<bool> = order.iter().map(|w| def.witness.observed(&w.witness, attempt.victim_aware)).collect();
    let seen = reported || order.iter().zip(&observed).any(|(w, &o)| o && w.witness.can_report);

    let mut per_witness = Vec::new();
    let mut reports = Vec::new();
    for (w, &observed) in order.iter().zip(&observed) {
        let q = ReactionIn { def, attempt, witness: w, observed, seen };
        if let Some(response) = ctx.reactions.react(&q) {
            per_witness.push(WitnessReaction { witness: w.witness.actor, response });
        }
        if !seen || !w.witness.can_report {
            continue;
        }
        let q = ReportIn { def, attempt, witness: w, observed, jurisdiction: &jurisdiction };
        let Some(target) = ctx.reports.target(&q) else { continue };
        let target = if w.law.is_some() { ReportTarget::Guard(w.witness.actor) } else { target };
        // A victim that knows was face to face with the offender: only a disguise hides who it was.
        let faced = w.witness.is_victim && attempt.victim_aware;
        let recognition = ctx.recognition.tier(&RecognitionIn {
            band: if faced { AwarenessBand::Alerted } else { w.witness.band },
            visibility: if faced { 1.0 } else { w.witness.visibility },
            disguise: ctx.disguise,
            is_law: w.law.is_some(),
            knows_offender: w.knows_offender,
        });
        reports.push(PlannedReport { reporter: w.witness.actor, target, recognition });
    }
    Assessment { jurisdiction, seen, per_witness, reports: ReportPlan(reports) }
}

/// Why a bounty was charged (decision 3, fairness), listed in the journal and stats (LW17).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BountyCause {
    pub crime: CrimeId,
    pub kind: RecordId,
    pub reporter: ActorKey,
    pub place: PlaceView,
    pub item: Option<RecordId>,
    pub recognition: Recognition,
    pub tick: u64,
}

/// One player's record in one jurisdiction: crime ids, causes of charged bounty, and sums held
/// back by `Description` reports until the player is identified.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CrimeLedger {
    /// The id the next [`open`](Self::open) hands out.
    pub next_id: CrimeId,
    /// Every id at or below is pardoned.
    pub paid_through: CrimeId,
    #[serde(default)]
    pub causes: Vec<BountyCause>,
    #[serde(default)]
    pub held: Vec<(CrimeId, i32)>,
}

impl Default for CrimeLedger {
    fn default() -> Self {
        Self { next_id: CrimeId(1), paid_through: CrimeId::NONE, causes: Vec::new(), held: Vec::new() }
    }
}

impl CrimeLedger {
    /// A new offence batch's id (`OpenMW` `newCrimeId`): opened only for a batch someone saw.
    pub fn open(&mut self) -> CrimeId {
        let id = self.next_id;
        self.next_id = CrimeId(id.0 + 1);
        id
    }

    /// Whether `id` is pardoned here.
    #[must_use]
    pub fn is_pardoned(&self, id: CrimeId) -> bool {
        id != CrimeId::NONE && id <= self.paid_through
    }

    /// A guard identified the player from a learned description (`CrimeCommand::Identify`): every
    /// held sum leaves [`held`](Self::held) and is returned, to be added to the bounty.
    pub fn identify(&mut self) -> i32 {
        self.held.drain(..).fold(0, |sum, (_, s)| sum.saturating_add(s))
    }

    /// Pay up (fine, jail, a bounty write reaching 0: `OpenMW` `recordCrimeId`): every opened id is
    /// pardoned and held sums are dropped. Returns the event the host emits.
    pub fn pardon(&mut self, player: PlayerId, jurisdiction: JurisdictionId, tick: u64) -> Pardon {
        self.paid_through = CrimeId(self.next_id.0 - 1);
        self.held.clear();
        Pardon { player, jurisdiction, through: self.paid_through, tick }
    }
}

/// Witnesses of `player`'s crime ids at or below `through`, in `jurisdiction`, calm down and restore their
/// disposition; AI29 ends the pursuit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pardon {
    pub player: PlayerId,
    pub jurisdiction: JurisdictionId,
    pub through: CrimeId,
    pub tick: u64,
}

impl Pardon {
    /// Whether a witness remembering `id` of `player`'s crimes in `jurisdiction` calms down (ids
    /// count per player and jurisdiction, so all three must match).
    #[must_use]
    pub fn calms(&self, player: PlayerId, jurisdiction: &JurisdictionId, id: CrimeId) -> bool {
        player == self.player && *jurisdiction == self.jurisdiction && id != CrimeId::NONE && id <= self.through
    }
}
