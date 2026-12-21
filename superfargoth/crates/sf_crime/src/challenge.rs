//! Challenge kinds (crime-locks.md "The pick seam", slice `LW11a`): a minigame is a data record, Rust
//! holds only the solver of each mechanic. Names no lock: it moves unchanged to `sf_challenge` when
//! pickpocket is its second user.
//!
//! - **Records** ([`register_kinds`]): `sf.challenge.kind` ([`ChallengeKindDef`]: solver, view,
//!   fallback, named `params`, the `simplified` patch) and `sf.challenge.slot` ([`ChallengeSlotDef`]:
//!   a use's `default` and `auto` kinds). Defaults in `superfargoth/base/framework/records/challenges.ron`.
//! - **Which kind runs** ([`ChallengeCatalog::choose`] then [`ChallengeCatalog::resolve`]): the lock's
//!   kind, else the tool's, else the slot's `default`; a kind whose solver is not registered (or whose
//!   view the client lacks) gives way to its `fallback`; every chain ends in [`ROLL`]. A fallback
//!   cycle is a load error ([`ChallengeCatalog::new`]).
//! - **Params** ([`resolve_params`]): each solver declares its numbers ([`ParamDef`]); an unknown or
//!   out-of-range value is a warning and the default is used.
//! - **The contract** ([`ChallengeStart`], [`ChallengeInput`], [`ChallengeEvent`], [`ChallengeEnd`],
//!   [`ChallengeSolver`]): every kind takes the same start and gives the same results, so the lock
//!   rules never know which kind ran. Pure and fixed-step: same start and inputs, same events.
//! - **[`RollSolver`]**: the chance roll, the first kind (Classic, auto, probe): no input, one step,
//!   one use ([`ChallengeEvent::Wear`]), [`ChallengeEnd::Success`] or [`ChallengeEnd::Failed`].
//!
//! Two words beyond the 2026-12-20 contract, both needed by the roll (crime-locks.md as built):
//! `Wear` (a use spent without a jam) and `Failed` (the attempt is over and lost), plus
//! `ChallengeStart::{chance, attempt}` (the roll's percent and the attempt count it seeds from).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};

use crate::lock::{roll_percent, splitmix64};

/// Record kind of a challenge kind ([`ChallengeKindDef`]).
pub const KIND_KIND: &str = "sf.challenge.kind";
/// Record kind of a challenge slot ([`ChallengeSlotDef`]).
pub const SLOT_KIND: &str = "sf.challenge.slot";
/// The kind and solver every fallback chain ends in.
pub const ROLL: &str = "roll";
/// The slots of the lock rules.
pub const SLOT_PICK: &str = "lock.pick";
pub const SLOT_PROBE: &str = "lock.probe";

/// One kind of minigame (crime-locks.md "Kinds and slots are records").
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChallengeKindDef {
    /// The registered solver that runs it.
    pub solver: String,
    /// The client view it needs (`None`: no view, e.g. the roll).
    pub view: Option<String>,
    /// The kind to run when this one cannot.
    pub fallback: Option<String>,
    /// Named numbers for the solver ([`ParamDef`]).
    pub params: BTreeMap<String, f32>,
    /// The Simplified option's patch of `params` (`LW11d`).
    pub simplified: BTreeMap<String, f32>,
}

/// One use of the challenges: which kind it runs by default and under the Auto option.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChallengeSlotDef {
    pub default: String,
    pub auto: String,
}

/// Registers the two kinds; the adapter calls this from its record registration.
///
/// # Errors
/// A kind name already registered with another type.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<ChallengeKindDef>(KIND_KIND)?;
    db.register_serde::<ChallengeSlotDef>(SLOT_KIND)
}

/// A load error of the catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChallengeError {
    /// Following `fallback` from this kind comes back to a kind already seen.
    FallbackCycle(String),
}

/// The kinds and slots in force (merged records).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChallengeCatalog {
    kinds: BTreeMap<RecordId, ChallengeKindDef>,
    slots: BTreeMap<RecordId, ChallengeSlotDef>,
}

impl ChallengeCatalog {
    /// A catalog from its rows.
    ///
    /// # Errors
    /// A fallback cycle.
    pub fn new(
        kinds: impl IntoIterator<Item = (RecordId, ChallengeKindDef)>,
        slots: impl IntoIterator<Item = (RecordId, ChallengeSlotDef)>,
    ) -> Result<Self, ChallengeError> {
        let catalog = Self { kinds: kinds.into_iter().collect(), slots: slots.into_iter().collect() };
        for start in catalog.kinds.keys() {
            let mut seen = BTreeSet::new();
            let mut at = Some(start.clone());
            while let Some(id) = at {
                if !seen.insert(id.clone()) {
                    return Err(ChallengeError::FallbackCycle(start.as_str().to_owned()));
                }
                at = catalog.kinds.get(&id).and_then(|k| k.fallback.as_deref()).map(RecordId::new);
            }
        }
        Ok(catalog)
    }

    /// The catalog of the merged records.
    ///
    /// # Errors
    /// A fallback cycle.
    pub fn from_records(db: &RecordDb) -> Result<Self, ChallengeError> {
        Self::new(
            db.iter::<ChallengeKindDef>().map(|(id, k)| (id.clone(), k.clone())),
            db.iter::<ChallengeSlotDef>().map(|(id, s)| (id.clone(), s.clone())),
        )
    }

    #[must_use]
    pub fn kind(&self, id: &RecordId) -> Option<&ChallengeKindDef> {
        self.kinds.get(id)
    }

    #[must_use]
    pub fn slot(&self, id: &str) -> Option<&ChallengeSlotDef> {
        self.slots.get(&RecordId::new(id))
    }

    /// The first choice: the lock's kind, else the tool's, else the slot's `default` (else [`ROLL`]).
    #[must_use]
    pub fn choose(&self, slot: &str, lock: Option<&RecordId>, tool: Option<&RecordId>) -> RecordId {
        lock.or(tool).cloned().unwrap_or_else(|| {
            self.slot(slot).filter(|s| !s.default.is_empty()).map_or_else(|| RecordId::new(ROLL), |s| RecordId::new(&s.default))
        })
    }

    /// Follows `fallback` from `first` until a kind can run (`runnable`: its solver is registered and
    /// its view, if any, is there). Ends in [`ROLL`] when the chain runs out.
    #[must_use]
    pub fn resolve(&self, first: &RecordId, runnable: impl Fn(&ChallengeKindDef) -> bool) -> RecordId {
        let mut at = first.clone();
        // A cycle is refused at load; the bound keeps a hand-built catalog safe too.
        for _ in 0..=self.kinds.len() {
            let Some(kind) = self.kinds.get(&at) else { break };
            if runnable(kind) {
                return at;
            }
            match kind.fallback.as_deref() {
                Some(next) => at = RecordId::new(next),
                None => break,
            }
        }
        RecordId::new(ROLL)
    }
}

/// One number a solver reads, declared like a tunable (crime-locks.md "Kinds and slots are records").
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParamDef {
    pub name: &'static str,
    pub unit: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
}

/// A kind's resolved numbers: every declared param, given or default.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Params(pub BTreeMap<String, f32>);

impl Params {
    /// The value of `name` (0 when the solver did not declare it).
    #[must_use]
    pub fn get(&self, name: &str) -> f32 {
        self.0.get(name).copied().unwrap_or(0.0)
    }
}

/// Resolves a kind's `given` numbers against its solver's `defs`; unknown names and out-of-range
/// values push a warning (the default is used).
#[must_use]
pub fn resolve_params(defs: &[ParamDef], given: &BTreeMap<String, f32>, warnings: &mut Vec<String>) -> Params {
    for name in given.keys().filter(|n| !defs.iter().any(|d| d.name == n.as_str())) {
        warnings.push(format!("unknown challenge param `{name}`"));
    }
    Params(
        defs.iter()
            .map(|d| {
                let v = match given.get(d.name) {
                    Some(v) if v.is_finite() && (d.min..=d.max).contains(v) => *v,
                    Some(v) => {
                        warnings.push(format!("challenge param `{}` = {v} outside {}..={} {}", d.name, d.min, d.max, d.unit));
                        d.default
                    }
                    None => d.default,
                };
                (d.name.to_owned(), v)
            })
            .collect(),
    )
}

/// The one option's two in-kind modes (Auto swaps the kind; `LW11d`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChallengeMode {
    #[default]
    Normal,
    Simplified,
}

impl ChallengeKindDef {
    /// The kind's numbers under `mode`: `params`, patched by `simplified` in that mode.
    #[must_use]
    pub fn params_for(&self, mode: ChallengeMode) -> BTreeMap<String, f32> {
        let mut out = self.params.clone();
        if mode == ChallengeMode::Simplified {
            out.extend(self.simplified.iter().map(|(k, v)| (k.clone(), *v)));
        }
        out
    }
}

/// The same start for every kind (crime-locks.md "The contract").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChallengeStart {
    pub kind: RecordId,
    /// [`rules_version`] of the kind record and its solver.
    pub rules_version: u64,
    /// Per object, without player, attempt or tick ("Leaving and returning").
    pub seed: u64,
    /// Attempts on this object since load (the roll mixes it into its seed).
    pub attempt: u32,
    /// Difficulty 0..=4: the lock's tier.
    pub rank: u8,
    /// The skill term over its full value, 0..=1.
    pub term01: f32,
    /// The roll's success chance in percent (the rules' chance under the roll mode).
    pub chance: f32,
    /// Uses left on the held tool item.
    pub tools: u32,
    /// Per jam (`LockRules` snap chance of the tier).
    pub break_chance: f32,
    /// Mastery (LW11c): the share of steps a snap keeps, and steps done at the start.
    pub keep_on_break: f32,
    pub auto_steps: u8,
    pub mode: ChallengeMode,
}

/// One tick of player input (stick and mouse send the same stream).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChallengeInput {
    /// Ticks since the start.
    pub tick: u32,
    pub axes: [i16; 2],
    pub buttons: u8,
}

/// What a step did (closed; kinds are open).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChallengeEvent {
    /// A jam: one tool use, a failed-pick noise.
    Jam,
    /// The tool broke.
    Snap,
    /// A step set (quiet).
    Step { done: u8, of: u8 },
    /// One use spent without a jam (the roll's attempt).
    Wear,
}

/// How a session ended (closed).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChallengeEnd {
    Success,
    /// Left: no outcome, no wear, no noise (jams already paid stay paid).
    Abort,
    OutOfTools,
    /// The attempt is lost (the roll's miss).
    Failed,
}

/// A solver's own state: plain data, so host and client step the same thing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SolverState(pub Vec<i64>);

/// One mechanic (crime-locks.md "The contract"). Pure, fixed-step.
pub trait ChallengeSolver: Send + Sync {
    /// The numbers it reads from a kind's `params`.
    fn params(&self) -> &'static [ParamDef];
    /// Bumped when the solver's rules change (part of [`rules_version`]).
    fn version(&self) -> u32 {
        1
    }
    fn start(&self, s: &ChallengeStart, p: &Params) -> SolverState;
    /// Once per fixed tick; `input` is the tick's input, if any.
    fn step(
        &self,
        st: &mut SolverState,
        s: &ChallengeStart,
        p: &Params,
        input: Option<&ChallengeInput>,
        events: &mut Vec<ChallengeEvent>,
    ) -> Option<ChallengeEnd>;
    /// 0..=1.
    fn progress(&self, st: &SolverState) -> f32;
}

/// The hash of a kind record and its solver's version (FNV-1a over the record's debug text, which
/// lists params in key order).
#[must_use]
pub fn rules_version(kind: &ChallengeKindDef, solver_version: u32) -> u64 {
    // tunables: const (FNV-1a offset basis and prime, a hash definition)
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0100_0000_01b3; // tunables: const (FNV-1a prime)
    let text = format!("{kind:?}/{solver_version}");
    text.bytes().fold(FNV_OFFSET, |h, b| (h ^ u64::from(b)).wrapping_mul(FNV_PRIME))
}

/// A session's seed: splitmix64 over (object, lock level), so the spot is the same on return and
/// after a reload and changes only with the level ("Leaving and returning").
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub const fn session_seed(object: u128, level: i32) -> u64 {
    let h = splitmix64((object >> 64) as u64);
    let h = splitmix64(h ^ object as u64);
    splitmix64(h ^ level as u32 as u64)
}

/// The chance roll (crime-locks.md "The first two kinds"): one step, one use, the seeded roll
/// against `ChallengeStart::chance`. Seeds from (session seed, attempt): a reload replays the same
/// first roll.
#[derive(Clone, Copy, Debug, Default)]
pub struct RollSolver;

impl ChallengeSolver for RollSolver {
    fn params(&self) -> &'static [ParamDef] {
        &[]
    }

    fn start(&self, _s: &ChallengeStart, _p: &Params) -> SolverState {
        SolverState(vec![0])
    }

    fn step(
        &self,
        st: &mut SolverState,
        s: &ChallengeStart,
        _p: &Params,
        _input: Option<&ChallengeInput>,
        events: &mut Vec<ChallengeEvent>,
    ) -> Option<ChallengeEnd> {
        let roll = roll_percent(splitmix64(s.seed ^ u64::from(s.attempt)));
        st.0 = vec![1];
        events.push(ChallengeEvent::Wear);
        Some(if roll < s.chance { ChallengeEnd::Success } else { ChallengeEnd::Failed })
    }

    fn progress(&self, st: &SolverState) -> f32 {
        if st.0.first().copied().unwrap_or(0) > 0 { 1.0 } else { 0.0 }
    }
}
