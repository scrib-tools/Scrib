# World map

## What it does
`M` (pad Select) opens a plain full-screen map: the baked tiles, an arrow where the player is and faces, one mark for a target
when something supplies it, the names of the places the player discovered, the player's own pins. Land nobody explored is covered. Time keeps running (owner, `map-in-hand.md`). Never seen in the game yet (2026-12-22).

## How it works
- **Data and logic, no screen**: `superfargoth/crates/sf_map` (Bevy-free): layers, places, fog grid, pins, `MapView` (camera, visible
  tiles, zoom limits, declutter). `sf_map_bevy` holds `MapMarks` (`here`, `target`): what any surface marks. The owner wants maps as
  objects in the world later; they reuse these two.
- **Bake**: `sf_map_bake` makes `map.index` and `map.tile`; `bevyrrowind bake`, or `bake --only-map` over an existing bake (it adds
  the map to the profile's manifest). `MapIndex.m_per_px` is the tiles' real resolution, coarser than the record's when over budget.
- **Screen**: `sf_ui_screens/src/map_screen.rs` `MapScreen`. Tiles come from an app-given `MapTiles`; a loaded coarse tile stands in
  for one still loading (`MapTiles`: `has` is only a question, `load` runs once per wanted tile); at most `map.screen.resident_tiles` are held. Drag or the directions move it, the wheel or the tab actions
  (Q / E, LB / RB) zoom, the first context action goes back to the player, Escape or B closes. No new keys. All of it stands in the shared line of keys
  (`MapScreen::legend`); the map ends above it, except on a page in the hands. A name stands on a strip of `--map-plate`.
- **Pins**: a right press at the pointer, or Confirm (Enter, A) at the map's middle; `MapScreen::pin_at` says whether that adds one or
  takes the one there away (within three quarters of `map.screen.mark_px`). The screen only asks (`MapScreenEvent`); `map_ui.rs` `pin`
  sends `MapCommand::Pin`, `apply_map` does it on the next fixed tick and `show` hands the new list back. Over `map.pins.max`: a
  toast (`pins_full`). The ring at the middle is there after a move by keys or a pad, or in gamepad mode; then the hint names
  Confirm, else the right button. Look: `--map-pin` in `theme.css`; words: `map-pin`, `map-unpin`, `map-pins-full`.
- **Cover**: `show` hands the player's `RevealGrid` to `MapScreen::set_explored` when `MapRevealRes` changed; `cover_picture` makes a
  picture of one texel a cell (first row = north, linear sampling) only when the land differs. It lies over the tiles, under the names
  and marks. Colour: `--map-cover` in `theme.css`. How far one step opens it: `map.reveal.radius_m` (live); how fine:
  the layer's `reveal_cell_m`, else `map.reveal.cell_m` (read at start). `map.cover.enabled` (live; console `tfow`) hides the node, also
  on the open map: `show` hands it to `MapScreen.params`. The picture waits until it is back; `MapReveal` and saves are not touched, and
  names still wait for discovery.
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
- **In the hands** (`map.hand.enabled`, live, off): `toggle` asks `HeldPages::take` ([ui-and-menus](ui-and-menus.md) "A page in the
  hands") for the page record `map` (`object_use.ron`, beside its use `map.read`) and puts the same screen on that page's camera.
  The arrow shows the player's look, not the camera's own way (the camera faces the sheet). Weapon drawn, something carried, swimming, falling, another object use, no body: the whole screen, as with the switch off. A second menu over it puts it away (`Ended::Covered`). The screen takes the mouse
  only from what it is drawn on (`map_screen.rs` `is_on`). Nobody has seen it yet (2026-12-23).
- **Saves**: section `sf/map` (`sf_map/src/save.rs`; registered in `mw_saves_bevy` `register`): per player the grid, places, applied
  records, pins, last stamp. `forget_map` (`on_load_reset`) empties `MapRevealRes`, `MapExplorers`, `MapMarks` before a load and before
  New Game (`apply_baseline` runs the same hooks). After a load indoors `recall` puts the arrow at the last stamp, up to
  `map.reveal.step_m` from the door. A save without the section loads an empty map.
- **Cost while closed**: `follow` when the player's place changed or a fade ended, one message read, two run conditions, the empty screen systems;
  `apply_map` each fixed tick returns at once unless the player moved or something asked. No tiles are held.

## Not built
A pin's text, icon and tracking (the data has them, the screen does not), `FillMap`, `EnableMapMenu`.

## Give it a target
Write `sf_map_bevy::MapMarks.target = Some(MapSpot { layer, at })`; `None` hides it. A spot on another layer is not shown.

## Gotchas
- `mw.map.layer.exterior` has zero bounds: they come from the index, else from `mw_world::map::MapWorld`.
- From a fade's cut until the body is moved, `PlayerPlace` is the new worldspace with the **old** position (a cellar's few metres are
  land near the origin): `follow` waits until the fade is over. Any other reader of `PlayerPlace` that remembers places must too.
- The theme's `:root` text colour is light and inherited: it wins over a Rust fallback colour. A text on the map needs its own rule
  (`.sf-map-name`), and the notice has a dark plate.
- `MapRevealRes` is marked changed only when something was stamped, discovered or asked: `is_changed` is a valid trigger.
- Two spellings of a district in the data ("Town, East", "Town, West") are two places: grouping is by the whole name.
- A test's gamepad needs the button's analog value too, or the action never fires; a pin needs the map laid out, so a camera.
- Tests: `sf_ui_screens` `tests_map`, `mw_rpg_bevy` `map_ui` (made-up records, a temporary store), `mw_saves_bevy` `found_places_are_saved`,
  `a_pin_survives_save_and_load`.
