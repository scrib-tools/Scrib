# Sample world: the sample opens a generated world

Row `sample-world`, branch `claude/after-sample-world`. **Slice 1 is built: the engine's sample walks in a generated world, without Morrowind.** Bare ground only. Nobody has seen it.

**For the owner:** `cargo run --release -p sf_worldgen --bin scrib-worldgen -- world <recipe>` with `superfargoth/base/framework/worldgen/worlds/skerry_sound.world.toml`, then
`cargo run --release -p sf_sample -- target/worldgen/skerry_sound.world`. Look for: does the ground come before you fall, does it stay whole while you run, is there a jerk every 256 m? (The bake was started here and cut off after 110 s, building included: how long it takes and this very world in the sample are not tried. A smaller world made by the same code is, in the test.)

## Built
- **a. Ground everywhere** (`sf_world/src/index.rs`): `ground_cells` gives every cell the ground passes through, `build_pages_over` indexes them beside the placements. Only for who asks. The game's generated worlds could:
  a cell of theirs without a plant has no collider now (`mw_exterior_bevy/src/worldgen.rs` `content_index`).
- **b. Host** `superfargoth/crates/sf_world_host_bevy`, used by the game: `WorldFolder::open(dir, ws)` (terrain, dry `start`, `label`, `ground()` = the index, `add_filter(app)`), `ground_index`, `start_view`,
  `sync_origin` / `add_origin`, the live filter (`worldgen.filter`, `.octaves`, `.sharp`). `sf_player_bevy::regrid::<Marker>`.
- Partition corners are at -128 m, not 0: use `Partition::cell_origin`.

- **c. The sample** (`sf_sample/src/world.rs`): `Content::load` takes a folder with `world.json` where it takes a level's file, a benchmark's `level` too; `adopt` puts player, camera and items under the
  root, `let_go` frees the player once there is ground. `bench.rs` `follow` counts in cells. How it works and what is missing: `superfargoth/docs/specs/sample.md` "A generated world".

**Ran on the merge that is in `claude/after`:** clippy of the whole workspace with tests; `sf_sample` whole (179) and `sf_world_host_bevy`; censuses, catalog and wiki refs one merge earlier.
The new test bakes a small world, opens it without a graphics card, waits for the ground, runs 300 m on it; the origin moves along and solid ground comes and goes.
**Not run on it:** the game's own tests (the host it shares was tested before the merge), hakari (`sf_sample` has two new dependencies), deny, CI, a window.
Seen while testing: slopes of about 45 degrees stop the runner, as they should; in a world of high relief a straight way soon ends. `skerry_sound` is such a world.

**Left of the row:** a benchmark file that names a world (it can, but no world is in the repository, so none is there), then slice 2.

## Plan, slice 2 (rocks and plants)
Move `mw_worldgen/src/world_scatter.rs` `placements` and `flora_rocks.rs` `resolve_library_rocks`, `world_rocks` (classes and the game's own models handed in), `mw_walkers_bevy/src/physics_rocks.rs`,
`physics_plants.rs`, and `worldgen.rs` `content_index`, `WorldgenIndex`, `add_standins`, `gate_scatter`. Rocks need baked libraries (`sf_rockgen` `bake::LibraryStep`), which the sample has none of: open.

## Lines to add
- CHANGELOG: "The floating origin's upkeep, the live erosion filter and opening a world folder are the engine's (`sf_world_host_bevy`); an index can stream bare ground."
- CHANGELOG: "The engine's sample opens a generated world: `sf_sample <world folder>`."
- ROADMAP: `sample-world` `[~]`: one walks on the bare ground of a generated world; rocks and plants (slice 2) and a benchmark file that names a world are left.
