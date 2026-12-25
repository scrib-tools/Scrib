# Parkour, PK1 to PK3 (branch `claude/after-parkour`, lane people)

**To try it (no scene yet):** in the game, set `move.freerun.enabled` on (`move.freerun.*` has the sliders). Hold sprint: crouch slides, jump leaps far, jump along a wall runs
on it, jump again leaves it, crouch just before landing rolls. There are no clips for the slide, the roll and the wall run yet, so look at speed and feel only.

**State, 25 December:** slide, long jump, roll out of a landing, wall run and the jump off it are built, off. Researched as far as the cloud reaches. Green: all tests of `sf_action`,
`sf_action_bevy`, `sf_combat`, `mw_player_bevy`, `mw_devtools_bevy`, the character tests of `sf_save_bevy`, clippy of all six. CI never ran. Nobody has seen it.
`tools/tunables-catalog.mjs --check` was red at 08:07 UTC for `character.human.enabled` (`sf_human/src/settings.rs`, lane life), not for this.

**How it works:** `docs/wiki/engine/locomotion-and-action.md`, "Free run"; records in `superfargoth/base/framework/rules/freerun.ron`; spec `parkour.md`.
Research: done as far as the cloud reaches; the makers' interviews, Epic and EA are blocked there and were not read again (said in the spec).

MERGED: `claude/after-parkour` (25 December, 15:35 Bangkok).

**Next**
1. PK0: level `parkour-lab` and scene `level-parkour` with the switch on its panel (pattern: `climb-lab`). It comes first: the owner has no scene yet.
2. Clips: slots `move.slide.start`, `move.slide.loop`, `air.land.roll`, `wall.run` in `bevyrrowind/base/animation/sources.ron` (UAL2 `Slide_*`, `WallRun_L/R_Loop`, UAL1 `Roll`).
   Without them the body slides standing. Not looked into: how the avatar shows a clip for a Sim move.
3. The sample does not read `freerun.ron`. Later: stamina, load, view tilt, crouch as a toggle.
