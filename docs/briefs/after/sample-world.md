# Sample world: the sample opens a generated world

Row `sample-world`, branch `claude/after-sample-world` (on `claude/after-water-host`). **Not done: no slice is finished.** There is one move and the plan below. The sample cannot open a world folder yet, and no benchmark names one.

## Built
- `sf_world_bevy/src/origin_rebase.rs` (was `mw_exterior_bevy`): what a shift of the floating origin does to motion vectors and temporal history. The game uses it from there; nothing should differ.

**Ran (Linux):** `sf_world_bevy` lib tests named `origin`: 3 pass; clippy clean on `sf_world_bevy` and `mw_exterior_bevy`, all targets; both censuses, catalog, wiki refs. **Not run:** the game's
other tests, the sample's (they compile), hakari, deny, a window. Nobody has seen the game with it.

## Found by reading, not run
- **An index without placements gives no ground.** A cell exists only where a placement is (`sf_world/src/index.rs` `build_pages`), and `sf_physics_bevy/src/stream.rs` `terrain_chunks` makes
  colliders only in resident Active cells. So a world of terrain alone has nothing to stand on, and neither has a cell without a plant. Wanted: empty cells over the terrain's extent in the index.
- A level file's `land_draw: Terrain` does not help: its provider (`mw_exterior_bevy/src/level/terrain.rs` `LevelTiles`) is over a `sf_level::Land`, and the sample turns it into a mesh (`foreign.rs`).
- The height map physics reads is filled without a graphics card on a GPU-filled world too, by the CPU twin (`update_terrain` step 2), but only with a `TerrainCamera`. `TerrainPlugin` wants a
  render plugin with `backends: None` in a headless test, as `mw_exterior_bevy/src/level/live.rs:73`.
- The sample's body, camera and items stand outside the worldspace root, so its origin never moves.

## Plan, slice 1 (terrain)
1. A crate `sf_world_host_bevy`, as `sf_water_host_bevy` is for water: no crate has terrain, physics, scatter and streaming at once (`sf_scatter_bevy` is thin). Then `cargo hakari`.
2. Move into it, the game calling it:
   - `exterior.rs` `sync_origin`: terrain origin, `OriginRebase`, `TemporalHistory`, the sky's sea level. The clouds' origin and the sea scaffold stay the game's, after it.
   - `mw_exterior_bevy/src/worldgen.rs`: `content_index`, `WorldgenIndex`, the live filter (`worldgen.filter`, `.octaves`, `.sharp`; their list goes into `CATALOG`), `report_timings`.
   - `apps/bevyrrowind/src/world_walk.rs` `start_view`. `mw_player_bevy/src/lib.rs` `regrid` (body back into grid coordinates) goes to `sf_player_bevy`, generic over the marker.
3. The sample: `content.rs` `over` takes a folder with `world.json` where it takes a `.ron` file now, so the command line and a benchmark's `level` both get it. It makes a `Level` with the folder's
   name and a spawn `start` from `scatter::start_m` (x east, y north; engine z = -y) at `GuideTiles::height`. A level must name a camera.
4. In a world: `WorldStreamingPlugin`, `TerrainPlugin`, `TerrainWorld`; camera under the root with `CellCoord`, `FloatingOrigin`, `TerrainCamera`, `StreamingAnchor::visual()`; body with
   `CellCoord`, `StreamingAnchor::gameplay()` and `regrid`; held until its ground is in (`CollisionReady`). `bench.rs` `follow` writes an absolute `Transform`: it needs `to_grid`.
5. Test: the recipe in `world_walk.rs` tests (1.6 km, 16 m) baked in a temporary folder.

## Plan, slice 2 (rocks and plants)
Move `mw_worldgen/src/world_scatter.rs` `placements` and `flora_rocks.rs` `resolve_library_rocks`, `world_rocks` (classes and the game's own models handed in), `mw_walkers_bevy/src/physics_rocks.rs`,
`physics_plants.rs`, and `worldgen.rs` `add_standins`, `gate_scatter`. Rocks need baked libraries (`sf_rockgen` `bake::LibraryStep`), which the game reads from its bake: the sample has none, open.

## Merging
Clean with `origin/main` 238dcb31e. With `origin/claude/ui` 97a12d7a0 11 files conflict: those of `water-host.md` and `ui-and-menus.md`.

## Lines to add
- CHANGELOG: "What a shift of the floating origin does to temporal history is the engine's (`sf_world_bevy::origin_rebase`)."
- ROADMAP: `sample-world` `[~]`: planned, one part moved; the sample opens no world yet.
