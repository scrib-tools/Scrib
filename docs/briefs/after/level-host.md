# Level host: a level's objects are placed by the engine

Row `level-host`, branch `claude/after-level-host` (on `claude/after-sample`). **Slices a to d are done.** CI never ran. Nobody has seen the game or the sample with it.

## Built
- **a, b:** `sf_level_bevy/src/place.rs` `LevelHost`: `place` puts every object under the worldspace's root (mesh, metre grid, collider, door leaf, mover, prop), `place_land` a `Mesh` land's ground
  and rocks, `take_down` removes the fixed bodies. The game calls them and adds its own marks. A level with land left and entered again there has one ground, not two; nothing else should differ.
- **c:** the sample uses the host (`sf_sample/src/lib.rs` `build`), on `sf_world_bevy::WorldspacePlugin` (new, split out of `WorldStreamingPlugin`). New there: a `dynamic` box can be pushed and is
  used where it went; the metre grid; a lamp glows alone among objects of its colour (`src/lamps.rs`).
- **d:** the sample opens a level by its file, on the command line or from a benchmark; what it lacks is named once in the log and left out (`src/foreign.rs`).

**To try it:** game: `touch-lab`, `river-lab`; leave to the main menu, start again, aim at an object. Sample: `cargo run -p sf_sample -- start` (lamp, door, light and shadow on player, items and
level, which are on two render layers now); `cargo run -p sf_sample -- bevyrrowind/base/levels/river-lab.ron`: walk the dry river bed, push the boxes.

**Tests passed (Linux):** `sf_level_bevy` 7, `sf_sample` 111 (2 ignored; new: `tests/it/host.rs` 2, `foreign.rs` 3), `sf_world_bevy` lib 152 (3 ignored), `mw_exterior_bevy` `level::` 269 (15
ignored), clippy on the four, both censuses, wiki refs. Not run: the rest of `mw_exterior_bevy`, `cargo deny`, hakari (no new crate or dependency).

## Limits
- No picture was drawn: the software renderer here refuses an engine shader (SPIR-V parse error in Mesa) at the first frame. Only the start-up ran in a window.
- Where a prop was pushed is in no save, and a new game does not put it back.
- No water in the sample. A `Terrain` land is one mesh there, however big: `forest-lab` (32 km) also has no spawn `start`, so it is refused.

## Next: drawn water in the sample (read only, nothing built)
From `mw_environment_bevy/src/water.rs`; the pool of `water-lab` first, it needs least:
- `add` `:768`: from `:855` on `WaterPlugin` and its resources: `OceanSpectrum`, `WaterWind`, `WaterLook`, quality, `WaterReflections`, `WaterRegionsInput`, foam files. Before that it
  turns the game's optics, wind, guide map and shore bake into them; which of these a pool can leave at their defaults is not known.
- `pools` `:1051`: one `WaterSurface::pool(level, look)` on the root's layer. The look is the game's optics table (`look_of` `:811`): the sample needs a record of its own.
- `mark_camera` `:1129`: `WaterCamera` on the camera. `sync` `:1167`: clock and origin cell into `WaterFrame`, before `WaterSystems::Drive`. It and `medium` `:730` (under water) read the
  terrain's `TerrainOrigin`, which the sample lacks (its cell is 0); `sf_water_bevy` itself does not depend on the terrain.
- `add_light_transmittance` `:929` is engine types only. `bind_quality` `:343` reads the game's quality tunables.
- A sea adds `sea_parts` `:907`, `spawn_ocean` `:1108`, `step` `:1080`. A river (`river-lab`) is `water_network.rs` `:483-486` (`WaterMeshSurface`), fed by `level/land.rs` `waters`.
- `swim`, `breath` and `float` are separate: drawn water alone holds nobody up.

## Merging
Into `origin/main` (01880ee3e): clean. Into `origin/claude/after-hosts` (cca8bcc14): conflicts in `sf_sample/src/{lib,list,view}.rs` and `sample.md`.

## Lines for others
- CHANGELOG: "2026-12-24: a level's objects and greybox land are placed by the engine (`sf_level_bevy::place`), in the game and in the sample; the sample's boxes can be pushed and it opens
  another game's level by its file; a level left and entered again has one ground, not two (level-host)."
- ROADMAP: `level-host` `[~]`: built, awaiting the owner's look; drawn water in the sample open.
