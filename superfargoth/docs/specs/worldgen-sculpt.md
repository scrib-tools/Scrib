# Ground shaped by hand, kept over a new bake

A maker lets a recipe make a world, then moves a hill or digs a bay in another program. A change of the recipe bakes the world again, and the hill stays.
Status 2026-12-25: built (`sf_worldgen::world::sculpt`), a tool for makers; nothing of it runs in a game. Proven on made-up worlds; no real one was shaped yet.

## Owner
- 2026-12-25, 11:55, on a survey of the Renzora engine: "all the good ideas from renzora should be included yes". Row `keep-sculpting`: "what was changed is stored as the difference per tile and
  added again". The words fix the design, and it is a tool, so there is no page.

## Industry comparison
Opened 2026-12-25 (Epic's and Unigine's manuals are blocked in this session, so nothing is said about them):
- [Renzora `apply.rs`](https://github.com/renzora/engine/blob/b16ad202f5aa20ae0511da8dcd427518962b246c/crates/renzora_terrain_graph/src/apply.rs): keeps what the last build wrote beside the ground; the hand's work is the
  difference, and a build writes new ground plus difference. No brush had to know of it. A change of resolution drops the work. **Taken: the difference, found afterwards.** Not taken: losing it with the grid.
- [HTerrain for Godot, manual](https://github.com/Zylann/godot_heightmap_plugin/blob/49887ff956f02263d9013006fa1994d34643a199/addons/zylann.hterrain/doc/docs/index.md): an import cannot be undone, "all terrain data will be
  overwritten"; the tool warns first. **Taken: say it before work is lost.**
- [Terrain3D, `heightmaps.md`](https://github.com/TokisanGames/Terrain3D/blob/ea9067bfcecf8f91d2db0cf96697b4ff7010f5a7/doc/docs/heightmaps.md): height pictures need 16 or 32 bits, and a scale that is known on both sides.
  **Taken: 16-bit PNG, the range printed, 8 bits refused.**

## Reuse check
- `Guide::read`, `Frame`, the `png` crate: there already. Renzora's code works on its own terrain chunks; only the idea fits. No crate does this.
- `stamps.rs` (pads, river beds) lays shapes on the *shown* ground and the bake never sees them; hand work must be seen by climate, cliffs, rocks and plants.
- Ledger: nothing on this.

## How
`run_world` reads the hand's work before it starts, makes its ground, adds the work, and only then maps cliffs, climate, rocks, plants and the start. So a wall dug by hand is a cliff with rocks at its foot.

In the world's folder, `sculpt/`: `ground.f32` (the bake without the hand), `<x>_<y>.f32` (metres to add, 64 x 64 samples a tile), `sculpt.json` (their grid).
- **Found afterwards:** `heights.f32` minus `ground.f32`, from any program. Under 0.5 mm is rounding.
- **Another grid** (finer, larger, smaller): the work keeps its place in metres, linear between samples. What lies outside is counted.
- **To hand on:** the tiles and `sculpt.json` without `ground.f32`, in an empty output folder, shape a new bake.
- **To drop it:** delete `sculpt/` and `heights.f32`.
- **A folder from before this:** if `heights.f32` no longer has the hash in `world.json`, the bake stops and says why. A bake that breaks off keeps the tiles.
- `world.json`, `stats.sculpt`: samples, highest, deepest, outside, and `moved`: where the generated ground under the work changed most.

**By picture:** `scrib-worldgen world-heights <dir>` writes `sculpt/heights.png` with room above and below; `--from <picture>` takes it back, only where a pixel's grey changed. One step of
grey is the range over 65,535: 1.5 cm for 1,000 m.

## Limits
- The work is added, not set: a place made level is level only while the ground under it stays. `moved` names the spot to look at. A tile that sets a height is the next word, if a maker asks.
- `[coast]`, troughs and rivers of the recipe do not know of it; `water` reads the finished heights, so rivers do.
- Shaping inside the running game: not built.
