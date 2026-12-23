//! Warnings and arrests on the host (`docs/specs/crime.md` "Jurisdictions, bounty and heat",
//! "Reactions, arrest, jail"; slice `LW14a`). Crime supplies the stance and settles the session; the
//! AI lane (AI29) notices, walks the guard up and fights or chases, the dialogue is the screen.
//!
//! - **Rules** ([`CrimeJurisdictions`]): the game's jurisdiction records, its arrest option records,
//!   its [`LawRules`] (`None`: [`StandardLaw`] over `crime.jail.bounty_per_day`), the jail clock of the
//!   session (solo `PassTime`) and its murder offence. A jurisdiction with no record is the default
//!   one, built from the `crime.law.*` tunables ([`Jurisdiction::standard`]).
//! - **Stance** ([`LawQuery::stance`], a system param for AI29): the guard's own jurisdiction's
//!   bounty (no bounty spreads), a murder on that ledger, then its open [`Warning`] (a `Warn` whose
//!   `crime.law.warn_window_s` passed is `Arrest`).
//! - **Requests** ([`ArrestRequest`], in write order, [`CrimeHostSystems::Arrest`] after the
//!   reports): `Warn` starts a guard's window (once: a repeat keeps the start); `Confront` opens a
//!   session when the guard is at `Arrest`, `Pursue` or an expired `Warn`; `Surrender` opens one at
//!   any stance but kill on sight; `Choose` settles the open session's option once
//!   ([`ArrestSession::choose`] on the jurisdiction's ledger, so `Pay` and `Jail` pardon there);
//!   `Dismiss` drops it unsettled (the guard died, the player left: the guard re-offers on sight).
//!   One session per player, and a session claims its guard: another player's request to that
//!   guard is refused `Busy` until it settles or is dismissed. Every outcome is an [`ArrestEvent`]; settling writes its
//!   [`CrimeEffect`]s as [`LawEffect`]s, the stream the game already applies (bounty, pardon), plus
//!   gold, confiscation, holster, heat, the fight and the sentence for the rows that apply them.
//! - **Heat** ([`CrimeArrestSettings::heat`], the `crime.heat.on_*` tunables): `Flee` and `Resist`
//!   raise it here; AI29 raises `SeenWanted` itself with [`sf_crime::seen_wanted`] over the same
//!   config.
//! - Warnings whose guard no longer stands at `Warn` (paid, pardoned, the bounty grew) are dropped
//!   each tick. Sessions and warnings are not saved (crime.md "Saves": the guard re-offers on sight).

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_time::{Fixed, Time};
use sf_crime::{
    ArrestIn, ArrestKind, ArrestOptionDef, ArrestRefusal, ArrestSession, CrimeLedger, HeatConfig, JailClock,
    Jurisdiction, JurisdictionId, LawCtx, LawRules, LawStance, Settle, StandardLadder, StandardLaw, Warning,
};
use sf_ids::{ActorKey, PlayerId};
use sf_interaction_bevy::InteractionTick;
use sf_records::RecordId;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, def};

use crate::host::CrimeView;
use crate::reports::{CrimeLaw, LawEffect};

// --- Tunables ---------------------------------------------------------------------------------

/// Gameplay metadata (net `Gameplay`, scope `Dev`, source `Guess`, live).
const fn gp<T: sf_tunables::Type>(d: Def<T>) -> Def<T> {
    d.source(Source::Guess).scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Live)
}

pub const WARN_WINDOW_S: Def<f32> = gp(def!(float "crime.law.warn_window_s" = 8.0)
    .range(2.0, 30.0)
    .help("Sim seconds a warned player has to comply before the guard arrests (KCD2, Skyrim warn beat)"));
pub const HEAT_ON_FLEE: Def<f32> = gp(def!(float "crime.heat.on_flee" = 0.5)
    .range(0.0, 1.0)
    .help("Pursuit heat raised when the player flees an arrest (AI29 cools it)"));
pub const HEAT_ON_RESIST: Def<f32> = gp(def!(float "crime.heat.on_resist" = 1.0)
    .range(0.0, 1.0)
    .help("Pursuit heat raised when the player resists an arrest"));
pub const HEAT_ON_SEEN_WANTED: Def<f32> = gp(def!(float "crime.heat.on_seen_wanted" = 0.25)
    .range(0.0, 1.0)
    .help("Pursuit heat a guard of the jurisdiction raises on seeing a player it knows is wanted"));
pub const WARN_FROM: Def<i64> = gp(def!(int "crime.law.warn_from" = 1)
    .range(0, 10_000)
    .help("Default jurisdiction: bounty from which a guard warns"));
pub const ARREST_FROM: Def<i64> = gp(def!(int "crime.law.arrest_from" = 40)
    .range(0, 10_000)
    .help("Default jurisdiction: bounty from which a guard arrests on sight"));
pub const PURSUE_FROM: Def<i64> = gp(def!(int "crime.law.pursue_from" = 1000)
    .range(0, 10_000)
    .help("Default jurisdiction: bounty from which guards chase on sight"));
pub const KILL_ON_SIGHT: Def<i64> = gp(def!(int "crime.law.kill_on_sight" = 1000)
    .range(0, 10_000)
    .help("Default jurisdiction: bounty from which guards attack, with a murder on record (no arrest offered)"));
pub const DECAY_PER_DAY: Def<i64> = gp(def!(int "crime.law.decay_per_day" = 10)
    .range(0, 1000)
    .help("Default jurisdiction: bounty forgotten per game day, 0 = none (RDR2: a bounty cools with time)"));
pub const MURDER_FLOOR: Def<i64> = gp(def!(int "crime.law.murder_floor" = 1000)
    .range(0, 10_000)
    .help("Default jurisdiction: decay stops at this bounty while a murder is on record"));
pub const JAIL_BOUNTY_PER_DAY: Def<i64> = gp(def!(int "crime.jail.bounty_per_day" = 100)
    .range(10, 1000)
    .help("Bounty served per day in jail (the framework law: max(1, bounty / this) days)"));

/// The arrest tunables, bound by [`crate::CrimeHostPlugin`].
pub const ARREST_TUNABLES: &[&dyn AnyDef] = &[
    &WARN_WINDOW_S,
    &HEAT_ON_FLEE,
    &HEAT_ON_RESIST,
    &HEAT_ON_SEEN_WANTED,
    &WARN_FROM,
    &ARREST_FROM,
    &PURSUE_FROM,
    &KILL_ON_SIGHT,
    &DECAY_PER_DAY,
    &MURDER_FLOOR,
    &JAIL_BOUNTY_PER_DAY,
];

#[allow(clippy::cast_possible_truncation)] // every bounty tunable is ranged within 0..=10000
pub(crate) const fn bounty_of(v: i64) -> i32 {
    v as i32
}

/// The values of [`ARREST_TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct CrimeArrestSettings {
    pub warn_window_s: f32,
    pub heat: HeatConfig,
    /// The default jurisdiction's ladder and decay (a game's Modern jurisdictions may read it too).
    pub ladder: StandardLadder,
    pub jail_bounty_per_day: i32,
}

impl Default for CrimeArrestSettings {
    fn default() -> Self {
        Self {
            warn_window_s: WARN_WINDOW_S.default_value(),
            heat: HeatConfig {
                on_flee: HEAT_ON_FLEE.default_value(),
                on_resist: HEAT_ON_RESIST.default_value(),
                on_seen_wanted: HEAT_ON_SEEN_WANTED.default_value(),
            },
            ladder: StandardLadder {
                warn_from: bounty_of(WARN_FROM.default_value()),
                arrest_from: bounty_of(ARREST_FROM.default_value()),
                pursue_from: bounty_of(PURSUE_FROM.default_value()),
                kill_on_sight: bounty_of(KILL_ON_SIGHT.default_value()),
                decay_per_day: bounty_of(DECAY_PER_DAY.default_value()),
                murder_floor: bounty_of(MURDER_FLOOR.default_value()),
            },
            jail_bounty_per_day: bounty_of(JAIL_BOUNTY_PER_DAY.default_value()),
        }
    }
}

// --- Rules --------------------------------------------------------------------------------------

/// The framework's arrest option records (a game names its own: Morrowind `mw.crime.arrest.*`).
pub const OPTION_PAY: &str = "crime.arrest.pay"; // tunables: const (record id)
pub const OPTION_JAIL: &str = "crime.arrest.jail"; // tunables: const (record id)
pub const OPTION_RESIST: &str = "crime.arrest.resist"; // tunables: const (record id)
pub const OPTION_FLEE: &str = "crime.arrest.flee"; // tunables: const (record id)

/// The game's law records and rules (module docs).
#[derive(Resource, Clone)]
pub struct CrimeJurisdictions {
    /// Jurisdiction records; one not listed is the default from the tunables.
    pub by_id: BTreeMap<JurisdictionId, Jurisdiction>,
    /// Arrest option records; the default jurisdiction offers them all, in this order.
    pub options: Vec<ArrestOptionDef>,
    /// `None`: [`StandardLaw`] over `crime.jail.bounty_per_day`.
    pub law: Option<Arc<dyn LawRules>>,
    /// Solo `PassTime`; a co-op session sets `Credit`.
    pub clock: JailClock,
    /// The murder offence: on record, it allows kill on sight (Modern).
    pub murder: Option<RecordId>,
    /// What serving a sentence costs (`crate::jail`); `None`: [`sf_crime::StandardJail`].
    pub jail: Option<Arc<dyn sf_crime::JailRules>>,
}

impl Default for CrimeJurisdictions {
    fn default() -> Self {
        let def = |id: &str, kind| ArrestOptionDef { id: RecordId::new(id), kind };
        Self {
            by_id: BTreeMap::new(),
            options: vec![
                def(OPTION_PAY, ArrestKind::Pay),
                def(OPTION_JAIL, ArrestKind::Jail),
                def(OPTION_RESIST, ArrestKind::Resist),
                def(OPTION_FLEE, ArrestKind::Flee),
            ],
            law: None,
            // tunables: const (session rule: solo passes time, co-op credits; crime.md "Reactions")
            clock: JailClock::PassTime,
            // tunables: const (record id: the adapter names its murder offence)
            murder: Some(RecordId::new("crime.murder")),
            jail: None,
        }
    }
}

impl CrimeJurisdictions {
    /// A jurisdiction's record, or the default one under that id.
    #[must_use]
    pub fn get(&self, id: &JurisdictionId, settings: &CrimeArrestSettings) -> Cow<'_, Jurisdiction> {
        self.by_id.get(id).map_or_else(
            || {
                let options = self.options.iter().map(|o| o.id.clone()).collect();
                Cow::Owned(Jurisdiction::standard(id.clone(), &settings.ladder, options))
            },
            Cow::Borrowed,
        )
    }

    /// The law rules in force.
    #[must_use]
    pub fn law(&self, settings: &CrimeArrestSettings) -> Arc<dyn LawRules> {
        self.law.clone().unwrap_or_else(|| Arc::new(StandardLaw { bounty_per_day: settings.jail_bounty_per_day }))
    }

    pub(crate) fn murder_on_record(&self, ledger: Option<&CrimeLedger>) -> bool {
        self.murder.as_ref().is_some_and(|m| ledger.is_some_and(|l| l.on_record(m)))
    }
}

// --- State and messages -------------------------------------------------------------------------

/// Open sessions (one per player) and guards' warnings (module docs). Not saved.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct CrimeArrests {
    sessions: BTreeMap<PlayerId, ArrestSession>,
    warnings: BTreeMap<(ActorKey, PlayerId), Warning>,
}

impl CrimeArrests {
    pub(crate) fn at_rest(&self) -> bool {
        self.sessions.is_empty() && self.warnings.is_empty()
    }

    /// The player's open session: the arrest dialogue lists its options.
    #[must_use]
    pub fn session(&self, player: PlayerId) -> Option<&ArrestSession> {
        self.sessions.get(&player)
    }

    #[must_use]
    pub fn warning(&self, guard: ActorKey, player: PlayerId) -> Option<&Warning> {
        self.warnings.get(&(guard, player))
    }

    /// The open session, for a game whose content settles it (Morrowind's guard dialogue scripts).
    pub fn session_mut(&mut self, player: PlayerId) -> Option<&mut ArrestSession> {
        self.sessions.get_mut(&player)
    }

    /// Ends the player's session if it is no longer open (the content settled it); returns it.
    pub fn end_settled(&mut self, player: PlayerId) -> Option<ArrestSession> {
        if self.sessions.get(&player).is_some_and(|s| !s.open) { self.sessions.remove(&player) } else { None }
    }
}

/// Requests to the arrest host (AI29, the dialogue, the player's input).
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub enum ArrestRequest {
    /// A guard at `Warn` spoke its warning: the window starts.
    Warn { player: PlayerId, guard: ActorKey, jurisdiction: JurisdictionId },
    /// A guard reached the player.
    Confront { player: PlayerId, guard: ActorKey, jurisdiction: JurisdictionId },
    /// The player yields to this guard.
    Surrender { player: PlayerId, guard: ActorKey, jurisdiction: JurisdictionId },
    /// The player picks an option of its open session.
    Choose { player: PlayerId, option: RecordId },
    /// The session ends unsettled.
    Dismiss { player: PlayerId },
}

/// What the arrest host did.
#[derive(Message, Clone, Debug, PartialEq)]
pub enum ArrestEvent {
    /// A warning runs until fixed tick `until`.
    Warned { player: PlayerId, guard: ActorKey, jurisdiction: JurisdictionId, until: u64 },
    /// A session opened: the dialogue shows its options.
    Opened(ArrestSession),
    Refused { player: PlayerId, guard: Option<ActorKey>, reason: ArrestRefusal },
    /// An option settled; its effects went out as `LawEffect`s.
    Settled { player: PlayerId, guard: ActorKey, jurisdiction: JurisdictionId, option: RecordId, kind: ArrestKind },
    Dismissed { player: PlayerId, guard: ActorKey },
}

// --- Stance -------------------------------------------------------------------------------------

/// A seconds tunable in fixed ticks (at least 1).
pub(crate) fn ticks_of(secs: f32, fixed: Option<&Time<Fixed>>) -> u64 {
    // tunables: const (fallback: Bevy's default fixed rate, 64 Hz, when no fixed clock exists)
    let hz = fixed.map_or(64.0, |f| 1.0 / f.timestep().as_secs_f64().max(1e-6));
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // seconds in a tunable range at a fixed rate
    let t = (f64::from(secs.max(0.0)) * hz).round() as u64;
    t.max(1)
}

/// Everything a stance reads.
struct StanceIn<'a> {
    jurisdictions: &'a CrimeJurisdictions,
    settings: &'a CrimeArrestSettings,
    law: &'a CrimeLaw,
    view: &'a CrimeView,
}

impl StanceIn<'_> {
    fn bounty(&self, player: PlayerId, j: &JurisdictionId) -> i32 {
        self.view.bounties.get(&(player, j.clone())).copied().unwrap_or(0)
    }

    /// The ladder's stance, before any warning.
    fn base(&self, player: PlayerId, j: &JurisdictionId, wanted_known: bool) -> LawStance {
        let jurisdiction = self.jurisdictions.get(j, self.settings);
        let ctx = LawCtx {
            bounty: self.bounty(player, j),
            murder_on_record: self.jurisdictions.murder_on_record(self.law.ledger(player, j)),
            wanted_known,
            jurisdiction: &jurisdiction,
        };
        self.jurisdictions.law(self.settings).stance(&ctx)
    }
}

/// The fixed tick now and the warn window in ticks.
#[derive(Clone, Copy)]
struct Clock {
    now: u64,
    window: u64,
}

impl StanceIn<'_> {
    /// Opens a session for a confronting guard (at `Arrest`, `Pursue` or an expired `Warn`) or a
    /// surrender (any stance; `ArrestSession::open` refuses kill on sight).
    fn open(
        &self,
        arrests: &CrimeArrests,
        rules: &dyn LawRules,
        at: Clock,
        (player, guard, j): (PlayerId, ActorKey, &JurisdictionId),
        surrender: bool,
    ) -> Result<ArrestSession, ArrestRefusal> {
        // One session per player, and the session claims its guard (crime.md "Co-op" 5).
        if arrests.sessions.contains_key(&player) || arrests.sessions.values().any(|s| s.guard == guard) {
            return Err(ArrestRefusal::Busy);
        }
        if !surrender {
            let base = self.base(player, j, true);
            let stance = match arrests.warnings.get(&(guard, player)) {
                Some(w) if w.jurisdiction == *j => w.stance_at(base, at.now, at.window),
                _ => base,
            };
            match stance {
                LawStance::Arrest | LawStance::Pursue => {}
                LawStance::Attack => return Err(ArrestRefusal::KillOnSight),
                LawStance::Ignore => return Err(ArrestRefusal::NoBounty),
                LawStance::Warn => return Err(ArrestRefusal::Stance(LawStance::Warn)),
            }
        }
        let jurisdiction = self.jurisdictions.get(j, self.settings);
        ArrestSession::open(
            &ArrestIn {
                player,
                guard,
                jurisdiction: &jurisdiction,
                bounty: self.bounty(player, j),
                murder_on_record: self.jurisdictions.murder_on_record(self.law.ledger(player, j)),
                gold: self.view.gold.get(&player).copied().unwrap_or(0),
                clock: self.jurisdictions.clock,
                defs: &self.jurisdictions.options,
            },
            rules,
        )
    }
}

/// The guard stance AI29 acts on (module docs).
#[derive(SystemParam)]
pub struct LawQuery<'w> {
    jurisdictions: Res<'w, CrimeJurisdictions>,
    settings: Res<'w, CrimeArrestSettings>,
    arrests: Res<'w, CrimeArrests>,
    law: Res<'w, CrimeLaw>,
    view: Res<'w, CrimeView>,
    tick: Res<'w, InteractionTick>,
    fixed: Option<Res<'w, Time<Fixed>>>,
}

impl LawQuery<'_> {
    /// Whether `jurisdiction` holds crimes of `player` it only has a description for.
    #[must_use]
    pub fn described(&self, player: PlayerId, jurisdiction: &JurisdictionId) -> bool {
        self.law.ledger(player, jurisdiction).is_some_and(|l| !l.held.is_empty())
    }

    /// What `guard`, enforcing `jurisdiction`, does about `player` now.
    #[must_use]
    pub fn stance(&self, player: PlayerId, guard: ActorKey, jurisdiction: &JurisdictionId, wanted_known: bool) -> LawStance {
        let s = StanceIn { jurisdictions: &self.jurisdictions, settings: &self.settings, law: &self.law, view: &self.view };
        let base = s.base(player, jurisdiction, wanted_known);
        let window = ticks_of(self.settings.warn_window_s, self.fixed.as_deref());
        match self.arrests.warning(guard, player) {
            Some(w) if w.jurisdiction == *jurisdiction => w.stance_at(base, self.tick.0.0, window),
            _ => base,
        }
    }

    /// The heat config AI29 raises `SeenWanted` with.
    #[must_use]
    pub fn heat(&self) -> HeatConfig {
        self.settings.heat
    }
}

// --- System -------------------------------------------------------------------------------------

/// The messages [`advance_arrests`] writes.
#[derive(SystemParam)]
pub struct ArrestOut<'w> {
    events: MessageWriter<'w, ArrestEvent>,
    effects: MessageWriter<'w, LawEffect>,
}

/// Requests in write order, then stale warnings dropped (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub fn advance_arrests(
    mut requests: MessageReader<ArrestRequest>,
    mut arrests: ResMut<CrimeArrests>,
    mut law: ResMut<CrimeLaw>,
    jurisdictions: Res<CrimeJurisdictions>,
    settings: Res<CrimeArrestSettings>,
    view: Res<CrimeView>,
    tick: Res<InteractionTick>,
    fixed: Option<Res<Time<Fixed>>>,
    mut out: ArrestOut,
) {
    let now = tick.0.0;
    let window = ticks_of(settings.warn_window_s, fixed.as_deref());
    let rules = jurisdictions.law(&settings);
    let arrests = &mut *arrests;
    for request in requests.read() {
        let s = StanceIn { jurisdictions: &jurisdictions, settings: &settings, law: &law, view: &view };
        match request {
            ArrestRequest::Warn { player, guard, jurisdiction } => {
                let base = s.base(*player, jurisdiction, true);
                if base != LawStance::Warn {
                    out.events.write(ArrestEvent::Refused {
                        player: *player,
                        guard: Some(*guard),
                        reason: ArrestRefusal::Stance(base),
                    });
                    continue;
                }
                let w = arrests.warnings.entry((*guard, *player)).or_insert_with(|| Warning {
                    guard: *guard,
                    player: *player,
                    jurisdiction: jurisdiction.clone(),
                    started: now,
                });
                if w.jurisdiction != *jurisdiction {
                    *w = Warning { guard: *guard, player: *player, jurisdiction: jurisdiction.clone(), started: now };
                }
                out.events.write(ArrestEvent::Warned {
                    player: *player,
                    guard: *guard,
                    jurisdiction: jurisdiction.clone(),
                    until: w.started.saturating_add(window),
                });
            }
            ArrestRequest::Confront { player, guard, jurisdiction } | ArrestRequest::Surrender { player, guard, jurisdiction } => {
                let surrender = matches!(request, ArrestRequest::Surrender { .. });
                let at = Clock { now, window };
                match s.open(arrests, rules.as_ref(), at, (*player, *guard, jurisdiction), surrender) {
                    Ok(session) => {
                        out.events.write(ArrestEvent::Opened(session.clone()));
                        arrests.sessions.insert(*player, session);
                    }
                    Err(reason) => {
                        out.events.write(ArrestEvent::Refused { player: *player, guard: Some(*guard), reason });
                    }
                }
            }
            ArrestRequest::Choose { player, option } => {
                let Some(session) = arrests.sessions.get_mut(player) else {
                    out.events.write(ArrestEvent::Refused { player: *player, guard: None, reason: ArrestRefusal::Closed });
                    continue;
                };
                let j = jurisdictions.get(&session.jurisdiction, &settings).into_owned();
                let ledger = law.ledgers.entry((*player, j.id.clone())).or_default();
                let mut settle = Settle { jurisdiction: &j, ledger, rules: rules.as_ref(), heat: &settings.heat, tick: now };
                let kind = session.options.iter().find(|o| o.id == *option).map(|o| o.kind);
                match (session.choose(option, &mut settle), kind) {
                    (Ok(effects), Some(kind)) => {
                        let guard = session.guard;
                        arrests.sessions.remove(player);
                        arrests.warnings.retain(|(_, p), w| !(*p == *player && w.jurisdiction == j.id));
                        for e in effects {
                            out.effects.write(LawEffect(e));
                        }
                        out.events.write(ArrestEvent::Settled {
                            player: *player,
                            guard,
                            jurisdiction: j.id.clone(),
                            option: option.clone(),
                            kind,
                        });
                    }
                    (result, _) => {
                        // `choose` refuses an option the session doesn't offer: `Ok` always has a kind.
                        let reason = result.err().unwrap_or(ArrestRefusal::UnknownOption);
                        out.events.write(ArrestEvent::Refused { player: *player, guard: Some(session.guard), reason });
                    }
                }
            }
            ArrestRequest::Dismiss { player } => {
                if let Some(session) = arrests.sessions.remove(player) {
                    out.events.write(ArrestEvent::Dismissed { player: *player, guard: session.guard });
                }
            }
        }
    }
    let s = StanceIn { jurisdictions: &jurisdictions, settings: &settings, law: &law, view: &view };
    arrests.warnings.retain(|(_, player), w| s.base(*player, &w.jurisdiction, true) == LawStance::Warn);
}

