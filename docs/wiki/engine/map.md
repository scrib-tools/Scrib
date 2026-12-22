# World map

## What it does
`M` (pad Select) opens a plain full-screen map: the baked tiles, an arrow where the player is and faces, one mark for a target
when something supplies it. Time keeps running (owner, `map-in-hand.md`). Never seen in the game yet (2026-12-22).

## How it works
- **Data and logic, no screen**: `superfargoth/crates/sf_map` (Bevy-free): layers, places, fog grid, pins, `MapView` (camera, visible
  tiles, zoom limits, declutter). `sf_map_bevy` holds `MapMarks` (`here`, `target`): what any surface marks. The owner wants maps as
  objects in the world later; they reuse these two.
- **Bake**: `sf_map_bake` makes `map.index` and `map.tile`; `bevyrrowind bake`, or `bake --only-map` over an existing bake (it adds
  the map to the profile's manifest). `MapIndex.m_per_px` is the tiles' real resolution, coarser than the record's when over budget.
- **Screen**: `sf_ui_screens/src/map_screen.rs` `MapScreen`. Tiles come from an app-given `MapTiles`; a loaded coarse tile stands in
  for one still loading; at most `map.screen.resident_tiles` are held. Drag or the directions move it, the wheel or the tab actions
  (Q / E, LB / RB) zoom, Escape or B closes. No new keys.
- **Host**: `bevyrrowind/crates/mw_rpg_bevy/src/map_ui.rs`: `MapData::load` (layer, index), `follow` (player's place outside -> mark;
  indoors the last one stays), `toggle`, `show` (marks and camera heading, only while open). A test level or a generated world has no
  map: a toast says so. No bake: it opens with a line saying what to run.
- **Cost while closed**: `follow` when the player's place changed, one message read, the empty screen systems. No tiles are held.

## Not built
Discovered places and their names, the cover over unexplored land, the `sf/map` save section, reset on a new game: the core and
`sf_map_bevy` have them, the game inserts no `MapBookRes` yet, so nothing is stamped. Pins, `ShowMap`, `FillMap`, `EnableMapMenu`.

## Give it a target
Write `sf_map_bevy::MapMarks.target = Some(MapSpot { layer, at })`; `None` hides it. A spot on another layer is not shown.

## Gotchas
- `mw.map.layer.exterior` has zero bounds: they come from the index, else from `mw_world::map::MapWorld`.
- Not saved: after loading a game indoors there is no arrow until the player goes outside.
- Tests: `sf_ui_screens` `tests_map`, `mw_rpg_bevy` `map_ui` (made-up records, a temporary store).
