# Level host: a level's objects are placed by the engine

Row `level-host`, branch `claude/after-level-host` (on `claude/after-sample`). **Slices a, b and c of four are done; d is being built.**
CI never ran. Nobody has seen the game or the sample run with it.

## Built
- **a, b:** `sf_level_bevy/src/place.rs` `LevelHost`: `place(level, worldspace)` puts every object under the worldspace's root (mesh, metre grid, collider, door leaf, mover, dynamic prop) and
  returns one `PlacedObject` per object; `place_land` the greybox ground and rocks of a `Mesh` land; `take_down` removes the fixed bodies. The game's `spawn`s call them and add their own marks.
- A level with land that is left and entered again in the game no longer stands on two grounds. Nothing else should differ there.
- **c:** the sample uses the host (`sf_sample/src/lib.rs` `build`): its own colliders, level drawing and door hanging are gone. `sf_world_bevy::WorldspacePlugin` (new, split out of
  `WorldStreamingPlugin`) gives it a worldspace root without streaming. New in the sample: a `dynamic` box can be pushed and is used where it went; the level shows the metre grid; a lamp glows
  alone among objects of its colour (`src/lamps.rs`).

**To try it:** game: `touch-lab`, `river-lab`; leave to the main menu, start again, aim at an object. Sample: `cargo run -p sf_sample -- start`; the lamp, the door, light and shadow on the
player, on items and on the level (they are on two render layers now). One more line in `levels/start.ron` with `dynamic: Some(8.0)` is a box to push.

**Tests passed (Linux):** `sf_level_bevy` 7, `sf_sample` 108 (2 ignored; 2 new in `tests/it/host.rs`), `sf_world_bevy` lib 152 (3 ignored), `mw_exterior_bevy` `level::` 269 (15 ignored),
clippy on the four, both censuses, wiki refs. Not run: the rest of `mw_exterior_bevy`, `cargo deny`, hakari (workspace dependencies only, no new crate).

## Limits
- The window was not seen: the software renderer here refuses one of the engine's shaders (SPIR-V parse error in Mesa) in the first frame, so only the start-up ran in a window.
- Where a prop was pushed is in no save, and a new game does not put it back.
- The sample cannot open the game's levels yet. No water is drawn there.

## Next
- **d, the game's levels in the sample:** a level by path in `Content` and in a benchmark file; `items::check` refuses a level's unknown `placed`.
- **Drawn water:** not looked into.

## Merging
See the last slice.

## Lines for others
- CHANGELOG: "2026-12-24: a level's objects and greybox land are placed by the engine (`sf_level_bevy::place`), in the game and in the sample, where boxes can now be pushed; a level left and
  entered again has one ground, not two (level-host, a-c)."
- ROADMAP: `level-host` `[~]`: a, b, c done; the game's levels in the sample open.
