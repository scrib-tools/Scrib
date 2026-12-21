# Locks and traps (`sf_crime`, `sf_crime_bevy`, `sf_rpg_ui`)

Status: spec written 2026-11-26 (LW0c: moved out of [crime.md](crime.md), rewritten for the
[crime roadmap](../../../docs/roadmaps/crime.md) decisions 8, 9 and 10); LW3, LW6, LW7 built 2026-11-29..12-01; "The pick
seam" rewritten 2026-12-20 (LW0g) for the owner's lockpicking answers (DECISIONS "Lockpicking"; research
`docs/research/locks-2026-12-20/`), its slices not built. Part of the crime system: shares
its crates, `ObjectLaw`, `OffenceAttempt`, co-op rules and the `sf/crime` save section. Meets the activation pipeline
of [interaction.md](interaction.md) "Activation contract" (as built: `sf_interaction_bevy/src/activate.rs`). Morrowind
numbers: [crime-adapter.md](../../../bevyrrowind/docs/specs/crime-adapter.md) "Locks and traps (A5)".

<!-- agent-summary -->
> **Agent summary.** Crime owns the lock (`LockState { level, locked, key, hp, broken, impossible }`), the trap
> (`TrapState`), keys, `LockRules` (pick, probe, force), `LockRequest` / `LockOutcome`, the trespass hook and the
> lock and trap overlay in `sf/crime`. Interaction owns the door. A gate system in `ActivationSystems::Gates` refuses
> an open with `Locked` or `TrapSprung`; `pick` and `probe` verbs become `LockRequest`s. Picking and probing go through one
> seam: a minigame is a challenge kind, a data record (`sf.challenge.kind`) naming a Rust solver; every kind takes the
> same `ChallengeStart` and gives the same closed result set; the chance roll is the first kind ("auto", Classic).
> Mastery and the per-player Normal / Simplified / Auto option act through the start inputs. Outcomes make noise
> through `NoiseEvent`.
<!-- /agent-summary -->

## Goal

A player can open a lock with its key, pick it, force it, or open it with a spell, and can disarm or spring a trap.
Every way in has a cost: tool wear, noise, trespass or vandalism. Rules are pure and seeded; the game supplies levels,
keys, trap spells and the pick formula. Non-goals: the door's swing and queue (IN33), the blow's damage (IN37),
physical noise (IN18), the trap's effect (effects.md `Inflict`), perception (ai.md).

## Reuse check

- **Bevy 0.20:** no lock, key or trap system. We use messages, components, `FixedUpdate` and system sets.
- **Crates (crates.io searched 2026-11-26 for "lockpick", "lockpicking", "lock minigame", "bevy rpg"):** no lock or
  trap crate; the Bevy RPG crates found (`bevy-magic`, `bevy_skills`, `bevy_stat_query`, `mmorpg`) cover magic, skills,
  stats and MMO plumbing, not locks. A lock is a game mechanic of a few hundred lines: we write it in `sf_crime`.
- **Ours:** `sf_interaction_bevy` gates, `sf_ai_bevy` `NoiseEvent`, `sf_effects` `Inflict`, `sf_stats` `UseSkill`,
  `sf_ids` seeded rolls, `sf_save_bevy` sections.
- **Industry** ("Industry comparison"): a sweet-spot minigame scaled by skill (Skyrim, KCD2), an auto option
  (Oblivion), loud failures (KCD2), forced entry as a crime.
- **Pluggable minigames** (`docs/research/locks-2026-12-20/swappable-seam.md`): no engine or open-source RPG with a
  swappable challenge layer found; Foundry VTT "Lock Picking" names a minigame per lock; seeded replay is the host check.

## Ownership split (decision 8)

| Who | Owns |
|---|---|
| Crime (`sf_crime`, `sf_crime_bevy`) | `LockState` (with `hp`), `TrapState`, keys, the gate, `LockRules` pick/probe/force, `LockRequest` / `LockOutcome`, trespass and vandalism offences, outcome noise, the lock and trap overlay in `sf/crime` |
| IN33 swing doors | the swing slot (Open/Closed, hinge, doorway queue); reads "Locked" from the gate's refusal |
| IN37 forced entry | the blow: strength, weapon, contents risk, impact noise; writes `Bashed` (crime turns it into `LockRequest::Force`) |
| IN18 noise | physical noise: impacts, doors, breaks |
| DQ-7 world functions | `Lock`, `Unlock`, `GetLocked` opcodes, acting on `LockState` through `CrimeCommand` |

Cores never name each other: `sf_crime` knows no verbs or doors, `sf_interaction` knows no locks. Only the host crate
`sf_crime_bevy` depends on `sf_interaction_bevy` (for `ActivationSystems`, `PendingUses`, `UseApproved`) and
`sf_ai_bevy` (for `NoiseEvent`).

## State

```rust
pub struct LockState { pub level: i32 /* 0 = never locked */, pub locked: bool, pub key: Option<RecordId>,
                       pub hp: u32 /* force damage left */, pub broken: bool, pub impossible: bool /* data flag */ }
pub struct TrapState { pub source: Option<RecordId> }     // an effect SourceDef (effects.md); None = disarmed
pub enum LockTier { Novice, Apprentice, Adept, Expert, Master }
```

Both live on `ObjectLaw` with content defaults and a sparse overlay. Unlocking keeps `level`, so a once-locked object
stays recognisable for trespass. `hp` starts at `LockRules::max_hp(level)` unless content sets it. A broken lock is
unlocked for good; only a script `Lock` repairs it (`broken = false`, `hp` refilled).

## The gate (decision 8, IN31 contract)

`sf_crime_bevy::lock_gate` runs `.in_set(ActivationSystems::Gates)` over `PendingUses::uses_mut()`. The set is in
`Update` after `ScriptSlot::Update` (`activate.rs` step 5), not `FixedUpdate`: the gate is a pure read of lock state,
and every change it causes (key use, trap clear) goes out as a request applied on the next fixed tick. The target is
`PlacementId(use.activation.target.0)`; a refusal is `PendingUse::refuse(TagId)` and reaches the prompt as
`UseRefused.reason`. Reason tags (consts in `sf_crime`): `locked`, `trap_sprung`. For each use whose target has an
`ObjectLaw`, it calls the pure, ordered rule:

```rust
pub fn gate_activation(law: &ObjectLaw, actor: &ActorView, verb: VerbClass) -> Gate;
pub enum VerbClass { Open, Pick, Probe, Other }   // the adapter maps verb tags to classes
pub enum Gate { Pass, KeyUsed { key: RecordId, trap_disarmed: bool }, Locked { tier: LockTier, impossible: bool },
                TrapSprung { source: RecordId } }
```

- `Open` class: a held key unlocks and disarms (`KeyUsed`, the use passes, the default opens; no trespass, no noise).
  Then a locked object refuses with reason tag `locked` and its trap stays (Tests); the prompt and IN33 read that
  reason. Then, on an object that would open, a trap fires instead: `TrapSprung`, the host refuses the use with
  reason tag `trap_sprung`, casts the trap and clears it.
- `Pick` and `Probe` classes pass the gates. Crime registers `pick` and `probe` as verbs (offered while a tool is
  readied; `sf_crime_bevy` mirrors `locked` and `trapped` as `InteractionStateTags` for their `requires`, with
`insert`/`remove` only, never `set`: lights and doors write other tags of the same placement). The same `locked`
tag is what IN37c's `bash` verb requires (interaction-destruction.md). Crime is
  their default handler: it reads `UseApproved` `.after(ActivationSystems::Default)` and turns the use into a
  `LockRequest`. Picking a trapped lock does not spring the trap.
- No escalation (activate.rs, owner 2026-11-26): a refused open never becomes `pick` or a bash. Forcing is the
  player's own act (an attack or IN37's verb).
- NPC uses pass the same gate; `ActorView` carries their keys.

## Requests and rules

```rust
pub enum LockRequest { Pick { object, tool }, Probe { object, tool }, Force { object, damage: u32 },
                       Open { object, magnitude: i32 } /* spell */, Lock { object, level: i32 } /* spell */ }
pub enum LockOutcome { Unlocked, Failed, Jammed, ToolBroken, Impossible, Disarmed, TrapSprung,
                       Damaged { hp_left: u32 }, Forced, Busy }
```

Requests ride the command stream; the host checks reach, tool and uses. `LockRules` is pure; rolls seed per object
("Leaving and returning"), splitmix64 as services SV1:

- `pick_term(&PickIn) -> f32`: the adapter's ported skill term (Morrowind `pickLock`'s `x`); `term01` = it over
  `lock.term_full`, clamped 0..=1, is what a challenge kind reads.
- `pick_chance(&PickIn) -> Chance { Impossible | Percent(f32) }`: the `roll` kind.
- `tier(level) -> LockTier` and `snap_chance(LockTier) -> f32`: five labels; break chance per jam.
- `mastery(&PickIn) -> LockTier`: the picker's rank, `pick_term` against `lock.mastery_levels` ("Mastery").
- `probe_chance(&ProbeIn)`, `force(&LockState, damage) -> (LockState, LockOutcome)`, `open_spell(&LockState, magnitude)`,
  `tool_wear(&Tool) -> u32`, `skill_use(LockOutcome) -> Option<StatOp>`, `max_hp(level)`.

Settlement returns `LockOutcome` plus `RpgCommand`s (tool uses -1, removed at 0) and `StatOp::UseSkill` on success.
Every pick, probe, force and Open spell emits `UnlockAttempted { player, object }`; the crime rules turn it into a
trespass `OffenceAttempt` when the object is owned and `level != 0 || locked || trapped`. A `Forced` outcome on an owned
object also files a vandalism `OffenceAttempt` (offence id from data). Scripts (DQ-7) use `CrimeCommand::{ Lock { object,
level: Option<i32> }, Unlock { object } }`: no roll, no trespass, no noise; the adapter picks the default level.

### Force (IN37)

IN37 computes the blow and writes the message `sf_interaction_bevy::Bashed(sf_interaction::Bashed { placement,
culprit: UserKey, result: BashResult { lock_damage: u32, .. }, tick, .. })` (interaction-destruction.md "Bashing
(IN37)"); crime's host turns each one on an `ObjectLaw` target into `LockRequest::Force { damage: result.lock_damage }`
(zero damage included), the offender being the culprit's `PlayerId` (an actor culprit files no offence until LW10). Crime subtracts it from `hp`: above 0 is
`Damaged`, at 0 the lock is `Forced` (`broken`, unlocked). `impossible` locks take no damage. The hit's impact sound is
IN18's; the lock giving way is crime's noise.

## The pick seam (decision 9, rewritten 2026-12-20)

Owner 2026-12-20 (DECISIONS "Lockpicking"; shape A of `docs/research/locks-2026-12-20/swappable-seam.md` §5-6): a minigame
is a **challenge kind**, a data record; Rust holds only the solver of each mechanic. Every kind takes the same start and
gives the same results, so the lock rules (who may try, wear, noise, trespass, skill use) never know which kind ran. The
chance roll is the first kind: "auto" and Classic pick it. Probe goes through the same seam.

### Kinds and slots are records

`sf.challenge.kind` and `sf.challenge.slot` (`sf_crime::register_kinds`), read through `sf_vfs`/`sf_mods` like every
record; defaults in `superfargoth/base/framework/records/challenges.ron`, patched by a game or mod. Live in a dev build;
an open session keeps the kind it started with.

```ron
define(kind: "sf.challenge.kind", id: "sweet_spot", value: (solver: "sweet_spot", view: Some("sweet_spot"), fallback: "roll",
    params: { "window_min_deg": 6, "window_max_deg": 40, "partial_deg": 15, "turn_s": 1.0, "jam_s": 0.6,
              "notches.novice": 1, "notches.apprentice": 1, "notches.adept": 2, "notches.expert": 2, "notches.master": 3 },
    simplified: { "window_scale": 2.0, "break_scale": 0.0, "hold_to_turn": 0 })),
define(kind: "sf.challenge.slot", id: "lock.pick", value: (default: "sweet_spot", auto: "roll")),
```

- **Params** are named numbers; each solver declares them with unit, range and default (`ParamDef`, shaped like a
  tunable's declaration); unknown or out of range: a load warning, the default used. Values above: Guess. `simplified`
  patches `params` (`window_scale` multiplies the window, `break_scale` the break chance).
- **Which kind runs**, first found: the lock's `challenge` field (per-lock kinds, e.g. a Dwemer puzzle, owner
  2026-12-20; Morrowind sets none), the tool item's, the slot's `default`. No registered solver, or no `view` on the
  client: its `fallback`; every chain ends in `roll` (a cycle is a load error).
- **Slots** are the uses: `lock.pick`, `lock.probe` (`roll` in every preset); later `pickpocket`, `trap.disarm`. A preset patches a slot
  (Classic, Stage 5: `lock.pick` default `roll`).
- **One more needs a file:** a wider spot, a five-notch lock, a kind that never snaps. A new mechanic (tumblers, a
  puzzle) needs a Rust solver and a view from a plugin (no foreign code at run time; Lua parked).

### The contract

`sf_crime::challenge` names no lock; it moves unchanged to `sf_challenge` when pickpocket is its second user (research §6).

```rust
pub struct ChallengeStart {          // the same for every kind
    pub kind: RecordId, pub rules_version: u64, // hash of kind record + solver version
    pub seed: u64,                   // per object ("Leaving and returning")
    pub rank: u8,                    // difficulty 0..=4: the lock's tier (pickpocket: the victim's)
    pub term01: f32, pub tools: u32, // skill term 0..=1; uses left on the held tool item
    pub break_chance: f32,           // per jam, `LockRules::snap_chance(tier)`
    pub keep_on_break: f32,         // mastery (auto_steps removed 2026-12-21, LW11c)
    pub mode: ChallengeMode,         // Normal | Simplified (Auto swaps the kind)
}
pub struct ChallengeInput { pub tick: u32 /* since start */, pub axes: [i16; 2], pub buttons: u8 }
pub enum ChallengeEvent { Jam, Snap, Step { done: u8, of: u8 } }
pub enum ChallengeEnd { Success, Abort, OutOfTools }
pub trait ChallengeSolver: Send + Sync {
    fn params(&self) -> &'static [ParamDef];
    fn start(&self, s: &ChallengeStart, p: &Params) -> SolverState;    // plain serde data
    fn step(&self, st: &mut SolverState, s: &ChallengeStart, p: &Params, input: Option<&ChallengeInput>,
            events: &mut Vec<ChallengeEvent>) -> Option<ChallengeEnd>;  // once per fixed tick
    fn progress(&self, st: &SolverState) -> f32;                        // 0..=1
}
```

- **Pure, fixed-step:** fixed-point or integer maths, no clock, rolls from splitmix64 (seed, tick): same start and inputs,
  same events on every machine. Axes and buttons: stick and mouse send the same stream.
- **Registry:** `ChallengeSolvers` (`sf_crime_bevy`, id to `Arc<dyn ChallengeSolver>`), filled by plugins (`roll`,
  `sweet_spot`); views in `sf_rpg_ui` by the same id. Trait objects, not `run_system_cached` (keyed by type; research §3).
- **Results, closed** (kinds are open). Events: `Jam` = `Jammed`, one tool use, noise `lock.pick_fail`; `Snap` =
  `ToolBroken`, noise `lock.pick_snap`, progress kept by `keep_on_break`, the next tool of the same item is readied;
  `Step` = a notch set, quiet. Ends: `Success` = `Unlocked` (probe: `Disarmed`) and the skill use; `Abort` = no outcome,
  no wear, no noise; `OutOfTools` = `Failed`. Pickpocket later maps the same set to its own outcomes.

**As built (LW11a part 1, 2026-12-21):** `sf_crime/src/challenge.rs`. The contract gained what the roll needs:
`ChallengeEvent::Wear` (a use spent without a jam), `ChallengeEnd::Failed` (the attempt is lost), `ChallengeStart::chance`
(the roll's percent under its mode) and `attempt` (attempts on the object since load). The per-object seed is
`session_seed(object, level)`; `roll_seed` stays for reports. `SolverState` is a `Vec<i64>`.

### The first two kinds

- **`roll`** (Classic, auto, probe): no input; one step runs `pick`/`probe` of `lock.rs` (as built) on the seeded roll
  and costs one use. `RollMode::Classic` keeps the ported `Impossible`; auto floors at `lock.auto_min_chance`.
- **`sweet_spot`** (Modern default; Skyrim, KCD2; owner 2026-11-26 Q1): axis 0 aims the pick, button 0 turns the
  cylinder. Each notch's spot angle comes from the seed; its window lerps `window_min_deg..window_max_deg` by `term01`
  (low skill: hard, never refused). Turning inside the window sets the notch after `turn_s`; within `partial_deg` beyond
  it the cylinder turns part way and jams; further out it jams at once. Holding against a jam for `jam_s` is a `Jam`,
  which `break_chance` may make a `Snap`. Letting go springs back to the last set notch; `notches.<tier>` open the
  lock. Every cue is seen and heard (no information by sound alone: Game Accessibility Guidelines, `minigames.md`).

### Mastery (owner 2026-12-20: both)

`LockRules::mastery` gives the picker's rank; it reaches every kind through the start:

- **No lock opens by itself** (owner 2026-12-21, replaces the automatic steps of 2026-12-20): every lock, at any rank,
  starts the slot's kind; the player is always free to play it. **Auto attempt** is offered in every kind's view
  (Oblivion's "Auto Attempt" button): one `roll` step, one use, as a jam on failure. Mastery makes it easy: its chance
  under `RollMode::Auto` is the ported chance + `lock.mastery.auto_bonus_per_rank` × max(0, mastery − lock tier)
  percent points, floored at `lock.auto_min_chance`, capped at 100. Its binding in the view is the owner's call (LW11b).
  Classic sets the bonus to 0.
- **A broken pick keeps progress** (Oblivion keeps set tumblers by Security rank): a `Snap` keeps
  `floor(done × keep_on_break)` steps, `keep_on_break = lock.mastery.keep_progress.<rank>`.

### Leaving and returning (owner 2026-12-20)

- Leaving costs no pick: cancel, reach lost or a hit taken ends the session `Abort`; jams already paid stay paid.
- **No reload trick:** the seed is splitmix64 (object, lock level), without player, attempt or tick: the spot is the same
  on return and after a reload (Dying Light 2; Skyrim's reload moves it) and changes only with the level. `roll` seeds
  from (object, level, n), n = attempts on that object since load: a reload replays the same first roll. Progress is
  not kept between sessions. Nothing new is saved; the as-built `roll_seed` drops player and tick (LW11a).

### The one option (owner 2026-12-20)

`ChallengeAssist { Normal, Simplified, Auto }`, one per player for every slot (lockpick, later pickpocket and hacking): a
`ui.setting` row on the Gameplay page like combat's `Assists` (combat-difficulty.md), carried by the player's request.
Sources: GTA 6 "Simplified Mini Games", Star Wars Outlaws "rhythm off", XAG 107 (bypass held, repeated, timed inputs).
Simplified patches the kind's `simplified` params (sweet spot: wider window, no snaps, a press toggles the turn); Auto
runs the slot's `auto` kind (`roll`, `RollMode::Auto`). Default Normal; Classic has no option (always `roll`).

### Host, client, co-op

- `Pick` or `Probe` opens a session: the host checks reach, the held tool, `impossible` ("Requires a key") and `Busy`
  (one session per object), emits `UnlockAttempted` once, resolves kind and mode, sends `ChallengeStarted`.
- The client runs the solver ahead for its view and streams `ChallengeInput`s; the host steps the same solver on its
  fixed tick from the inputs it holds, so jams and snaps sound when they happen. The host's events are final; on a
  difference the client takes the host's state. Solo runs the same path. A `rules_version` mismatch aborts at no cost.
- The world does not pause (Thief: the risk is being seen or heard). Sessions are not saved; a load drops them freely.

**As built (LW11a part 2, 2026-12-21):** `sf_crime_bevy/src/challenge.rs`. The sender checks reach; the tool and stats
come from `CrimeView::tools` (`LockTools`), a trap's difficulty from `CrimeView::trap_difficulty`. No held tool: nothing
happens (the verbs need one). Leaving is `ChallengeLeave { player }`; inputs `ChallengeInputSent { player, session, input }`
(the input whose `tick` equals the session's step). Wear, jams and snaps are `ToolWorn { item, uses_left, broken }`,
applied by the game; out of uses before an end is `OutOfTools`. A probe's `term01` is its chance over 100 (the rules have
no probe term) and its rank the tier of the trap's difficulty. Not yet: the lock's and tool's own kinds (`LW11b`, with the
first kind that needs them), readying the next piece after a snap (`LW11b`), mastery (`LW11c`), Simplified (`LW11d`).
New tunables `lock.term_full`, `lock.auto_min_chance`, `lock.snap_chance.<tier>` (`CHALLENGE_TUNABLES`).

**As built (LW11a part 3, 2026-12-22):** an approved use of a `Pick` or `Probe` class verb becomes the `LockRequest`
(`request_sessions`). A verb's `requires` reads the object's state tags and its user's tags together (`locked` +
`holding.lockpick`), and a `sf.interact.bind` with `adds: true` lays its def over whatever the object has. Morrowind's side:
`mw_crime_bevy/src/locks.rs` (held tool, stats, rules, wear, trap costs). Until `sweet_spot` has a solver every pick runs `roll`.
The key wins: `mirror_key_tags` gives a player the user tag `has.key` (`TAG_HAS_KEY`) while the lock it looks at has a key it carries,
and `pick` asks for its absence (one fixed tick behind the focus).

**As built (LW11b, 2026-12-22):** `sf_crime/src/sweet_spot.rs` and `sf_ui_screens/src/sweet_spot_screen.rs`, off until tried in the
game (`lock.by_hand`). Axis 0 is a movement (full scale = `aim_deg_s`), the pick moves only while the cylinder rests; movements sent
late add up and buttons stay held, so a late input is never lost. More params: `return_s`, `aim_deg_s`, `window_scale`,
`break_scale`, `hold_to_turn`. An emptied tool ends `OutOfTools` on the next step, unless the game has readied another of the same
item. Not yet: the lock's and tool's own kinds, sounds, the auto attempt (the view sends `SweetSpotEvent::Auto`, nothing reads it).

### The game's part

`LockRules` (term, chance, tiers, mastery ranks, skill use through its skill-use seam), tool quality, and patches of
the framework's kinds and slots; no game formula in the framework. Morrowind: crime-adapter.md "Locks and traps (A5)".

## Outcome noise (decision 10)

`sf_crime_bevy` writes a `NoiseEvent` (ai.md "Noise", `sf_ai_bevy/src/hearing.rs`: `tick, at, space, kind:
NoiseKindId, loudness_m, source: Some(PerceptTarget::Player(key)), reveals_source, notify: None`) for: a failed or
jammed pick, a snapped pick, a sprung trap, a forced lock. A successful pick, a key use and the Open spell are quiet.
IN18 keeps every physical noise (impacts, doors, breaks). The source is the object; `reveals_source` is true.

## Traps

Stage 1: a trap fires on activation only (the gate), as an effect `Inflict` from the object at the actor. The range
rule is an adapter option (Classic: on the actor within activation reach, else it detonates at the object). Probe
disarms (`Disarmed`) or fails (`Failed`, uses -1); a key disarms. Proximity and tripwire triggers, detection and NPCs
springing traps come with LW22.

## Commands and events

Client to host: `LockRequest`, `ChallengeInput` stream, `CrimeCommand::{ Lock, Unlock }` (scripts). Host to clients
(each with tick, player): `ChallengeStarted { session, start }`, `ChallengeEvents { session, tick, events, end }`, `LockAttempted { object, outcome }`, `LockChanged { object,
lock, trap }`, `TrapSprung { object, actor, source }`, `Refused { reason }`. `GetLocked` reads `LockState.locked`.

**Scheduled locks** (a shop's street door at closing; MA8f, 2026-12-01): the schedule's owner (the AI's shop hours) sends
`CrimeCommand::Lock { level }` at the closing edge and `Unlock` at the opening edge, as a script would. No second,
rule-owned lock layer: crime stays the one source of lock state, so the gate, the `locked` tag, the prompt and the
`sf/crime` save need nothing new, and a pick, bash or Open spell between edges wins until the next edge (the morning
`Unlock` is a no-op on an open door; the evening `Lock` relocks a forced one, `broken` cleared like a script `Lock`).
A level-less `Lock` uses the adapter's default (`script_lock_level`; Morrowind 100); the schedule may pass its own.

## Co-op

Host-authoritative on the fixed tick; lock and trap state is world state, one copy on the host. Clients send requests
and input streams, never state. One challenge session per object; one `LockChanged` for all. Offences go to the actor
(crime.md Co-op 6).

## Saves

`sf/crime` `objects: Vec<ObjectLaw>` carries `lock: Option<LockState>` and `trap: Option<Option<RecordId>>` as a sparse
overlay on content defaults: only changed objects, reverting equals base. Open challenge sessions are not saved (an attempt
in progress is dropped, no wear); nothing of a minigame is saved ("Leaving and returning"). Shape golden with crime.md "Saves" (constructor: crime.md "Seams in code").

## Tunables

Declared in `sf_crime` (tunables.md); the adapter may override them.

| Key | Unit | Range | Default | Source |
|---|---|---|---|---|
| `lock.term_full` | term at which `term01` = 1 | 1-200 | 100 | Guess |
| `lock.snap_chance` | 0-1 per jam, per tier | 0-1 | 0.05, 0.1, 0.15, 0.25, 0.4 | Guess |
| `lock.tier_levels` | lock level, 4 bounds | 1-100 | 20, 40, 60, 80 | Guess (Skyrim's five tiers) |
| `lock.hp_per_level` | hp per level | 0-20 | 2 | Guess |
| `lock.auto_min_chance` | percent | 0-50 | 5 | Guess |
| `lock.mastery_levels` | term, 4 bounds (Apprentice..Master) | 1-200 | 25, 50, 75, 100 | Guess (Oblivion's milestones) |
| `lock.mastery.auto_bonus_per_rank` | percent points per rank above the lock | 0-50 | 25 | Guess (owner 2026-12-21: auto attempt easy with mastery) |
| `lock.mastery.keep_progress` | share kept per rank, 5 values | 0-1 | 0, 0.25, 0.5, 0.75, 1 | Guess (Oblivion) |

A kind's numbers (window, jam time, notches) are its record's `params`, declared by its solver ("Kinds and slots are
records"); the old `lock.window_*`, `lock.jam_s` rows moved there (2026-12-20, never bound).

`NoiseKind` rows are records, not tunables: `lock.pick_fail` 3 m, `lock.pick_snap` 8 m, `lock.trap_sprung` 15 m,
`lock.forced` 20 m (`loudness_m`, Guess).

## Tests

Bevy-free, exact, seeded (`sf_crime`), headless for the host (`sf_crime_bevy`):

- **Gate**: key unlocks and disarms, no trespass; trap fires before open and the use is refused `trap_sprung`; locked and
  trapped without a key is `Locked` and the trap stays; `Pick` on a trapped lock does not spring it.
- **Roll**: `pick_chance` Impossible and Percent; Classic `Impossible` refuses; auto in Modern floors at the minimum.
- **Kinds as data**: a kind and a slot defined under made-up ids resolve; patching the slot changes the kind run; lock,
  tool and slot precedence; an unregistered solver or a missing view falls back to `roll`; a fallback cycle is a load
  error; an out-of-range param warns and uses the default.
- **Solvers**: same start and inputs give the same events and end; the window widens with `term01` and is never zero;
  a jam costs one use; snap chance per tier; `Abort` costs nothing; a tampered client result loses to the host's steps.
- **Mastery and option**: no lock opens without a start (any rank); the auto attempt's chance rises by the bonus per
  rank above the lock, capped at 100, and costs one use; a snap keeps
  `floor(done × keep)`; Simplified applies the kind's patch; Auto runs the slot's `auto` kind; the spot is the same
  after an abort and after a reload; a reload replays the same first roll.
- **Force**: `Damaged` until 0 hp, then `Forced`, `broken`, unlocked; owned gives vandalism and trespass, unowned
  nothing; `impossible` takes no damage.
- **Trespass**: `UnlockAttempted` yields an offence only when owned and (level or locked or trapped); an
  unlocked-but-once-locked owned object is still trespass; the Open spell emits it.
- **Noise**: one `NoiseEvent` of the right kind per failed, snapped, sprung and forced outcome; none for success, key,
  Open spell.
- **Tool wear**: uses -1 per attempt or jam, removed at 0.
- **Scripts**: `Unlock` keeps the level; `Lock` repairs a broken lock.
- **Co-op** (two `PlayerId`s): one session per object, the second gets `Busy`; one `LockChanged`.
- **Saves**: overlay round trip; revert equals base.

## Industry comparison

| Game | Technique | Us |
|---|---|---|
| Morrowind / OpenMW | one roll per attempt (`security.cpp` `pickLock`), pick uses, refused below a skill term, key disarms, trap on activation, Open spell, trespass on each attempt | **match** in Classic (`Roll`, adapter A5); Modern drops the skill refusal |
| Oblivion | tumbler minigame plus an "Auto Attempt" button; picks break on a fail; set tumblers kept by Security rank | **match**: auto attempt in every view, auto option, `keep_progress` |
| Skyrim | rotate to a sweet spot, skill widens it, a jam breaks the pick; five tiers on the prompt; "requires key" locks; no forcing | **match**: `sweet_spot`, tiers, `impossible`; we add forcing |
| KCD2 | sweet spot glows when aligned, a wrong turn jams and snaps loudly, skill gives margin, opening makes noise | **match**: jam and snap, outcome noise |
| Fallout 4, Starfield | locks above a perk level cannot be tried; Starfield banks auto-attempts per rank | **depart** (only the data flag refuses; owner 2026-12-21: no lock opens by itself, mastery raises the auto attempt's chance) |
| Dying Light 2 | cancel keeps the pick and the spot | **match**: free `Abort`, seed per object |
| GTA 6, Star Wars Outlaws | one "simplified minigames" setting | **match**: Normal / Simplified / Auto |
| Foundry VTT "Lock Picking" | each lock names a minigame type or the global default | **match**: lock > tool > slot |
| Skyrim, Fallout mods | replace the one lockpicking menu file; two mods collide | **depart**: kinds sit side by side |
| Thief | picking takes time in the open; the risk is being seen or heard | **match**: the minigame runs in the world, failures are loud |
| Forced entry (modern RPGs) | bash a lock, loud, a crime if owned | **match**: IN37 blow, `Force`, vandalism |

## Build plan

Rows and checks: [crime roadmap](../../../docs/roadmaps/crime.md) §4, Stage 1. **Built** (as-built detail: wiki
rpg-and-scripting, ledger crime): LW3 `sf_crime/src/lock.rs` (gate, `StandardLockRules`, `Roll` `pick`/`probe` under
`RollMode`, force, spells, `roll_seed`); LW6 `sf_crime_bevy/src/host.rs` (`LockAction::{Force, Open, Lock}`, no
`Pick`/`Probe` yet); LW7 the `sf/crime` overlay.

**Next, picking (owner 2026-12-20), one commit each, in order.** Engine first: checks run on a synthetic level
`level-locks` (made in LW11a): chests at the five tiers, one trapped, a keyed door, a "requires a key" door, picks and
probes in the pack. Seyda Neen is Stage 1's later in-context check.

1. **A5** `mw_crime` `MwLockRules` (crime-adapter.md A5): `pickLock`/`probeTrap`, mastery ranks (Security use kinds
   already mapped, 3eed9213). Test: exact vs `security.cpp`. No owner check.
2. **LW11a** `sf_crime::challenge` + host: the two record kinds and `challenges.ron`, solver registry, `roll`,
   `LockAction::{Pick, Probe}` sessions (wear, skill use, trespass, `Busy`), `pick`/`probe` verbs while a pick or probe
   is held, seeds per object. Tests: "Kinds as data", co-op `Busy`, a reachability test over the scene's records.
3. **LW8** `InteractPrompt`: tier label, trapped, "Requires a key", owned, stolen count, from the host's rules. Test:
   exact vs the rules. Owner check **LW-1** (with LW11a): the prompt matches each chest; pick by roll, probe the trap.
4. **LW11b** `sweet_spot` solver + its view (`sf_rpg_ui`, over the world, one line of keys, mouse and stick). Tests:
   "Solvers". Owner check **LW-2**: the feel at Novice and Master.
5. **LW11c** mastery: `LockRules::mastery`, the auto attempt in every kind's view and its rank bonus, `keep_on_break`;
   drop the as-built `ChallengeStart::auto_steps` (always 0). Tests: mastery half.
6. **LW11d** the option: `ChallengeAssist` setting, `simplified` patches, Auto. Tests: option half, a setting override.
   Owner check **LW-9** (with LW11c): a master's auto attempt on a novice chest opens it; the minigame stays playable; a snapped pick keeps a notch; Simplified
   and Auto each open a Master chest.

Then **LW13** outcome noises, **LW22** proximity and tripwire traps, Classic's slot patch in Stage 5.
