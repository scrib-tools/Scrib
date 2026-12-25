**For the owner:** `scene level-foot-shapes`: snow with five rows of prints, from the left boot, bare foot, paw, claw, hoof; three people walk beside them. Panel (Insert): "Prints show the foot" (off: plain ovals). Look whether you can tell the five apart, left from right, and whether the walkers leave their own feet. F11: your own body.

Spec: `superfargoth/docs/specs/foot-shapes.md`. Slices 1 to 3 are built; the switch `surface.prints.enabled` is off in the game, on in the scene. Check SW-9, awaiting owner.

## Built
- Level words (`superfargoth/docs/specs/test-levels.md`, "Part 2"): `cover: Some((snow: 0.8))` (or `ash`), lies from the first frame and is held, needs `climates`; `prints: [(shape, from, to, step, apart, size)]`, a line of steps. One more row is a line in the level file. `level-ground-snow` can use both.
- `mw_exterior_bevy/src/level/cover.rs` (holds the cells; panel actions `level.cover.snow`, `level.cover.ash`) and `level/prints.rs` (ovals and shaped marks, once, near the camera; action `level.prints.again`).
- `levels/foot-shapes.{ron,kit.ron,climates.ron}`, `scenes.ron`. The scene sets `surface.prints.memory=8192`: the walkers would otherwise push the rows out of the memory in a few minutes. Shaped prints reach about 6 m from the camera, so the rows are short and near.
- Fargoth in shoes, Elone with bare feet, Ajira (paw). No creatures.

## Tests run (Linux, headless, 2026-12-25)
- After the merge with `claude/after`: `mw_exterior_bevy` modules `level`, `foot_shapes`, `trails`: 336 passed, 15 ignored; `sf_level` 55 passed. Not run: the rest of `mw_exterior_bevy`. `check -p bevyrrowind` and clippy clean.
- `level/prints_tests.rs` on the real level file, with the game's weather and surface plugins and a made-up snow picture: snow > 0.5 under every print, every print is in the memory the ring is pressed from, the five shapes exist and draw, ovals first and shapes when the switch goes on, the panel binds.
- `level/cover_tests.rs` on a made-up level: snow and ash lie from the first frame and are still there after 12 clear hours.
- No test covers the two calls in `level/land.rs` (`cover::add`, `prints::add`) that a real start goes through: the tests call them directly.

## Unproven
- Nobody has seen the picture; no frame cost measured. The scene was never started here (no game files).
- 80 % snow, the length of steps, and the sizes are guesses; the panel has sliders.
- People walk on a level drawn through the terrain for the first time. Such a level gets no navmesh floor; their paths are scripted and should not need one. If they stand still or sink, look there first.
- Not written: a test that a saved shape file changes the picture live, and that a change of boots changes a living character's shape.

## Without the game's files
The look of the snow is a texture of the game (Bloodmoon's `Tx_BM_snow_01`, else the first ground texture named snow). Without one no snow is drawn, so no prints either: a bare plain. The log says `surface cover snow: ... (ok)` or `(missing)`; no such line: no snow texture was found.

## For the laptop
- `bash bevyrrowind/tools/owner_launch.sh --brief scene level-foot-shapes`, then the same without `--brief`.
- Do the three people walk, and leave prints? Is the snow so deep that the bottom of a print is hidden (slider "How much snow lies")?
- Creatures: `bash bevyrrowind/tools/owner_launch.sh view "Skaal Village" --set surface.prints.enabled=true`, console `surface set snow 1`. Do guars, wolves and boars leave prints, toes forward?
- The record id of Bloodmoon's Tusked Bristleback (model `mount`), the only one with hooves.
- Cost: `ab surface.prints.enabled false,true` in the console.

## Lines to add
- ROADMAP: foot shapes: slice 3 built, SW-9 awaits the owner. (The CHANGELOG has its line.)
