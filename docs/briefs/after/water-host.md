# Water host: a level's water, drawn and felt, is made by the engine

Row `water-host` of `NEXT.md`, lane `answers`. Branch `claude/after-water-host`. **Claimed, nothing built yet:** the run that claimed it reached its context limit after the pause menu. Below is
what it found by reading; nothing of it was compiled or run. The plan is a proposal.

## First: merge, in this order
1. `claude/after-menu-host` (holds `after-hosts`, `after-level-host`, `after-sample`).
2. `claude/after-swim-host`: **the sample's felt pool is already there** (`sf_sample/src/pool.rs`, `sf_swim_bevy`): `pool.rs` `add` makes a `WaterWorld` with one `WaterKind::Pool` body from the
   level's `water`, and draws it as a plain see-through surface (`sample.water.*`). Do not build that again; this row replaces the plain surface and moves the making of the body. Both branches
   change `sf_sample`: expect conflicts there (not tried).

## What is where (`bevyrrowind/crates/mw_environment_bevy/src/water.rs`, main 01880ee3e)
General, no Morrowind in it: `Water`, `SeaPlace`, `SeaSync`, `step` :1080, `spawn_ocean` :1108, `bed` :1136, `feed_cover` :1151, `sync` :1167, `pools` :1051, `shore_done` :1009 (but its optics map),
`add_light_transmittance` :929, the `bind_*` of the engine's own tunables from :343 on.
The game's: `MwWaterSource` (`sea_parts` :907, `add_interiors` :974), the optics table (`optics_records`, `look_of` :811, `optics_map`, `cell_openness`), `mw_water::shore_settings`, `ids::exterior()` as
the fallback place (`medium` :730, `feed_cover`), `ExteriorCamera` (`mark_camera` :1129), `perf::Off` (`underwater_switch` :721), `SeaState`, `water_network`, `worldgen_water`, swim, breath, float.
In between: `sync`, `medium` and `bed` read `sf_terrain_bevy`'s `TerrainOrigin` and `TerrainHeightsMap`. A game without terrain has neither: its cell is 0.

## Slices, smallest first
1. **Pool.** A crate beside `sf_water_bevy` (say `sf_water_host_bevy`; `sf_water_bevy` itself has no worldspace, sky or terrain dependency and should keep that): `Water`, the place, `pools`, `mark_camera`,
   `sync`, `medium`, `step`, `feed_cover`, `add_light_transmittance`. The game hands in: levels by worldspace, looks, which camera, the place meant when none is active. `add` keeps its signature
   and calls it, so the level tests in `mw_exterior_bevy` stay as they are. Proof: the sample opens `bevyrrowind/base/levels/water-lab.ron` unchanged, its pool drawn by the engine, a benchmark
   names it; `foreign.rs` no longer lists `water`. `active_bubbles00` and the torch in that level stay left out.
2. **Sea:** `spawn_ocean`, `bed`, `bind_sea_wind`, `SeaSync`. The spectrum and the body are the game's (`WaterSource` is an engine trait already).
3. **Shore:** the bake's thread and `shore_done`; the optics map becomes a hook.
4. Then `weather`, the same way.

## Watch
- `origin/ci/batch18` changes `water.rs` (27 lines), `swim.rs`, `breath.rs`, `sf_water/src/network`. `claude/after-sea`, `after-shore`, `after-swim-host` work on water too: move, do not rewrite.
- Which of `WaterPlugin`'s resources (`OceanSpectrum`, `WaterWind`, `WaterReflections`, `WaterRegionsInput`, foam files) a lone pool can leave at their defaults is not known.
- `water_network.rs` may hold the same `Water` resource by name: `grep -rn "Res<Water>\|ResMut<Water>"` before the move. Keep a re-export at the old path.
- No CI, no pull request, no frame cost claimed (`AFTER-V1.md`).
