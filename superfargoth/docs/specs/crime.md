# Crime, law, stealth, locks and traps (`sf_crime`, `sf_crime_bevy`, `sf_rpg_ui`)

Status: spec written 2026-11-10, revised 2026-11-25, reviewed against code 2026-11-29 (LW-REV: "Seams in code") (LW0: AI perception design, walked reports, lock contract;
plan in the [crime roadmap](../../../docs/roadmaps/crime.md), "decision N" below = its §3; locks and traps: [crime-locks.md](crime-locks.md)); nothing built. Builds on [stats.md](stats.md) (`Counter` stats such as bounty,
`StatOp`, `UseSkill`), [rpg.md](rpg.md) (`RpgCommand`, inventory, provider claims), [services.md](services.md)
(`ServiceKind`, `DealVeto`, `Purse`), [effects.md](effects.md) (`SourceDef`: a trap is an effect source),
[ai.md](ai.md) "Perception and stimuli" (`OffenceObserved`, awareness, fact store), [action.md](action.md) (the Sneak
mode flag), [rule-hooks.md](rule-hooks.md) (pure rules), [save.md](save.md), [net.md](net.md) "Net-ready rules". First
user: Bevyrrowind ROADMAP 2.8 ([crime-adapter.md](../../../bevyrrowind/docs/specs/crime-adapter.md)).

<!-- agent-summary -->
> **Agent summary.** Three small systems sharing one vocabulary: **ownership** (who may take or use an object),
> **law** (witnesses react and walk a report to a guard; bounty per jurisdiction lands only on delivery; a guard
> warns, arrests or pursues; jail is a short local scene) and **locks and traps** (lock level and HP, key, trap
> source; pick, probe and force as host requests). Everything is a Bevy-free pure rule over one input struct
> (`sf_crime`), driven by a thin host (`sf_crime_bevy`) from commands: `OffenceAttempt` in, `CrimeEvent` out.
> Witnesses and detection come from the AI lane through two seams (`WitnessQuery`, answered by `sf_ai_bevy`, a fake
> in tests; `DetectionRules`, the concealment formula `sf_ai` consumes), so slices LW1-LW5 are pure and unit-testable. Stolen state is a per-player **ledger** keyed by (item record, owner), not a stack flag, so stacks
> still merge. Bounty is a stat per jurisdiction, per player. Read next: "Design", "Co-op", "Build plan", "Open questions".
<!-- /agent-summary -->

## Goal

A player can take what is not theirs, get seen or not, collect a bounty, be confronted, pay, serve or fight, and clear
the record; pick a lock or disarm a trap with a tool; sneak past an observer. The rules are exact and testable without
AI, rendering or UI; the game supplies the numbers (offence table, jurisdictions, jail place) and the content flags.

Non-goals: perception itself (sight cones, hearing, awareness memory: [ai.md](ai.md), this spec defines two seams),
combat damage and sneak-attack multipliers (combat.md), the dialogue engine (the arrest is a dialogue state the host
opens), werewolf and vampire reveal (game rules that call `OffenceAttempt`), faction membership (stats.md; here only
"is expelled" is written through `StatOp`), shops (services.md; here only the stolen-goods veto and fence offers),
persuasion and bribery of guards (a later `ArrestOption`).

## Canonical technique

Every shipped open-world RPG splits crime into four steps, and so do we:

1. **Ownership is data on objects** (Bethesda: owner NPC or faction + minimum rank, plus a global that lifts it;
   Skyrim adds crime-faction hold ownership; KCD: owned items and "private" areas; Cyberpunk: area zones).
2. **An offence is an event with a kind, a victim, and an amount.** Whether it counts is decided by **witnesses**
   (line of sight plus a detection roll, Skyrim/Oblivion: a hearing radius; KCD: a witness must see and then
   report). Unwitnessed crimes cost nothing (Bethesda), except killing and assault on a victim.
3. **Consequence = bounty in a jurisdiction** (Skyrim: one crime faction per hold, bounty above a threshold sets
   guards on you; Morrowind and Oblivion: one global bounty; KCD: reputation per town plus fines; GTA: wanted level).
4. **Resolution**: pay, serve time (skill loss in Morrowind/Oblivion; Skyrim: a stat-reduction sleep; KCD: jail
   with a stat penalty), flee, or fight; stolen goods are confiscated on pay or jail.

Locks and traps: [crime-locks.md](crime-locks.md). Stealth: concealment versus observer perception; Bethesda rolls per check, modern
stealth games (Skyrim, Dishonored, Thief) fill a meter over time. We offer both behind one rule.

## Reuse (Bevy, then crates, then our own)

Bevy: events, components, `FixedUpdate`; nothing for crime. Crates: none (a game mechanic). Ours, existing:
`sf_stats` (bounty counter, `StatOp::UseSkill`, `CounterSet`), `sf_rpg` (`RpgCommand`, `service::DealVeto`),
`sf_effects` (`Inflict` for a trap), `sf_ids` (seeded rolls, `ActorKey`, `PlayerId`), `sf_records` (offence and
jurisdiction defs as records), the AI lane's fact store and `OffenceObserved`, `sf_save_bevy` sections.
New: `sf_crime` (rules, ledger, lock state) and `sf_crime_bevy` (host). Interaction ("activate this") knows no
locks: crime's gate runs in its `ActivationSystems::Gates` ([crime-locks.md](crime-locks.md)).

## Design

### Crates and layers

- `sf_crime` (Bevy-free): types, ownership, `StolenLedger`, offences and `assess`, `CrimeLedger`, `LockState`,
  `TrapState`, `gate_activation`, rule traits with `Standard*` defaults, settlement as `Vec<RpgCommand>` and
  `Vec<CrimeEffect>`, serde data.
- `sf_crime_bevy`: host systems on the fixed tick, requests and events, wiring to AI, services, stats, saves.
- `sf_rpg_ui`: `InteractPrompt` and `StealthView` view-models; arrest dialogue buttons ride the dialogue view.
- Game adapter crate: rules, records, GMSTs (Morrowind: `mw_crime`, [crime-adapter.md](../../../bevyrrowind/docs/specs/crime-adapter.md)).

**Seams in code** (LW-REV 2026-11-29, checked against the tree; names below win over older text):

- **Ids.** An object is a `sf_world::PlacementId` (the activation pipeline's target: `Activated.target =
  Handle(placement.0)`, `activate.rs:248`); `ObjectKey` in this spec is that id, no new type. A container's store is
  `Holder::Actor(ActorKey(placement.0))` (`mw_rpg_bevy` `inventory.rs`). Players: `PlayerId` at run time (commands,
  events, `ServiceCtx.player`, `Holder::Player`), `PlayerKey` in saves and where AI and interaction name players
  (`PerceptTarget::Player`, `UserKey::Player`); the host maps one to the other. `JurisdictionId`, `CrimeId`,
  `ReportId`, `OwnerKey` (= `Owner` as a map key) are new in `sf_crime`.
- **Time.** Ticks are `u64` fixed ticks (as `sf_ai::PerceptClock`, `sf_interaction::Tick`; not `sf_action::Tick`).
  Days are `sf_rpg::GameTime::day` (`u32`, days since start), read from `sf_ids::GameClock`; no `GameDay` type.
- **Stats.** Counters are `f32` (`StatOp::CounterSet { stat: StatIdx, value: f32 }`); rules compute bounty as `i32`,
  the host writes it rounded.
- **AI side not built yet** (AI loop): `OffenceObserved`, the fact store (`crime.witnessed`, `Wanted`, `Jailed`), the
  `Report` directive (AI22) and heat (AI29). `sf_crime` takes witnessed ids and `wanted_known` as plain inputs and
  emits `Pardon`/`HeatRaise` as data; nothing in crime waits on the fact store.
- **Saves.** `sf/crime` is built like `sf/ai`: the constructor `SaveSection::value(key(CRIME), CRIME_VERSION, ..)` in
  `sf_save_bevy/src/sections/mod.rs`, shape and version in `sf_crime::save`, ordered after the RPG state and overlay.

### Ownership

```rust
pub enum Owner { None, Actor(ActorKey), Faction { id: RecordId, min_rank: i32 } }
pub struct Ownership { pub owner: Owner, pub lifted_by: Option<RecordId> }   // a game global; != 0: nobody owns it
// objects are sf_world::PlacementId ("Seams in code")
```

The framework has no script globals: `lifted_by` names the adapter's global, and the host fills `OwnerCtx.lifted:
bool` from the adapter's value of it, so `owned_for` stays pure.

`Ownership` is content data on placed objects plus a sparse overlay; **containers pass their owner to their
contents**, an actor owns its inventory. `OwnerRules::owned_for(&OwnerCtx) -> OwnershipVerdict { Free | Owned {
victim, faction } }` is pure over rank, lifting global and own property; `use_allowed(&UseCtx)` adds dead, in-combat,
sleeping or knocked-out victims and adapter `never_take` chests.

**Stolen state is a per-player ledger, not a stack flag** (that would split stacks): `StolenLedger { entries:
BTreeMap<(RecordId item, OwnerKey), Vec<Lot>> }`, `Lot { count: u32, day: u32 /* GameTime::day */, at: WorldPos }`, oldest first
(decision 11; KCD2 hot goods):

- `record_taken(item, owner, count, day, at)` pushes a lot; skips currency and dead or gone owners (adapter opt-in).
- `reconcile(item, held)` after **every inventory change** clamps lots to what is held, oldest first: sold goods stop
  being stolen (OpenMW never clears, `mechanicsmanagerimp.cpp` 1079-1135, so honest copies turn "stolen"; Classic keeps
  that, crime-adapter.md).
- `cool(day, pos, &Cooling)`, daily and before each sale offer: `Modern { days, distance_m }` drops a lot `days` old
  or `distance_m` from where it was taken; `Permanent` (Classic) never drops.
- `confiscate(held)` removes lots in map order (deterministic); `stolen_from(item, merchant)` matches the merchant or
  its primary faction; `stolen_count(item)` shows "N stolen" on an unsplit stack.
- **Restricted zones** (LW19; Skyrim, KCD2 private rooms): a `Restricted { owner, grace_s }` record gives `Warn` on
  entry; staying past `grace_s` is trespass. **Possession is evidence** (LW20): a frisk (AI23 suspicion, then search)
  that finds lots files a possession offence and confiscates. Tunables: "Reactions, arrest, jail".

**As built (LW1, 2026-11-29):** `sf_crime/src/ownership.rs` (`StandardOwnership`, `StandardUse` over `ActorTargetState`: dead or fighting
actors free, knocked-out or sleeping not, never-take always a crime; `UseVerdict::Crime { owner, victim }`) and
`stolen.rs` (`StolenLedger` with `Taken`, reconcile across owners by day, `Cooling`, `confiscate(held)`, `take_from`;
`stolen_veto(ledger, lines, held, merchant, fences, VetoPolicy::{VictimOnly, Hot})` -> `StolenRefusal::{Confiscate,
Refuse}` -> `DealVeto` labelled `crime.stolen.confiscate`/`refuse`, no effects; Hot sells honest copies first;
`fence_price`). Tunables bind in LW6 (no defaults in the core).

### Offences as data

```rust
pub struct OffenceDef {                // a record, kind "crime.offence"
    pub id: RecordId,                  // theft, pickpocket, trespass, assault, murder, ... open set
    pub bounty: BountyRule,            // Flat(i32) | PerValue { mult: f32, min: i32 } | FromArg
    pub witness: WitnessRule,          // Seen | SeenOrVictimAware | VictimAlwaysAware | Heard
    pub provoke: Provocation,          // fight amount for witnesses and victim (rules input)
    pub disposition: DispositionHit,   // for witnesses and victim (rules input)
    pub expels: ExpelRule,             // None | VictimFaction | NamedFaction
    pub say: Option<RecordId>,         // witness bark concept (`BarkCue`, dialogue-rules.md "Barks")
}
```

`OffenceAttempt { offender: PlayerId, kind: RecordId, victim: Option<ActorKey>, subject: Option<ObjectKey>,
arg: i32, faction: Option<RecordId>, tick }` is the one input, emitted by gameplay code (takes, doors, hits, kills,
pickpocketing, beds, forced locks, spells). A follower acting on its leader's command (`AttackTarget` on a non-hostile,
followers.md) files the attempt with the leader as `offender`; its own unordered acts stay its own (LW10 `Culprit`).
`assess(&OffenceCtx) -> Assessment { per_witness: Vec<WitnessReaction>, reports: ReportPlan, jurisdiction }` is pure and adds **no
bounty** in either preset: bounty lands only when a report is delivered ("Reports and recognition"). Departs from the
2026-11-10 text, which added `Assessment.bounty` at assess (decision 2).

`WitnessReaction { witness, reaction: Reaction, disposition_delta, permanent: bool }` with `Reaction = Ignore | Flee |
Fight | Pursue | Say(topic)`. `ReactionRules` (adapter) fills them from the witness's data (alarm, fight, guard flag)
and the offence def. The host forwards `Pursue`/`Fight`/`Flee` to the AI lane as directive requests (ai.md).
As built 2026-12-22 (`apply_reactions`): `Fight` is a wish, the witness's temperament decides as it does for a blow: fight,
run (`AiFleeRequest`) or stand; a `LawEnforcer` always fights. `Flee` runs. With
`ai.flight.enabled` off (the default) whoever would run stands (BG-491). A person who runs still reports (decided by the
agents, owner to confirm).

**As built (LW2, 2026-11-29):** `sf_crime/src/offence.rs`; names here win over the text above. `OffenceAttempt` adds
`victim_aware` (OpenMW's `commitCrime` flag, read by `SeenOrVictimAware`) and `place: PlaceView` (jurisdiction, query
centre); `Provocation`/`DispositionHit` = `RoleAmounts { witness, victim: Amount::{Zero, Flat, PerArg} }`;
`WitnessReaction { witness, response: Response { reaction, disposition_delta, fight_delta, permanent, say } }` (a bark
rides with any reaction, so `Say` left `Reaction`; `fight_delta` for Classic's base Fight edit); `ReportPlan(Vec<
PlannedReport { reporter, target, recognition }>)`, `ReportTarget::Post(PlaceView)` (no `PlaceRef` type).
`assess(&OffenceCtx)` takes `WitnessView { witness, law, knows_offender }` and four rule traits (`JurisdictionRules`,
`ReactionRules`, `ReportRules::target -> Option`, `RecognitionRules::tier`; standard recognition is LW2b), walks
witnesses in `ActorKey` order once each, reports only if someone observed and `can_report`, a law witness its own
target; `Assessment { jurisdiction, seen, per_witness, reports }`, no bounty. `CrimeLedger::open` (ids from 1,
`CrimeId::NONE` = 0; opened only for a seen batch), `pardon` (paid through, held dropped) -> `Pardon { .., tick }`,
`Pardon::calms(player, jurisdiction, id)`. `OffenceTable::get` errors `UnknownOffence`. A2 (2026-11-29): `seen` needs an
observer with `can_report` (an ally or corpse that saw counts for nothing, OpenMW `commitCrime`); `assess_reported` forces
`seen` (an unseen assault on a guard is reported anyway); `ExpelRule::VictimElseNamed` + `ExpelRule::faction`.

### Jurisdictions, bounty and heat

```rust
pub struct Jurisdiction {             // a record, kind "crime.jurisdiction"
    pub id: JurisdictionId,
    pub bounty_stat: StatKey,         // Counter: `bounty` for the default, `bounty.<id>` otherwise (stats.md)
    pub ladder: Vec<LadderStep>,      // LadderStep { from: i32, stance: Stance }, ascending by `from`
    pub kill_on_sight: Option<i32>,   // bounty >= this: Attack, no arrest offered
    pub kill_needs_murder: bool,      // true: Attack also needs a murder on record (Modern, owner); Classic false
    pub decay_per_day: i32,           // 0 = no decay (Classic)
    pub murder_floor: i32,            // decay stops here while a murder is on record
    pub options: Vec<RecordId>,       // ArrestOption records offered here
    pub jail_place: PlaceRef, pub release_place: PlaceRef, pub guard_class: RecordId,
}
pub enum Stance { Ignore, Warn, Arrest, Pursue, Attack }
```

```rust
pub trait JurisdictionRules: Send + Sync {          // adapter, pure, event rate (LW0f)
    fn at(&self, p: &PlaceView) -> JurisdictionId;               // whose law holds at a place
    fn of_law(&self, a: &LawActorView) -> Option<JurisdictionId>; // whose law this actor enforces; None = not law
}
pub struct PlaceView { pub worldspace: Option<WorldspaceId>, pub pos: WorldPos }
pub struct LawActorView { pub actor: ActorKey, pub class: Option<RecordId>, pub groups: Vec<RecordId>,
                          pub post: PlaceView }     // groups = faction memberships (stats.md); post = placed position
```

Skyrim answers with the hold, RDR2 the state, KCD2 the town; Oblivion and Classic Morrowind one jurisdiction; a
generated world its settlements' and regions' owners. The adapter fills the record numbers; a game without records
gets one default jurisdiction from the `crime.law.*` tunables. Three uses, one rule each (Skyrim: a crime lands in
the hold where it happens; RDR2: the state):

- **A crime's jurisdiction is the place's**, fixed at sight: `Assessment.jurisdiction = at(offence place)`, copied
  into each `Report`. `ReportRules::target` prefers law of that jurisdiction; any law may receive it, and the bounty
  still lands in the report's jurisdiction.
- **A guard enforces only its own**: `LawCtx` carries the bounty of `of_law(guard)`; `ArrestSession.jurisdiction` is
  the guard's. No bounty spreads to another jurisdiction (Skyrim, RDR2); a `Wanted` fact may travel by gossip
  (ai-memory.md) but only a guard of its `about` jurisdiction acts on it, elsewhere it is reputation only. Pursuers
  keep their jurisdiction's heat across a border until AI29 loses the player; guards across it read only their own.
- **Where the player is**: the host keeps `CurrentJurisdiction(JurisdictionId)` per player, re-resolved on cell or
  worldspace change (event rate, never per frame) and emitted as `JurisdictionEntered { player, jurisdiction }`; the
  HUD and an adapter's single-value scripts read it. Travel is a teleport: resolved on arrival.

**Bounty is a debt**: a `Counter` stat per player per jurisdiction that scripts, dialogue and the HUD read directly.
Writers: `CrimeCommand::AddBounty` (only from a delivered report), `Pay`, `Clear` and the daily decay (`-=
decay_per_day`, never below `murder_floor` while a murder is on the `CrimeLedger`), all via `StatOp::CounterSet`.

**Heat is pursuit** (decision 5; GTA, Cyberpunk 2.0, RDR2): AI29's level per (player, jurisdiction) over AI8f's
last-known-position search. Crime only raises it (`HeatRaise { player, jurisdiction, cause: Fled | Resisted |
SeenWanted }`); AI29 cools it while the guards have lost the player and ends the pursuit at zero, or on `Pardon`.
Losing the guards never lowers the bounty.

**The ladder** (`LawRules::stance(&LawCtx { bounty, murder_on_record, wanted_known, jurisdiction }) -> Stance`, pure; `wanted_known` = this guard holds a `Wanted` fact, ai-memory.md, which `SeenWanted` needs): the highest
step with `from <= bounty`, else `Ignore`; `Attack` at `bounty >= kill_on_sight`, and only with a murder on record while `kill_needs_murder` (Modern, owner);
Classic clears it: Morrowind attacks at `iCrimeThreshold` x `iCrimeThresholdMultiplier` (crime-adapter).
`Warn` gives `crime.law.warn_window_s` to comply, then `Arrest`; at `Pursue` guards chase on sight. Fleeing and
resisting raise heat, never the stance.

**Fairness** (decision 3; KCD2 players call unseen bounties unfair): every bounty entry carries `BountyCause {
crime: CrimeId, kind, reporter, place, item, recognition, tick }`, listed in the journal and stats screen (LW17).

**As built (LW17, 2026-12-01):** `sf_rpg_ui/src/crime_record.rs`, `crime_record(&PlayerLaw, bounties, current, &dyn
CrimeLabels)`: `BountyRow` (`crime.bounty`) per jurisdiction with a bounty or a held sum, current first; `CrimeRow`
(`crime.cause`) per crime id, newest first, with offence, item, place, every knowing reporter, best recognition and status
`charged | held | paid` (`open()` = the stats screen's filter). `Unknown`-only crimes charge nothing and are not listed.

`CrimeLedger { next_id, paid_through, causes: Vec<BountyCause>, held }` per (player, jurisdiction): every offence batch gets
an increasing `CrimeId`; witnesses remember the ids they saw (AI fact `crime.witnessed`); paying sets `paid_through =
next_id - 1` and the host emits `Pardon { player, jurisdiction, through }`; witnesses with ids `<= through` calm down and
restore their disposition. This is OpenMW's calm-down mechanism (`player.cpp` 414-426, `actors.cpp` 1203-1223) made data.

### Witnesses (the AI seam)

```rust
pub trait WitnessQuery {
    /// Who observed this offence, now. Event-time, tier-independent (ai.md "Perception and stimuli").
    fn witnesses(&self, q: &WitnessRequest) -> Vec<Witness>;
}
pub struct WitnessRequest { pub offender: PlayerId, pub at: WorldPos, pub kind: RecordId, pub victim: Option<ActorKey>,
                            pub rule: WitnessRule, pub radius_m: f32, pub tick: Tick }
pub struct Witness { pub actor: ActorKey, pub saw: bool, pub heard: bool, pub is_victim: bool, pub can_report: bool,
                     pub band: AwarenessBand, pub visibility: f32 }    // sf_ai::AwarenessBand, sight visibility
```

The AI lane answers with `OffenceObserved { offender, kind, witnesses, at, tick }` (ai.md "Crime, reactions,
adapter"), event-time, from its own LOS and awareness; `band` and `visibility` feed recognition. `can_report` is false
for the offender's allies and followers, another player (Co-op 6), the dead, the `Downed` and actors already fighting
the victim. `WitnessQuery` has one implementation, `sf_ai_bevy`'s event-time query (AI8b, LW9); `sf_crime` tests use a
fake; no stand-in (decision 7). Until LW9, offences are ledgered and logged with no bounty.

### Reports and recognition

A witness never adds bounty: it walks a report to the law (decision 2; RDR2, KCD2; owner 2026-11-25, both presets).

```rust
pub struct ReportPlan(pub Vec<(ActorKey, ReportTarget, Recognition)>);  // one per witness with `can_report`
pub enum ReportTarget { Guard(ActorKey), Post(PlaceRef) }                // ReportRules::target (adapter)
pub struct Report { pub id: ReportId, pub crime: CrimeId, pub offender: PlayerId, pub reporter: ActorKey,
                    pub jurisdiction: JurisdictionId, pub recognition: Recognition, pub born: Tick,
                    pub state: ReportState }
pub enum ReportState { Pending, Walking(ActorKey /* guard */), Delivered, Cancelled(CancelCause) }
pub enum CancelCause { Dead, Downed, Bribed, Threatened, Timeout }
pub enum Recognition { Unknown, Description, Identified }
```

The host owns reports on the fixed tick. A guard who witnesses is its own target: it delivers on the next tick.
`Pending` becomes `Walking(guard)` when AI22's `Report` directive starts;
arrival sends `ReportDelivered { report, guard }`. Cancelled when the reporter dies, is `Downed` (combat), takes a
bribe or yields to a threat (`ReportRequest::Stop { report, by: Bribe { gold } | Threat }`, from dialogue or an
interaction verb, settled by `ReportRules::stop`, pure, seeded), or misses `crime.report.timeout_s`. A cancelled report
files nothing; shouts on the way raise awareness, never bounty.

On delivery, once per `CrimeId`, the host adds the offence's `BountyRule` sum with its `BountyCause` to the
**report's** jurisdiction (the crime's place, "Jurisdictions") and emits `OffenceCommitted`; a second report of the
same crime adds only a cause. Classic: the adapter maps Morrowind's sums and `reportCrime` rules onto delivery
(crime-adapter.md, LW0e). Departs from the old Classic plan (instant report at event time, as OpenMW does).

**Recognition** (decision 4; RDR2: seen versus identified witnesses, masks lawmen see through; Hitman: disguises
their own staff see through): `RecognitionRules::tier(&RecognitionIn { band, visibility, disguise, is_law,
knows_offender }) -> Recognition`, pure, fixed at sight; `disguise` in [0, 1] is the highest `Disguise` (item data) the
offender wears. Standard: score = `visibility × (1 − disguise)`; `Identified` at `band >= Alerted` and score >=
`identify_at`, `Description` at score >= `describe_at`, else `Unknown`; one tier higher for law and acquaintances (the
adapter says who knows the offender). `Identified` charges the bounty; `Unknown` charges nothing and feeds AI23
suspicion only; `Description` charges nothing at delivery: the guard learns the look and the bounty lands when a guard
identifies the player (owner Q2, 2026-11-26). Classic: always `Identified`. A delivered `Description` report's sum
waits in its jurisdiction's `CrimeLedger.held` (`Vec<(CrimeId, i32)>`) and moves to the bounty on
`CrimeCommand::Identify { player, jurisdiction }` (a guard's sight check over the learned look: AI lane); `Pardon`
drops held sums with the rest.

**As built (LW2b, 2026-11-29):** `sf_crime/src/report.rs`. `Report` adds `target`, `kind`, `arg`, `place`, `item` (the
delivery sum and cause; `OffenceAttempt.item` is new for it); `file_reports(assessment, crime, attempt, &mut ReportId)`
files `Pending` ones only for a seen batch. `Report::apply(ReportEvent::{Started, Arrived, ReporterDied,
ReporterDowned, Tick}, ReportPolicy { timeout_ticks, on_timeout: Cancel | Deliver }, now) -> Option<ReportChanged>`;
settled reports never move, a guard witness delivers on the first tick after filing, Classic delivers at the timeout.
`stop_report` asks `ReportRules::stop(&StopIn { report, by: StopBy, seed })` (default never, Classic). Rules
`StandardRecognition { identify_at, describe_at }`, `ClassicRecognition`; `HeatRaise { .., amount, tick }` from
`HeatConfig` (`crime.heat.on_*`), `seen_wanted` only for the guard's own jurisdiction. Tunables bind in the host.

**As built (LW9a, 2026-12-01):** pure `sf_crime::deliver(report, def, &mut CrimeLedger, bounty, now) -> Option<Delivery>`
(rule above; `Unknown` and pardoned crimes change nothing; a cause is listed for every `Description`/`Identified`
delivery) and `CrimeLedger::identify`. Host `sf_crime_bevy/src/reports.rs`: assessing is the game's system in
`CrimeHostSystems::Assess` writing `OffenceAssessed` (Morrowind's reaction and report rules borrow its actors' stats per call,
so they can't be host rule slots); the host files, advances (`ReportUpdate`, `LawCommand::StopReport` via
`CrimeLawRules::stops`), delivers from `CrimeView::bounties` and emits `ReportFiled`, `ReportStateChanged`,
`OffenceCommitted`, `LawEffect(CrimeEffect::{SetBounty, Pardon})`. `Identify`/`Pardon` are `LawCommand`s (not
`CrimeCommand`, the lock scripts' stream). Tunables `crime.report.timeout_s`, `crime.recognition.*` (`CrimeReportSettings`).

**The walk, as built (AI22, 2026-12-22, BG-381):** `sf_crime_bevy/src/walk_report.rs`; no separate `Report` directive, an
`Investigate` with origin `crime.report`. One witness per crime walks (best recognition, then nearest), to the nearest awake
guard in its worldspace, else, where the game lists ways out (`ReportExits`), to the nearest of those; the others take over
when it is stopped. (decided by the agents, owner to confirm):
- *A place without a guard:* reaching the way out gets the word out, so a theft in a shop is still reported and can still be
  stopped on the way. Outdoors the report waits for a guard or the timeout.
- *The offender leaves:* a walk begun ends `crime.report.away_s` later; else every door would be an escape. It needs no
  distances, so it also holds for a witness whose cell is gone.
- *A witness who fights the offender* walks once the fight is over; an offender who runs from it is reported.
- *Saves:* the open reports are saved, the walk is not: a load drops the saved directive and starts again; the timeout
  counts from the load, since `Report::born` is in ticks no save keeps.
- *The switch:* `crime.report.walk`, off by default until the owner has looked. Off, a scaffold (`pursuit.rs`
  `carry_reports`) delivers `crime.report.arrive_s` after the crime with nobody moving, unless the witness died; a
  knocked-down one still reports. Flipped live, a walk ends and its report arrives by the clock, or the walk takes over.
  Once the walk has passed: delete the scaffold, its tunable and the switch.
- *A knocked-down witness* reports nothing. A witness under a script's or quest's order, or in company, stays.

**Concern (LW-AI1, 2026-12-01).** The AI's sight climbs past Curious only toward a target someone has a concern about
(ai.md "Who sight concerns", `MA4g`); crime decides when a player concerns every observer: **wanted** (the bounty of its
current jurisdiction `>= crime.concern.wanted_from`; a bounty elsewhere concerns no one here, as no bounty spreads) or
**caught offending** (an offence somebody saw within `crime.concern.offending_s`; an unseen one, never). Trespassing joins
with the Stage 4 zones. As built: `sf_crime_bevy/src/concern.rs` `CrimeConcerns` (not saved: rebuilt from the bounty,
the window is seconds) in `CrimeHostSystems::Concern` after the reports, `ConcernChanged`, and `JurisdictionEntered` on a
change of `CrimeView::current` (the game fills it from its `at`, with the bounties); the game mirrors the AI's
`AiConcerning` onto the player's perceivable body.

### Reactions, arrest, jail

- **Notice on sight** is a perception event in the AI lane (AI29), never a scan; crime supplies the stance.
  A guard looks for whom its own law wants (Warn and up): `seek_wanted` lists them in the AI's `AiSeeks` (ai.md), so it
  notices them twice as fast as a stranger would be, and the innocent as before (BG-378).
- **Arrival** (BG-624, 2026-12-26): within `crime.pursuit.reach_m` the guard stops, turns to the player and speaks once he
  faces them; a player who walks off is followed (`crime.pursuit.slack_m`). OpenMW's `AiPursue` turns within 100 units too.
- **Words** (as built 2026-12-22): each witness whose `Response::say` names a concept sends one `BarkCue` at `Reaction`
  (`sf_crime_bevy::say`), `event.offence` = the kind. The bark queue's gaps and dedupe keep a crowd from speaking at once.
- **Arrest** is a host-owned `ArrestSession { player, guard, jurisdiction, bounty }`, opened when a guard at `Arrest`,
  `Pursue` or an expired `Warn` reaches the player, or when the player surrenders; the dialogue is the screen. Options
  are `ArrestOption { id, kind, available }` records the jurisdiction lists (decision 13; KCD2): `Pay` (the fine,
  `LawRules::fine(bounty)`), `Jail`, `Resist` and `Flee` (heat up, session closes; on `Resist` the guard fights),
  `Surrender` (yield mid-pursuit; never under kill on sight); `Persuade`, `Bribe` later (LW21). `ArrestRequest {
  Choose { session, option } | Surrender }` in, `ArrestEvent` out. Morrowind's guard dialogue drives it (DQ-15 hooks).
- **Pay**: bounty to 0, `StolenLedger::confiscate` into the jurisdiction's evidence store, `Pardon`, drawn weapon
  holstered. **Jail** (decision 12; KCD2): `Sentence { days = LawRules::jail_days(bounty), place, clock: JailClock }`,
  bounty to 0, goods confiscated, `Pardon`, fade to `jail_place`, a short local scene (`crime.jail.scene_s`). One rule,
  clock by session: `PassTime` in solo (days pass as a rest does, owner 2026-11-25), `Credit` in co-op (the shared clock
  never moves; the days count for the jailed player only). Then `JailRules::served(days, &PlayerView) ->
  Vec<RpgCommand>`: Modern = reputation hit (a `Jailed` fact, ai-memory.md), no skill loss (Classic hook keeps Morrowind's); release at
  `release_place`. A saved `Sentence` resumes. **Departs** from the old Co-op 6 (time skipped for one player).
- **Fines on the way out**: `ServiceKind` offers `crime.pay` (thieves' guild style: pay without being arrested)
  and `crime.clear` (script/quest effect: `Clear { jurisdiction }`) reuse services.md; an adapter script can call
  the same `CrimeCommand`s.
- **Net**: reports, heat raises and sessions are host-owned, per player, on the fixed tick; clients see
  `ReportChanged` and send `ReportRequest`/`ArrestRequest`.

**As built (LW5, 2026-11-29):** `sf_crime/src/law.rs`. The stance enum is `LawStance` (`sf_ai::Stance` is the body's);
`PlaceRef` is `PlaceView`; `bounty_stat` is a `sf_stats::StatKey`. `LawRules { stance, fine, jail_days }`, `StandardLaw
{ bounty_per_day }` (`ladder_stance`; fine = bounty; days `max(1, bounty / per_day)`), `decay` (floor = `min(murder_floor,
bounty)` while `CrimeLedger::on_record(murder kind)`), `Warning::stance_at`. `ArrestSession::open(&ArrestIn)` refuses
`KillOnSight` (surrender too) and `NoBounty`; options `ArrestOptionDef { id, kind: Pay | PayKeepGoods | Jail | Resist |
Flee }` in the jurisdiction's order, Pay needs the gold; `choose(option, &mut Settle)` settles once into `CrimeEffect`s
(second choice `Closed`). `Sentence { .., release_place, clock, served }`, `serve(&dyn JailRules)`; `StandardJail` =
a `Jailed` fact. The host binds `crime.jail.bounty_per_day` and `crime.law.warn_window_s`. `CrimeEffect::RaiseSkill { skill,
source }` (A3, 2026-11-29) asks the stats rules for one skill level: the Classic jail sends `Penalty` once a day.

**As built (LW14a, 2026-12-01):** `sf_crime_bevy/src/arrest.rs`, set `CrimeHostSystems::Arrest` after `Reports`.
`CrimeJurisdictions` (records, option defs, `LawRules`, jail clock, murder kind; an unlisted id is
`Jurisdiction::standard` from `crime.law.{warn,arrest,pursue}_from` / `kill_on_sight`); `LawQuery::stance` (AI29's
seam: own-jurisdiction bounty, murder on that ledger, then the guard's `Warning`). `ArrestRequest { Warn, Confront,
Surrender, Choose, Dismiss }` (one session per player, keyed by player rather than a session id) -> `ArrestEvent`; settling
writes its `CrimeEffect`s as `LawEffect`s. Heat config and `crime.jail.bounty_per_day` bound here; decay and
`murder_floor`, `jail.scene_s` come with their rows. The game side (Morrowind records, gold, effects, dialogue) is LW14b.
**As built (LW-COOP, 2026-12-01):** `sf_crime_bevy/src/tests_coop.rs` (the "Tests" Co-op list). The arrest host now also
refuses `Busy` a request to a guard holding another player's open session (Co-op 5, the claim; it was keyed by player
only); two guards hold two arrests side by side. Reports, ledgers, `SetBounty` and `Pardon` were per player already;
crime ids are per (player, jurisdiction) ledger, so A's charged crime 1 never dedupes B's.

**As built (LW5d, 2026-12-01):** `sf_crime_bevy/src/decay.rs`, `decay_bounties` in `CrimeHostSystems::Arrest` after the
arrests: each game day passed since the last tick (`CrimeDecayClock`, not saved; the first day, an earlier day and a load only
restart it) runs `decay` on every bounty of a player in the view, starting from this tick's `LawEffect(SetBounty)` when there is
one. `crime.law.decay_per_day` / `murder_floor` live in `StandardLadder` (default jurisdiction; a game's Modern ones read it).

**As built (LW15a, 2026-12-01):** `sf_crime_bevy/src/jail.rs`, `advance_jail` in `CrimeHostSystems::Jail` (after
Concern, so a game's own settlement after the arrests lands the same tick). `CrimeSentences` holds every
`SentenceStarted` of the `LawEffect` stream, one per player (`in_jail`); the game sends `JailRequest::Begin { player,
place }` once its arrest screen closed and it moved the player (`place` becomes the release place: the game's own jail
spot); the scene is `crime.jail.scene_s` counted in fixed ticks (a paused game pauses it, so "s (real)" is sim seconds at
the real rate); then `Sentence::serve` with `CrimeJurisdictions::jail` (`None` = `StandardJail`) goes out as `LawEffect`s.
The settle's `MoveTo(jail_place)` stays the framework's default move; a game with its own jail placement may ignore it.

**Crime tunables** (tunables.md; `crime.law.*` set the default jurisdiction only; heat cooling is AI29's):

| Tunable | Unit | Range | Default | Source |
|---|---|---|---|---|
| `crime.report.timeout_s` | s (sim) | 30-900 | 180 | Guess |
| `crime.report.walk` | switch | | off | Decision (off until its look has passed) |
| `crime.report.arrive_s` (scaffold, walk off) | s (sim) | 0-600 | 20 | Guess |
| `crime.report.reach_m` / `replan_m` | m | 1-6 / 0.5-10 | 2 / 1.5 | Guess (as `crime.pursuit.*`) |
| `crime.report.hurry` | ratio to its walk | 1-4 | 1.5 | Guess |
| `crime.report.stuck_s` / `away_s` | s (sim) | 2-60 / 0-600 | 8 / 20 | Guess |
| `crime.recognition.identify_at` / `describe_at` | score 0-1 | 0-1 | 0.6 / 0.25 | Guess |
| `crime.recognition.look_m` | m | 0-50 (0 never) | 8 | Guess |
| `crime.stealth.light_near_m` | m | 0-20 | 3 | Guess |
| `crime.concern.wanted_from` | bounty | 1-100000 | 1 | Guess (any bounty here: Skyrim's hold guards) |
| `crime.concern.offending_s` | s (sim) | 0-300 | 20 | Guess |
| `crime.law.warn_window_s` | s (sim) | 2-30 | 8 | Guess (KCD2, Skyrim warn beat) |
| `crime.heat.on_flee` / `on_resist` / `on_seen_wanted` | heat level 0-1 | 0-1 | 0.5 / 1.0 / 0.25 | Guess |
| `crime.law.warn_from` / `arrest_from` / `pursue_from` | bounty | 0-10000 | 1 / 40 / 1000 | Guess |
| `crime.law.kill_on_sight` / `murder_floor` | bounty | 0-10000 | 1000 / 1000 | Guess |
| `crime.law.decay_per_day` | bounty per game day | 0-1000 | 10 | Guess (RDR2 cools) |
| `crime.jail.bounty_per_day` / `scene_s` | bounty per day / s (real) | 10-1000 / 3-60 | 100 / 12 | Guess |
| `crime.stolen.cool_days` / `cool_distance_m` | game days / m | 1-60 / 0-50000 (0 off) | 7 / 2000 | Guess (KCD2) |
| `crime.fence.fresh_price_mult` | price fraction | 0.1-1 | 0.5 | Guess |
| `crime.fence.enabled` | switch | | off | Decision (Q5: no fences in Morrowind content; off until the owner has looked) |
| `crime.trespass.grace_s` | s (sim) | 2-60 | 10 | Guess |

### Fences and stolen goods in services

`StolenVeto` (services' `DealVeto`; seam: the adapter's `ServiceRules::vet_deal(ctx, session)`, `sf_rpg`
`service/mod.rs:251`, is the only veto hook and `ServiceCtx` carries no stolen state, so `sf_crime` exposes a pure
`stolen_veto(&StolenLedger, &TradeSession, merchant, &FenceRules) -> Result<(), DealVeto>` and the game's trade host
hands it the player's ledger: Bevyrrowind's `MwServiceRules::vet_deal`, `mw_rpg` `barter.rs:597`, today `Ok(())`): selling a lot `stolen_from(item, merchant)` vetoes with `Confiscate` (goods to
the merchant, then a theft `OffenceAttempt`, as Morrowind). Modern: other merchants refuse hot lots, no offence;
cooled goods sell anywhere. Classic: only the victim refuses, forever. `FenceRules::price_mult(&Merchant, &Item)` marks
fences (decision 11; Skyrim, KCD2), who buy hot goods at price × `crime.fence.fresh_price_mult`: framework on,
Morrowind content none unless a mod flags a merchant.

**The refusal as shown** (BG-144, decided by the agents, owner to confirm): a plain refusal leaves the trade open with
its offer and says why on the deal bar, so the player takes the piece out and goes on. The victim's confiscation ends
the trade back to the dialogue, as before, with the reason as a toast. Text: the label's Fluent key, `-` for `.`.

**Fences as records** (as built 2026-12-22; decided by the agents, owner to confirm):
- *Who:* records `sf.crime.fence` (`FenceDef { buys: bool = true, price: Option<f32> }`), id `npc:<record>`, `class:<id>`
  or `faction:<id>`. Of a merchant's keys, in that order, the first with a row decides alone, so one person can say no for a
  listed faction. A price outside 0-1 refuses the row (an error line). No price: `crime.fence.fresh_price_mult`.
- *Which pieces:* `hot_pieces(n) = min(n - (held - stolen), stolen)`, honest copies first, one function for the veto and the
  price. A line's share is `hot(before + count) - hot(before)`, `before` = the item's pieces on earlier lines
  (`QuoteLine::before`); a change of one line re-quotes the later lines of its item.
- *Price:* `plain(honest) + fence_price(plain(hot))`, at least 1 a hot piece and never above the honest price (goods worth
  nothing: 0), asked through the game's veto seam (`mw_rpg::StolenVet::price`) at every
  quote, so the window shows what Accept pays. The price column quotes each stack as if sold alone.
- *Sold is gone:* when a deal settles, the game reports each item sold with the count held before it (`GoodsSold`), and those
  hot pieces leave the ledger (`StolenLedger::leave`, the same count as the price). An honest piece bought in that deal
  stays honest. Classic: stolen forever.
- The victim takes its goods back though it is a fence. `VictimOnly` (Classic) knows no hot goods: plain price.
- *Switch:* `crime.fence.enabled`, off by default: nobody is a fence, prices and refusals as before.
  `CrimeHostRules::fences` = `Some` replaces records and switch. Flipped while a trade is open, lines already on the table
  keep their price: open the trade again.
- *Shipped rows* (`bevyrrowind/base/records/fences.ron`): a suggestion behind the switch, since Q5 says no fences in Morrowind
  unless a mod adds them: `faction:thieves guild`, `faction:camonna tong`. Checked in the NPC records' dump of
  github.com/Skooma-Breath/Morrowind_Item_Finder (`NPC_/*.json`, commit `60486a44`; ANAM faction, CNAM class, AIDT services):
  both factions have pawnbrokers who trade nearly everything (`allding`, `both gro-durug`, `sottilde`; `marasa aren`,
  `meder nulen`). Left out: `class:smuggler` (38 NPCs with 0 gold but for the class's own services, not checked),
  `class:thief service` (nearly all trade only picks and probes, 0x60) and `class:pawnbroker` (honest shops too). UESP could not
  be opened from this session.

### Stealth and detection

Decision 6: crime owns the concealment formula, AI owns detection. The sneak state is the `Sneak` mode flag in
`sf_action::ActionState` (action.md); this spec never moves a character. One pure seam (`sf_crime/src/stealth.rs` is
the source of truth for names):

```rust
pub trait DetectionRules: Send + Sync {
    /// How hidden the target is from the observer right now; larger is better hidden. 0..~200.
    fn concealment(&self, i: &DetectIn) -> f32;
}
pub struct DetectIn { pub target: TargetView, pub observer: ObserverView, pub distance_m: f32,
                      pub angle_rad: f32 /* 0 = in front */, pub factors: VisibilityFactors }
```

- **Inputs.** `factors` is ai.md's `VisibilityFactors`: stance, size, disguise, stat modifiers, and `light` = AI8d's
  `LightExposure` after the observer's `darkness` (ai.md "Light exposure"). Crime never reads light. `TargetView {
  stats, stealth: StealthState { sneaking, moving: Speed } }` and `ObserverView { stats }` carry stats only: duty,
  drink, sleep and mood are the observer's `PerceptionProfile`/`PerceptionStates` (ai.md "Perception profile", AI0g).
- **AI side** (ai.md "Awareness"): `sf_ai` owns the loop, meter, bands, `Awareness` and `PlayerDetection` (max over
  observers that count). Its `DetectionModel` is **Meter** (default; gain × `visibility_from_concealment(c)` =
  `clamp(1 - c/100, 0, 1)`) or **Classic**: one seeded roll per sight check inside `sf_ai`, so no roll enters
  `DetectIn`. Bevyrrowind's Classic rules are MA5, Morrowind's `awarenessCheck` ported as a `DetectionRules`.
- **Default rules.** `StandardDetection` (modern): light, stance (crouched, prone), behind the observer's facing, minus
  a speed reveal above a free speed, clamped. Darkness hides nothing up to `light_near_m` and all again at twice it (2026-12-22: a guard 3 m from a thief in a candle-lit shop
  did not know him). It ignores other distance (the meter's `f_dist`), size, disguise and
  modifiers. Upright, still and in front equals the old light-only visibility. Tunables: the 9 `crime.stealth.*` in
  `sf_crime_bevy/src/lib.rs` (`TUNABLES`; Guess, Live; defaults = `StandardDetectionConfig::default()`).
- **Host.** `sf_ai_bevy/src/detection.rs`: `AiDetectionRules(Arc<dyn DetectionRules>)` (default `StandardDetection`,
  replaceable) and the target's `AiVisibilityFactors` (absent = upright); sight builds one `DetectIn` per check on the
  stack. `CrimeStealthPlugin` binds the tunables and swaps the `Arc` on a change, only while the installed rules are
  its own (`Arc::ptr_eq`).
- **Built:** LW4a (seam, `StandardDetection`), LW4b1 (sight seam), LW4b2 (live tunables), MA18 (Bevyrrowind writes the
  player's `AiVisibilityFactors` from `Mode::Sneak`, ai-adapter.md). **Next:** stats and `StealthState` in the views
  (still default), MA5 Classic, MA19 (chameleon, invisibility, size), LW12 eye.
- **Departs** (owner 2026-11-25) from per-NPC indicators: one sneak eye ("Prompt and HUD").
- **Departs** from crime reading light: light arrives through `factors` from AI8d.
- **Departs** from nearest-observer exposure: `PlayerDetection` is the max over observers.

Pickpocket takes the lock seam's shape ([crime-locks.md](crime-locks.md), decision 9): `Timer` (KCD2 hold-to-search, risk from victim awareness, LW18)
or `Roll` = `PickpocketRules::caught(&PickIn, roll) -> bool` (Classic and "auto").

### Locks and traps

Moved to [crime-locks.md](crime-locks.md) (LW0c, decisions 8-10): `LockState`, `TrapState`, the activation gate,
`LockRules`, `LockRequest` / `LockOutcome`, the `LockInteraction` seam, outcome noise, force, traps, their tests.

### Prompt and HUD

`InteractPrompt { target, name, owned: Option<OwnerLabel>, taking_is_crime: bool, stolen_count: u32, lock:
Option<LockView>, trapped: bool, pickpocket: Option<PickChanceView> }` (LW8) is built from the host's own pure functions
(`use_allowed`, `gate_activation`, `LockRules` preview), so the prompt cannot disagree with the outcome. Owned and
crime-if-taken marks the crosshair and the item row; `LockView` shows the tier label. `StealthView { sneaking,
exposure: Hidden | Caution | Searched | Detected }` (LW12, [stealth-eye.md](stealth-eye.md)) drives one sneak eye: exposure = `PlayerDetection.band` (ai.md "Net,
saves, HUD"): Unaware is Hidden; Curious, Suspicious are Caution; Searching is Searched; Alerted is Detected. Classic shows
Morrowind's sneak icon only. `BountyView { jurisdiction, name, bounty }` shows the `CurrentJurisdiction`'s bounty
(hidden at 0); the stats screen lists every nonzero jurisdiction with its causes (LW17). Screens send intents only;
themes style `sf-crime-*` parts.

**The eye as built (LW12, 2026-12-23):** `AwarenessBand::exposure` (`sf_ai`), drawn by `sf_ui_screens` `stealth_eye.rs` from `StealthEyeView`; off
(`ui.stealth.enabled`). One addition to the table above: an onlooker without a concern has a meter that never rises, so its sight contact counts as
Detected, at any distance, since they can witness a crime from there (`mw_player_bevy` `sneak_use.rs`; the same pass feeds the Sneak skill, which
alone keeps `fSneakUseDist`; decided by the agents, owner to confirm). Allies who have not turned on the player, the dead and the dormant do not count. It opens at once and closes after `ui.stealth.hold_s` (place and times decided by the agents, owner to confirm).

**As built (2026-12-22):** `take_verdict` (`sf_crime_bevy` `host.rs`) is the one answer: `apply_takes` files by it, `judge_focus` hands
it to the focus as `TakeOffences` (prompt, hold to commit), the game's container window asks it for its own source. A rank, a lifting
global, a never-take chest or a dead body counts the same before and after the take. The `InteractPrompt` fields for locks, traps and
stolen counts are still LW8.

### Commands and events (net rules 2, 5, 8)

Client to host: `OffenceAttempt` (emitted by host systems; scripts through `CrimeCommand`), `LockRequest`,
`ArrestRequest`, `ReportRequest::Stop`. **Takes:** there is no framework take command (world pickups are the game's,
Bevyrrowind `mw_rpg_bevy::TakeRequest` / `apply_takes`; container takes are `RpgCommand::MoveStack` out of the
container's holder), so `sf_crime_bevy` defines the fact `ItemTaken { player: PlayerId, from: TakenFrom::{
Placement(PlacementId) | Holder(Holder) }, item: RecordId, count: u32, at: WorldPos, tick }`, written by the game's
take paths after the take; the host derives ownership, the ledger lot and the offence from it.
Host to clients (each with tick, player): `ReportChanged { report, state }`, at delivery `OffenceCommitted { id,
bounty_added, jurisdiction, cause: BountyCause }`,
`BountyChanged { jurisdiction, total }`, `Pardon`, `ArrestOffered/ArrestEnded`, `SentenceStarted/SentenceServed`,
`LockChanged`, `TrapSprung` (fields in crime-locks.md), `StolenChanged { item, count }`, `Refused { reason }`.

**As built (LW6, 2026-11-29):** `sf_crime_bevy/src/host.rs`. `ItemTaken { player, from, item, count, value, currency }`:
the game also passes the piece value and the money flag (the host knows neither); place, lot position and day come from
`CrimeView` (players with handle, key, `place`, `exterior`; keys, ranks, set lifting globals, actor conditions,
never-take objects, `day`), which the game keeps current. A take from a container is
`TakenFrom::Placement` (no law on record = nobody's); `Holder::Actor(ActorKey(placement.0))` also reads one with an
`ObjectLaw` (its ownership passes to the contents), else an actor's inventory. `StolenLedgers` (per player):
`vet_sale` for the trade host (policy + fences from `CrimeHostRules`), `StolenConfiscated` (lots out, then theft on the
merchant), `HeldChanged` (reconcile), daily `cool` (`crime.stolen.cool_*`; Classic sets `Permanent`); offences go out as
`OffenceAttempted(OffenceAttempt)` for LW9a. `Refused` is the activation pipeline's `UseRefused`.

## Co-op (net-ready rules)

1. **Fixed tick**: offences, lock attempts and arrests apply on the host tick; rolls seed from (player, object or
   victim, attempt, tick), splitmix64 as services SV1.
2. **Commands only**: screens and scripts send requests; nothing writes bounty, the ledger or lock state directly.
3. **State apart**: all of `sf_crime` is serde data; presentation (prompt, eye, fades) never feeds gameplay.
4. **Pure steps**: ownership, assess, reactions, gate, pick, probe, detection, fine, jail days are pure.
5. **One owner**: host-owned. The arrest session claims the guard (provider claim, rpg.md) so two players cannot
   share one guard's dialogue; lock and ownership state is world state, one copy on the host.
6. **Crime is per player** (decision 15): `OffenceAttempt.offender` is a `PlayerId`; ledger, `CrimeLedger`, bounty
   and sentence are per player. Another player is never a witness, allies never report (as Morrowind), a guard
   pursues the offender only; `SharedBounty` comes later. `CurrentJurisdiction` is per player (each from its own
   position), so two players in two towns read two bounties. Co-op jail is `JailClock::Credit`: the others play on and
   the shared clock moves only on a passed party rest vote (net.md "Time, pause and rest").
7. **Stable ids**: `ObjectKey`, `ActorKey`, `PlayerId`, `RecordId`, `CrimeId`.
8. **Events are data**; `StolenChanged` precedes the HUD refresh.

## Saves

- `sf/crime` (owner `sf_crime`, v2, optional): `players: Map<PlayerKey, PlayerLaw { stolen: Vec<(RecordId, OwnerKey,
  Vec<Lot>)>, crime: Vec<(JurisdictionId, CrimeLedger)>, reports: Vec<Report>, sentence: Option<Sentence>, fights: Vec<ActorKey> }>`
  (`fights`, v2: who fights the player for the law's sake, so that a pardon after a load ends it);
  `objects: Vec<ObjectLaw { object: ObjectKey, lock: Option<LockState>, trap: Option<Option<RecordId>>, ownership:
  Option<Ownership> }>`, a sparse overlay of changed objects (lock, trap: crime-locks.md "Saves"). Empty parts omitted.
- Elsewhere: bounty is a stat per jurisdiction (`sf.character`), witness crime ids are AI facts, heat is AI29's
  directive, evidence stores are containers. `CurrentJurisdiction` is not saved (re-resolved from the position on
  load); a `Report` saves its jurisdiction. Adapter-side migrations of old single-bounty saves: the adapter's spec.
- Arrest sessions are not saved (the guard re-offers on sight). Nor is a chase: a load drops the directives of origin
  `crime.pursuit` (`CrimePursuits::loaded`), and a guard who still sees a wanted player starts a new one. A `Sentence` resumes with its `JailClock` (LW15a: held
  again and marked resumed; its scene restarts on the game's next `Begin`, the days not yet passed). Unknown object keys are dropped and reported (save.md). Shape goldens for v1 and v2; a v1 section loads with no `fights`.

**As built (LW7, 2026-11-29):** shape `sf_crime::save` (`CrimeSave`, `PlayerLaw`, `ObjectLawSave::{diff, apply}`,
`check`: overlay strictly ordered, one ledger per jurisdiction), section `sf_save_bevy::sections::crime` (order 340,
after RPG/overlay, before AI), golden `tests/shapes/sf.crime.v2.json`; host `sf_crime_bevy::{crime_save, crime_load}`.
Entries whose object has no base yet wait in `ObjectLaws` (applied on `insert_base`, saved again as they are), so
"unknown keys dropped" is not done: crime cannot tell an unloaded cell from a removed object. `HeldLaw` keeps an absent
player's law and the parts no host resource holds yet (ledgers, reports, sentence until LW9a/LW15); a joining player
gets its ledger by `adopt_held_law`. `Report.offender` / `Sentence.player` stay `PlayerId` (remap on load: LW9a/LW15).

## Performance

Event-rate only: an offence is one assess call (<= 64 candidate witnesses: <= 0.1 ms excluding the AI query; the
AI query is budgeted in ai.md, batched LOS <= 2 rays per witness), a lock attempt is arithmetic, a ledger op is
O(log n) over at most a few hundred entries, `reconcile` runs per inventory change (<= 5 microseconds). The
prompt is built for the one focused object (<= 10 microseconds, never per object per frame). **No per-frame scan of
guards**: noticing a wanted player is a perception-driven event, not a loop (OpenMW polls it per actor per frame,
`actors.cpp` 1153-1225).

## Industry comparison

| Game | Technique | Us |
|---|---|---|
| OpenMW / Morrowind | owner or faction + rank, global lifts; witness = LOS + roll; bounty global; alarm 100 reports at once; guards pursue above a threshold, arrest dialogue; jail with skill loss; stolen map by item id | **match** (adapter), except the report walks (owner, Classic too); ledger adds reconcile, jail loss and the prompt marker are hooks |
| Oblivion | same model, bounty global, fences, jail loss | **same rules**, different numbers |
| Skyrim | crime factions per hold, bounty per faction added at once by any witness, trespass areas, witnesses must see or hear, fences, Thieves Guild clears bounty, stolen items marked per stack, one graded sneak eye | **match**: per-place jurisdictions, guards enforce their own only; **option**: `crime.clear`, Meter model; **match**: one eye from `PlayerDetection`; per-stack marker rejected (stack splitting) |
| KCD, KCD2 | witnesses walk to guards or confront; fines, jail, flee, talk out; reputation per town; stealth by noise and light; players call unseen bounties unfair | **match**: walked `Report`, `ArrestOption` data, `BountyCause` in the journal, per-town jurisdictions |
| RDR2 | eyewitness runs to the law and can be stopped (threat, pay, beat, kill); seen versus identified; masks fool civilians, not lawmen; bounty cools with time away | **match**: `ReportState` with cancel causes, `Recognition` with the law tier, `decay_per_day` |
| Thief; TLOU2, Hitman | light gem (the player's own light); graded awareness per NPC | **match**: light from `LightExposure` (AI8d), graded bands in `sf_ai`; per-NPC markers rejected (owner: one eye) |
| Hitman | disguises pass most NPCs; staff of the disguise's role see through it | **match**: `Disguise` item data, one tier higher for law and acquaintances |
| GTA, Cyberpunk 2.0 | wanted level or heat: pursuit around the last known position, lost by breaking sight and waiting; escalating units | **match**: heat = AI29 over AI8f LKP, apart from the bounty debt; ladder per jurisdiction |
| Elden Ring / Souls | no crime system (NPC aggro and a world event per murder) | covered by `Reaction::Fight` via the same assess |

Gaps: bribe/persuade options (LW21), trespass zones (LW19) (industry-audit.md).

## Tests

Bevy-free, exact assertions, synthetic records and GMSTs (`sf_crime` tests):

- **Ownership**: actor-owned is `Owned { victim }`; a faction owner with `min_rank 3` is owned at rank 2 and
  free at 3; a non-member is owned; `lifted_by` global nonzero frees both; a container hands its owner to contents.
- **Ledger**: `record_taken` skips currency and dead owners; `reconcile` clamps, oldest lot first; `cool` drops by
  days or distance, never under `Permanent`; `confiscate` follows map order; `stolen_from` matches merchant or faction.
- **Offences**: `BountyRule` Flat, PerValue (minimum 1 when the product floors to 0), FromArg; unknown kind is an
  error; `assess` is total over empty witness lists and never changes bounty.
- **Reports**: delivery applies the bounty once per `CrimeId` to the report's jurisdiction (another jurisdiction's guard
  receiving it changes nothing); each cancel cause files nothing; recognition tiers exact (disguise, law,
  acquaintance; Classic `Identified`); a `Description` delivery holds its sum, `Identify` moves it, `Pardon` drops it.
- **Jurisdictions** (fake `JurisdictionRules`, two jurisdictions A, B): a crime at A charges A only; a B guard's
  stance reads B's bounty (A's 5000 gives `Ignore`); a `Wanted` fact about A held by a B guard raises no heat;
  `CurrentJurisdiction` changes once per border crossing, never per tick.
- **CrimeLedger**: ids increase; `Pardon` through `paid_through` calms exactly the witnesses with ids `<=`.
- **Law flow**: `stance` ladder exactly at each boundary, kill on sight only for murder; `Warn` window then `Arrest`; Flee and Resist raise heat, never the stance; decay stops at the floor (Classic none); arrest options; Pay then Jail refuse a second time;
  `jail_days` floor; `PassTime` moves the clock, `Credit` never; a saved sentence resumes; goods confiscated once.
- **Locks and traps**: [crime-locks.md](crime-locks.md) "Tests".
- **Detection**: `StandardDetection` exact per term (light, stance, behind, speed reveal, clamp); upright, still, in
  front equals light-only visibility (model, roll and meter tests are `sf_ai`'s).
- **Witnesses**: a fake `WitnessQuery`; allies and the dead never report; deterministic order.
- **Co-op** (headless, two `PlayerId`s): A steals, only A's bounty and ledger change; B is not a witness; both open
  the same chest, one `LockChanged`; a second `ArrestRequest` on a claimed guard fails `Busy`.
- **Saves**: `sf/crime` serde round trip, shape golden, sparse overlay equals base after revert, unknown key dropped.
- **View-models**: prompt marker equals `use_allowed`; stolen count; lock row hidden when `level == 0`.

## Build plan

Slices, dependencies and checks: [crime roadmap](../../../docs/roadmaps/crime.md) §4. Stage order: 0 specs LW0a-e;
1 owned things and locks LW1, LW3, A0, A1, A5, LW6, LW7, LW11, LW8; 2 sneak LW4 (built), MA5, LW12, LW13; 3 reports
and law LW2, LW2b, LW5, A2, A3, LW9 (first bounty), LW14, LW15 (jail), LW16, LW17; 4 a thief's trade LW18, A4,
LW19-LW21, LW10, LW22; 5 Classic A8. Rules first: LW1-LW5 need no AI, Bevy or UI.

## Open questions (owner)

None open (roadmap §7).

Answered:

- Q1 minigame feel (owner 2026-11-26, as recommended): lockpick sweet spot (Skyrim, KCD2), pickpocket KCD2
  hold-to-search; "auto" and Classic roll.
- Q2 headgear (owner 2026-11-26, as recommended): hides you in Modern, law and acquaintances see through it; a
  `Description` report charges no bounty until a guard identifies the player; Classic off.
- Q3 bounty scope (owner 2026-11-26, **changed**): per jurisdiction in Morrowind too (the framework model), Morrowind
  jurisdictions as data from regions, settlements and factions; single-value script functions act on the
  jurisdiction the player is in (recommended). Done in LW0f: "Jurisdictions, bounty and heat", crime-adapter.md
  "Jurisdictions".
- Q4 jail (owner 2026-11-26, as recommended): Modern time and confiscation, no skill loss, a reputation hit; Classic
  keeps skill loss.
- Q5 stolen goods (owner 2026-11-26, as recommended): cool off in Modern, fences buy hot goods at a discount;
  Classic permanent.

- Solo jail clock (owner 2026-11-25): the days pass as in Morrowind (`JailClock::PassTime`).
- Co-op scope (2026-11-25, decision 15): per player, `SharedBounty` later.
- Stolen state (2026-11-25, decision 11): reconcile plus cool-down, Classic permanent.
- Detection model (2026-11-25, decision 6): Meter default, Classic roll.
- Co-op jail (2026-11-25, decision 12): days credited, shared clock fixed.
- Arrest options (2026-11-25, decision 13): data rows, Persuade and Bribe in LW21.
