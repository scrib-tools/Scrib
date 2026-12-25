# Parkour, PK0 to PK3 (branch `claude/after-parkour`, lane people)

**To try it:** `bevyrrowind bake` first (five new clips), then `bevyrrowind scene level-parkour`. Four lanes straight ahead: hold sprint; crouch slides under the green
beam, jump clears the blue gaps, crouch just before the ground rolls out of the orange drop, a jump close to the purple lane's wall runs along it, jump again leaves it.
Switch and sliders: panel (Insert). In the game: off, `move.freerun.enabled`.

**State, 25 December:** slide, long jump, roll out of a landing, wall run and the jump off it, the test scene, and clips for slide, roll and wall run (left and right).
Research: done as far as the cloud reaches (said in the spec). CI never ran. Nobody has seen it, and the new clips were never cooked in the cloud (no install).
Green on the merged state: all tests of `sf_action`, `sf_action_bevy`, `mw_player_bevy` (libs); `level::parkour_lab_tests` (one run down each lane on the level's own bodies); the clip file's parse
test in `mw_graphs`; clippy of the four crates with all targets. **Not run:** the rest of `mw_graphs`, `mw_bake`, `mw_exterior_bevy` and `mw_devtools_bevy` (the test gate refuses that many crates an hour; CI's).

**How it works:** `docs/wiki/engine/locomotion-and-action.md`, "Free run"; records in `superfargoth/base/framework/rules/freerun.ron`; clips in
`bevyrrowind/base/animation/sources.ron`; what the body shows: `mw_player_bevy/src/avatar.rs` `driven_clip`; spec `parkour.md`; check MOVE-PK.

MERGED: `claude/after-parkour`.

**Next**
1. On the laptop: bake, then look at the five slots in the report (`move.slide.start`, `move.slide.loop`, `air.land.roll`, `wall.run.left`, `wall.run.right`): each must name its clip.
2. The jump off a wall shows the plain jump; UAL2 has `WallRun_Jump_L/R`. The slide has no exit clip (UAL2 `Slide_Exit`): it blends to the run.
3. The sample does not read `freerun.ron`. Later: ledge hang (PK4), stamina, load, view tilt, crouch as a toggle.
