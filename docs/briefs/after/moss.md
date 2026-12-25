# Moss: handoff (lane `ground`, 2026-12-25)

**For the owner: nothing to look at yet.** Only the rules (where moss grows, how mossy a place is) are built and tested; no picture, switch or scene exists.

## Works (slice 1 of `superfargoth/docs/specs/moss.md`)
- `sf_surface/src/moss.rs`: the mask (`facing`, `amount`) and its constants, listed for the shader test (`moss::SHADER_CONSTANTS`).
- `Climate.moss` (0 to 1, default 0); `sf_surface::view::fill_moss` gives a cell's byte, blended over borders. Nothing calls it yet.
- `CoverChannel::Moss`, arrays of `CoverChannel::COUNT`; `ground_share`; `DrawnLook` (a tiling picture with heights made from noise, for a game with no moss picture). `pack` adds slices 4 and 5 only with a moss look; the host does not read `drawn` yet, and `mw_weather::cover::active_layers` picks no moss.
- No climate of the game or of a level names `moss`.

## Changed against the spec
- The patch noise multiplies the amount instead of being added: added, a high patch would grow moss in a dry place.

## Nobody has seen
All of it. No shader, no GPU run, no cost.

## Next: slice 2, decided from reading the code, not tried
1. **Cells.** Binding 44 to `texture_2d_array`, two layers (`cells.rs`: `CellWrite.layer`, `cells_image`; vendored `surface_weather.rs` layout; `layer.wesl` `surface_cells_at`, `surface_cell_load`, `surface_raise_amounts` and callers). Climate values: `WeatherRecords.0.climate_record(c).moss`. Switching moss on or off must force a full rewrite.
2. **Slots after 26:** look (1 / tiling, ground share, contrast), look origin (x, y, z), patch origin (x, y, z, 1 / tile), numbers (amount, threshold, side share, leaf gain), shade direction. All zero while off. Tile = `MOSS_PATCH_CELLS` x `patch_m`; keep the patch origin modulo `MOSS_AGE_SCALE`, so the age noise does not jump when the origin shifts.
3. **Shade direction** from `sf_sky` `Orbit` (`north_heading_deg`, `latitude_deg`): no tunable.
4. **What may grow it: mark what stands still,** not what moves (the spec says the reverse): a forgotten mark then leaves a wall bare instead of a door green. `MeshFlags` bit 25 and a component beside `TerrainBlendReceiver`, set in `lod_live.rs` `spawn_levels` (`blend.is_some()` means static; buckets too), `residency.rs` ranges, `sf_rockgen_bevy/src/spawner.rs`, and fixed objects in `sf_level_bevy/src/place.rs` (not the dynamic branch, not doors). Tree impostors must not take it, `proxy.wesl` may.
5. **Overhead:** one four-texel read of the near shelter map for `open` and `leaves`. `surface_exposure` mixes the two, so it cannot be used as it is.
6. `FLAG_MOSS` = 32. The early return in `apply_surface_layer` covers the off case.

Then slice 3 (scene). Cells are 32 m and blended, so dry stones must stand clear of the border; `level/*` climates are in `weather/level-climates.ron`. Newest example: `level-foot-shapes`.

## Lines for the lists
- ROADMAP: moss, slice 1 of 4 done; the shader is next.
- Bugs: none found.
- Open with the owner: `docs/reviews/sheet-moss-2026-12-25.html` (how much; on houses too?).

## For the laptop
Nothing to run.
