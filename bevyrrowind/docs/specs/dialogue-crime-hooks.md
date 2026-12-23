# Dialogue crime hooks (DQ-15)

> Morrowind's guards settle a bounty through dialogue: their greeting offers "pay the fine" / "go to jail" / "resist",
> and the chosen INFO's result script calls `PayFine`, `PayFineThief` or `GoToJail`. This spec routes those calls,
> `GetPCInJail` and `ShowMap` from the script runtime to crime and the map, writes the five arrest globals the guards'
> filters read, and hands a pursuing guard's arrest over to the dialogue window. Crime's side (the `ArrestSession`, the
> effects, the jail) is crime-adapter.md "Guards, pay and jail" (A3, built) and crime's LW14/LW15 (not built). Roadmap
> row DQ-15 (`docs/roadmaps/dialogue-quests.md`); crime waits on it (crime.md roadmap LW14). Reviewed against code
and OpenMW 4e718b50 (DQ-15-REV, 2026-12-01): jail timing, in-run `GetPCInJail`, report enums, close point fixed.

## What OpenMW does (4e718b50, read this run)

| Piece | OpenMW | Behaviour |
|---|---|---|
| `PayFine` / `PayFineThief` | `mwscript/miscextensions.cpp` 1361-1384 | `PayFine`: bounty 0, confiscate, `recordCrimeId`, holster; `PayFineThief`: bounty 0, `recordCrimeId`; no gold taken (crime-adapter.md; `mw_crime::run_crime_script` emits the same set) |
| `GoToJail` | `miscextensions.cpp` 1351-1359 -> `mwworld/worldimp.cpp` 3539-3573 | **first call**: `mGoToJail = mPlayerInJail = true`, bounty 0, `recordCrimeId`, confiscate, `days = max(1, bounty / iDaysinPrisonMod)`, then returns "so the player can read the dialog text"; **second call** from `World::update` (1568: `if (mGoToJail && !paused)`): attack cancelled, holster, dialogue mode removed, jail window with the days |
| Pause | `engine.cpp` 271, 334; `mwworld/datetimemanager.cpp` 255-260; `files/data/scripts/omw/ui.lua` 14-17, 126-133; `mwlua/uibindings.cpp` 58 | every UI mode, `Dialogue` included, pauses the world by default (the builtin `ui.lua` sends `Pause "ui"`), so `GoToJail`'s second call runs on the first frame after the player has left the dialogue |
| `GetPCInJail` | `miscextensions.cpp` 1386-1393 | `isPlayerInJail()`: true from the first `GoToJail` until the jail window closes (`worldimp.cpp` 1575-1578) |
| `ShowMap "prefix"` | `mwscript/guiextensions.cpp` 110-137 | every exterior cell whose name starts with `prefix` (case-insensitive) becomes a visited location on the world map; an empty prefix throws (ends the script) |
| Arrest globals | `worldimp.cpp` 3485-3512 (`updateDialogueGlobals`), through `mwdialogue/dialoguemanagerimp.cpp` `updateGlobals` (339-342), called by `startDialogue` (144) and `updateActorKnownTopics` (346; it runs after each topic, choice and text with topics: 119, 400, 508) | `PCHasCrimeGold`, `PCHasGoldDiscount`, `CrimeGoldDiscount`, `CrimeGoldTurnIn`, `PCHasTurnIn` from bounty, gold and two GMSTs (`mw_crime::MwDialogueGlobals::compute`, A3) |
| Arrest | `mwmechanics/aipursue.cpp` 30-79 | the pursuing guard reaches the player with LOS and pushes the dialogue window on itself; the "arrest greeting" is the guard's ordinary greeting, chosen by its INFO filters (`PcCrimeLevel`, the arrest globals) |

## What we have (code, 2026-12-01)

- `mw_script` parses all five (`functions.txt` 111, 221-224): `PayFine`/`PayFineThief`/`GoToJail` are `later`,
  `GetPCInJail`/`ShowMap` `stub`, so each call reaches `Host::unhandled` and does nothing. Script calls bind to typed
  `Host` methods (`interp.rs` `Binding::{Stat, Ai, Builtin}`: `say`, `stat`, `ai`, ...). Two hosts implement `Host`:
  `mw_rpg::runner::RunHost` (dialogue results, `ResultRunner`; reports `ResultReport`) and `mw_rpg::ScriptHost`
  (global and object scripts; reports `ScriptReport`, `script_host.rs` 43). Both wrap one `api::GameRun`, which pushes
  `mw_rpg::GameOp`s (= `ResultEffect`, never saved) and reads its own writes back through an `Overlay` (rolled back
  with a faulted script's `Checkpoint`); `mw_rpg_bevy`'s `Rpg::apply` (`dialogue.rs` 978) carries the ops out.
- `mw_crime` (Bevy-free, A3, in hakari's excludes; no dependency on `mw_rpg*`, so no cycle):
  `MwCrimeScript { PayFine, PayFineThief, GoToJail }`, `run_crime_script` (effects in OpenMW order; it also closes an
  open `ArrestSession` of that jurisdiction), `MwDialogueGlobals::{compute, pairs}` (mixed-case `NAMES`; `RecordId::new`
  lowercases), `MwCrimeGmst`. No host holds an `ArrestSession` yet (only `mw_crime::law` names it; `sf_crime_bevy`'s
  `CrimeView` is crime's input view, no session): LW14. `mw_crime` has no dependents.
- `mw_rpg_bevy`: the window opens only from activation (`talk_on_activate` -> `open_dialogue`, `dialogue.rs` 1380-1415,
  refused while `ActiveTalk` exists or a menu is up); every close path (Goodbye, Back, walk-away, a service screen)
  ends in one system, `end_closed_talk` (1548-1561, removes `ActiveTalk`). No message opens or reports a conversation.
  No map system exists. The player's gold is the `gold_001` stack of `RpgState::pc.loadout`.
- `GetPCCrimeLevel` reads `script_stats` `i.bounty`; crime-adapter.md "Single-value scripts and dialogue" makes it the
  *current* jurisdiction's bounty (the arrest session's, else the law actor's, else the player's place). The globals
  below read the same value, so they follow that routing when crime lands it.

## Design

### Script side (DQ-15a)

- `mw_script`: a `Binding::Crime(CrimeFn)` family, `CrimeFn { PayFine, PayFineThief, GoToJail, GetPcInJail }`, and
  `Host::crime(&mut self, f: CrimeFn) -> Option<f64>` (default `None` -> `unhandled`, as `stat`/`ai`); a
  `Builtin::ShowMap` with `Host::show_map(&mut self, prefix: &str) -> bool` (default `false`: `unhandled`).
  `functions.txt`: the five become `live`.
- `mw_rpg`: `GameOp::Crime(CrimeCall)` (`CrimeCall { PayFine, PayFineThief, GoToJail }`, `mw_rpg`'s own enum: `mw_rpg`
  stays free of `mw_crime`; the host maps 1:1 to `MwCrimeScript`) and `GameOp::ShowMap { prefix: String }`. Both live on
  `GameRun` (`crime`, `show_map`, `pc_in_jail`), so `RunHost` and `ScriptHost` stay one-line forwards. `GoToJail` also
  sets an `Overlay::jailed` flag, and `GameRun::pc_in_jail()` = that flag or a new `MwWorld::pc_in_jail() -> bool`
  (default `false`): `GetPCInJail` reads 1 later in the same script, as OpenMW's immediate `mPlayerInJail`, and a
  rolled-back script drops it with its op.
- Empty `ShowMap` prefix: no op and a new report variant (`ResultReport::EmptyShowMap`, `ScriptReport::EmptyShowMap`,
  both `mw_rpg`). OpenMW throws and ends the script; our interpreter has no host-raised stop, so the rest of the script
  runs. The DQ-15a esm test proves the install has no empty prefix, so no content sees the difference.
- **Known gap, same run:** `PayFine`/`GoToJail` zero the bounty in crime, after the run; a later `GetPCCrimeLevel` in
  the same script still reads the old bounty (OpenMW: 0). The DQ-15a esm test lists results that read it after one of
  the three calls; if any exist, `GameRun` also writes the bounty 0 into its stats overlay (read-back only, no op).

### Host side (DQ-15b; `mw_rpg_bevy/src/dialogue/crime_hooks.rs`, new)

- **Out** (Bevy messages, defined here; crime's Morrowind host and the map consume them):
  `MwCrimeScriptCall { player: PlayerId, speaker: Option<ActorKey>, script: MwCrimeScript, tick: DialogueTick }` for
  each `GameOp::Crime`; `JailDue { player, speaker: Option<ActorKey> }` for `GoToJail`'s second step (below);
  `ShowMapRequest { prefix: String }` (no consumer until a world map exists: logged at debug).
- **In**: `JailStatus { player, in_jail: bool }` from crime (LW15 writes `false` when a sentence ends, `true` when a
  saved sentence resumes on load).
- **`GetPCInJail`** = resource `PcInJail` (per player), set by the first `GoToJail` (OpenMW order) and by `JailStatus`;
  not saved (crime's saved `Sentence` restores it through `JailStatus`).
- **Two-call `GoToJail`** (OpenMW's second call waits for an unpaused frame, and its dialogue pauses the world, so the
  jail comes once the player leaves the window; ours does not pause, so the host keys on the close instead): the first
  call (inside the result script) sends `MwCrimeScriptCall { GoToJail }` at once (crime settles: bounty 0, pardon,
  confiscation, the days), sets `PcInJail` and marks the open `ActiveTalk` `jail_pending`. The window stays open: the
  player reads the guard's line and leaves by any path (Goodbye, Back, walk-away); `end_closed_talk` then sends
  `JailDue`, once. The host never closes the window itself. Crime holds `run_crime_script(GoToJail)`'s `MoveTo` and
  `SentenceStarted` effects until `JailDue` (seam for LW14, `.ralph/QUESTIONS.md` "For the crime loop"). Outside a
  dialogue (a global script, a console line) `JailDue` goes on the next tick.
- **Arrest globals**: the host writes `MwDialogueGlobals::compute(bounty, gold, &MwCrimeGmst)` into
  `rpg.state.globals` (`pairs()` through `RecordId::new`) in `open_dialogue` before `Rpg::open` picks the greeting, and
  after every request the window applies (`request_at`), so the next topic list and greeting filters see them. `bounty`
  = what `GetPCCrimeLevel` reads; `gold` = `pc.loadout.count("gold_001")`; the GMSTs from the record db once at load.
  `mw_rpg_bevy` gains `mw_crime` (Bevy-free core; `cargo deny`, `cargo hakari generate` in DQ-15b).

### Arrest hand-off (DQ-15c)

Framework seam in `sf_rpg` (new `talk.rs`, Bevy `Message`s behind the `bevy` feature, as `BarkCue`), game-agnostic:

```rust
pub enum TalkCause { Activate, Arrest, Script }
pub struct TalkRequest { pub speaker: ActorKey, pub player: PlayerId, pub cause: TalkCause }
pub struct TalkClosed { pub speaker: ActorKey, pub player: PlayerId, pub cause: TalkCause, pub opened: bool }
```

- Crime opens its `ArrestSession` when a guard reaches the player (crime.md "Reactions, arrest, jail"), then writes
  `TalkRequest { cause: Arrest }`. The host opens the window as activation does (`open_dialogue`); the greeting is the
  ordinary selection, so Morrowind's guard greetings (filters on `PcCrimeLevel` and the globals above) are the arrest
  screen. Dialogue never reads or writes the `ArrestSession`: the result scripts' `PayFine`/`GoToJail` reach it through
  `MwCrimeScriptCall`, and `run_crime_script` closes it.
- A request the host cannot honour (the same refusals as `talk_on_activate`: `ActiveTalk` exists, `menu_open`, or
  `!rpg.knows_actor`) answers at once with `TalkClosed { opened: false }`. `ActiveTalk` gains `cause: TalkCause`, and
  `end_closed_talk`, the one close point, sends `TalkClosed { opened: true, cause }` (activation-opened ones with
  `Activate`), so crime sees an arrest the player walked away from with the session still open (crime decides:
  `Resist`, crime.md).
- `TalkCause::Script` is `ForceGreeting`'s (DQ-9; scripting-adapter.md): it waits instead of being refused, so it writes no
  `TalkRequest`; an arrest of the same frame opens first.
- **`Alarmed`** (found by DQ-15d): the pursuit arrest greetings ("Pay the court %PCCrimeLevel gold", choices Pay 1 /
  Jail 2 / Resist 3) filter on `Alarmed` 1; the "you turned yourself in" ones (90 % turn-in, choice Pay 5) on
  `PcCrimeLevel` alone. OpenMW 4e718b50 sets a guard alarmed when he starts pursuing (`mwmechanics/actors.cpp`
  1172-1198, `mechanicsmanagerimp.cpp` 1406-1409), clears it once the player paid (`actors.cpp` 1203-1215), and the
  filter reads it (`mwdialogue/filter.cpp` 657-659). Every `TalkRequest { Arrest }` is a pursuing guard, so its speaker
  reads `Alarmed` 1 until the window closes; elsewhere the function stays unhandled (neutral 0, reported) until crime or
  AI exposes their alarm state.

## Reuse check

Bevy: plain `Message`s, as the bark and reply hosts. Crates: none fits a Morrowind opcode bridge. Ours: `mw_crime`'s
`run_crime_script`, `MwDialogueGlobals`, `MwCrimeGmst` (A3) are reused, never copied; the window opens through the
existing `open_dialogue`; scripts bind through the existing `Host` family pattern.

## Industry comparison

Arrest, fine and jail as a guard conversation with pay / jail / resist is the shipped pattern: OpenMW (above) and the
games crime.md "Industry comparison" already cites (decision 13, KCD2). What this spec adds is only the seam: content
dialogue drives a host-owned crime session through typed events, which is the "dialogue is the screen" rule of crime.md.
Two departures from OpenMW, neither visible to vanilla content: the jail's second step keys on the window closing, not
on the first unpaused frame (same moment for the player, since OpenMW's dialogue pauses the world: checked in DQ-15-REV);
an empty `ShowMap` prefix skips the call instead of ending the script (the install has none: DQ-15a test).

## Tests

- **DQ-15a**: per function, `RunHost` and `ScriptHost` push the exact `GameOp` (`PayFine` -> `Crime(PayFine)`, ...,
  `ShowMap "Vivec"` -> `ShowMap { prefix: "Vivec" }`); `GetPCInJail` returns `MwWorld::pc_in_jail`, and 1 after a
  `GoToJail` earlier in the same script (0 again after a rollback); empty prefix -> `EmptyShowMap` and no op; real
  install: every INFO result and script using one of the five compiles and runs with no unhandled report, no empty
  `ShowMap` prefix, and the count of results reading `GetPCCrimeLevel` after a crime call printed (skips without).
- **DQ-15b**: headless app: a result script `PayFine` -> one `MwCrimeScriptCall { PayFine }`; `GoToJail` -> the call at
  once, `GetPCInJail` 1, the window still open several frames later with no `JailDue`; Goodbye -> exactly one `JailDue`
  (and the same through Back); `JailStatus { in_jail: false }` -> `GetPCInJail` 0; globals: bounty 100, gold 50 ->
  `PCHasCrimeGold` 0 at open, and after `AddItem gold_001 60` in a response the next request sees 1.
- **DQ-15c**: real install, a Seyda Neen guard: `TalkRequest { Arrest }` with the player's bounty over `iCrimeThreshold`
  opens the window on an INFO whose filters read `PcCrimeLevel`; with bounty 0 the ordinary greeting; a request while a
  window is open -> `TalkClosed { opened: false }`; Goodbye -> `TalkClosed { opened: true, cause: Arrest }`.
- **DQ-15d**: real install: the guard's pay-fine choice runs its result script to `MwCrimeScriptCall { PayFine }` with the
  gold removed and `PCHasCrimeGold` as the filters saw it. The owner check waits for LW14/LW15 (arrest flow and jail on
  this branch).

## Slices

| Row | Deliverable | Crates | Test |
|---|---|---|---|
| DQ-15a | `CrimeFn` + `Host::crime`, `Host::show_map`; `GameOp::Crime`/`ShowMap` from both hosts; `MwWorld::pc_in_jail` | `mw_script`, `mw_rpg` | `test -p mw_script -p mw_rpg` |
| DQ-15b | `crime_hooks.rs`: messages out/in, `PcInJail`, two-call jail, arrest globals | `mw_rpg_bevy` (+ `mw_crime` dep) | `test -p mw_rpg_bevy`; deny, hakari |
| DQ-15c | `sf_rpg::talk` (`TalkRequest`, `TalkClosed`, `TalkCause`), host wiring | `sf_rpg`, `mw_rpg_bevy` | `test -p sf_rpg -p mw_rpg_bevy` |
| DQ-15d | real-install reachability; "For the crime loop" message list | `mw_rpg_bevy` | `test -p mw_rpg_bevy` |

## As built

- **DQ-15a** (2026-12-01): the five are `Builtin`s (`PayFine`, `PayFineThief`, `GoToJail`, `GetPcInJail`, `ShowMap`)
  dispatching to `Host::crime(CrimeFn)` / `Host::show_map` (the `ScriptOp` pattern, no new `Binding` family);
  `InstanceHost` forwards both. `GameRun::{crime, crime_fn, pc_in_jail, show_map}` + `Overlay::jailed`; reports
  `ResultReport::EmptyShowMap`, `ScriptReport::EmptyShowMap { script }`. `mw_rpg_bevy` logs the two ops at debug until
  DQ-15b. Real install: 455 INFO results + 6 scripts use them, all run (14 crime ops, 522 `ShowMap` ops on a first
  pass), no empty prefix, **0 results read `GetPCCrimeLevel` after settling**, so the same-run gap needs no overlay.
- **DQ-15b** (2026-12-01): `mw_rpg_bevy/src/dialogue/crime_hooks.rs`: messages `MwCrimeScriptCall`, `JailDue`,
  `ShowMapRequest` out, `JailStatus` in, sent by `send_crime_hooks` (after `end_closed_talk`). `GetPCInJail` reads
  `Content::in_jail` (not saved, as `ai_runs`); `Talk::jail_pending` is set by the first `GoToJail` and
  `end_closed_talk` makes the jail due (`Rpg::talk_closed`); outside a talk it is due on the next run. Arrest globals
  in `Rpg::open` before the greeting and at the end of `Rpg::after`; GMSTs via `MwCrimeGmst::from_db` at load.
- **DQ-15c** (2026-12-01): `sf_rpg::talk` (`TalkCause`, `TalkRequest` + `refused()`, `TalkClosed`); host
  `mw_rpg_bevy/src/dialogue/talk_requests.rs` `talk_on_request` (in the activation chain after `talk_on_activate`;
  first request of a frame wins; also refuses a non-host player, since `Rpg::open` talks for the host only).
  `ActiveTalk.cause`; `open_dialogue` takes the cause and returns whether it opened; `end_closed_talk` writes
  `TalkClosed { opened: true }` when the app registers it. Real install: bounty 1001 on `chargen boat guard 1` greets
  with the turn-yourself-in arrest INFO (reads `PcCrimeLevel`), bounty 0 with "Move along."
- **DQ-15d** (2026-12-01): reachability, real install (a Seyda Neen `imperial guard`, chargen skipped as a new game does):
  bounty 1001 + gold, `TalkRequest { Arrest }` -> "Pay the court 1001 gold" (`Alarmed`, `PCHasCrimeGold` 1); Pay Gold ->
  `RemoveItem Gold_001 GetPCCrimeLevel`, `SetPCCrimeLevel 0`, `PayFine`: exactly 1001 gold gone, one
  `MwCrimeScriptCall { PayFine }` from that guard to the host. Activation by a wanted player = turn-in line (900).
  `Content::alarmed` (not saved) is the `Alarmed` set. Owner check waits for crime's LW14/LW15.
