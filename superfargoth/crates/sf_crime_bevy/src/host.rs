//! The crime host (`docs/specs/crime.md` "Commands and events", crime-locks.md "The gate",
//! "Requests and rules"). Slice `LW6`: lock and trap state as world state, the activation gate,
//! the forced, spelled and scripted lock changes, takes into the per-player stolen ledgers and
//! theft offences, and the stolen-goods veto for the game's trade host.
//!
//! - **State** (host-owned, net rule 5): [`ObjectLaws`] (each placed object's [`ObjectLaw`]: the
//!   content base the adapter fills plus what play changed, the sparse overlay `sf/crime` saves,
//!   `LW7`) and [`StolenLedgers`] (one [`StolenLedger`] per player). Nothing outside the host
//!   systems writes them (net rule 2): clients and scripts send [`LockRequest`], [`CrimeCommand`],
//!   the game's take paths write [`ItemTaken`] after the take.
//! - **The game's view** ([`CrimeView`]): which handle and key each player has, where it stands,
//!   the keys every actor holds, faction ranks, set lifting globals, actor conditions, never-take
//!   objects and the game day. The game keeps it current; the host only reads it.
//! - **Gate** ([`lock_gate`], `Update`, `ActivationSystems::Gates`): every pending use on an object
//!   with an [`ObjectLaw`] goes through [`gate_activation`] (the verb's class from
//!   [`CrimeHostRules::verbs`], `None` = the primary use = [`CrimeHostRules::primary`]). `Locked`
//!   refuses `locked`, `TrapSprung` refuses `trap_sprung`; a key use passes. A use sees the
//!   settlements of the uses before it in the same frame (one trap fires once), and every change
//!   is queued and applied on the next fixed tick (crime-locks.md "The gate").
//! - **Fixed tick** ([`CrimeHostSystems::Apply`], after `BashSystems::Land`), in order: the gate's
//!   settlements ([`LockChanged`], [`TrapSprung`]); `Bashed` blows on locks as `Force`;
//!   [`LockRequest`]s (`Force`, `Open` spell, `Lock` spell); `Pick` and `Probe` open challenge
//!   sessions, stepped once per tick (`crate::challenge`, `LW11a`);
//!   [`CrimeCommand`]s (script `Lock`/`Unlock`: no offence); every [`LockAttempted`] (a pick or probe
//!   that earned a skill use also as [`LockSkillUsed`], for the game's stats); trespass and
//!   vandalism as [`OffenceAttempted`] for the player; an owned object a player broke ([`ObjectBroken`]) is vandalism too,
//!   worth what was destroyed; then [`ItemTaken`] (lot + theft offence),
//!   [`StolenConfiscated`] (the victim takes its goods back, then a theft offence), [`HeldChanged`]
//!   (reconcile: a clamp, so after the moves) and the daily cooling, each change as [`StolenChanged`]. Then
//!   [`mirror_key_tags`] tags the players who carry the key of the lock they look at, [`mirror_lock_tags`] keeps `locked` and `trapped` in `InteractionStateTags` (insert/remove
//!   only: other systems write other tags of the same placement).
//! - **Offences** are filed, not judged: [`OffenceAttempted`] carries the framework
//!   [`OffenceAttempt`] for the witness and report host (`LW9a`). An actor (NPC) culprit files none
//!   (`LW10`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use bevy_app::{App, FixedUpdate, Plugin, Update};
use bevy_ecs::prelude::*;
use sf_coords::WorldPos;
use sf_crime::{
    ActorTargetState, ActorView, Confiscated, Cooling, FenceRules, FenceTable, Gate, LockConfig, LockOutcome, LockRules, LockState,
    MerchantView, NoFences, ObjectLaw, ObjectLawSave, OffenceAttempt, OwnerCtx, OwnerKey, OwnerRules, Ownership, OwnershipVerdict,
    PlaceView, REASON_LOCKED, REASON_TRAP_SPRUNG, RecordFences, SaleLine, SkillUse, StandardLockRules, StatView, Tool, StandardOwnership, StandardUse, StolenLedger,
    StolenRefusal, TAG_HAS_KEY, TAG_LOCKED, TAG_TRAPPED, Taken, UseCtx, UseRules, UseVerdict, VerbClass, VetoPolicy, force,
    JurisdictionId, gate_activation, is_trespass, is_vandalism, lock_spell, open_spell, script_lock, script_unlock, settle_gate,
    sale_price, stolen_veto,
};
use sf_ids::{ActorKey, PlayerId, PlayerKey};
use sf_interaction::{TagId, UserKey};
use sf_interaction_bevy::{
    ActivationSystems, BashSystems, Bashed, FocusCandidates, FocusOwnedSystems, FocusState, InteractionStateTags, InteractionTick,
    InteractionUser, PendingUses, PlayerFocus, TakeOffences, UseApproved,
};
use sf_records::{RecordDb, RecordId};
use sf_rpg::Holder;
use sf_rpg::service::TradeLine;
use sf_script_bevy::sf_script::Handle;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, def};
use sf_tunables_bevy::TunablesAppExt;
use sf_world::PlacementId;

use crate::pursuit;
use crate::rest::{LawStage, ReportStage, apply_awake, jail_awake, law_awake, reports_awake, tags_awake};
use crate::reports::{
    CrimeLaw, CrimeLawRules, CrimeReportSettings, DESCRIBE_AT, IDENTIFY_AT, LawCommand, LawEffect, OffenceAssessed,
    OffenceCommitted, REPORT_TIMEOUT_S, ReportFiled, ReportStateChanged, ReportUpdate, advance_reports, file_assessed,
};

// --- Tunables ---------------------------------------------------------------------------------

/// Gameplay metadata of the host tunables (net `Gameplay`, scope `Dev`, source `Guess`, live).
const fn gp<T: sf_tunables::Type>(d: Def<T>) -> Def<T> {
    d.source(Source::Guess).scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Live)
}

pub const TIER_APPRENTICE: Def<i64> = gp(def!(int "lock.tier_levels.apprentice" = 20)
    .range(1, 100)
    .help("Lowest lock level shown as Apprentice (crime-locks.md lock.tier_levels; Skyrim's five tiers)"));
pub const TIER_ADEPT: Def<i64> = gp(def!(int "lock.tier_levels.adept" = 40)
    .range(1, 100)
    .help("Lowest lock level shown as Adept"));
pub const TIER_EXPERT: Def<i64> = gp(def!(int "lock.tier_levels.expert" = 60)
    .range(1, 100)
    .help("Lowest lock level shown as Expert"));
pub const TIER_MASTER: Def<i64> = gp(def!(int "lock.tier_levels.master" = 80)
    .range(1, 100)
    .help("Lowest lock level shown as Master"));
pub const HP_PER_LEVEL: Def<u32> = gp(def!(count "lock.hp_per_level" = 2)
    .range(0, 20)
    .help("Force damage a lock takes per lock level before it gives way, hp per level"));
pub const COOL_DAYS: Def<u32> = gp(def!(count "crime.stolen.cool_days" = 7)
    .range(1, 60)
    .help("Game days after which a stolen lot is no longer hot (Modern; KCD2 hot goods)"));
pub const COOL_DISTANCE_M: Def<f32> = gp(def!(float "crime.stolen.cool_distance_m" = 2000.0)
    .range(0.0, 50000.0)
    .help("Distance from where a lot was taken past which it is no longer hot, m (0 = off; Modern)"));
pub const FENCE_PRICE_MULT: Def<f32> = gp(def!(float "crime.fence.fresh_price_mult" = 0.5)
    .range(0.1, 1.0)
    .help("Price fraction a fence pays for hot goods, unless its sf.crime.fence row names its own"));
pub const FENCES_ON: Def<bool> = gp(def!(bool "crime.fence.enabled" = false)
    .help("Merchants with an sf.crime.fence row buy hot goods below their price; off = everybody refuses them"));

/// The host tunables, bound by [`CrimeHostPlugin`].
pub const HOST_TUNABLES: &[&dyn AnyDef] =
    &[&TIER_APPRENTICE, &TIER_ADEPT, &TIER_EXPERT, &TIER_MASTER, &HP_PER_LEVEL, &COOL_DAYS, &COOL_DISTANCE_M, &FENCE_PRICE_MULT, &FENCES_ON];

/// The values of [`HOST_TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct CrimeHostSettings {
    pub lock: LockConfig,
    pub cool_days: u32,
    pub cool_distance_m: f32,
    pub fence_price_mult: f32,
    /// Whether the fence records count ([`FENCES_ON`]).
    pub fences: bool,
}

impl Default for CrimeHostSettings {
    fn default() -> Self {
        Self {
            lock: LockConfig {
                tier_levels: [
                    i32_of(TIER_APPRENTICE.default_value()),
                    i32_of(TIER_ADEPT.default_value()),
                    i32_of(TIER_EXPERT.default_value()),
                    i32_of(TIER_MASTER.default_value()),
                ],
                hp_per_level: HP_PER_LEVEL.default_value(),
                skill: None,
            },
            cool_days: COOL_DAYS.default_value(),
            cool_distance_m: COOL_DISTANCE_M.default_value(),
            fence_price_mult: FENCE_PRICE_MULT.default_value(),
            fences: FENCES_ON.default_value(),
        }
    }
}

#[allow(clippy::cast_possible_truncation)] // ranged 1..=100
const fn i32_of(v: i64) -> i32 {
    v as i32
}

// --- Rules and the game's view ------------------------------------------------------------------

/// The offence records the host files (the adapter's ids: Morrowind `mw.crime.theft`, ...).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostOffences {
    pub theft: RecordId,
    pub trespass: RecordId,
    pub vandalism: RecordId,
}

/// The game's rules for the host. Rule slots left `None` use the framework defaults bound from
/// [`CrimeHostSettings`].
#[derive(Resource, Clone)]
pub struct CrimeHostRules {
    /// `None`: [`StandardLockRules`] over [`CrimeHostSettings::lock`].
    pub locks: Option<Arc<dyn LockRules>>,
    pub owners: Arc<dyn OwnerRules>,
    pub uses: Arc<dyn UseRules>,
    /// `None`: the [`CrimeFences`] records while `crime.fence.enabled` is on, else nobody ([`fence_rules`]).
    pub fences: Option<Arc<dyn FenceRules>>,
    pub veto: VetoPolicy,
    /// `None`: `Cooling::Modern` from the settings; Classic sets `Permanent`.
    pub cooling: Option<Cooling>,
    /// Verb tag -> class (the adapter's verbs); unlisted verbs are `Other`.
    pub verbs: BTreeMap<TagId, VerbClass>,
    /// The class of a use with no verb (the target's primary use: doors and containers open).
    pub primary: VerbClass,
    pub offences: HostOffences,
    /// The level a script `Lock` with no level sets (the adapter's default).
    pub script_lock_level: i32,
}

impl Default for CrimeHostRules {
    fn default() -> Self {
        Self {
            locks: None,
            // tunables: const (rule slot: the framework default rules, the adapter replaces them)
            owners: Arc::new(StandardOwnership),
            // tunables: const (rule slot: the framework default rules, the adapter replaces them)
            uses: Arc::new(StandardUse),
            fences: None,
            veto: VetoPolicy::Hot,
            cooling: None,
            verbs: BTreeMap::new(),
            primary: VerbClass::Open,
            offences: HostOffences {
                // tunables: const (record id: the adapter names its offence records)
                theft: RecordId::new("crime.theft"),
                // tunables: const (record id: the adapter names its offence records)
                trespass: RecordId::new("crime.trespass"),
                // tunables: const (record id: the adapter names its offence records)
                vandalism: RecordId::new("crime.vandalism"),
            },
            // tunables: const (content data: the adapter's script Lock default level; 0 = none set)
            script_lock_level: 0,
        }
    }
}

/// One player as the host sees it (the game keeps it current).
#[derive(Clone, Debug, PartialEq)]
pub struct CrimePlayer {
    pub id: PlayerId,
    pub key: PlayerKey,
    /// Its script handle (`sf_script_bevy::PLAYER` for the host's player).
    pub handle: Handle,
    /// Where it stands: an offence's place.
    pub place: PlaceView,
    /// Its position in the space cooling measures in (an interior's exterior entrance).
    pub exterior: WorldPos,
}

/// What the game tells the host about the world (crime.md "Ownership": the host fills the rules'
/// inputs). Never gameplay state: the game rewrites it as its own state changes.
#[derive(Resource, Clone, Debug, Default)]
pub struct CrimeView {
    pub players: Vec<CrimePlayer>,
    /// The key items each actor (player or NPC, by script handle) holds.
    pub keys: BTreeMap<Handle, Vec<RecordId>>,
    /// Each player's rank in each faction it belongs to.
    pub ranks: BTreeMap<(PlayerId, RecordId), i32>,
    /// The lifting globals (`Ownership::lifted_by`) whose value is nonzero.
    pub lifted: BTreeSet<RecordId>,
    /// Actors not awake and well (absent = `Awake`).
    pub actor_states: BTreeMap<ActorKey, ActorTargetState>,
    /// Objects taking from is always a crime (the adapter's evidence chests).
    pub never_take: BTreeSet<PlacementId>,
    /// `GameTime::day`: lot days and cooling.
    pub day: u32,
    /// Each player's bounty per jurisdiction, from the game's bounty stats (absent = 0): report
    /// delivery adds to it (`LW9a`).
    pub bounties: BTreeMap<(PlayerId, JurisdictionId), i32>,
    /// Each player's current jurisdiction (the game's `JurisdictionRules::at` of its place, or its
    /// arrest's): "wanted" reads its bounty (`LW-AI1`), a change is `JurisdictionEntered`.
    pub current: BTreeMap<PlayerId, JurisdictionId>,
    /// Each player's gold (absent = 0): an arrest offers `Pay` only when it covers the fine (`LW14`).
    pub gold: BTreeMap<PlayerId, i32>,
    /// Each player's lock tools and the stats its pick and probe read (absent: no tool held).
    pub tools: BTreeMap<PlayerId, LockTools>,
    /// Each trap source's probe difficulty (the game's: Morrowind the trap spell's cost; absent = 0).
    pub trap_difficulty: BTreeMap<RecordId, f32>,
}

/// A player's lock tools as the game readies them (`OpenMW`: the equipped lockpick or probe) and the
/// stats the lock rules read (`PickIn::picker`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LockTools {
    pub stats: StatView,
    pub pick: Option<Tool>,
    pub probe: Option<Tool>,
}

impl CrimeView {
    #[must_use]
    pub fn player(&self, id: PlayerId) -> Option<&CrimePlayer> {
        self.players.iter().find(|p| p.id == id)
    }

    pub(crate) fn by_key(&self, key: PlayerKey) -> Option<&CrimePlayer> {
        self.players.iter().find(|p| p.key == key)
    }

    fn owned_for(&self, rules: &dyn OwnerRules, player: &CrimePlayer, ownership: &Ownership) -> OwnershipVerdict {
        let rank = match &ownership.owner {
            sf_crime::Owner::Faction { id, .. } => self.ranks.get(&(player.id, id.clone())).copied(),
            _ => None,
        };
        let lifted = ownership.lifted_by.as_ref().is_some_and(|g| self.lifted.contains(g));
        rules.owned_for(&OwnerCtx { ownership, taker: ActorKey::player(player.key), rank, lifted })
    }
}

// --- State --------------------------------------------------------------------------------------

/// Every placed object's [`ObjectLaw`]: the content base and what play changed (module docs).
#[derive(Resource, Clone, Debug, Default)]
pub struct ObjectLaws {
    base: BTreeMap<PlacementId, ObjectLaw>,
    changed: BTreeMap<PlacementId, ObjectLaw>,
    /// Loaded overlay entries whose object has no base yet (its cell is not loaded): applied by
    /// [`ObjectLaws::insert_base`], saved again as they are.
    pending: BTreeMap<PlacementId, ObjectLawSave>,
    /// Objects whose interaction tags need a refresh.
    dirty: BTreeSet<PlacementId>,
}

impl ObjectLaws {
    /// The adapter's content law of `object` (loading a cell; a later call replaces it). A loaded
    /// save entry waiting for it applies now.
    pub fn insert_base(&mut self, object: PlacementId, law: ObjectLaw) {
        if let Some(entry) = self.pending.remove(&object) {
            let now = entry.apply(&law);
            if now == law {
                self.changed.remove(&object);
            } else {
                self.changed.insert(object, now);
            }
        } else if self.changed.get(&object) == Some(&law) {
            self.changed.remove(&object);
        }
        self.base.insert(object, law);
        self.dirty.insert(object);
    }

    pub(crate) fn is_dirty(&self) -> bool {
        !self.dirty.is_empty()
    }

    /// The object's law now (changed, else content).
    #[must_use]
    pub fn get(&self, object: PlacementId) -> Option<&ObjectLaw> {
        self.changed.get(&object).or_else(|| self.base.get(&object))
    }

    /// The objects play changed, with their law now.
    pub fn changed(&self) -> impl Iterator<Item = (PlacementId, &ObjectLaw)> {
        self.changed.iter().map(|(k, v)| (*k, v))
    }

    /// The `sf/crime` overlay (`LW7`): what changed from each base, plus the loaded entries still
    /// waiting for their cell; ordered by object.
    #[must_use]
    pub fn overlay(&self) -> Vec<ObjectLawSave> {
        let mut out: BTreeMap<PlacementId, ObjectLawSave> = self.pending.clone();
        for (object, now) in &self.changed {
            let base = self.base.get(object).cloned().unwrap_or_default();
            if let Some(entry) = ObjectLawSave::diff(*object, &base, now) {
                out.insert(*object, entry);
            }
        }
        out.into_values().collect()
    }

    /// Load (full replace): every change goes, then each entry applies to its base, or waits for
    /// it.
    pub fn restore(&mut self, overlay: Vec<ObjectLawSave>) {
        let old: Vec<PlacementId> = self.changed.keys().chain(self.pending.keys()).copied().collect();
        self.dirty.extend(old);
        self.changed.clear();
        self.pending.clear();
        for entry in overlay {
            let object = entry.object;
            let base = self.base.get(&object).cloned();
            let waits = base.is_none();
            // What was made in play never gets a base: its entry stands on its own until one comes.
            let base = base.unwrap_or_default();
            let now = entry.apply(&base);
            if now != base {
                self.changed.insert(object, now);
            }
            if waits {
                self.pending.insert(object, entry);
            }
            self.dirty.insert(object);
        }
    }

    /// What came out of the container `from` lies on its own as `piece` (it broke): still its owner's, neither locked nor trapped.
    /// Saved as a change, for an object made in play has no content base.
    pub fn pass_on(&mut self, from: PlacementId, piece: PlacementId) {
        let Some(ownership) = self.get(from).map(|l| Ownership::contents_of(&l.ownership)) else { return };
        if ownership != Ownership::default() {
            self.set(piece, ObjectLaw { ownership, ..ObjectLaw::default() });
        }
    }

    /// Host only: `object`'s law becomes `law`; equal to its base, the change goes.
    pub(crate) fn set(&mut self, object: PlacementId, law: ObjectLaw) {
        self.pending.remove(&object);
        if self.base.get(&object) == Some(&law) {
            self.changed.remove(&object);
        } else {
            self.changed.insert(object, law);
        }
        self.dirty.insert(object);
    }
}

/// Each player's stolen goods.
#[derive(Resource, Clone, Debug, Default)]
pub struct StolenLedgers(pub(crate) BTreeMap<PlayerId, StolenLedger>);

impl StolenLedgers {
    /// For a host step that moves a player's goods and their lots together.
    pub fn of_mut(&mut self, player: PlayerId) -> &mut StolenLedger {
        self.0.entry(player).or_default()
    }

    #[must_use]
    pub fn get(&self, player: PlayerId) -> Option<&StolenLedger> {
        self.0.get(&player)
    }

    /// A player's ledger for a game's own confiscation (an arrest's `Confiscate` into its evidence chest).
    pub fn get_mut(&mut self, player: PlayerId) -> Option<&mut StolenLedger> {
        self.0.get_mut(&player)
    }

    /// The stolen-goods check of a sale (crime.md "Fences and stolen goods in services") for the
    /// game's trade host: `held(item)` is what the player holds before the deal. On `Confiscate`
    /// the trade host moves the goods and writes [`StolenConfiscated`]. `fences`: [`fence_rules`]' (a
    /// confiscation does not depend on them).
    ///
    /// # Errors
    /// The [`StolenRefusal`] that stops the deal.
    pub fn vet_sale(
        &self,
        rules: &CrimeHostRules,
        fences: &dyn FenceRules,
        player: PlayerId,
        lines: &[TradeLine],
        held: impl Fn(&RecordId) -> u32,
        merchant: &MerchantView,
    ) -> Result<(), StolenRefusal> {
        let Some(ledger) = self.0.get(&player) else { return Ok(()) };
        stolen_veto(ledger, lines, held, merchant, fences, rules.veto)
    }

    /// What `merchant` pays `player` for one line of a sale ([`sale_price`]), by the same `fences` and rules as
    /// [`Self::vet_sale`].
    pub fn sale_price(
        &self,
        rules: &CrimeHostRules,
        fences: &dyn FenceRules,
        player: PlayerId,
        line: SaleLine<'_>,
        merchant: &MerchantView,
        plain: impl Fn(u32) -> i64,
    ) -> i64 {
        match self.0.get(&player) {
            Some(ledger) => sale_price(ledger, line, merchant, fences, rules.veto, plain),
            None => plain(line.count),
        }
    }
}

/// Gate settlements waiting for the next fixed tick (host-internal).
#[derive(Resource, Clone, Debug, Default)]
pub struct GateWork(Vec<(PlacementId, Handle, Gate)>);

impl GateWork {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

// --- Messages -------------------------------------------------------------------------------------

/// A lock action a player asks for (crime-locks.md `LockRequest`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LockAction {
    /// Opens a pick session with the player's held pick (`crate::challenge`).
    Pick { object: PlacementId },
    /// Opens a probe session with the player's held probe on the object's trap.
    Probe { object: PlacementId },
    /// Forcing damage (an attack on the lock); `Bashed` blows become this.
    Force { object: PlacementId, damage: u32 },
    /// An Open spell of `magnitude`.
    Open { object: PlacementId, magnitude: i32 },
    /// A Lock spell of `magnitude`.
    Lock { object: PlacementId, magnitude: i32 },
}

/// Client to host: a player's lock action (reach and the spell are checked by the sender).
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct LockRequest {
    pub player: PlayerId,
    pub action: LockAction,
}

/// Scripts to host (`Lock`/`Unlock`): no roll, no trespass, no noise.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub enum CrimeCommand {
    Lock { object: PlacementId, level: Option<i32> },
    Unlock { object: PlacementId },
}

/// Where a take came from (crime.md `TakenFrom`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TakenFrom {
    /// A placed item picked up from the world, or what a placed container holds (its owner is its contents').
    Placement(PlacementId),
    /// An actor's inventory: its own things. A container with a law on record is read as its placement; one
    /// without would be taken for an actor, so a game sends containers as [`Self::Placement`].
    Holder(Holder),
}

/// The game's take paths, after the take: the host derives ownership, the lot and the offence.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct ItemTaken {
    pub player: PlayerId,
    pub from: TakenFrom,
    pub item: RecordId,
    pub count: u32,
    /// Value of one piece (the theft's argument is `value × count`; the money item: 1).
    pub value: i32,
    /// The game's money item: an offence, never a lot.
    pub currency: bool,
}

/// The game, once an object is destroyed for good and someone did it: the host derives ownership and the offence.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObjectBroken {
    pub object: PlacementId,
    pub culprit: UserKey,
    /// The value destroyed: the object and what was lost in it (the offence's argument).
    pub value: i32,
}

/// The game, after any change of what a player holds of `item` (sold, dropped, used).
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct HeldChanged {
    pub player: PlayerId,
    pub item: RecordId,
    pub held: u32,
}

/// The game's trade host after a `Confiscate` veto moved the goods back to the victim merchant.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct StolenConfiscated {
    pub player: PlayerId,
    pub merchant: MerchantView,
    pub goods: Vec<Confiscated>,
    /// The theft offence's argument (the goods' value).
    pub value: i32,
}

/// Host to clients: an object's lock or trap changed (one for every player).
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct LockChanged {
    pub object: PlacementId,
    pub lock: Option<LockState>,
    pub trap: Option<RecordId>,
    pub tick: u64,
}

/// Host to clients: a trap fired at `actor`; the game casts `source` on it.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct TrapSprung {
    pub object: PlacementId,
    pub actor: Handle,
    pub source: RecordId,
    pub tick: u64,
}

/// Host to clients: a player's lock action and its outcome.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct LockAttempted {
    pub player: PlayerId,
    pub object: PlacementId,
    pub outcome: LockOutcome,
    pub tick: u64,
}

/// Host to the game: a player's successful pick or probe earned a skill use (`Attempt::skill`,
/// crime-locks.md "skill use through its skill-use seam"). The game maps the attempt to its stat
/// op (the skill's use kind is the game's). Written by the pick and probe sessions (`LW11a`).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LockSkillUsed {
    pub player: PlayerId,
    pub skill: SkillUse,
    pub tick: u64,
}

/// Host to clients: the stolen count of `item` a player carries now.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct StolenChanged {
    pub player: PlayerId,
    pub item: RecordId,
    pub count: u32,
    pub tick: u64,
}

/// An offence filed for the witness and report host (`LW9a`).
#[derive(Message, Clone, Debug, PartialEq)]
pub struct OffenceAttempted(pub OffenceAttempt);

// --- Plugin ---------------------------------------------------------------------------------------

/// Binds `crate::arrest::ARREST_TUNABLES` into `CrimeArrestSettings`.
fn bind_arrest(app: &mut App) {
    use crate::arrest::{
        ARREST_FROM, CrimeArrestSettings as S, DECAY_PER_DAY, HEAT_ON_FLEE, HEAT_ON_RESIST, HEAT_ON_SEEN_WANTED, JAIL_BOUNTY_PER_DAY,
        KILL_ON_SIGHT, MURDER_FLOOR, PURSUE_FROM, WARN_FROM, WARN_WINDOW_S, bounty_of,
    };
    let _ = app.add_tunable(&WARN_WINDOW_S).bind_resource(|s: &mut S, v| s.warn_window_s = v);
    let _ = app.add_tunable(&HEAT_ON_FLEE).bind_resource(|s: &mut S, v| s.heat.on_flee = v);
    let _ = app.add_tunable(&HEAT_ON_RESIST).bind_resource(|s: &mut S, v| s.heat.on_resist = v);
    let _ = app.add_tunable(&HEAT_ON_SEEN_WANTED).bind_resource(|s: &mut S, v| s.heat.on_seen_wanted = v);
    let _ = app.add_tunable(&WARN_FROM).bind_resource(|s: &mut S, v| s.ladder.warn_from = bounty_of(v));
    let _ = app.add_tunable(&ARREST_FROM).bind_resource(|s: &mut S, v| s.ladder.arrest_from = bounty_of(v));
    let _ = app.add_tunable(&PURSUE_FROM).bind_resource(|s: &mut S, v| s.ladder.pursue_from = bounty_of(v));
    let _ = app.add_tunable(&KILL_ON_SIGHT).bind_resource(|s: &mut S, v| s.ladder.kill_on_sight = bounty_of(v));
    let _ = app.add_tunable(&DECAY_PER_DAY).bind_resource(|s: &mut S, v| s.ladder.decay_per_day = bounty_of(v));
    let _ = app.add_tunable(&MURDER_FLOOR).bind_resource(|s: &mut S, v| s.ladder.murder_floor = bounty_of(v));
    let _ = app.add_tunable(&JAIL_BOUNTY_PER_DAY).bind_resource(|s: &mut S, v| s.jail_bounty_per_day = bounty_of(v));
}

/// The host's fixed-tick sets (module docs).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CrimeHostSystems {
    /// Lock work, then takes and the ledgers.
    Apply,
    /// The game's assessment of this tick's `OffenceAttempted` (its witness query and rules) into
    /// `OffenceAssessed` (`crate::reports`).
    Assess,
    /// Reports filed, advanced and delivered; law commands (`crate::reports`).
    Reports,
    /// Warnings and arrest sessions (`crate::arrest`), then the daily bounty decay (`crate::decay`).
    Arrest,
    /// Who concerns every observer: wanted here, caught offending (`crate::concern`).
    Concern,
    /// Jail sentences held, scenes begun, sentences served (`crate::jail`).
    Jail,
    /// `locked` / `trapped` into `InteractionStateTags`.
    Tags,
}

/// The crime host (module docs). Needs `sf_interaction_bevy::InteractionPlugin` (the activation
/// pipeline, `Bashed`, the tick).
#[derive(Default)]
pub struct CrimeHostPlugin;

impl Plugin for CrimeHostPlugin {
    #[allow(clippy::too_many_lines)] // one registration list
    fn build(&self, app: &mut App) {
        app.init_resource::<CrimeHostSettings>()
            .init_resource::<CrimeHostRules>()
            .init_resource::<CrimeView>()
            .init_resource::<ObjectLaws>()
            .init_resource::<StolenLedgers>()
            .init_resource::<GateWork>()
            .init_resource::<TakeOffences>()
            .init_resource::<crate::save::HeldLaw>()
            .add_message::<LockRequest>()
            .add_message::<CrimeCommand>()
            .add_message::<ItemTaken>()
            .add_message::<HeldChanged>()
            .add_message::<ObjectBroken>()
            .add_message::<StolenConfiscated>()
            .add_message::<LockChanged>()
            .add_message::<TrapSprung>()
            .add_message::<LockAttempted>()
            .add_message::<LockSkillUsed>()
            .add_message::<StolenChanged>()
            .add_message::<OffenceAttempted>()
            .init_resource::<CrimeReportSettings>()
            .init_resource::<CrimeLawRules>()
            .init_resource::<CrimeLaw>()
            .add_message::<OffenceAssessed>()
            .add_message::<ReportUpdate>()
            .add_message::<LawCommand>()
            .add_message::<ReportFiled>()
            .add_message::<ReportStateChanged>()
            .add_message::<OffenceCommitted>()
            .add_message::<LawEffect>()
            .init_resource::<crate::concern::CrimeConcernSettings>()
            .init_resource::<crate::concern::CrimeConcerns>()
            .add_message::<crate::concern::ConcernChanged>()
            .add_message::<crate::concern::JurisdictionEntered>()
            .init_resource::<crate::arrest::CrimeArrestSettings>()
            .init_resource::<crate::arrest::CrimeJurisdictions>()
            .init_resource::<crate::arrest::CrimeArrests>()
            .add_message::<crate::arrest::ArrestRequest>()
            .add_message::<crate::arrest::ArrestEvent>()
            .init_resource::<crate::decay::CrimeDecayClock>()
            .init_resource::<crate::jail::CrimeJailSettings>()
            .init_resource::<crate::jail::CrimeSentences>()
            .add_message::<crate::jail::JailRequest>()
            .configure_sets(
                FixedUpdate,
                (
                    CrimeHostSystems::Apply.after(BashSystems::Land),
                    CrimeHostSystems::Assess,
                    CrimeHostSystems::Reports,
                    CrimeHostSystems::Arrest,
                    CrimeHostSystems::Concern,
                    CrimeHostSystems::Jail,
                    CrimeHostSystems::Tags,
                )
                    .chain(),
            )
            // The stages of a tick without a crime do not run (`crate::rest`).
            .configure_sets(FixedUpdate, (ReportStage.run_if(reports_awake), LawStage.run_if(law_awake)))
            .add_systems(FixedUpdate, judge_focus.in_set(FocusOwnedSystems))
            .add_systems(
                FixedUpdate,
                (
                    crate::save::adopt_held_law,
                    apply_locks,
                    crate::challenge::open_sessions,
                    crate::challenge::step_sessions,
                    file_broken.run_if(on_message::<ObjectBroken>),
                    apply_takes,
                )
                    .chain()
                    .in_set(CrimeHostSystems::Apply)
                    .run_if(apply_awake),
            )
            .add_systems(FixedUpdate, (file_assessed, advance_reports).chain().in_set(CrimeHostSystems::Reports).in_set(ReportStage))
            .add_systems(
                FixedUpdate,
                (crate::arrest::advance_arrests, crate::decay::decay_bounties).chain().in_set(CrimeHostSystems::Arrest).in_set(LawStage),
            )
            .add_systems(FixedUpdate, crate::concern::update_concerns.in_set(CrimeHostSystems::Concern).in_set(LawStage))
            .add_systems(FixedUpdate, crate::jail::advance_jail.in_set(CrimeHostSystems::Jail).run_if(jail_awake))
            .add_systems(FixedUpdate, (mirror_lock_tags, mirror_key_tags).chain().in_set(CrimeHostSystems::Tags).run_if(tags_awake));
        let _ = app
            .add_tunable(&crate::concern::WANTED_FROM)
            .bind_resource(|s: &mut crate::concern::CrimeConcernSettings, v| s.wanted_from = v);
        let _ = app
            .add_tunable(&crate::concern::OFFENDING_S)
            .bind_resource(|s: &mut crate::concern::CrimeConcernSettings, v| s.offending_s = v);
        bind_arrest(app);
        crate::challenge::build(app);
        let _ = app
            .add_tunable(&crate::jail::SCENE_S)
            .bind_resource(|s: &mut crate::jail::CrimeJailSettings, v| s.scene_s = v);
        pursuit::add(app);
        add_gate(app);
        crate::walk_report::add(app);
        let _ = app.add_tunable(&REPORT_TIMEOUT_S).bind_resource(|s: &mut CrimeReportSettings, v| s.timeout_s = v);
        let _ = app.add_tunable(&IDENTIFY_AT).bind_resource(|s: &mut CrimeReportSettings, v| s.recognition.identify_at = v);
        let _ = app.add_tunable(&DESCRIBE_AT).bind_resource(|s: &mut CrimeReportSettings, v| s.recognition.describe_at = v);
        bind_locks(app);
        let _ = app.add_tunable(&COOL_DAYS).bind_resource(|s: &mut CrimeHostSettings, v| s.cool_days = v);
        let _ = app.add_tunable(&COOL_DISTANCE_M).bind_resource(|s: &mut CrimeHostSettings, v| s.cool_distance_m = v);
        bind_fences(app);
    }
}

/// The gate and the approved picks; no frame without a use runs them.
fn add_gate(app: &mut App) {
    // A lock speaks before the need of a use's record.
    app.add_systems(Update, (
                lock_gate
                    .in_set(ActivationSystems::Gates)
                    .before(sf_interaction_bevy::OutcomeSystems::Gate)
                    .run_if(|p: Res<PendingUses>| !p.uses().is_empty()),
                crate::challenge::request_sessions
                    .after(ActivationSystems::Default)
                    .run_if(|m: Res<Messages<UseApproved>>| !m.is_empty()),
            ));
}

/// The lock rules in force: the game's, else the standard ones over the settings.
pub(crate) fn lock_rules(rules: &CrimeHostRules, settings: &CrimeHostSettings) -> Arc<dyn LockRules> {
    rules.locks.clone().unwrap_or_else(|| Arc::new(StandardLockRules(settings.lock)))
}

fn bind_locks(app: &mut App) {
    let _ = app.add_tunable(&TIER_APPRENTICE).bind_resource(|s: &mut CrimeHostSettings, v| s.lock.tier_levels[0] = i32_of(v));
    let _ = app.add_tunable(&TIER_ADEPT).bind_resource(|s: &mut CrimeHostSettings, v| s.lock.tier_levels[1] = i32_of(v));
    let _ = app.add_tunable(&TIER_EXPERT).bind_resource(|s: &mut CrimeHostSettings, v| s.lock.tier_levels[2] = i32_of(v));
    let _ = app.add_tunable(&TIER_MASTER).bind_resource(|s: &mut CrimeHostSettings, v| s.lock.tier_levels[3] = i32_of(v));
    let _ = app.add_tunable(&HP_PER_LEVEL).bind_resource(|s: &mut CrimeHostSettings, v| s.lock.hp_per_level = v);
}

fn bind_fences(app: &mut App) {
    app.init_resource::<CrimeFences>();
    let _ = app.add_tunable(&FENCE_PRICE_MULT).bind_resource(|s: &mut CrimeHostSettings, v| s.fence_price_mult = v);
    let _ = app.add_tunable(&FENCES_ON).bind_resource(|s: &mut CrimeHostSettings, v| s.fences = v);
}

/// Who buys hot goods, from the records ([`load_fences`]).
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct CrimeFences(pub FenceTable);

/// Reads `db`'s [`sf_crime::FENCE_KIND`] rows into [`CrimeFences`]. Returns a line per refused row, for the host's log.
pub fn load_fences(world: &mut World, db: &RecordDb) -> Vec<String> {
    let (table, errors) = FenceTable::from_db(db);
    world.insert_resource(CrimeFences(table));
    errors
}

/// The fences in force: the game's, else the records' while the switch is on, else nobody.
#[must_use]
pub fn fence_rules(rules: &CrimeHostRules, settings: &CrimeHostSettings, records: &CrimeFences) -> Arc<dyn FenceRules> {
    match &rules.fences {
        Some(f) => f.clone(),
        None if settings.fences => {
            Arc::new(RecordFences { table: records.0.clone(), fresh_price_mult: settings.fence_price_mult })
        }
        None => Arc::new(NoFences),
    }
}

// --- Gate -----------------------------------------------------------------------------------------

/// The activation gate (module docs). Pure read of lock state; changes are queued.
pub fn lock_gate(
    mut pending: ResMut<PendingUses>,
    laws: Res<ObjectLaws>,
    view: Res<CrimeView>,
    rules: Res<CrimeHostRules>,
    settings: Res<CrimeHostSettings>,
    mut work: ResMut<GateWork>,
) {
    let locks = lock_rules(&rules, &settings);
    // This frame's settlements, so a later use on the same object sees them.
    let mut settled: BTreeMap<PlacementId, ObjectLaw> = BTreeMap::new();
    for use_ in pending.uses_mut() {
        let object = PlacementId(use_.activation.target.0);
        let Some(law) = settled.get(&object).or_else(|| laws.get(object)) else { continue };
        let class = use_.verb.map_or(rules.primary, |v| rules.verbs.get(&v).copied().unwrap_or(VerbClass::Other));
        let keys = view.keys.get(&use_.activation.actor).map_or(&[][..], Vec::as_slice);
        let gate = gate_activation(law, &ActorView { keys }, class, locks.as_ref());
        match &gate {
            Gate::Pass => continue,
            Gate::Locked { .. } => {
                use_.refuse(TagId::of(REASON_LOCKED));
                continue;
            }
            Gate::TrapSprung { .. } => use_.refuse(TagId::of(REASON_TRAP_SPRUNG)),
            Gate::KeyUsed { .. } => {}
        }
        let mut next = law.clone();
        settle_gate(&mut next, &gate);
        settled.insert(object, next);
        work.0.push((object, use_.activation.actor, gate));
    }
}

// --- Fixed tick: locks ----------------------------------------------------------------------------

/// The lock outputs of one fixed tick.
#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct LockOut<'w> {
    changed: MessageWriter<'w, LockChanged>,
    sprung: MessageWriter<'w, TrapSprung>,
    attempted: MessageWriter<'w, LockAttempted>,
    offences: MessageWriter<'w, OffenceAttempted>,
}

/// Lock inputs: queued gate work, blows, requests and script commands.
#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct LockIn<'w, 's> {
    work: ResMut<'w, GateWork>,
    bashed: MessageReader<'w, 's, Bashed>,
    requests: MessageReader<'w, 's, LockRequest>,
    commands: MessageReader<'w, 's, CrimeCommand>,
}

fn changed_msg(object: PlacementId, law: &ObjectLaw, tick: u64) -> LockChanged {
    LockChanged { object, lock: law.lock.clone(), trap: law.trap.source.clone(), tick }
}

/// One player action's offences (crime-locks.md "Requests and rules": trespass when owned and
/// once locked, locked or trapped; vandalism when a forced lock was owned). `outcome` is `None`
/// when a challenge session opens (trespass only, once).
#[allow(clippy::too_many_arguments)]
pub(crate) fn file_lock_offences(
    rules: &CrimeHostRules,
    view: &CrimeView,
    player: &CrimePlayer,
    object: PlacementId,
    before: &ObjectLaw,
    outcome: Option<LockOutcome>,
    tick: u64,
    out: &mut MessageWriter<OffenceAttempted>,
) {
    let attempt = |kind: &RecordId| offence_on(rules, view, player, object, &before.ownership, kind, 0, tick);
    if is_trespass(before, true) {
        out.write_batch(attempt(&rules.offences.trespass));
    }
    if outcome.is_some_and(|o| is_vandalism(o, true)) {
        out.write_batch(attempt(&rules.offences.vandalism));
    }
}

/// The offence of `kind` on `object`; `None` when it is nobody's, or free to `player`.
#[allow(clippy::too_many_arguments)]
fn offence_on(
    rules: &CrimeHostRules,
    view: &CrimeView,
    player: &CrimePlayer,
    object: PlacementId,
    ownership: &Ownership,
    kind: &RecordId,
    arg: i32,
    tick: u64,
) -> Option<OffenceAttempted> {
    let OwnershipVerdict::Owned { owner, victim } = view.owned_for(rules.owners.as_ref(), player, ownership) else { return None };
    let faction = match owner {
        OwnerKey::Faction(f) => Some(f),
        OwnerKey::Actor(_) => None,
    };
    Some(OffenceAttempted(OffenceAttempt {
        offender: player.id,
        kind: kind.clone(),
        victim,
        subject: Some(object),
        item: None,
        arg,
        faction,
        victim_aware: false,
        place: player.place.clone(),
        tick,
    }))
}

/// Vandalism of what players broke, once per [`ObjectBroken`] (an actor's break files none, as its blows: `LW10`).
#[allow(clippy::needless_pass_by_value)] // system params
pub(crate) fn file_broken(
    mut broken: MessageReader<ObjectBroken>,
    (laws, view, rules): (Res<ObjectLaws>, Res<CrimeView>, Res<CrimeHostRules>),
    tick: Res<InteractionTick>,
    mut out: MessageWriter<OffenceAttempted>,
) {
    for b in broken.read() {
        let UserKey::Player(key) = b.culprit else { continue };
        let (Some(player), Some(law)) = (view.by_key(key), laws.get(b.object)) else { continue };
        out.write_batch(offence_on(&rules, &view, player, b.object, &law.ownership, &rules.offences.vandalism, b.value, tick.0.0));
    }
}

/// One player's lock action on `object`: the new law (if any) and the outcome.
fn act(action: &LockAction, law: &ObjectLaw) -> Option<(ObjectLaw, LockOutcome)> {
    let lock = law.lock.as_ref();
    let mut next = law.clone();
    match *action {
        LockAction::Force { damage, .. } => {
            let (l, outcome) = force(lock?, damage);
            next.lock = Some(l);
            Some((next, outcome))
        }
        LockAction::Open { magnitude, .. } => {
            let (l, outcome) = open_spell(lock?, magnitude);
            next.lock = Some(l);
            Some((next, outcome))
        }
        LockAction::Lock { magnitude, .. } => {
            let l = lock_spell(&lock.cloned().unwrap_or_default(), magnitude)?;
            next.lock = Some(l);
            Some((next, LockOutcome::Unlocked))
        }
        // Sessions, not one-shot actions (`crate::challenge::open_sessions`).
        LockAction::Pick { .. } | LockAction::Probe { .. } => None,
    }
}

const fn action_object(action: &LockAction) -> PlacementId {
    match *action {
        LockAction::Force { object, .. }
        | LockAction::Open { object, .. }
        | LockAction::Lock { object, .. }
        | LockAction::Pick { object }
        | LockAction::Probe { object } => object,
    }
}

/// Applies the tick's lock work in order (module docs).
#[allow(clippy::needless_pass_by_value)] // system params
pub(crate) fn apply_locks(
    mut input: LockIn,
    mut out: LockOut,
    mut laws: ResMut<ObjectLaws>,
    view: Res<CrimeView>,
    rules: Res<CrimeHostRules>,
    settings: Res<CrimeHostSettings>,
    tick: Res<InteractionTick>,
) {
    let tick = tick.0.0;
    for (object, actor, gate) in std::mem::take(&mut input.work.0) {
        let Some(law) = laws.get(object) else { continue };
        let mut next = law.clone();
        let source = law.trap.source.clone();
        settle_gate(&mut next, &gate);
        if let (Gate::TrapSprung { .. }, Some(source)) = (&gate, source) {
            out.sprung.write(TrapSprung { object, actor, source, tick });
        }
        if next != *law {
            out.changed.write(changed_msg(object, &next, tick));
            laws.set(object, next);
        }
    }
    // Blows on locks are `Force`; an actor (NPC) culprit forces without an offence (LW10).
    let blows: Vec<(Option<PlayerId>, LockAction)> = input
        .bashed
        .read()
        .map(|b| {
            let player = match b.0.culprit {
                UserKey::Player(key) => view.by_key(key).map(|p| p.id),
                UserKey::Actor(_) => None,
            };
            (player, LockAction::Force { object: b.0.placement, damage: b.0.result.lock_damage })
        })
        .collect();
    let requests = input.requests.read().map(|r| (Some(r.player), r.action.clone()));
    for (player, action) in blows.into_iter().chain(requests) {
        let object = action_object(&action);
        let Some(law) = laws.get(object).cloned() else { continue };
        let Some((next, outcome)) = act(&action, &law) else { continue };
        let player = player.and_then(|p| view.player(p));
        if let Some(p) = player {
            out.attempted.write(LockAttempted { player: p.id, object, outcome, tick });
            // A Lock spell is no unlock attempt.
            if !matches!(action, LockAction::Lock { .. }) {
                file_lock_offences(&rules, &view, p, object, &law, Some(outcome), tick, &mut out.offences);
            }
        }
        if next != law {
            out.changed.write(changed_msg(object, &next, tick));
            laws.set(object, next);
        }
    }
    let locks = lock_rules(&rules, &settings);
    for command in input.commands.read() {
        let object = match command {
            CrimeCommand::Lock { object, .. } | CrimeCommand::Unlock { object } => *object,
        };
        let law = laws.get(object).cloned().unwrap_or_default();
        let current = law.lock.clone().unwrap_or_default();
        let lock = match command {
            CrimeCommand::Lock { level, .. } => script_lock(&current, *level, rules.script_lock_level, locks.as_ref()),
            CrimeCommand::Unlock { .. } => script_unlock(&current),
        };
        let mut next = law.clone();
        next.lock = Some(lock);
        if next != law {
            out.changed.write(changed_msg(object, &next, tick));
            laws.set(object, next);
        }
    }
}

// --- Fixed tick: takes and ledgers ----------------------------------------------------------------

/// Take inputs.
#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct TakeIn<'w, 's> {
    taken: MessageReader<'w, 's, ItemTaken>,
    held: MessageReader<'w, 's, HeldChanged>,
    confiscated: MessageReader<'w, 's, StolenConfiscated>,
}

/// The ownership and condition of a take's source.
fn take_source(laws: &ObjectLaws, view: &CrimeView, from: &TakenFrom) -> Option<(Ownership, UseCtxParts)> {
    match from {
        TakenFrom::Placement(p) => {
            // No law on record: nobody's, but a never-take object stays one.
            let ownership = laws.get(*p).map(|l| l.ownership.clone()).unwrap_or_default();
            Some((ownership, UseCtxParts { actor: None, never_take: view.never_take.contains(p), subject: Some(*p) }))
        }
        TakenFrom::Holder(Holder::Player(_)) => None,
        TakenFrom::Holder(Holder::Actor(a)) => {
            let as_placement = PlacementId(a.0);
            if let Some(law) = laws.get(as_placement) {
                // A container: its own ownership passes to its contents.
                let parts = UseCtxParts { actor: None, never_take: view.never_take.contains(&as_placement), subject: Some(as_placement) };
                return Some((Ownership::contents_of(&law.ownership), parts));
            }
            let state = view.actor_states.get(a).copied().unwrap_or_default();
            Some((Ownership::inventory_of(*a), UseCtxParts { actor: Some(state), never_take: false, subject: None }))
        }
    }
}

/// Whether `player` taking from `from` would be a theft, and whose: the rule [`apply_takes`] files by, for whoever shows
/// it before the take (the prompt, a container's window). Its own things are always allowed.
#[must_use]
pub fn take_verdict(laws: &ObjectLaws, view: &CrimeView, rules: &CrimeHostRules, player: &CrimePlayer, from: &TakenFrom) -> UseVerdict {
    let Some((ownership, parts)) = take_source(laws, view, from) else { return UseVerdict::Allowed };
    let verdict = view.owned_for(rules.owners.as_ref(), player, &ownership);
    rules.uses.use_allowed(&UseCtx { verdict, actor: parts.actor, never_take: parts.never_take })
}

/// The rule's answer for what each player may focus this tick and what it focuses now, before the focus step reads it.
#[allow(clippy::needless_pass_by_value)] // system params
pub(crate) fn judge_focus(
    mut candidates: MessageReader<FocusCandidates>,
    (laws, view, rules): (Res<ObjectLaws>, Res<CrimeView>, Res<CrimeHostRules>),
    focus: Res<PlayerFocus>,
    mut offences: ResMut<TakeOffences>,
) {
    let current = focus.iter().filter_map(|(user, s)| Some((user, s.target()?)));
    let offered = candidates.read().flat_map(|m| m.candidates.iter().map(|(object, _)| (m.player, *object)));
    let now = offered
        .chain(current)
        .filter(|(user, object)| {
            let UserKey::Player(key) = *user else { return false };
            let from = TakenFrom::Placement(*object);
            view.by_key(key).is_some_and(|player| !take_verdict(&laws, &view, &rules, player, &from).is_allowed())
        })
        .collect();
    offences.set_if_neq(TakeOffences(now));
}

struct UseCtxParts {
    actor: Option<ActorTargetState>,
    never_take: bool,
    subject: Option<PlacementId>,
}

/// Applies the tick's takes, holdings, confiscations and the daily cooling (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system params
pub(crate) fn apply_takes(
    mut input: TakeIn,
    mut ledgers: ResMut<StolenLedgers>,
    laws: Res<ObjectLaws>,
    view: Res<CrimeView>,
    rules: Res<CrimeHostRules>,
    settings: Res<CrimeHostSettings>,
    tick: Res<InteractionTick>,
    mut stolen: MessageWriter<StolenChanged>,
    mut offences: MessageWriter<OffenceAttempted>,
    mut cooled_day: Local<Option<u32>>,
) {
    let tick = tick.0.0;
    for t in input.taken.read() {
        let Some(player) = view.player(t.player) else { continue };
        let UseVerdict::Crime { owner, victim } = take_verdict(&laws, &view, &rules, player, &t.from) else { continue };
        let subject = take_source(&laws, &view, &t.from).and_then(|(_, parts)| parts.subject);
        let ledger = ledgers.0.entry(t.player).or_default();
        if let Some(owner) = owner.clone() {
            let recorded = ledger.record_taken(Taken {
                item: t.item.clone(),
                owner,
                count: t.count,
                day: view.day,
                at: player.exterior,
                currency: t.currency,
                victim_dead: false,
            });
            if recorded {
                stolen.write(StolenChanged { player: t.player, item: t.item.clone(), count: ledger.stolen_count(&t.item), tick });
            }
        }
        let faction = match owner {
            Some(OwnerKey::Faction(f)) => Some(f),
            _ => None,
        };
        let count = i32::try_from(t.count).unwrap_or(i32::MAX);
        offences.write(OffenceAttempted(OffenceAttempt {
            offender: t.player,
            kind: rules.offences.theft.clone(),
            victim,
            subject,
            item: Some(t.item.clone()),
            arg: t.value.saturating_mul(count),
            faction,
            victim_aware: false,
            place: player.place.clone(),
            tick,
        }));
    }
    for c in input.confiscated.read() {
        let Some(player) = view.player(c.player) else { continue };
        let Some(ledger) = ledgers.0.get_mut(&c.player) else { continue };
        let mut items = BTreeSet::new();
        for g in &c.goods {
            ledger.take_from(&g.item, &g.owner, g.count);
            items.insert(g.item.clone());
        }
        for item in items {
            stolen.write(StolenChanged { player: c.player, count: ledger.stolen_count(&item), item, tick });
        }
        // As Morrowind: the goods go back, then a theft offence against the merchant.
        offences.write(OffenceAttempted(OffenceAttempt {
            offender: c.player,
            kind: rules.offences.theft.clone(),
            victim: Some(c.merchant.actor),
            subject: None,
            item: c.goods.first().map(|g| g.item.clone()),
            arg: c.value,
            faction: None,
            victim_aware: true,
            place: player.place.clone(),
            tick,
        }));
    }
    for h in input.held.read() {
        let Some(ledger) = ledgers.0.get_mut(&h.player) else { continue };
        let before = ledger.stolen_count(&h.item);
        ledger.reconcile(&h.item, h.held);
        let after = ledger.stolen_count(&h.item);
        if after != before {
            stolen.write(StolenChanged { player: h.player, item: h.item.clone(), count: after, tick });
        }
    }
    if *cooled_day != Some(view.day) {
        *cooled_day = Some(view.day);
        let cooling =
            rules.cooling.unwrap_or(Cooling::Modern { days: settings.cool_days, distance_m: settings.cool_distance_m });
        cool_all(&mut ledgers, &view, cooling, tick, &mut stolen);
    }
}

/// Cools every player's ledger at its position (daily), each count change as [`StolenChanged`].
fn cool_all(
    ledgers: &mut StolenLedgers,
    view: &CrimeView,
    cooling: Cooling,
    tick: u64,
    stolen: &mut MessageWriter<StolenChanged>,
) {
    for (player, ledger) in &mut ledgers.0 {
        let here = view.player(*player).map(|p| p.exterior);
        let before: BTreeMap<RecordId, u32> =
            ledger.iter().map(|(i, _, _)| (i.clone(), ledger.stolen_count(i))).collect();
        ledger.cool(view.day, here, cooling);
        for (item, count) in before {
            let after = ledger.stolen_count(&item);
            if after != count {
                stolen.write(StolenChanged { player: *player, item, count: after, tick });
            }
        }
    }
}

// --- Tags -----------------------------------------------------------------------------------------

/// Tags each player who carries the key of the lock it looks at ([`TAG_HAS_KEY`]), from the last tick's focus.
pub fn mirror_key_tags(laws: Res<ObjectLaws>, view: Res<CrimeView>, focus: Res<PlayerFocus>, mut users: Query<&mut InteractionUser>) {
    let tag = TagId::of(TAG_HAS_KEY);
    for mut user in &mut users {
        let key = focus
            .get(user.user)
            .and_then(FocusState::target)
            .and_then(|t| laws.get(t))
            .and_then(|l| l.lock.as_ref())
            .filter(|l| l.locked && !l.broken)
            .and_then(|l| l.key.as_ref());
        let on = key.is_some_and(|k| view.keys.get(&user.actor).is_some_and(|held| held.contains(k)));
        if user.tags.contains(&tag) == on {
            continue;
        }
        if on {
            user.tags.push(tag);
        } else {
            user.tags.retain(|t| *t != tag);
        }
    }
}

/// Mirrors `locked` (locked and not broken) and `trapped` into `InteractionStateTags` for the
/// objects whose law changed (insert/remove only, never `set`).
pub fn mirror_lock_tags(mut laws: ResMut<ObjectLaws>, mut tags: ResMut<InteractionStateTags>) {
    if laws.dirty.is_empty() {
        return;
    }
    let (locked, trapped) = (TagId::of(TAG_LOCKED), TagId::of(TAG_TRAPPED));
    for object in std::mem::take(&mut laws.dirty) {
        let law = laws.get(object);
        let is_locked = law.and_then(|l| l.lock.as_ref()).is_some_and(|l| l.locked && !l.broken);
        let is_trapped = law.is_some_and(|l| l.trap.source.is_some());
        for (tag, on) in [(locked, is_locked), (trapped, is_trapped)] {
            if on {
                tags.insert(object, tag);
            } else {
                tags.remove(object, tag);
            }
        }
    }
}
