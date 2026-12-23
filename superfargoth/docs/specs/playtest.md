# Playtest: a test player inside the game

Status: **PT-1 built, 2026-12-23: `fight` runs headless in the sample and repeats; the other verbs are next.** Crates: `sf_playtest` (no Bevy: files, runner, log, `fight`), `sf_playtest_bevy`
(the test player on the fixed tick), an adapter in `bevyrrowind/`. Replaces `bevyrrowind/tools/play/*.py` once PT-4 stands.

## Why

The Python scripts drive the real window from outside: keys over HTTP, `time.sleep`, and a log file read with regular
expressions (`bevyrrowind/tools/play/drive.py`, `m3.py` `duel`). They react late, at the speed of the machine, so one script on one
save won the cave fight once and lost it four times (BG-456). A red run does not say whether the game or the script is at fault. They
also mix two questions that need different tests:

| Question | Test | May fail a build |
|---|---|---|
| Does this step work? (talk, buy, open, load) | One run, a fixed seed, exact expectations | yes |
| Can this fight be won, and how hard is it? | N seeds, a win rate with its spread printed | never |
| Does it feel good? | The owner plays | never |

## Industry comparison

- **Sea of Thieves** (Rare, [GDC 2019](https://media.gdcvault.com/gdc2019/presentations/Masella_Robert_AutomatedTestingOf.pdf)): integration tests are small
  maps with one behaviour each; asking for a condition every frame replaced fixed delays. A failed test is retried once, a repeat
  offender is quarantined, then deleted. About 12 small actor tests per integration test. Feel is left to people.
- **OpenMW** ([testing_util.lua](https://github.com/OpenMW/openmw/blob/5ce1fd46087352ddd8d5425dc53005287799f647/scripts/data/integration_tests/testing_util/testing_util.lua)): tests are scripts inside the game that yield every
  frame; a runner outside only starts the game and reads the results.
- **The Talos Principle** ([Croteam](https://blog.playstation.com/2015/09/25/the-talos-principle-on-ps4-designing-ai-to-test-a-game-about-ai/)): a bot walks marked routes with rendering skipped.
- **Unreal Gauntlet** ([docs](https://dev.epicgames.com/documentation/en-us/unreal-engine/gauntlet-automation-framework-overview-in-unreal-engine)): starts sessions; the controller that plays lives inside the game.

All of them put the player inside the game and wait for conditions, never for seconds.

## Reuse check (2026-12-23)

- **Bevy 0.20**: `TimeUpdateStrategy::FixedTimesteps(1)` gives one fixed tick per update. Used.
- **Ours**: `mw_exterior_bevy::exterior::build(.., headless: true)` is the whole game without window or GPU (proven by
  `travel_reach_tests.rs`); `long_life_tests.rs` plays rounds of new game, save, rest, death and load; `sf_action::Command` is input
  per tick; `sf_nav` answers paths. Used.
- [bevy_playtest](https://github.com/mcanevet/bevy_playtest) 0.52 (Bevy 0.20.1, MIT/Apache): in-process and headless, with a seeded bot that looks for panics, errors and
  NaN. Its scripted input is timed by frame number, so it cannot react to anything. Not the base; try it later as a crash
  hunter (PT-6).
- `leafwing_input_playback` (Bevy 0.15) and `bevy_behave` (0.18) are behind. `bevy-e2e` drives from outside, the fault we are leaving.
  `ci_testing` fires events at fixed frames.

So the player and its step format are ours; everything under them exists.

## Design

- **On the fixed tick.** The test player reads the world and writes what a player's input layer writes: `PlayerInput`'s sampler (stick, view,
  buttons, lock request) for the body, screen requests for the UI. Nothing sleeps. It never writes game state: no teleport, no console,
  no health. A step that needs that is marked `setup` and printed as such.
- **It knows what a person could see:** screens and their words, the focus prompt, characters in view and what they do. A script
  that needs hidden state for a decision is a fault of the script.
- **A playthrough is a file** (`playtests/<name>.ron`, read through `sf_vfs`): start (new game, save, level), seed, steps. A step has one verb,
  its arguments, `expect` and a limit in ticks. Verbs are Rust, kinds of condition are Rust, everything else is the file.
  - Engine verbs: `go_to`, `look_at`, `use`, `press`, `choose` (a row or button by its text key), `wait_for`, `fight`, `save`, `load`.
  - The game adapter adds its own (`talk`, `buy`, `rest`) by registration. The engine names no game.
- **`fight` is a skill profile, also data:** reaction time in ticks, how often it guards, when it swings, how far it stands. A profile that never misses says
  nothing about players, so a win rate always names its profile.
- **Three ways to run one file:** a test (headless, as fast as it goes), `bevyrrowind playtest <name>` (headless, printed), and with `--window` in the
  real game at normal speed, to be watched.
- **A failure explains itself:** step, tick, position, screen words, and the last seconds of combat and AI log lines, in one
  report under `target/playtest/`. With `--window`, a picture.
- **Flaky tests:** a red run is repeated once with the same seed. Same seed, other result = a bug of its own (something is not
  repeatable) and it is reported as that, never as a pass.
- **What stays outside:** the picture, shaders, the operating system's input. The keyboard-and-mouse way in keeps one short smoke test
  over BRP: menu, move, open a screen, quit.

## Repeatability comes first

The bar is the same events in the same order (hits, deaths, screens), not the same bits: the project does not aim for bit-exact
simulation (`net.md`). The log also compares tick and damage, which is stricter.

**Measured 2026-12-23: in the sample, runs with one seed agree**, event for event, with the same ticks and damage
(`cargo test -p sf_sample --test it playtest::`, 4-core Linux, one binary). Varied: twice in one process (`careful` and `careless`), beside 8
spinning threads (twice the cores) and the other tests, and in two further processes. Another seed gives another log, so the comparison can fail.
Not covered: another machine, compiler or OS; a navmesh; streaming; any game but the sample. Suspects there, from reading only: streaming and
assets finish in real time; budgets by `Instant::now` (`mw_rpg_bevy` `barks.rs:328`, `exchanges.rs:348`); unordered systems. If streaming is the
cause, the runner holds the tick while the world loads, as a player waits for a loading screen.

- `TimeUpdateStrategy::FixedTimesteps(1)`: one tick per update.
- The player looks and presses in `FixedPreUpdate`, hits and deaths are read in `FixedLast`: no order against gameplay is left open.
- **One seed varies both** (decided by the agents, owner to confirm): `begin` sets `NpcTuning.seed` and the player's own dice (salted, one row per
  step) from it. A foe that always does the same would be learned by heart. The AI's search has its own seed (actor and tick), so it repeats too.

**First win rates** (20 seeds, `how_often_each_skill_wins`): `careful` 20 of 20 (95 % interval 84 to 100 %), 3 to 6 blows taken; `careless` 20 of 20, 0
to 2 taken. So the sample's brute is no test of skill: swinging without pause keeps it from striking, and waiting costs more. All numbers in both skills are guesses.

## As built (PT-1)

- A step is `(do: "<verb>", with: (<the verb's own fields>), expect: [Died("..."), Screen("...")], limit: <ticks>)`; `skill` and `seed` stand at the
  top. `with` stays raw text until the verb reads it, so a game's verb brings its own fields. All are read before the first tick.
- `App::add_verb(name, make)` registers a verb; it gets the `Sight` and a read-only `&World`, and moves only the `Hands`.
- Seen: characters in the view's cone and range (from the skill), nothing solid between the heads. Where they are is known at once, what they do after the
  reaction time.
- `InputTaken` (`sf_action_bevy`) keeps the devices off the player's sampler, else an idle mouse lets go every button each frame. While the player's
  controls are off (dead, a talk), the hands do nothing.
- Defences: `StepBack` and `Guard`. The sample's player has no guard, so `Guard` is only unit-tested, as is the lock-on. No dodge yet (PT-2).
- Waiting, the player gives no ground: the first version backed off from the brute until both fell off the level.
- The fixed tick stands still under a screen that pauses the game, and so does the runner: `choose` (PT-3, PT-5) needs a second place to run.

## Slices

- **PT-1** (built) The test player and `fight` in a synthetic level, headless: one fight, the same seed twice, events compared; then 20 seeds, win rate
  printed. Proves the approach or kills it cheaply.
- **PT-2** The cave duel of `m3.py` on PT-1, and with it the cause of BG-456.
- **PT-3** `go_to`, `use`, `choose`, `wait_for`; milestone 1 (new game, save, quit, continue) as a file.
- **PT-4** `talk`, `buy`; milestone 2 (first job) and the rest of milestone 3. The Python scripts go; the BRP smoke test stays.
- **PT-5** The sample (`sf_sample`) plays its own file without Morrowind: the one that can run on CI. Files that need the install run on the
  owner's machine.
- **PT-6** Trial of `bevy_playtest` as a crash hunter on the sample.

## Co-op

The test player is one more source of `Command`, as a remote player will be.
