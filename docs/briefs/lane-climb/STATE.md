# State of the bake rows, for the next session

Done: rows 1 to 5, and the review's point on `hostile: true` (431717c3e). Next: row 6. Nothing of rows 6 to 9 is written.
Row 6 is being built since 2026-12-23 11:50 UTC.
A row costs an agent 170k to 240k tokens: one row per fresh agent, with the hints below in its brief.
`cargo install --locked cargo-hakari --root /tmp/cargotools` takes under 2 minutes; `apt-get update` comes before the packages.

What follows is from reading the code, not tried.

## Row 6: one cache of decoded models
- Move `Decoded<T>`, its counters and `GeometryCache::get` from `mw_bake/src/nav.rs` (about :523-660) into `sf_bake`; `mw_bake/src/water.rs` uses `GeometryCache` too.
- The `Baker` can own the model cache (`RunCx::shared::<T>()`), so no step's constructor changes.
- Keep `Arc<CookedModel>` or `Arc<CookedSkinned>`: `build_l1` and `build_near` take the first already; `model_demand` takes `&Cooked`.
- `build_l1` decodes each submesh once per placement, `append` in `sf_lod/src/near.rs` too: once per node is enough, with a limit.
- The navmesh caches may hold 288 MiB, and the water has a second set. Empty the model cache after the far field and after the demand step.
- `FarBake::bake_policies` (new in row 5) decodes each cooked model once and should use the cache.

## Row 7: ground layers at 1024 first
- `mw_bake/src/world.rs` `LAYER_ARRAY_SIZE` (2048) is the subject of `terrain.layers`, so a second size is a second product and no version changes.
- The reader is `BakedTerrain::layers_capped(settings.layer_array_size, &settings.layer_cap)` (`sf_terrain/src/bake.rs` about :1348, `sf_terrain_bevy/src/lib.rs` about :1391). Check what it takes when two sizes, or only the smaller, are baked.
- `graphics_presets.ron` :190: High has `texture.max_size_px` 2048. Check the order's "High loads 1024" for ground layers before building on it.
- Row 1's stamp holds every tunable's value. If the preset decides the size, its choice must reach `Tunables` before `bake`, or be a field of the stamp.
- `LayersStep::run` reads the files of all layers before it decodes any: chunks like row 2's bound that memory.

## Row 8: what the wait is for
- Row 1's stamp is written at the end of a whole run only. A manifest saved half way needs no stamp; a bake stopped after it looks again, which is right.
- `Finishing::left` collects from the map and the water: keep that when they move.
- The report and the errors at the end of `run` read every part's result; side by side they must print in today's order.

## Open from rows 1 to 5
- Later steps that use the same texture each read it once more; authored overrides are read twice.
- `load_content` was not touched: with many loose files it may take more than the 3 s of row 1.
