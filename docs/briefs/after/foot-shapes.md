**For the owner:** no scene to look at yet. In the real game, where snow lies, the switch `surface.prints.enabled` (off) now lets every walking character press its own foot: boot, bare foot, paw, claw or hoof, left and right. The scene `level-foot-shapes` comes next.

Spec: `superfargoth/docs/specs/foot-shapes.md`. Branch `claude/after-foot-shapes`. Slices 1 and 2 are built; of slice 3 the files and the marks are built, the scene is not.

## Built in slice 3
- Shapes: `bevyrrowind/base/records/foot_prints/{boot,bare,paw,claw,hoof}.ron` (`sf.surface.print`). Rules: `records/foot_rules.ron` (`mw.foot.print`): worn boots or shoes first, then race; creatures by id, then by model file. Taken again from `LiveRecords`. One more shape or rule needs a file.
- `mw_actors::foot_prints::rule_of` finds the rule; `mw_actors::equip::worn_boots` is shared with the footstep sounds. `mw_exterior_bevy/src/foot_shapes.rs` puts `FootShape { shape, size }` on the animator, again after a change of boots.
- `trails.rs` `foot_stamps` writes a `PrintMark` beside the `TrailStamp`. Left: the foot's rest place on the rig has x > 0. It now reads the ground of the active worldspace, so a level with terrain (`land_draw: Terrain`) gets prints too.

## Tests run (Linux, 2026-12-25)
- `mw_exterior_bevy` 12 passed (filters foot, trails::, boots, equip): a made-up walker with two legs and one with four press left and right marks of the shape their rule names; off, only ovals; every rule of the game's files names a shape that draws, and all five are used. Not run: the rest of the crate.
- `mw_actors` 3 passed (the nearest rule counts), `mw_audio_bevy` with its `dev` feature 2 passed (the footstep class still follows the boots).
- Clippy clean on the six touched crates. Not tested: that a saved file changes a walker's shape (the reload copies `item_surfaces.rs`), nor a change of boots on a living character.

## Next: the scene (nothing of it exists)
1. Snow that lies: a level cannot ask for it yet. Add `snow: Option<f32>` to `sf_level::Level` (also the list in `sf_sample/src/foreign.rs`) and hold it: after `WeatherSystems::Evaluate`, when a cell differs, call `sf_weather_bevy::surface_set(world, Channel::Snow, v, "all")`. It needs cells: give the level `climates` (`levels/foot-shapes.climates.ron`, as `weather-lab`), else it fails with "no cover cells". Snow melts within about 6 game hours if it is not held.
2. `levels/foot-shapes.ron`: `land_draw: Terrain`, flat `land` (as `swash-lab.ron`), `surface_weather: true`, `weather: "clear"`. Without terrain there are no prints.
3. Walkers with `path` (`PingPong`): `fargoth` with `common_shoes_01` (boot), `elone` with an outfit without shoes (bare), a Khajiit such as `ajira` (paw), an Argonian such as `huleeya` (claw), `guar`, `nix-hound`. Hoof: only Bloodmoon's boar has one; add `foot: Option<String>` to `sf_level::Actor`, a shape given by the level, so that the lane is never empty.
4. Kit: switch `surface.prints.enabled`, sliders `.relief`, `.scale`. `scenes.ron` with `--set surface.prints.enabled=true` and `spec:`; visual-check entry "awaiting owner".
5. Test: the level's cell under each lane has snow > 0 and a mark there reaches `PrintFrame`. The step from mark to ring is tested only in `sf_surface_bevy` (`switch_and_sliders_drive_the_ring`).

## Unproven
- Nobody has seen a print. No frame cost measured. Which creatures' rigs have legs with contact curves is only known on the laptop; without legs there are no prints, as before.
- Sizes of creatures' feet, and the shapes, are guesses. The model names come from the owner's files (`docs/research/realdata/3-clips.md` section 5).
- `tools/design-census.mjs --check` fails on `sf_net` and `sf_net_bevy` (another lane's).

## Lines to add
- CHANGELOG: "Characters press the print of their own foot in snow and ash (`surface.prints.enabled`, off)."
- ROADMAP: foot shapes: slice 3 has files and marks, the scene is open.

## For the laptop
- `bash bevyrrowind/tools/owner_launch.sh view "Skaal Village" --set surface.prints.enabled=true`, then `surface set snow 1` in the console and walk. Question: do guars, wolves and boars leave prints, with the toes forward?
- The record id of Bloodmoon's Tusked Bristleback (model `mount`).
- Cost: `ab surface.prints.enabled false,true` in the console.
