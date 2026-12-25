# The stormy sea into `claude/after`: merged and tested here, not pushed there (lane together, 25 December, 05:00 UTC)

**Not in `claude/after`.** This session's permission check (auto mode) stopped its push to that branch, so the merge exists only as the patch beside this file.

**What it adds:** `claude/after-sea` 50f3d9cb0, five of six slices of the storm sea. Off in the game. Scenes: `level-open-sea` ("Waves far out", "Room for a storm", wind to 25) and `level-swash` ("Sea keeps its height around the square", "Foam of waves that break before the square"). Nobody has seen it, no cost is measured (`docs/briefs/after/sea.md` there).

**How to make the same merge** (tried on `claude/after` 1ae58864f, gives the tested merge plus what came in since):
```sh
git merge --no-ff --no-commit origin/claude/after-sea      # seven conflicts
git show origin/claude/together:docs/briefs/together/sea-into-after.patch | git apply
git add -u && git commit
```
The conflicts: both sides added lines at the same place, both are kept. In `sf_shore_bevy/src/render.rs` `shift_bed` goes, because `claude/after` moved it to `window_work.rs`; `SeaParams` stays.

**Tested, on Linux, on `claude/after` 1e507aa42 with the sea in it:** clippy of the whole workspace, warnings as errors; `cargo deny check`; `cargo hakari`; the tunables, catalog, content and wiki checks. Tests, 0 failed: `sf_water_bevy` and `sf_shore_bevy` whole (215); by name `mw_exterior_bevy` and `mw_environment_bevy` water, shore, coast, forest, upscaler, kit, scenes (124).
**On cb6ad2d88 with `claude/ui` a86de5691, the upscaler and the sea:** clippy also with `bevyrrowind/dev`; 652 tests, 0 failed (`sf_sky_bevy` whole; panels, screens, themes, presets by name).
**Not run:** the rest of the workspace's tests, Windows, a window, the setup screen (it came in after the tested state).

**Found:** no break between the lanes in what was run.
**`water-host` meets the sea** in `mw_environment_bevy/src/water.rs` and `mw_exterior_bevy/src/level/shore.rs` (trial merge at 04:16 UTC): whoever comes second clears these two.
