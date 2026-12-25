# Sample world: the sample opens a generated world

Row `sample-world`, branch `claude/after-sample-world`. **Not done: the sample cannot open a world folder yet.** The engine's side is built (a, b); `sf_sample` is untouched (c to e are left).

## Built
- **a. Ground everywhere** (`sf_world/src/index.rs`): `ground_cells` gives every cell the ground passes through, `build_pages_over` indexes them beside the placements. Only for who asks. The game's generated worlds could:
  a cell of theirs without a plant has no collider now (`mw_exterior_bevy/src/worldgen.rs` `content_index`).
- **b. Host** `superfargoth/crates/sf_world_host_bevy`, used by the game: `WorldFolder::open(dir, ws)` (terrain, dry `start`, `label`, `ground()` = the index, `add_filter(app)`), `ground_index`, `start_view`,
  `sync_origin` / `add_origin`, the live filter (`worldgen.filter`, `.octaves`, `.sharp`). `sf_player_bevy::regrid::<Marker>`.
- Partition corners are at -128 m, not 0: use `Partition::cell_origin`.

**Ran (Linux):** `sf_world` index and scheduler tests; the host's folder test (bakes a small world: dry start, every place of the ground in a cell that holds it); clippy clean on `sf_world`, the host, `sf_player_bevy`, `mw_player_bevy`,
`mw_exterior_bevy`, `bevyrrowind`; hakari, censuses, catalog, wiki refs;
of the game `a_baked_folder_...` and `a_hidden_tree_is_not_solid`. After it, green: all of `sf_player_bevy` (13) and `sf_sample` (139), `mw_exterior_bevy` `origin worldgen level:: tunables` (285), `mw_player_bevy` `focus grid origin spawn` (9). No test covers `regrid` or `sync_origin` by name. **Not run:** the game's other tests, `cargo deny`, a window. Nobody has seen the game with it.

## Left of slice 1
Read, not run:
1. `sf_sample/src/content.rs` `over`: where it takes a `.ron` file, a folder with `world.json` (`sf_world_host_bevy::FILE`) too. It makes a `Level` with the folder's name, a camera and a spawn `start` at `WorldFolder::start`
   (yaw to the summit), and keeps the `WorldFolder` in `Content`. The command line and a benchmark's `level` both go through there.
2. New `sf_sample/src/world.rs`, when there is a folder: `WorldIndexSource` (a `MemoryIndex` with `ground()`), `WorldStreamingPlugin`, `TerrainPlugin`, `TerrainWorld::new(tiles)`, `add_origin`, `add_filter`. `view.rs` adds
   `RevealGatePlugin`, and so does streaming: guard it with `is_plugin_added`.
3. An `adopt` system there (`Startup` after `player::enter`; `PostUpdate` before `BigSpaceSystems::RecenterLargeTransforms`): what stands outside the root goes under it (`ChildOf(registry.ensure(..).root)`, `CellCoord::default()`):
   `Player` with `StreamingAnchor::gameplay()` and `AwaitingGround`; `PlayerCamera` with `FloatingOrigin`, `TerrainCamera`, `StreamingAnchor::visual()`, `OriginRebase`; items (`Look`). Their transforms are absolute, which `regrid`
   and the camera rig then put right. `regrid::<Player>` in `RunFixedMainLoop`, after `ActionSystems::Interpolate`, as in `mw_player_bevy`.
4. Take `AwaitingGround` off when a probe hits ground below the feet: `CollisionReady` alone is true before the terrain's collider is built. `terrain_chunks` needs `TerrainHeightsMap`, filled only with a `TerrainCamera`.
5. `bench.rs` `follow` writes an absolute `Transform`: with a `CellCoord` it needs `to_grid`.
6. Test: `RECIPE` of `folder.rs`'s test; `DefaultPlugins` with `backends: None` (`mw_exterior_bevy/src/level/live.rs:73`), because `TerrainPlugin` wants a render plugin. Rests at `tiles.height`, crosses 256 m, cells come and go.
7. `sample.md`: how to open a world, limits.

## Plan, slice 2 (rocks and plants)
Move `mw_worldgen/src/world_scatter.rs` `placements` and `flora_rocks.rs` `resolve_library_rocks`, `world_rocks` (classes and the game's own models handed in), `mw_walkers_bevy/src/physics_rocks.rs`,
`physics_plants.rs`, and `worldgen.rs` `content_index`, `WorldgenIndex`, `add_standins`, `gate_scatter`. Rocks need baked libraries (`sf_rockgen` `bake::LibraryStep`), which the sample has none of: open.

## Lines to add
- CHANGELOG: "The floating origin's upkeep, the live erosion filter and opening a world folder are the engine's (`sf_world_host_bevy`); an index can stream bare ground."
- ROADMAP: `sample-world` `[~]`: the engine's side is built; the sample opens no world yet.
