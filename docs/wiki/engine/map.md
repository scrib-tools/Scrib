# World map

## What it does
`M` (pad Select) opens a plain full-screen map: the baked tiles, an arrow where the player is and faces, one mark for a target
when something supplies it, the names of the places the player discovered. Time keeps running (owner, `map-in-hand.md`). Never seen in the game yet (2026-12-22).

## How it works
- **Data and logic, no screen**: `superfargoth/crates/sf_map` (Bevy-free): layers, places, fog grid, pins, `MapView` (camera, visible
  tiles, zoom limits, declutter). `sf_map_bevy` holds `MapMarks` (`here`, `target`): what any surface marks. The owner wants maps as
  objects in the world later; they reuse these two.
- **Bake**: `sf_map_bake` makes `map.index` and `map.tile`; `bevyrrowind bake`, or `bake --only-map` over an existing bake (it adds
  the map to the profile's manifest). `MapIndex.m_per_px` is the tiles' real resolution, coarser than the record's when over budget.
- **Screen**: `sf_ui_screens/src/map_screen.rs` `MapScreen`. Tiles come from an app-given `MapTiles`; a loaded coarse tile stands in
  for one still loading (`MapTiles`: `has` is only a question, `load` runs once per wanted tile); at most `map.screen.resident_tiles` are held. Drag or the directions move it, the wheel or the tab actions
  (Q / E, LB / RB) zoom, Escape or B closes. No new keys.
- **Places**: `mw_world::map::MapWorld` makes one place per name of the exterior cells (all cells of a town, their box as footprint;
  unnamed cells and interiors are none); `sf.map.place` records join them and win. `map_ui.rs` `index_places` builds `MapBookRes`
  from them once, on the first frame. `follow` writes the player into `MapExplorers` outside and removes them indoors or under the free
  camera; `apply_map` (`FixedUpdate`) stamps the reveal grid and discovers a place when the player stands in its footprint. `ShowMap`
  in a dialogue result discovers by name prefix.
- **Names**: `show` gives `MapScreen.labels` every known place of this zoom (`MapView::named_places`); the screen hides those without
  room (`declutter`), by the size each text really came out with.
- **Host**: `bevyrrowind/crates/mw_rpg_bevy/src/map_ui.rs`: `MapData::load` (layer, index), `follow` (player's place outside -> mark;
  indoors the last one stays), `toggle`, `show` (marks and camera heading, only while open). A test level or a generated world has no
  map: a toast says so. No bake: it opens with a line saying what to run.
- **Cost while closed**: `follow` when the player's place changed, one message read, two run conditions, the empty screen systems;
  `apply_map` each fixed tick returns at once unless the player moved or something asked. No tiles are held.

## Not built
The cover over unexplored land (the grid is stamped, nothing draws it). The `sf/map` save section and the reset: **found places are
lost when the game closes and stay through a new game or a load**. Next: register `sf_map_bevy::map_section()` in `mw_saves_bevy`
`register` and an `on_load_reset` for `MapRevealRes`, `MapExplorers`, `MapMarks`; New Game runs the same hooks (`apply_baseline`), so
`teardown.rs` needs nothing. Pins, `FillMap`, `EnableMapMenu`.

## Give it a target
Write `sf_map_bevy::MapMarks.target = Some(MapSpot { layer, at })`; `None` hides it. A spot on another layer is not shown.

## Gotchas
- `mw.map.layer.exterior` has zero bounds: they come from the index, else from `mw_world::map::MapWorld`.
- Not saved: after loading a game indoors there is no arrow until the player goes outside.
- `MapRevealRes` is marked changed only when something was stamped, discovered or asked: `is_changed` is a valid trigger.
- Two spellings of a district in the data ("Town, East", "Town, West") are two places: grouping is by the whole name.
- Tests: `sf_ui_screens` `tests_map`, `mw_rpg_bevy` `map_ui` (made-up records, a temporary store).
