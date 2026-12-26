# The sample (`sf_sample`)

A plain game on the framework crates alone: grey boxes, ground, sky, sun, one character that walks, runs, sprints and
jumps, a third-person camera, a lamp to turn on and off, a door, items to pick up, hold and put down. No art, no setting, no game's data. It is what someone starting
a new game copies. ROADMAP: SAMPLE-1.

`cargo run -p sf_sample` opens on the main menu, for `levels/start.ron`; `cargo run -p sf_sample <level>` plays `levels/<level>.ron` at once.
`cargo run -p sf_sample -- --mod <folder> [level]` plays a folder of one's own over it: the [starter guide](../starter-guide.md) builds one, step by step.
`cargo run -p sf_sample -- [--mod <folder>] <path>.ron` goes into a level's file, another game's too ("Another game's level").
`cargo run -p sf_sample -- <world folder>` goes into a generated world ("A generated world").
`cargo run --release -p sf_sample -- [--mod <folder>] --bench <name>` measures `benchmarks/<name>.ron` ("Benchmark").
Both take `--set <name>=<value>` and `--tunables <file.toml>`. F3 shows the frame times, Ctrl+F3 the feature switches and what each costs, backquote or F1 the
console (`ab <tunable> <A>,<B>` measures a live value); not while a benchmark runs (`src/dev.rs`).

## What starter templates ship (read 2026-12-22)

| Template | Contents, by its own page |
|---|---|
| [Kenney Starter Kit 3D Platformer](https://github.com/KenneyNL/Starter-Kit-3D-Platformer) (Godot, MIT) | character controller with double jump, collectable coins, falling platforms, camera rotate and zoom, gamepad, CC0 models and sounds |
| [Godot 3D platformer demo](https://github.com/godotengine/godot-demo-projects/tree/master/3d/platformer) | a `CharacterBody3D` character, touch controls |
| [bevy_new_2d](https://github.com/TheBevyFlock/bevy_new_2d) | splash, title, loading, menus, settings, sound markers, widgets, theme, dev tools |
| [Bevy 0.20 examples](https://github.com/bevyengine/bevy/blob/v0.20.0/examples/README.md) | one feature each (fixed-timestep movement, free camera, game menu); none lists a third-person character |

## Reuse check

Everything is the engine's own; the crate is wiring. Level: `sf_level` (its parser, meshes and palette). Character:
`sf_action_bevy` (chooser, 60 Hz tick, mover) on `sf_physics_bevy::Physics` as the ground. Camera: `sf_camera_bevy`.
Sky and sun: `sf_sky_bevy`. Files: `sf_mods` over `sf_vfs` and `sf_records`. Speeds: `sf_tunables_bevy`. Keys: the
`sf_ui` keymap. Objects to use: `sf_interaction_bevy` (focus, verbs, activation, `Light`, swing doors), indexed from the
level by `sf_level_bevy::points`; prompt: `sf_ui_screens`' HUD, styled by `sf_ui_css`. Items: `sf_rpg`'s
`CharacterRpg` (inventory; the hand is an equipment slot), `sf_world`'s `PlacementOverlay` (what was taken, what lies where),
`sf_ui_screens`' `SheetScreen` for the list. Jobs: `sf_rpg`'s quests, `sf_ui_screens`' quest line. No new system.

## A generated world

- A level called by a word that is a folder with a `world.json` is that world, on the command line or as a benchmark's `level`; relative paths
  start where a level file's do. `src/world.rs` makes the level that goes with it: empty, with the folder's name and the recipe's start, looking to the summit.
- The engine opens it (`sf_world_host_bevy`): the ground streams in cells, drawn and solid; the origin floats with the camera; `worldgen.filter`,
  `.octaves` and `.sharp` change it while it runs.
- What the sample puts into the world stands free, its place counted from zero. In a world `adopt` puts the player, the camera and the items
  under the root, also those that come later (a load, a death, an item put down). The player waits for ground below the feet.
- **Not there yet:** rocks, plants, water, roads, people, creatures and chests (a world folder names none, and `adopt` does not know them). The
  ground needs Bevy's render plugins, so a test runs it without a graphics card, not without them.

## Where it lives (decided by the agents, owner to confirm)

- `superfargoth/crates/sf_sample`: a library and a thin `main`, so that tests build the same app.
- Its content is `base/` in the crate (`base/sample` beside a shipped exe).
- The player, the people and the creatures that fight are a plain figure with a skeleton that stands, walks, runs, falls and swims ([sample-model.md](sample-model.md)); who has no `sample.body` record is a grey capsule with a box for a face.
- A level does not stream: it is small and stands at the origin (a generated world does, "A generated world"). The level stands under a worldspace's root (`sf_world_bevy::WorldspacePlugin`), built by the engine's
  level host; its floating origin stays at the root's middle, so all places are plain world metres. The characters, the items and the camera are outside
  the root, on the shared render layer; the camera, the sun and a lit lamp have both layers. `big_space` does the transforms, not Bevy's `TransformPlugin`.
- A `dynamic` box of a level is a prop: the character pushes it by walking into it, and one with `interact` is used where it is now. Where a prop
  went is in no save, and a new game does not put it back.
- Keys are the ones the other game in this repo uses (WASD, Space, Left Shift sprint, Caps Lock walk, mouse, wheel; pad
  sticks, South, East; E and pad West use). The window holds the cursor while it has the focus.

- The lamp is the engine's own light: verbs `relight` and `snuff`, shown as "Turn on" and "Turn off".
- The door is the engine's own too. Its hinge is in its kind (`objects.ron`), as the lamp's light is, not in the level: a
  door of another width is another kind. It swings away from whoever opens it and waits for a character in its way.
- In focus: the object's nearest point is within reach of the body's surface, within an angle of the way the character
  (not the camera) faces, with nothing solid between. The best by nearness and facing wins; the engine's focus steadies it.

Items (decided by the agents, owner to confirm):

- A level places an item with a `placed` line (`sf_level`: "a content record placed as is"), not `interact` on an object: an
  object line needs a shape, and the item's record already has it for the hand and for where it is put down.
- The use key puts the held item down when nothing to use is in front, as the other game here does
  (`docs/wiki/engine/interaction.md` "Carry keys"), so there is no key for it. I and pad North open the list, as there.
- The list is `SheetScreen`, not the stock inventory: that one's cells are pictures without names
  (`sf_ui_screens/src/carry.rs:1`), and these items have none. The game waits while it is open.
- Put down: ahead, a gap from the body; blocked, further round to either side; no room, it stays in the hand. It lands on
  what is below (the ground, a box) and stands still: a fixed body cannot fall through the ground.
- For a save: `Belongings` (serde) and `WorldOverlay` (`to_bytes`); the world follows the overlay when it is replaced. How
  they are keyed: "Saving".

People (decided by the agents, owner to confirm):

- A person is a `sample.person` record and a `placed` line, as an item is: a solid grey capsule that turns to who speaks to it.
- What they say is the engine's own rule format, `sf.dialogue.rule` ([dialogue-rules](dialogue-rules.md)), in the engine's session
  and window; no format of the sample's own. A line may ask who speaks, what the player has and what is remembered; it may
  set a fact (`writes`) and give or take an item (`effects`: `Item`, added to the engine's list for every game).
- Facts live in the engine's dialogue memory (`memory.*`), not in a second store. "Said before" is `once`.
- Every topic a person can answer is listed: nothing is learned first, and words in a line are no links.
- A rule that asks for or does what the sample cannot (a dice check, an unknown item or fact) stops it at the start by name.
- For a save: `Story::save` and `Story::load` (`StorySave`, serde; the engine's save codec, since RON has no 128-bit ids).

Fighting (decided by the agents, owner to confirm):

- A creature is a `sample.creature` record and a `placed` line. The player's own numbers and moves are a record too (`sample.player`).
- Left mouse and pad right bumper swing, as in the other game here. One always swings the player's own moveset; what is in the
  hand goes along with it and changes nothing yet.
- Rules are the engine's (`StandardCombat`). No move costs stamina, as nothing shows it.
- What is drawn in a swing is the shape that hits. A creature's body leans and falls by `body.ron`; every creature's sheet needs a
  death with such a path, checked at the start, since nothing else would show it.
- Dead, it lies where it stood, blocks no one, and stays.
- A creature with `senses` attacks the player (`src/foes.rs`). Noticing, hunting, searching and giving up are the engine's
  (`sf_ai_bevy` sight, combat drive, `fighter.rs`): they need no navmesh and little host code. It sees ahead, not behind; a wall hides.
  Out of sight it looks where one was last, then goes back to its place and turns as it stood.
- It walks straight, as there is no navmesh: something between them stops it.
- Its moves are picked by a table per moveset (`tactics/*.ron`). A name that is not there stops the start; too short a windup is a warning.
- A creature can throw (`throws` in its record; `src/shots.rs`): an item of `items.ron`, as many as the record says. The engine draws, aims, flies
  and lands it (`sf_shots_bevy`, `sf_combat_bevy::npc_shot`). In the air it is drawn as the item it is. What misses lies in the world as any item, in nobody's
  way, and is picked up; what hits is gone. The last 64 stay (`combat.ranged.stick.max`). Nothing here moves by physics, so what falls or bounces off lies on the
  floor below at once. A new body, after a load or a death, has all of them again, and what was in the air is gone. The player throws nothing.
- Health does not come back by itself (the simplest rule; the engine has no other one yet), only with a return from death.

Dying and coming back (decided by the agents, owner to confirm):

- The engine's own cycle and screen ([player-death](player-death.md)): one falls, `death.beat_s` later the screen fades in, and it
  waits for its one choice, "Come back" (`DeathChoice::Respawn`, added to the engine's screen for every game). No penalty.
- One comes back at the level's `start`, whole, in a fresh body (`src/player.rs` `Entrance::player`, as at the start of the game).
  What one has, what lies where and what people remember are not in the body, so they stay. The dead creatures stay dead.
- Living creatures are at their places again, whole, and have forgotten the player. Read for it: the WoW server AzerothCore sends a creature
  that has nobody left to fight home (`CreatureAI.cpp:236` `EnterEvadeMode`) and heals a third of its health at a time
  while it does not fight (`Creature.cpp:912`, `:1050`); QuakeWorld puts back the player alone and touches nothing else (`QW/progs/client.qc` `respawn`).
  The first, because a fight one lost starts again as it was: left hurt, any creature is beaten by dying often enough. It is at once,
  not a walk home, because the start may be in its sight and nobody watches meanwhile.
- The dead use nothing, and the item in their hand is not drawn until they are back.
- Who falls out of the level dies, creatures too: at the engine's kill height (`PhysicsWorld::kill_height`, 10 m below its lowest
  part). Before, one fell on without end.

Water (`src/pool.rs`; decided by the agents, owner to confirm):

- A level's `water` line is one still plane over its ground; who falls off the level falls. `levels/pool.ron` is a basin of boxes. Without the
  line none of the swim or breath systems is there, only their tunables, so that a record for one is no mistake.
- The query, the drawn surface and sight under water are the engine's (`sf_water_host_bevy`), with its plain look, over the ground's rectangle.
- A level's `sea` is the engine's too (`add_sea`, `add_shore`): its own wind, the shore and the bed of the level's `land`, what stands in it (`standing::add`); without a land it is open sea.
- Swimming, breath and its bar are the engine's (`sf_swim_bevy`; [swimming](swimming.md)). Up is the jump key; down is `dive`, left Control and
  pad left bumper, which sneaks on land. There is no pulling oneself out over an edge: the sample has no climbing rules, so stairs or a ramp.
- Who drowns and who sinks is a `sample.swimmer` record with the id of a creature or `sample/player`; without one, one swims and needs no
  air. An id nobody has stops the start. People stand still and are not asked.
- Drowned, one dies as of a blow nobody struck. The dead sink, so that they come to lie. Breath is not saved: loaded, it is full.

Searching (decided by the agents, owner to confirm):

- A container is a `sample.container` record and a `placed` line; a creature with `search` can be searched once it lies dead. Both name an
  engine loot list (`loot.ron`; [rpg.md](rpg.md) "Loot lists") and the kind of usable object they are (`src/search.rs`).
- Everything in it goes to the player with one press, and one line says what it was: there is no window to leave things in. Searched, it
  offers nothing more; a chest stays where it stands.
- Drawn at the first search, from this game's number and the thing's stable id. Saved: that number and what was searched. So a load before
  the search finds the same again, another new game something else. Saves from before this load; everything can still be searched there.
- A list may ask what a line may ask of the game (a job, the dead, what one has), not what is remembered of a talk. Anything else, and any
  name that is not there, stops the start. Nobody here has a level, so an entry's `level` is not reached.

Saving (decided by the agents, owner to confirm):

- F5 saves, F9 loads, on no pad button, as in the other game here (`mw_controls_bevy/src/lib.rs:231`); `controls.toml` has them. They work
  with a window open and on the death screen too. One line says what came of it.
- The engine's files, two quicksaves kept, in the user's data folder (`src/main.rs`). No autosave: nobody asked for one yet.
- F9 takes the newest quicksave of this playthrough; in a run that has not saved or loaded yet, of any. The death screen offers this
  playthrough's newest, so not in such a run (the engine's rule); F9 works there.
- Saved: where the player is and faces, their health, what they have and hold, what was searched, what lies where, who is dead and where, what people
  remember and said. The rest is as after coming back. Not saved: the lamp, the door and stamina.
- The dead lie where they fell, so that a loaded place looks as it was left.
- A save belongs to its level. `placed` things are keyed by their record and how-manieth they are of it: other lines may come, go and
  move; reordering two of the same kind swaps what a save knows of them.

A job (decided by the agents, owner to confirm):

- A job is the engine's quest: its steps an `sf.quest.steps` record, how far it is in `WorldRpg`, its line on the HUD
  `QuestLinePlugin`. Who gives it, what moves it on and what it pays are dialogue rules; so one file, `jobs.ron`, holds all of it.
- Added to the engine: the dialogue effect `Stage` (a line could change no quest). The rest was there: `quest.<job>.stage`,
  `world.dead.<creature>`.
- **Done before it was asked for counts.** `world.dead` is how many lie dead, whenever that was, as in Morrowind (OpenMW
  `mwdialogue/filter.cpp`, `Function_Dead`: `countDeaths`). The WoW server AzerothCore counts a kill only for quests one already has
  (`PlayerQuest.cpp` `KilledMonsterCredit`): its creatures come back, these do not, so the job would be lost for good. It is
  counted from the bodies, which a save has; nothing new is saved for it.
- **What was put down is to be fetched again:** a step may go back, as AzerothCore's `ItemRemovedQuestCheck` does. It is a rule, not code.
- Rules under `quest.next` are said by nobody and fire once they hold, asked again after a death or a change in what one has,
  did or was told. Each has to leave the stage it asks for, else the start is refused: it would fire for ever.
- Declined, it is offered again at the next talk. The reward and the last stage are one answer, so it is paid once.
- The line shows the one job followed (the engine's pick: the newest one open); there is no screen of all jobs.
- A new person, Ben, gives it: Ann stays the example of plain talk.

Menus (decided by the agents, owner to confirm):

- The engine's phases (`AppPhase`) and screens (`MainMenuScreen`, `PauseMenuScreen`, `SaveLoadScreen`); here `src/menu.rs`. The level is one
  and small, so it is built once and stands still behind the menu, covered by a plain colour. No `Loading` phase.
- **New game** is the engine's baseline (`sf_save_bevy::baseline`): what every section of a save held at the start, applied as a load.
  What no save holds is put back beside it: lamps, doors (`LightRest`, `DoorRest`), the way people face. Its first save starts a folder of its own.
- **Continue** loads the newest save of any playthrough, and is there only if one loads (`VerifyRequest`). Load is there with any save, a
  damaged one too, so that it can be deleted (F, pad West).
- Esc and pad Start pause (the engine's keys). A window that is open closes first; the dead cannot pause, their screen comes in a moment.
- **Leaving saves first** (Main menu and Quit in the pause; `sf_save_bevy::leave`, switch `save.on_exit`), after one question that says so.
  Nothing is lost, so Continue goes on from there, in the middle of a fight too (the creatures are whole and at their places, as after
  any load). Endless Sky saves on quitting too, when landed (v0.10.12 `source/main.cpp:502`); engine side: `save.md` "Save on quit". A save that fails keeps
  one in the game once; the second time one leaves without. The window's own close button does the same.
- Save in the pause writes a new save at once, no list to pick from: nothing is overwritten. These are kept until deleted.
- F5 is refused behind the main menu; F9 works there, as in the game.
- The list says how long ago a save was made, not the date: the engine knows no local time zone.
- A `SamplePlugin` without a save folder has no main menu, and a pause with Resume and Quit only.

Options (decided by the agents, owner to confirm):

- **A row is a record whose id is a tunable's name** (`records/options.ron`, `sf_ui_bevy::TunableRowsPlugin`). Four to begin with: mouse
  speed, stick speed, camera distance, saving on leaving. A row without its tunable is left out, so the engine's sound and
  start-video rows, which do nothing here, are not there, nor is saving on leaving without a save folder.
- A row starts at the value in force, a mod's `tunables.ron` included; a reset goes back to that.
- `controls.toml` is what a reset of the keys brings back, a mod's own file too. The keys screen lists the game's actions only.
  A mod's `controls.toml` replaces the whole file, its `[ui]` table (the windows' keys) included.
- Kept in `options.toml` beside the saves, a mod's game apart. Written when the last menu closes, or when the game ends. A file
  that cannot be read is told in the log, and the next change writes a new one.
- An open window comes first: the list's key closes the list unless the list needs it (choose, back, arrows), and saving keeps
  only keys no window uses. While a key is being chosen, none of them acts.
- Tests: `tests/it/options.rs`.

Starter guide (decided by the agents, owner to confirm):

- **One's own game is a mod over the sample** (`Content::load_mod`), the engine's own format: a `mod.toml`, a file of the same path
  replaces the sample's, records and words come on top. So six small files are enough: body, camera, keys and menus are there.
- `--mod` is the word of the other game's `mods` command. One folder: a player's list of mods is a profile, and nobody asked for it here.
- The guide's level is `start`, as the sample's: with no level named the same folder is a game with its own main menu.
- Its saves are in `mods/<id>/` of the sample's save folder and carry the mod's id: neither lists, loads or counts away the other's.
- Order: floor, walls, a thing (its record, then its place), a person, the words. Godot's first 3D game starts with the ground and the light and
  adds creatures later ([`first_3d_game/index.rst`](https://github.com/godotengine/godot-docs/blob/master/getting_started/first_3d_game/index.rst));
  OpenMW CS' tour defines the record first and places it after ([`tour.rst`](https://github.com/OpenMW/openmw/blob/master/docs/source/manuals/openmw-cs/tour.rst)).
  Here every step ends in something to see.
- The level is shown whole each time it changes: one copies files, not pieces, and the test can play every step.
- What people say is in a words file from the first line on, as a rule's `response` cannot hold the words themselves ("What the engine lacks", 20).
- A start that fails prints plain lines, without the table of loaded mods; what is only odd is printed too and stops nothing. New: an
  `interact` that names no kind stops the start (before: a thing one could not use, and a line in the log).
- Tests, `tests/it/guide.rs`: read the files and the messages out of the guide. A block's file is the path on the line above it.

Another game's level (decided by the agents, owner to confirm):

- A level called by a word that ends in `.ron` is that file, unchanged, on the command line or as a benchmark's `level`. A relative path starts at
  the mod's folder; without a mod at the folder the program runs in, for a benchmark at the sample's own `base/`.
- What the level asks for and the sample lacks is left out and named once in the log (`src/foreign.rs`, `Content::left_out`): trees, ground
  layers, actors, weather and so on by the format's word, a `placed` or `interact` without a record by its id. A `Terrain` land stands as one plain mesh, however big it is.
- A level called by its name is as strict as before: an unknown `placed` or `interact` stops the start. Every level needs a spawn `start`.
- Its still `water` is drawn and swum in, its `sea` drawn and felt (no test swims in it). Its simulated `shore` runs in the window only (the graphics card works it out), without its sound and without wet sand, which is the terrain's. A land's water is not there: one walks on the bed.
- Tests: `tests/it/foreign.rs`, on the other game's `river-lab`, `water-lab` and `beach-lab`.

Benchmark (decided by the agents, owner to confirm):

- `cargo run --release -p sf_sample -- --bench town`: warm-up, a fixed way of the camera, the report, and out. It prints where the report
  is: `benchmarks/` in the sample's data folder, a mod's below `mods/<id>/`; a new run replaces the last one's. It is `sf_diag`'s own
  ([diag](diag.md)): `<name>.md`, `.json`, `.csv` with one row a frame, `.warmup.csv`. Exit code 0: measured and written. Not 0: a wrong
  file or name, a report that could not be written, the window closed before the end, or a gate the file itself asks for. Ours asks for none.
- **A benchmark is a file, `benchmarks/<name>.ron`** (`src/bench.rs` `File`): the level, the window's size, the warm-up and what is measured
  (`sf_diag`'s `Measure`: a way, seconds or frames). A mod brings its own the same way, or replaces a level of ours to fly our way through it.
- **`town`** is 400 m wide: 1976 objects (64 houses with a door and a lamp each, 49 lit lanterns, 900 boxes, 400 pillars, 25 ramps, 25
  stairs), 208 items, 64 chests, 72 people, 36 posts, 16 brutes. The way is about 690 m at 10 m/s, 70 s, after 5 s of warm-up.
  **All of these are a guess** at a small place in an open world, taken from no game. The first 280 m are at the height of a rider, the rest from above.
- **`street`** is the same town seen by the player where the level starts, standing still, 30 s (a guess). Only a benchmark without a way can
  compare: `--bench street --ab <name>=<A>,<B>` goes back and forth between two values of a number in one run (`sf_devpanel_bevy::flip_ab`)
  and writes `ab.md` and `ab.csv` beside the report. It lasts as long as the comparison: 8 times 3 s, the first two not counted; `--set
  bench.ab.phase_s=`, `bench.ab.phases=`, `bench.ab.settle_s=` change that. `--ab` again adds another comparison after it. Refused: a way,
  a number that needs a restart, a value out of its range.
- The level is laid out by `repeat` lines ([format](test-levels.md) "Repeats"), new in the engine's level format, so 60 lines are enough.
- The camera flies, the player stands at the start. Everything runs as in play. The brutes see nobody from their places; a test goes the whole way to make sure.
- Nothing of the player's counts: the saves' folder is not opened, so neither the kept options nor the kept keys are read (stronger than
  `IgnoreKeptOptions`, which reads them and holds the rows back), nothing is saved, and chances are the same each time.
- The window does not wait for the screen (`AutoNoVsync`) nor sleep behind another one.
- Without `--bench` no plugin, system or resource of it is there.
- **No numbers yet:** only the owner's laptop can measure. Known: the way goes on in real time, so a slow machine draws fewer frames of the
  same way; a key pressed meanwhile still reaches the game; every object is drawn with a mesh of its own, and those of one colour share a material (`sf_level_bevy::place`; a lamp
  has its own), and that is part of what is measured.
- Tests: `tests/it/bench.rs`, the comparison's in `tests/it/dev.rs`; the format's: `sf_level/src/repeat_tests.rs`.

What items do by themselves (`src/meters.rs`; decided by the agents, owner to confirm):

- `meters.ron` gives an item meters ([rpg.md](rpg.md) "Meters"): the blade's edge falls with every blow that lands and makes it hit up to half
  as hard again, dull it hits like the bare hand; the lamp shines while it is held and burns one of its 300 seconds each second.
- Only the piece in the hand works, and not while a screen that waits is open. The list shows a line under the row and the numbers; one line
  says when a meter runs low and when it is used up. Nothing refills one yet.
- Put down, a piece keeps where it stands (`Laid`, by its placement). Saved with the rest: version 3; older saves load.

## What a modder edits (`superfargoth/crates/sf_sample/base/`)

| File | What |
|---|---|
| `mod.toml` | name, version, where the files are; a mod of one's own has one too ([starter guide](../starter-guide.md)) |
| `assets/levels/start.ron` | ground, boxes, ramps, stairs, the hour of the sun, the spawn, usable objects (`interact`), items, containers, people and creatures (`placed`) ([format](test-levels.md)) |
| `assets/levels/duel.ron`, `fling.ron` | a bare yard with the brute, and one with the flinger, who throws |
| `assets/benchmarks/town.ron` | a benchmark: its level, the window's size, warm-up, the camera's way and speed, or seconds or frames |
| `assets/levels/town.ron` | the level it measures: what is repeated, how often, how far apart |
| `assets/records/tunables.ron` | height, radius, walk, run and sprint speed, jump height, gravity, camera distance, use reach and angle, lamp brightness, door swing time, where an item is put down, how far creatures see, whether anything is thrown and what misses stays, how long after a death the screen comes; any of the engine's own (`quests.hud.*`: when the job's line shows) |
| `assets/records/objects.ron` | kinds of usable object (light, hinge, verbs) and the verbs |
| `assets/records/items.ron` | kinds of item: name, shape, colour, where it is held, how it is used; how one flies that is thrown (`sf.combat.projectile`, the same id) |
| `assets/records/meters.ron` | what an item does by itself: its meters, what empties or fills them, what they give |
| `assets/records/containers.ron` | what can be searched besides the dead: name, shape, colour, its loot list |
| `assets/records/making.ron`, `making_items.ron` | making: tables (shape, name, way, factor), ways, traits, what comes out, powers, pages ([format](crafting.md)); its items |
| `assets/levels/making.ron` | a crate, a pot and a bench (`cargo run -p sf_sample making`) |
| `assets/records/effects.ron`, `assets/levels/fire.ron` | fire and smoke (`sf.fx.effect`, [format](particles.md)) and which kind of lamp burns with which (`sample.flame`); a fire and two torches to put out and light (`cargo run -p sf_sample fire`) |
| `assets/records/loot.ron` | what containers and dead creatures hold: weights, numbers, lists in lists, conditions |
| `assets/records/people.ron` | people, their topics, lines, choices and what those need, give, take and remember |
| `assets/records/jobs.ron` | jobs: what each asks for step by step, who gives it, what moves it on, what it pays |
| `assets/records/yard.ron` | a whole quest in one file: two people, a thief, his key, a door that asks for it, the steps, every line ([sample-quest.md](sample-quest.md)) |
| `assets/records/swimming.ron`, `assets/levels/pool.ron` | who drowns and who sinks, how long a breath lasts and what drowning takes; the pool and what stands in it |
| `assets/records/creatures.ron` | creatures: size, colour, health, attack, poise, moveset, senses (with them it attacks), what it throws and how many (`throws`), what it has on it (`search`); the same for how the player fights |
| `assets/combat/*.ron` | moveset sheets: moves, when each hits, how hard, what follows it, reactions; a draw and what it lets fly (`fling.ron`) |
| `assets/tactics/*.ron` | how a creature picks its moves: how often, how far they reach, pauses |
| `assets/animation/weapon.ron`, `body.ron` | where the weapon and a creature's body go during a move, as timed points |
| `assets/l10n/en/sample.ftl` | the words: prompt, list, death screen, menus, everything people say |
| `assets/records/ui.ron`, `assets/ui/theme.css` | the screens of the HUD, the list, the talk, the death and the menus, the pause menu's entries and their order, the theme; its colours |
| `assets/records/options.ron` | the rows of the options: one more is a row named after a tunable, and its words |
| `assets/controls.toml` | keys and pad buttons, saving and loading too, and the windows' own (`[ui]`); what a reset brings back |
| `assets/loading/` | pictures for the loading screen (png, tga, bmp, dds), one at random; the sample brings none |
| `assets/animation/slots.ron` | how long each move's clip lasts while there are no clips |
| `assets/records/bodies.ron`, `assets/models/`, `assets/animation/person.animgraph.ron` | who shows a model, the model with its clips, which clip plays when ([sample-model.md](sample-model.md)) |

One more benchmark, box, lamp, door, item, meter, container, loot list, person, job, creature, moveset, topic, choice, kind or level: a file (a choice with a new answer is two records). Files are read at the start, not while it runs.

## Slices

1. **Start** (built, awaiting the owner's look). Tests: `cargo test -p sf_sample`.
2. **An object to use** (built, awaiting the owner's look): the lamp. `dynamic` props: built 2026-12-24, seen by nobody; no level of ours has one yet.
3. **A door** (built, awaiting the owner's look).
4. **An item** (built, awaiting the owner's look): pick up, hold, put down, a list of what one has.
5. **A person to talk to** (built, awaiting the owner's look): greeting, topics, choices that take, give and are remembered.
6. **One creature to fight.** 6a (built, awaiting the owner's look): something to hit that stands still and can be beaten.
   6b (built, awaiting the owner's look): the brute beyond the ramp and the stairs notices, comes, attacks and is beaten; health on the HUD.
   6c (built, awaiting the owner's look): one that throws, in a level of its own (`sf_sample fling`).
7. **Dying and coming back** (built, awaiting the owner's look).
8. **Save and load** (built, awaiting the owner's look).
9. **A small job** with a reward (built, awaiting the owner's look): Ben wants the brute beaten and pays with a medal.
   **The locked yard** (built, awaiting the owner's look): Finn, his sister, the thief with the key, and what one tells Finn at the end ([sample-quest.md](sample-quest.md)).
10. **Menu.** 10a (built, awaiting the owner's look): main menu, pause, list of saves. 10b (built,
    awaiting the owner's look): options and keys, from both menus, kept between runs.
11. **Starter guide** (built, awaiting the owner's look): [starter-guide.md](../starter-guide.md), from an empty folder to a room with
    one item and one person, by files alone; a test follows its files. Its second page, [change-guide.md](../change-guide.md): seven small
    changes to the sample itself and what one sees after each; `tests/it/changes.rs` makes each and looks.
    **Making** (CR4 of [crafting.md](crafting.md), built, awaiting the owner's look): a table, the making screen, the notebook; `levels/making.ron`.
12. **Benchmark scene** (built, awaiting the owner's look and the laptop's numbers): `--bench town`, a big level from a short file, with `sf_diag`'s report.
13. **A pool** (built, awaiting the owner's look): swim, dive, breath, drown, get out; `cargo run -p sf_sample pool`.

## What the engine lacks

Found only in the game part, so every new game writes it again. Numbers stay (other documents cite them); new ones go at the end.
**The five that matter most:** 1 (player), 10 (screens and the game), 7 (focus), 3 (level), 9 (items). Paths: `mw_*` is `bevyrrowind/crates/mw_*`; "here" is `sf_sample`.

1. **Player host:** the body's components and its camera are the engine's, and both games use them (`sf_player_bevy::PlayerSpawn`, `view_of`). Still each game's: where it starts, its looks,
   and what becomes of the old body on a load or a death (`mw_player_bevy/src/lib.rs` `spawn_body`, `respawn_on_load`; here `src/player.rs` `Entrance`).
2. **Bindings: gone,** `sf_player_bevy` (`src/lib.rs:40`, `:69`, `Rebind` `:104`) and `sf_ui_bevy::bind_action`. What stays a game's own is its list of actions and default keys
   (`mw_controls_bevy/src/lib.rs:73` `Control`; here `src/controls.rs:18`, `controls.toml`). Keys that are not the body's: 24.
3. **Level host: the engine has it** (`sf_level_bevy/src/place.rs`, `LevelHost`: meshes, the metre grid, colliders, doors, dynamic props, greybox land under a worldspace root;
   the other game uses it). Still a game's own: a land's water and terrain (`mw_exterior_bevy/src/level/{land,terrain}.rs`). The sample
   uses it since 2026-12-24 (`src/lib.rs` `build`).
4. **Movement feel as tunables:** the framework's speeds and gravity are plain defaults; the game part has constants (`mw_player_bevy/src/feel.rs:19`; here `src/tunables.rs:84`).
5. **Capsule feed:** the engine feeds only `Mover`s; bodies push, and doors stop for, an action-driven character only if the host writes its `CharacterCapsule`
   (`mw_walkers_bevy/src/physics.rs:602` `action_capsules`; here `src/doors.rs` `capsule`, the same few lines).
6. **Slot times without clips:** the base move rules name clips; with none, the host must invent their lengths (here `src/fight.rs:114` `SlotTime`). The weapon's path has a reader (`SocketTracks::from_ron`).
7. **Focus query:** the keys are the engine's, and both games use them (`sf_player_bevy/src/interact.rs`: two keys, the list of verbs, `InteractLatch`). What a player faces is each game's choice of query
   (`mw_player_bevy/src/lib.rs` `update_focus`, a camera ray; here `src/usable.rs` `aim`, by facing), as are the systems that send candidates, keys and commands
   (`mw_interaction_bevy/src/input.rs` `candidates`, `commands`).
8. **Base vocabulary:** the engine's own state tags (`lit`, `door.open`) are named by each host before its records compile (`mw_interaction/src/data.rs:31`, `:107`; here `src/usable.rs:78`).
9. **Item host:** putting down is the engine's since 2026-12-24, and both games use it (`sf_player_bevy/src/drop.rs`: `drop_place`, where it lands; `put_down`, out of the bag and into the world in one step).
   Still each game's: an item's record, what is kept with a piece that lies there, taking it (`mw_rpg_bevy/src/inventory.rs` `apply_takes`, tied to Morrowind's records, gold and crime marks; here
   `src/items.rs` `take`), and showing it (here `lay`).
10. **Screens and the game:** the switches are the engine's, and both games use them (`sf_player_bevy`): `Standstill` (time), `Hearing` (the player's keys), `CursorHold`, `MenuCursor`. When each is thrown is
    the game's (`mw_exterior_bevy/src/pause_menu.rs` `pause_time`, `mw_player_bevy/src/lib.rs` `controls_active`, `grab_cursor`; here `src/pause.rs`). Still each game's own: a key that opens a screen
    (`mw_rpg_bevy/src/inventory_ui.rs`; here `src/list.rs`, 24).
11. **Dialogue host:** the window's life is the engine's since 2026-12-24, and both games use it (`sf_ui_screens/src/talk_host.rs`: `OpenTalk::show`, `TalkWindow::answer`, `TalkEnd::settle`; the end is told as
    `TalkClosed`), as are the settings (`bind_options`, `bind_memory`), the rows of choices (`sf_rpg_ui` `option_rows`), what counts as heard (`DialogueOutput::heard`) and the rules remembered
    (`DialogueMemory::fire_all`). Still each game's: what the lines ask, carrying out what they do, and which topics are offered (`mw_rpg_bevy/src/dialogue.rs` `Rpg::after`, there from scripts; here
    `src/talk.rs` `Host::settle`). The sample shows no interjections, so `dialogue.passive.max` does nothing here; barks, exchanges and quick replies are the other game's alone, with their tunables.
12. **Combat host:** sheets, slot times and tracks into `ActionRules` and `CombatData`, a `Fighter` from a record (`mw_player_bevy/src/combat.rs:706` `add`, `:896` `arm`; here `src/fight.rs:144`
    `Fights::read`, `:229` `combatant`). The live `combat.*` numbers follow by themselves in both games since 2026-12-25
    (`sf_combat_bevy/src/tuning.rs`): a game registers what it obeys, the game all of them, the sample `combat.npc.*` (and `SfShotsPlugin` its `combat.ranged.*`), the bar's, the thuds' and the lean's (`src/fight.rs` `obeyed`).
13. **The dead:** a body that lies and blocks no one, and an action-driven body that falls out of the world, are the engine's since 2026-12-25, and both games use them (`sf_physics_bevy/src/fallen.rs`:
    `lie_down`, `CorpseShape`; `report_fallen` tells `BodyFellOut` once per fall). Still each game's: when a dead one lies and what it loses (`mw_player_bevy/src/npc_fighters.rs` `bury`, a ragdoll takes it;
    here `src/fight.rs` `fall`, once it is on the ground), and what follows a fall (`mw_player_bevy/src/lib.rs` `return_fallen`, back to the last ground; here death). The other game's two narrower guards, a
    fall far below the last ground and the void under an interior, are its own (`guard_fall`).
14. **Attacker host:** a landed hit told as `AiDamaged` and hostility on sight are the engine's since 2026-12-25, and both games use them (`sf_ai_bevy`: `src/damage.rs` `add_hits`; `src/on_sight.rs`, which makes
    whoever carries `AiFightsOnSight` hostile once it has noticed that target). Still each game's: who would fight (`mw_walkers_bevy/src/fight_sight.rs`, a rating by distance; here every creature with
    `senses`), and the way back to its place: the other game's walkers go home on the navmesh (`mw_walkers_bevy/src/reaction.rs`, Return) and keep their post, here, without a navmesh, `src/foes.rs` `go_back`
    walks straight. `combat.npc.*` follows the store by itself (12).
15. **Death host:** the death screen's life is the engine's since 2026-12-25, and both games use it (`sf_death_bevy/src/screen.rs`: `DeathWindow::keep` opens it with the fade, again after a load that failed,
    keeps its model in step and closes it once the player lives; `load_chosen` asks for the last save; `death_screen_waits`, nothing runs while nobody is dead). Still each game's: which entries, the words of
    the last save, what its own entries do (`mw_saves_bevy/src/death.rs`: choose a save; `mw_exterior_bevy/src/pause_menu.rs`: main menu; here `src/death.rs`: back at the start), and closing the other windows
    at a death (`close_menus` there; here none). A creature back at its place and whole stays the sample's (`src/fight.rs` `place`, a new body): the other game's dead always go back to a save, whose load
    makes every body in the cells around anew, so it has no use for a reset.
16. **Save host:** the keys, the lines that say what came of it, closing windows on a load (`mw_saves_bevy/src/lib.rs:866`, `:909`, `:625`; here `src/save.rs:179`, `:197`, `:154`), and the user's data
    folder (`mw_boot_bevy/src/mods.rs:39`; here `src/main.rs:13`).
17. **Quest host:** carrying out a stage, following a quest and telling the HUD (`mw_rpg_bevy/src/quest_track.rs:136` `follow`, `:73` `tell_hud`; here `src/jobs.rs:115`, `:125`), and rules that move a quest on
    by themselves (here `src/talk.rs:272` `Host::go_on`; the other game's are its scripts). `sf.quest.steps` has no name for its quest, so each host finds one elsewhere (here the word `job-<id>`).
18. **Lamps and doors in a save:** no section holds them. They can be set (`LightRest`, `DoorRest`; `src/usable.rs:95` `rest`), so it is only a section.
19. **Menu host:** the pause menu and leaving are the engine's (`sf_menu_bevy/src/pause.rs`, `leave.rs`) and both games use them; its entries are `ui.menu_entry` records. Still each game's: phases to screens, the main menu, the list of saves with its words (`mw_exterior_bevy/src/main_menu.rs:226`, `:308`, own pause entries `pause_menu.rs` `host_pause_menu`,
    `teardown.rs:79`, `mw_saves_bevy/src/menu.rs:389`, `:452`; here `src/menu.rs`).
20. **Words in a rule:** `response` is a record id (`sf_rpg/src/rules/rule.rs:178`), which is folded to small letters (`sf_records/src/id.rs:14`): a first line needs a words file as well.
    A name that is not in it is shown as it is; nothing says so at the start.
21. **A level is one file, not records:** a mod that wants one more box in someone else's level has to replace all of it (here `src/content.rs:131`), and a level file in the wrong folder shows the
    other one without a word.
22. **A level has to name a camera** (`sf_level/src/lib.rs:633`), also where the host has its own.
23. **Benchmark host:** the window for a measured run, the machine in the report, the camera on `FlyThroughPose`, a run closed early (`mw_devtools_bevy/src/perf.rs:271` `record_meta`, `:484`; here `src/bench.rs:91`,
    `:135`, `:127`, `:145`).
24. **Keys beside an open window: gone,** both games use `sf_ui_bevy::GameKeys` (`src/game_keys.rs`): keys that are not the body's (a list, quick save), off while a key is chosen, only those the window leaves
    free, bound anew on a change. A game's own: its list of such keys and what they do (`mw_controls_bevy/src/lib.rs` `bind_windows`; here `src/list.rs`, `src/save.rs` `bind`).
25. **Options host:** opening the options and the keys is the engine's, and both games use it (`sf_ui_screens/src/open_options.rs`). Still each game's: carrying out a change and a reset, and the kept file
    (`mw_exterior_bevy/src/pause_menu.rs` `host_options`, tied to its graphics presets, 29; here `src/options.rs` `change`, `add`). Rows named after a tunable are the engine's (`sf_ui_bevy::TunableRowsPlugin`).
26. **Measuring while one plays: gone,** `sf_devpanel_bevy` and `sf_console_bevy`; a game hands in its camera, the place's name, what holds its keys, its list of tunables
    (here `src/dev.rs` `DevTools`). Missing here: what upscaler runs.
27. **Swimming and breath: gone,** `sf_swim_bevy` (`SwimPlugin`, `BreathPlugin`), and both games use it (here `src/pool.rs`).
28. **Loading screen host: gone,** `sf_menu_bevy/src/loading.rs` (`LoadingScreenPlugin`: a picture out of a folder, progress, silence behind it), and both games use it. When loading ends is the
    game's, or `ends_when_drawn` for a world that is whole from the start (`src/lib.rs`).
29. **Graphics presets:** the engine has the mechanism (`PresetsPlugin`); the page of levels, a pick and the kept level at the start are the game's (`mw_exterior_bevy/src/graphics_page.rs:97`, `:217`, `:166`,
    `quality_presets.rs:172`). None here.
30. **People who live:** the engine has the orders (`sf_ai_bevy` `AiDirectives`); what makes one walk, sit and work is the game's (`mw_walkers_bevy/src/directive_drive.rs`, `slot_use.rs`, `activity.rs`,
    the last without a Morrowind crate). Here people stand (`src/people.rs:69`).
31. **Water host:** still water and the sea with its shore are the engine's, and both games use them (`sf_water_host_bevy`: query, pool, sea, sight under water, tunables). Still the other
    game's: the bed of streamed terrain, the optics by region (`mw_environment_bevy/src/water.rs` `add`) and the quality tier. The simulated shore of a level is the engine's too (`sf_shore_host_bevy`); each game's: the surf's sound, and when its rivers rest. Each game's: harm to who has no stat sheet, a death move without a blow (here `src/pool.rs` `drown`).
32. **Who shoots:** each host says, tick by tick, that a fighter has something to shoot (`Launcher`: `mw_rpg_bevy/src/shot.rs:141`; here `src/shots.rs` `ready`), and what its things are through
    `sf_shots_bevy::ShotItems`. The flight, its look, the hit and what stays are the engine's, and both games use them.
33. **From a model's file to a walking body:** every step is the engine's (import, clips, graph, skin), what strings them together is not: read the two files, make them ready beside the game, hang the
    figure on whoever wears it, tell the graph how they move (here `src/bodies.rs` `make`, `dress`, `drive`; the other game has baked products and `sf_character_bevy`'s `CharacterContent`).
    Of moves (`sf_action` slots) the graph hears nothing here, so blows, hits and deaths have no clips; the weapon and what is held do not hang on the hand.
