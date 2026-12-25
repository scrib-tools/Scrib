# Study: RedGem (2026-12-25)

Source: https://github.com/carlosdanielpohlod/redgem, commit `d7d0c5c` (2026-12-24), shallow clone, read only, nothing built or run.
Paths below without "ours" are in that clone.

## What it is
A small-game 3D engine with an editor and Ruby scripting: C++17 on raylib (OpenGL), Jolt, mruby, glTF scenes made in Blender
(`README.md`, `CMakeLists.txt:1-9`). Not Rust, not Bevy: no code drops into Scrib; a port means rewriting.

## Activity, licence, assets
- One author. First commit 2026-10-10, 2,864 commits on main (GitHub commits API pages), ~570 pull requests, v1.0.0 2026-12-22,
  67 stars, 4 forks (GitHub API). That pace suggests heavy agent use (inference; no co-author trailers in the 50-deep clone).
- Licence MIT (`LICENSE`, (c) 2026 Carlos Daniel Pohlod): compatible with GPL-3.0; code may be ported with notice, file and commit.
- Assets are separate: CC0 (Poly Haven, ambientCG, Kenney, MakeHuman); the showcase street uses BlenderKit models that may not be
  redistributed (`showcase/CREDITS.md`); the demo video uses Fab and CC BY assets (`README.md`). Take no assets without checking each.

## What works against the claims
Spot-checked files hold real code (occlusion, river flow, ground rules, fuzz targets); 300 files under `tests/`. Nothing was run:
tests passing, performance and looks are unchecked. `KNOWN_LIMITATIONS.md` (~1,100 lines) states gaps openly.

## Worth taking
1. **Sounds behind walls are quieter and muffled.** `src/audio/occlusion.hpp:17-46`, `occlusion.cpp`, ray hook
   `src/app/engine.cpp:337-341` (static bodies only; volume 0.4, low-pass 1 kHz, 0.2 s fade).
   Ours: none (no occlusion in `sf_audio*`; `docs/wiki/engine/audio.md` "Known limits"); `superfargoth/docs/specs/audio.md:182-189`
   says `bevy_audio` cannot low-pass and names `bevy_seedling` / `bevy_kira_audio`.
   Size: volume-only small; with low-pass medium-large (audio backend). Idea (the maths is a few lines).
2. **Fuzz the readers of files from strangers.** `tests/fuzz/` (8 targets: glTF, images, KTX2, archive, JSON, network),
   `tests/fuzz/run_fuzzers.sh` (time and memory limits, found inputs kept as regression seeds).
   Ours: no fuzz target found in our crates (grep of manifests and sources). Gain: a broken mod file cannot crash the game.
   Size small per reader (cargo-fuzz; `mw_nif`, `mw_records`, saves). Whether any of ours panics on bad input: unchecked. Idea.
3. **A "check my game" command, no play needed.** `src/project/game_checks.hpp:25-59`: dialogue nodes that lead nowhere, missing
   translation keys per language, quest stages and items that do not exist, menu files and their fonts and pictures.
   Ours: `mods` subcommand (`bevyrrowind/apps/bevyrrowind/src/main.rs:345`, mods.md) and load-time errors; I found no
   equivalent whole-content check (not exhaustively verified). Gain: a modder learns of mistakes in seconds. Medium. Idea.
4. **Ground painted by rules** (height, slope, noise patches). `src/scene/ground/ground_rules.hpp:3-46`, `ground_rules.cpp` (226 lines).
   Ours: terrain layers come from baked splat; no height/slope rule painter found in `sf_terrain`; worldgen land use is a different
   thing. Gain: synthetic levels and made worlds get sand, grass, rock without hand painting. Small-medium. Code or idea.
5. **Sky visibility from 16 depth views** around the camera. `src/render/sky_occlusion.hpp:1-60` (2048 atlas, redrawn one view
   at a time). Ours: screen-space march over top-down height maps (`superfargoth/docs/specs/gi.md:289-308`). Theirs can see
   which side a porch or canopy is open to; one height per spot cannot (inference). Large, costs shadow-like views. Idea; not now.

## We already have it, equal or better
- Rivers and rocks: theirs relaxes a stream function round rocks (`src/scene/river_field.cpp:217-440`); ours solves the water on
  ground raised by solids (`sf_water/src/solids.rs`), falls, spray, reactive water.
- Frame hitch causes: theirs labels a stall shader/streaming/upload (`src/render/frame_hitches.hpp`); ours lists the counters that
  changed in the frame (`sf_diag/src/report.rs:182-196`).
- Script time limit: theirs watchdog (`src/script/script_budget.hpp`); ours `call_timeout` (`sf_script/src/context.rs:36-57`).
- Scripted play tests with input replay: `redgem-test`; ours `sf_playtest` + `playtests/*.ron`.
- Agent tools (MCP edit/run/shot, `docs/mcp.md`): ours BRP, console, owner scripts. Their one-call "query the playing game"
  (raycast, overlap, path, animation state) is a fair checklist for our BRP verbs.
- Impostors and crown shade: ours bakes directional self-shade (`sf_lod/src/shade.rs`); theirs is a box-position darkening
  (`src/render/crown_shade.hpp`), which also covers near leaves; whether our near trees have that is unchecked.
- Far field, streaming, shadows, atmosphere, cloth: theirs is small-scene scale (not compared in depth).

## Not looked at
Multiplayer (relay, room codes, STUN: `src/net/`): may be worth a read when co-op starts. Right-to-left text
(`src/render/bidi_text.cpp`): our Cargo.lock has `parley` 0.11.1; its bidi behaviour is unchecked. Editor UI, Android export,
block texture encoder.
