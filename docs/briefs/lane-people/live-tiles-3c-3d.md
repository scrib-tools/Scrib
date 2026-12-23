# 3c design (checked against 6bdea0ec6) and what 3d needs
Built: `sf_nav_bevy/src/rebuild.rs`: `trait LiveTiles` (:99): `exists(key)` asked on the IO pool once per hole; `make(key)` on a builder thread -> `MadeTile{bytes,built}` or `NoTile::{Nowhere,Failed,Never}`; implemented for `TileBuilder`; `make_tile(builder,key)` for wrappers. `NavRingPlugin::live` (residency.rs:234), `collect_built` (:381), `RingStats` waiting/building/built. `TileState::Building` (sf_nav/src/ring.rs). Tunables `ai.nav.rebuild.*`: workers 1, workers_loading 4, busy_ms_per_s 500, max_swaps 4; in the scheduler's burst mode threads don't rest and max_swaps is lifted.
1. sf_nav_bake: body of `Shared::has_tile` (lib.rs:143) becomes public `region_has_tile(&NavRegion, &BuildConfig, x, z)`.
2. mw_bake/src/nav/live.rs: `can_build(&Manifest) -> Result<(), CannotBuild>` looks only for SPACE_STEP and AGENTS_STEP keys, no file read. `space_of(&Manifest, &Store, &WorldspaceId) -> Result<Option<SpaceFacts>, CannotBuild>`: one product, through the private `read`.
3. mw_walkers_bevy/src/nav.rs: `struct GameTiles { products, bake, classes, spaces: Mutex<BTreeMap<WorldspaceId, Option<SpaceFacts>>>, builder: OnceLock<Result<TileBuilder, String>> }` implements LiveTiles. `exists`: space_of, cached, then region_has_tile with REGION/REGION_ORIGIN; a read error answers true so `make` reports the damage once. Do NOT open the builder in `exists`: every interior's ring has holes outside the world, a complete bake would open it. `make`: `builder.get_or_init` opens Store::open(bake.root().join(LIVE_DIR)) and tile_builder; an error becomes NoTile::Never(why): one log line, holes stay as today. Else make_tile. tile_builder uses rayon's global pool.
4. `add`: can_build ok: `live: Some(..)`; else one info line with the reason and `live: None`. "No navmesh" only if `!has_tiles && can_build.is_err()`. The level path (mw_exterior_bevy/src/level/nav.rs) adds no ring: no change.
5. Tests over the made-up bake of mw_bake/src/nav/live_tests.rs: complete bake: builder never opened, interior with holes outside included; no tiles but cells: navmesh on and a tile built; older bake and damaged space product: one line each, holes stay `Unbaked`.
# 3d
Loading screen: wait with a time cap until every key of `ring.ring().layout().tiles_within(&at, metres)` has a `ring.ring().state(k)` that is Some and not Building (`ring` = Res<BakedNavRing>). The faster pace comes only while `Streaming` is in burst, which ends when the cells are in: keep burst on.
Bake: only the start area's `nav.tiles`; keep every mw.nav.cell, mw.nav.space, mw.nav.agents, links, routes, collision.cook, level-0 terrain.tile.
# After 3c and 3d
- 5a: time the stages of one tile (walking-tiles-plan.md section 4), before any change to the detail mesh; then 5b and 5c in one commit (one re-bake). Raise `BAKE_TAG` there: it still says navmesh 0.2.2, 0.2.6 is vendored.
- 4, the river: river-plan.md, slices 0 to 4, shipped together (every edit makes players solve again). 359 s: the biggest single step.
- 6, `items.check`: not looked at yet.
- Deadline 2026-12-24 20:00 Bangkok. If 3c is not green by midday that day, stop row 3 there (harmless with a full bake).
- An agent is stopped at about 210k tokens: one slice each, briefs that name line ranges.

# After 4270a92a7 (3c's wiring and the tile size check are built)
Left of the review of 70dc6f86a, with designs:
- Built 2026-12-23: walks and chases wait for a tile being built (nav.md "Waiting for a build"). `wait-for-tiles-draft.py.txt` is
  superseded: no line walk between tiles, and an activity's time on the way does count.
- Not started: `ai.nav.rebuild.enabled` (`NavBuildSettings`, read in `Builds::live` and `request`; off must also settle the tiles
  that wait as `Unbaked`); the opening of the builder (`GameTiles.builder` keeps its `Result`; `spaces` in `mw_bake/src/nav/live.rs`
  reads all worldspaces or none: leave a damaged one out, try an I/O error again after a rest, a few times); another tile size than
  the bake's (`nav.rs` `add` gives the ring the records' sizes although `can_build` said `OtherTiles`: no ring then); the test of a
  bake by another navmesh version.
- Broken object in the live store: on a read error drop the object, `forget`, build once more.
- Full or read-only disk: carry the bytes, only when the baker has pins; `Store::open` fails on a read-only disk too. Batch 7 edits `build_with` near there.
- `Pool::run`: rest after `NoTile::Failed` too.
- `ai.nav.rebuild.cache_mib` declared in `rebuild.rs`, folder cleared in `GameTiles::open` (already a builder thread).
- 3d: `start-area-plan.md`. Row 6: `items-check-plan.md`; batch 7's `sf_bake/src/decoded.rs` may already be its slice 1.
