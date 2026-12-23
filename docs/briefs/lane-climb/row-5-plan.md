# Row 5: debug view and the climb level (plan, read from the code 2026-12-23)

Row 3 is being built first; nothing here is built. Removed with this folder by the last slice.

**5a, the view (`nav.draw links`, today "not built yet (NV9)" in `sf_nav_bevy/src/console.rs`).**
- Links that exist: from the resident tiles (`tile_summaries`, `tile_geometry` for polygons with `PolyFlags::LINK`, then
  `NavBackend::link_ends` and `poly_link` for the kind). An arc per link, a colour per kind, an arrow at the landing, grey when
  disabled. Works in the open world too.
- Why there is none: `LinkReport::refused` (start point and `LinkRefusal`) exists only while a tile is built
  (`NavBackend::link_report` builds it again) and is never stored. So a resource `TileKey -> LinkReport` in `sf_nav_bevy`, filled by a
  host that still has the geometry. The open world has none at run time: say so in the console line, never bake there.
- The levels have it: `mw_exterior_bevy/src/level/nav.rs` `LevelNavSource::tile_input` with `LevelGeometry`. Ask on the async pool
  when the layer goes on, drop the result when it goes off.
- A refusal is a cross in a colour per reason; the counts per reason in the console line and in `nav.stats`. No text in the world.
- An actor's own refusal (its row in `moves.ron`, a failed link) is the corridor's: one line for `nav.draw paths <actor>`.

**5b, the level `climb-lab`** (`bevyrrowind/base/levels/climb-lab.ron`, kit, `level-climb` in `scenes.ron`).
- Three blocks with tops at 1, 2 and 3 m: the first two inside the mantle band (0.54-2.25 m), the third above it, so only its ramp
  leads up. A drop of 3 m is inside the limit (3.9 m).
- Actors as in `ai-lab.ron` (real record ids, `ai: true`): a guard, a commoner and a creature without a row in `moves.ron`. Every id
  used elsewhere already.
- Panel: the switches for walkers and fighters, the links layer, the paths layer. No keys.
- Headless: the level's own geometry gives links up to 1 and 2 m and `TooHigh` at 3 m, a path by the ramp to 3 m, a body
  arrives on each top. Entry in `docs/visual-checks/ai.md` and its line in `visual-checks.md`, "awaiting owner".
