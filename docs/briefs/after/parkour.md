# Parkour, PK1 to PK3 (branch `claude/after-parkour`, lane people)

**State, 25 December:** slide, long jump, roll out of a landing, wall run and jump off it are written, off (`move.freerun.enabled`). Not merged into `claude/after`.
Tests: the first run of `sf_action`'s new tests found three faults; they are repaired, and the run after that has not ended yet. `sf_action_bevy` (tests with the real
mover, `tests_freerun.rs`), `sf_combat`, `mw_player_bevy` and `mw_devtools_bevy` have **not compiled yet** with this. Clippy and CI never ran. Nobody has seen it.

**How it works:** `docs/wiki/engine/locomotion-and-action.md`, "Free run"; records in `superfargoth/base/framework/rules/freerun.ron`; spec `parkour.md`.
Research: done as far as the cloud reaches; the makers' interviews, Epic and EA are blocked there and were not read again (said in the spec).

**Next**
1. Compile and test the crates above, clippy, merge `claude/after`, push there.
2. PK0: level `parkour-lab` and scene `level-parkour` with the switch on its panel (pattern: `climb-lab`). Until then the owner has no scene to try it in.
3. Clips: slots `move.slide.start`, `move.slide.loop`, `air.land.roll`, `wall.run` in `bevyrrowind/base/animation/sources.ron` (UAL2 `Slide_*`, `WallRun_L/R_Loop`, UAL1 `Roll`).
   Without them the body slides standing. Not looked into: how the avatar shows a clip for a Sim move.
4. The sample does not read `freerun.ron`. Later: stamina, load, view tilt, crouch as a toggle.
