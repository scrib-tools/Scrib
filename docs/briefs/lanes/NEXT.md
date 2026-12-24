# The next rows, for any lane without work (`COMMON.md` 5)
Only the coordination writes here and keeps at least five rows free. From the top, unless a row names a lane. None of it goes into version 1: `AFTER-V1.md` holds for all of them (branch, no pull request, no CI, dates, handoff).
**Take a row:** its branch is `claude/after-<row>`. It exists already: the row is taken, next one. Free: from `origin/main`, an empty commit `Claim: <your lane> [skip ci]`, push. Refused: another lane was faster, next row.
**Before you build:** search the code, the ledger and the open branches for it; what is built is not built again. The mechanism goes into `superfargoth/`, proven on made-up content; `bevyrrowind/` gets data and an adapter. Look features are off in the game.

### level-host
For lane `answers` first (it built `repeat:` for level files), others from the 25th 02:00. From the general reviewer (`docs/reviews/direction.md` on `claude/direction`, 21:40, finding 2). What makes a level file a place (meshes, colliders, doors, dynamic props, the metre grid: `spawn` in `bevyrrowind/crates/mw_exterior_bevy/src/level.rs`) moves into the engine beside `sf_level_bevy`; the game keeps what reads its own records. Proof: the sample opens one of the existing water or forest levels of `bevyrrowind/base/levels`, unchanged, and its benchmark can name it. Moved, not rewritten; the game's level tests stay as they are. Merge `claude/after-sample` in first: it changes the level format and the sample.
### arrows
For lane `combat` first, others from the 25th 08:00. Arrows and thrown weapons stick in what they hit (ground, wood, bodies), move with it, can be taken back, and vanish by a budget; stone turns them away. `docs/roadmaps/combat.md` C8a, C8b; `sf_combat*`, `sf_physics*`.
### hosts
From the general reviewer (`docs/reviews/direction.md` on `claude/direction`, finding 1). The player's host in the engine: spawn, body, input, camera, what the player faces, stopping the game under a screen (`superfargoth/docs/specs/sample.md` "What the engine lacks" 1, 2, 7, 10). One crate in `superfargoth/`; the sample deletes its `src/player.rs` and `src/controls.rs` for it, the game's `mw_player_bevy` keeps only what is Morrowind's. One host per slice, both users in the same commit. Then 9, 11, 12, 24, 25 of that list (3 is the row `level-host`, another lane). The files still change for version 1: merge `origin/main` before every slice, move code without rewriting it, existing tests stay as they are.
### people-host
Same finding. What makes an AI order a body that walks, does an activity and uses a seat moves from `mw_walkers_bevy` (`activity.rs`, `slot_use.rs`, `directive_drive.rs`) into the engine. Proof: two made-up people with a routine in the sample, no line of theirs in Rust. The game keeps its records and adapters; its tests stay as they are. Merge `origin/main` before every slice.
### dev-panel
Same finding. The perf panel, the panel of the feature switches and the live A/B (`mw_devtools_bevy`: `perf_panel*.rs`, `features_panel*.rs`, `live_ab.rs`) into the engine beside the console, so that the sample can measure itself: its benchmark scene needs them. The game's catalog becomes a list the game hands in.
### swim-host
Same finding; small. Swimming and breath (`mw_environment_bevy/src/swim.rs`, `breath.rs`) into the engine: who floats, dives, rises, runs out of air. Morrowind's effects (water breathing, swift swim), its water and its numbers stay in the game as data and an adapter. Proof: a pool in the sample where a made-up person dives and drowns. The game's tests stay as they are.
### menu-host
Same finding; one slice at a time. What any game needs of a main menu, a pause menu, a loading screen and graphics presets moves from `mw_exterior_bevy/src/` (`loading_screen.rs` first, it is nearly free of the game; then `pause_menu.rs`, `main_menu.rs`, `quality_presets.rs`) into the engine; which rows, which presets and what they set are files the game hands in. The sample uses each in the same commit and drops its own (`sf_sample/src/menu.rs`; `claude/after-sample` changes it now: look there first). Stopping the game under a screen belongs to `hosts`, the setup screen to `claude/after-setup`. Merge `origin/main` before every slice; the game's tests stay as they are.
### sample
The engine without Morrowind, the measure of whether it is one (`superfargoth/docs/specs/sample.md`): options and keys, then the benchmark scene, then the list of what a new game still cannot do without code from `bevyrrowind/`, each with the place where it sits today. Crate `sf_sample`.
### sea
A stormy sea: slices 2 to 6 of `docs/reviews/storm-sea-diagnosis-2026-12-21.md` section 5 (owner's go 2026-12-21; slice 1 is built), BG-325, BG-351. `sf_water`, `sf_water_bevy`. Not `sf_shore*`.
### shore
The owner's look of 24 December (WA-43): waves and wet sand are right. Wrong: BG-334, a stall at every move of the square along the beach (strip fill on the main thread; 31 to 48 ms); BG-559, about 2 m into the sea the ground suddenly gets lighter; BG-560, spray barely visible. Then BG-349, BG-350. `superfargoth/docs/specs/shore-sim.md`; `sf_shore*`.
### lamps
Shadows only for the lamps where one sees them (owner: "no brainer"): ROADMAP 1.23, full row in `bevyrrowind/docs/archive/ROADMAP-to-2026-12-21.md`:93, `superfargoth/docs/specs/lamp-shadow-cache.md`, `local-shadows.md`. The choice is testable without a graphics card. No milliseconds claimed.
### splashes
Splashes from legs, bodies and things that fall into water (WH-1, then WH-2 to WH-4; same archive file, :164). TIDAL 07 is method only, it has no licence. On `sf_fx`; `sf_water_fx_bevy`. Agree with `claude/after-particles` on `sf_fx` changes: small and generic.
### haze
Heat haze over fires, lava and hot ground (owner 2026-12-16; same archive file, :161, from `bevy-coven/bevy_elements`). An emitter is data on a record; levels by preset; a test level.
### switches
Live switches for what can only be changed by a restart: lamps, water, rain, particles (`superfargoth/docs/specs/feature-switches.md` FS-L4 to FS-L8), so that the laptop can measure each. Off must cost nothing: a test counts it.
