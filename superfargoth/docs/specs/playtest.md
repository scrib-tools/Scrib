# Playtest: a test player inside the game

Status: **PT-1 and PT-5 built, PT-3 and PT-4 begun (never run with an install), 2026-12-23: the sample plays its job from the main menu to the medal, headless, and repeats.** Crates: `sf_playtest` (no Bevy: files, runner, log, `fight`), `sf_playtest_bevy`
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

- **On the fixed tick**, and on real time while a screen pauses the game. The test player reads the world and writes what a player's input layer
  writes: `PlayerInput`'s sampler (stick, view, buttons, lock request) for the body, key messages for the screens. Nothing sleeps. It never writes game state: no console,
  no health; the two exceptions are the jump ("Travel") and a death by rule ("Quests"). A step that needs that is marked `setup` and printed as such.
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
- The player looks and presses in `FixedPreUpdate`, hits and deaths are read in `FixedLast`: no order against gameplay is left open. The screens are read
  between `PostUpdate` and `Last`. In `Last` it was unordered against the save driver, which closes the menus on a load: `main_menu closes` came one tick
  early or late by the threads' chance (found 2026-12-25).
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
- Who casts is seen to cast (`Doing::Casting`) until the spell leaves the hand, and the defence answers it as a blow. `phase_of` (`sf_combat_bevy`) has no word for it and
  reads it as idle, so foes do not react to a cast.
- Waiting, the player gives no ground: the first version backed off from the brute until both fell off the level.

## Travel: jump or walk

Walking says nothing about a quest's logic (owner 2026-12-23), so a playthrough has `travel`: `Jump`, the default, or `Walk`. Files about the way itself (`m1`,
`m3`, the benches, `job`, `duel`) say `travel: Walk`. The steps are the same either way; `by` is for who walks.

- **The jump is one of two deliberate exceptions** to "never writes game state". A verb still only reads the world: it puts the wish into `Hands::jump`, and one system
  (`deeds`, `sf_playtest_bevy`) hands it to the game's `Jumps`: where a name is, whether its ground is loaded, what an arrival waits for, and the travel. A game without
  `Jumps` refuses such a file before the first tick.
- `go_to` (`sf_playtest::JumpTo`): a goal whose ground is not loaded is travelled to first; then a free floor is looked for around it by the ground probe (within `near`,
  on its level first, nothing solid between) and taken, facing it. None: the step fails and says so. A goal that walked off meanwhile is followed. `At(x, z)` has no
  height: its floor is looked for up and down from the player's own, storey by storey, the nearest first (under a roof that may be the wrong one). A body the game put aside, because the
  goal had no floor yet, goes on from there.
- The game (`mw_playtest_bevy/src/jump.rs`) writes a door's `StartTravel { party: true }` and is there when the fade is over. Names: a record, `ref:<content file>#<index>`,
  `door:<worldspace>`. The body in the player's worldspace first, then the overlay, then the whole world index. `go_in` lands behind the nearest door to a place, or
  from elsewhere the first of the content; the door is not opened, so its lock and script are not tried.
- The player's clock stands still while a travel's black screen waits for the disk. Without a window the fades take no time, and the fade does not give up
  by itself: its patience is counted in game time, which runs ahead of the disk there.
- A step out of ticks says what it waited for.

## Quests: deaths by rule, and what is counted

- `kill` (`who`, `near`, `by`): `Rule`, the default, or `Fight`. By rule the player goes there and the nearest living one dies by the path a death takes in that game (`Rule`, the second thing that
  writes the world), so whatever hears of deaths hears of it; done once the game counts one more dead. Asked again each second: who is still being dressed can't die yet.
  The log has the death once, also of one who does not fight and so dies without a word of the fighting (`Died` holds for both). A game without a `Rule` refuses the file.
- `Is("<name>", n)`, `Gained("<name>", n)` and `GainedAtLeast("<name>", n)` (since the step began; at least: for what goes on by itself, as a clock) hold a number of the game's `Tally` against the file: what a person could count. In the
  game: `bag:<item>`, `dead:<record>`, `journal:<quest>`, `saves:by_hand` (a save the player asked for was really written; not the game's own), `clock:hours` (a rest really passed), `metres:<name>` (with `AtMost`: `m2` proves by it that the ride ended in the right town, which a jump
  from there would not). A kind the game does not count is refused before the first tick; a wrong id is not, it stays 0.
- `In("<place>")`: the part of the world the player is in. `Alive`: they have a body that lives. Both prove a Continue: `m1` saves in a house, a new game begins outdoors.
- The game (`mw_playtest_bevy/src/rule.rs`): a walker dies by the console's `Kill`, a fighter by `CombatantDied`. People and things are found by record where the player is, so `use` and
  `take` reach what has no name of its own.

## Quests: a folder of them

- `playtests/quests/`: one file per quest, one more needs one more file. `batch` (`sf_playtest_bevy::play`) plays a folder in order of name, a line each: passed (by jumps, if nobody
  walked), the step that failed, or why it was not played. A red or unreadable one does not stop the others.
- A quest with a real fight gets a fresh game (a fight's dice come from the clock and the fighters' ids, which go on in a shared one), and so does each with `--alone`. A panic is a red line of its own, also on the way back to the menu (the line of the quest whose world it was); one on another thread makes the run red whenever it comes, from the building of the game to the updates after the last step, and is told with the step that was on, or the last one. Crash reports of a playtest go to `target/playtest/crashes`, never to the player's folder. While a game loads, a line every 10 s says for what (`Host::waits_for`), and so does the page of a run that ends there. Folders within the folder count.
- **One start of the game for all that pass:** between two the host takes the game back to its start (`Host::back`). `leave_unsaved` does it as the pause menu's way to the main menu, without a save,
  and deletes the saves of the test's own folder first, so the menu offers no Continue. After a red one, or a file that ended outside a game, the next gets a fresh game. Settings a quest changed stay.
- A red one is repeated alone, as ever; the two are compared from their own first tick (`Run::from`), since the clock of a shared game goes on. Red after others and green alone is "does not repeat", and its line names who played before it: something of theirs was left in the game.
- `talk`, `ask` and `take` are the engine's now (`phrases.rs`). `ask` is a whole conversation in one step: the person, the rows, words of the last reply (`hears`), the leave. Words that stood there
  from an earlier reply count too: where that matters, hold a number (`Gained`) against it.
- A jump through a door skips its lock and its script. `go_in` with `opens: true` jumps only to the near side, also of a door in another place (the store's is outdoors, the player still in the house), and opens it by hand: `m2` does so at the store, so a missing key is red.
- In the sample, in CI: `quests/job.ron` and after it `quests/stone.ron`, which looks for what the first might have left (medal, save, dead brute). In the game: `bevyrrowind playtest quests`; `m2` is
  `quests/m2` now. The game's way back to the menu has not run with an install.

## As built (PT-5)

`playtests/job.ron`: new game, the job taken, the brute beaten, the medal paid and seen in the list, a quicksave and its load, the main menu and Continue, Quit and
Continue in a second app on the same folder. Two runs in about 20 s alone (4-core Linux, headless), the same event for event.

- **A load is proven by what changed after the save:** the stone is picked up, then the quickload takes it off the list and it lies there again; Continue brings
  the later state. `a_load_that_brings_nothing_back_is_found_out`: with a load that only says "Loaded", the file goes red at that step.
- One bug of the sample came up, by two runs that parted: the prompt read "Pick up" without a name for one frame, or not, after a thing was taken (`usable.rs`
  `prompt` and `items.rs` `lay` had no order). Fixed.

- **The player has a clock of their own** (`PlayerTick`, a schedule). The fixed loop stands still while `Time<Virtual>` is paused, the person before it does
  not. One tick per fixed tick in `FixedPreUpdate`; paused, one per timestep of `Time<Real>` in `PreUpdate`. With `FixedTimesteps(1)` that is one per
  update either way, so it repeats. Limits, reactions and the log count these ticks, not `ActionTick`.
- **Keys go in as `KeyboardInput` and `MouseButtonInput` messages**, before Bevy reads the devices: keymap, contexts, router and highlight have their say, and
  an unbound action is refused before the first tick. `press` takes `Key("<context>.<action>")`, or `Button(Jump)` for what the body does: the body does
  not hear the first kind (`InputTaken`).
- **Nothing is decided on an old picture** (`Sight::typing`): after a key, `choose`, `press`, `use` and the game's hours wait until it is up and the screens have been read since.
  Else, at six ticks a frame, the same key was pressed for a picture that had not changed yet (`the_menus_are_played_at_a_low_frame_rate`).
- At the end, passed or failed, `InputTaken` goes and no button stays down: the devices are the player's again.
- `wait_for: Died(..)` counts from the step's beginning, so a death in the very tick the step before ended is not missed.
- **Screens are read once a frame** (`screen.rs`): the nodes that show, their texts, the buttons of the screen that hears the keys, the highlight. A row scrolled out of
  its list still counts as seen. `choose` goes where the layout says the row is, and tries the other ways if the highlight does not move.
- `Says("<key or words>")` holds when a line on the screen contains the words, in upper and lower case as given. `Not(...)` turns any `Expect` round.
- `save` and `load` are a key and the game's notice; one that still stands from before does not count. Runs whose logs
  are compared write their saves in the foreground (`SaveConfig.background = false`): a background write, the game's default, ends when the disk is done, not at a
  tick. `save_load_and_continue_work_with_the_games_own_settings` plays the save, the load and both Continues with the default.
- `go_to` has no navmesh: straight on, around what a sweep of the body meets within `looks_ahead_m` (skill), by the places the file names (`by`). A dead
  end is not solved; the limit ends it. A step up is walked, a ramp is gone round.
- `use` needs `says`: with any prompt it would take whatever lies beside the person.
- The log also has the words that come up and the steps done. A line with the clock's time in it (the list of saves: "saved 0 min ago") would part two runs;
  the job does not open that list.
- Things without an entity in the headless sample (lamp, door) have no name to look for: `At(x, z)`.

## As built (the report and the second run)

- `Play::run(host)` (`sf_playtest_bevy::play`) is the one way to play a file without a window. The host is a closure that builds the app, or a `Host` that
  can also say that it waits for the disk (`loads`): the player's clock stands still meanwhile, the game's goes on.
- Outcomes: `Passed`; `Fails` (red twice with one seed: same step, tick and reason); `NotRepeatable` (red, then anything else, a pass too), with the
  place where the two logs part. A run can hang on nothing: past the sum of its limits it fails with "the player's clock stands still".
- `<reports>/<name>-<seed>.txt` holds the step as in the file, the reason, tick, position, who is in view and what they do, the screens with their words and
  rows, the prompt, and the last 10 s of the event log. The other run gets a page of its own (`-again`) only if it failed elsewhere. A page of an older run is removed first.
- **The game's own log lines are not in it.** Bevy's task pools belong to the process, not to an `App`: a line written in a worker thread does not
  say whose it is, and tests run side by side. A program that plays one file alone can add its log itself.
- `start_again` waits until the game has ended itself (Quit writes `AppExit`), then the host builds it anew on the same folders and the steps go on.

## As built (what the frames cost)

- Every run also writes `<reports>/<name>-<seed>-frames.md`: a row for the whole run, one for its loading, one per step, with median, p99, max, stutters (and a minute),
  and the medians of the main, render and GPU time and of the main thread's six stages. The counting is the benchmarks' (`sf_diag`).
- Frame time is wall time from one `First` to the next: without a window `Time` is set by hand. Loading (the player waits) is no step's.
- Without a window nothing is drawn: the page is the CPU's cost, one fixed tick a frame, and says so. With `--window` it is the game's frame rate without vsync and without
  Bevy's 60 Hz for a window nobody is in (the page names pixels, present mode and start preset; the GPU column needs `diag.panel.gpu_timers`), held against
  `diag.panel.target_ms`; a miss is written down, it does not make the run red. A step of under a second is not judged.
- The run owns the gauges (`DiagCounters`), as a benchmark does, so the perf panel (F3) shows no stages during one, nor after it with `--stay`.
- In a window the player's clock now stands still while the world loads, as it did without one.

**Benches are playthroughs too** (FB-2), as data: `bench-fight` (level `fight-three`: the player against three for 20 s) and `bench-village` (level `village`:
a walk among 18 people). The numbers are the rows of their `fight` and `go_to` steps. `fight` with `for_ticks` goes on with the next of that name after a
death and is done when the time is up or nobody of them is left (red if none was ever seen); `of: Some(3)` ends it with the third body in view, without a look round over an empty floor; a player who falls first makes the run red, and its page ends there. `start: Level(..)` opens a file of `base/levels/`
as `view level:<name>` does, with the player in it. Neither has run with an install: whether the player lives for 20 s is a guess.

## As built (the game's side)

**Without an install the game itself plays here too:** `apps/bevyrrowind/tests/made_up_install.rs` writes a content file and box models (one village, two rooms), bakes
them and runs `bevyrrowind playtest` on them: main menu, character creation, the bag, a door opened by hand, a save, quit, Continue, in under a minute. Found by it: the loading
screen waited 120 s of game time for pipelines nobody compiles; a Save chosen beside the door's autosave only asked to write over it, and the run was green all the same (review of ad1a230b0; the step makes a new save now); `use` looks down at what lies low (`Use::search`), and takes a step back, as far as there is room, when that is lower than the game lets one look (the cup on the made-up shop's floor: the camera ends at 70 degrees, the player stood 0.27 m from it). A second quest there, `errand`,
talks, takes money, rides, opens a door by hand, kills by rule, is paid and waits two hours: `ask`, `talk`, `buy`, `go_in`, `kill` and `rest` against the game's own screens. Its people have
bones and clips of standing still (without clips the bake makes no graph, and nobody gets a body), no mesh. Found by the cup there: whatever `breakables.ron` lets break had no Take and no Carry on the prompt, as its def offers no use (now `InteractableDef::has_uses`).

**Nothing here has run on the original's content.** Proven: the three files parse, every verb takes its arguments, keys are in
the game's keymap, text keys in its language file (`mw_playtest_bevy` tests); chain, guide and `dismiss` play in the sample. `talk`, `buy`, `rest` and `go_in` have
met the screens on the made-up install only.

- A verb made of others is a chain (`Make::chain`): `talk` = `go_to`, `use`, the dialogue; `buy` = a service, a row, the answers; `rest` = the pause
  menu, hours by left and right, Rest or Wait; `go_in` = the nearest door that leads to a place (a locked one only if there is no other), first to the ground before it, until the player is there.
- `Guide`: what a person knows beyond the view, told by the game: where a place is (`door:<worldspace>`, from `DoorLinks`) and the way over the navmesh. `go_to`
  walks by its corners, asked anew every half second, and steers round what stands in the way as before. Another floor is not there.
  The room ahead is felt in pieces of 0.2 m, each from the floor the last one ended on (`verbs.rs` `room`). Before, one level sweep took every ramp and stair
  for a wall, so the player turned aside below any goal that lies higher (likely BG-547; test `it_walks_up_a_ramp_and_stairs`).
- `HeardAsKeys`: the game reads Use from the keymap's action, not from the player's sampler, so the test player presses its key as well.
- `dismiss: ["Ok"]` closes message boxes whenever they come up; the step waits meanwhile. A picture in a button in place of its label says the label.
- `bevyrrowind playtest <name>`: while the world first streams in, the player's clock stands still. Its saves and settings are its own, in
  `target/playtest/user/<name>/`, emptied before each run; so a name is letters, digits, `_` and `-` only (`plain_name`). Without a window it saves in the foreground, with one
  as the game does.
- `--window` ends with the file; with `--stay` the window stays and the keys are the person's. Closed before the last step it is red and says at which step of how many. It
  can't start the game a second time in one process: a file with `start_again` ends there, says so, and is no failure.

**Missing:** m3 has no guarded stand before the death. Whether two runs of the real game agree is unmeasured.
`Says("Saved")` would prove little: the date in the list of saves (`saves-stamp`) starts with the same word. m1 and m2 ask for `Gained("saves:by_hand", 1)`.

## Slices

- **PT-1** (built) The test player and `fight` in a synthetic level, headless: one fight, the same seed twice, events compared; then 20 seeds, win rate
  printed. Proves the approach or kills it cheaply.
- **PT-2** The cave duel of `m3.py` on PT-1, and with it the cause of BG-456.
- **PT-3** (its verbs are built with PT-5) Milestone 1 (new game, save, quit, continue) as a file.
- **PT-4** `talk`, `buy`; milestone 2 (first job) and the rest of milestone 3. The Python scripts go; the BRP smoke test stays.
- **PT-5** (built) The sample (`sf_sample`) plays its own file without Morrowind: the one
  that can run on CI. Files that need the install run on the owner's machine.
- **PT-6** Trial of `bevy_playtest` as a crash hunter on the sample.

## Co-op

The test player is one more source of `Command`, as a remote player will be.
