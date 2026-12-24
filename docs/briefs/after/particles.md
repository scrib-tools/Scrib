# After particles: rain, smoke and fire on the GPU system

State (2026-12-25 00:30 Bangkok): **row 1 built, off** (`mw.particles.gpu`); **row 2 half**: soft edges and lamp light in the engine, one new smoke
file; no modern flame. **Row 3**: births where rain lands, and bodies out of the rain's map, are built; who plays them and the files are not, so nothing shows in the game. **Row 4 half**: no rain in the scene. CI and `cargo hakari`
never ran on this branch (a dev-dependency came in: `sf_precip_bevy` for `sf_fx_bevy`'s tests); nobody has seen it; no milliseconds. Merges clean with main 01880ee3e.

## Works (how: wiki particles.md)
`StandingFx`, the models' emitters on the GPU, soft edges, lamp light, `shape: Landing(..)`, `FxRequest::Amount`; scene `level-fire` (FX-2). Out of the rain's map: skinned meshes, a body's
rigid parts, loose items, debris (headless tests only).

Try: `bevyrrowind scene level-fire`, Insert, "On the graphics card". In the game: a place with torches or a chimney, console `mw.particles.gpu true|false`; `mw.particles.gpu_distance_m`, `fx.share_m 0`.
`fx.enabled` is not needed. Budget: `fx.max_instances` 64, `fx.max_particles` 20000.
Tests: `cargo test -p mw_assets --lib gpu_particles`; `cargo test -p sf_fx_bevy --lib -- --include-ignored --test-threads=1`
(needs a Vulkan adapter; Linux: package `mesa-vulkan-drivers`).

## Look at first
- How many real emitters are refused, and why: run with `RUST_LOG=mw_assets=debug`, lines "stays on the CPU". Never counted: no install here.

## Next
1. **Row 3, points 6 and 7** (spec particles.md "Rain on the ground"; 5 is built, `shelter_casters.rs`). No code yet; worked out from the source:
   - `PrecipKind.effects: Vec<(RecordId, f32, f32)>` for `splash` (nobody sets or reads it). An old `define` that says `splash` loads, serde drops it; an old
     *patch* of it would fail whole (`sf_records/src/kinds.rs` checks each path): decide, test it.
   - New system in `sf_weather_bevy`, **after `PrecipSystems`**: before it `Precip::enabled` is still on under water (`weather_site` sets it, `precip_water` takes it away, each frame).
     Kinds and intensities: `CurrentWeather.frame.precip`, not `Precip.slots`. Eye: `sf_view_bevy::GameView`, the active one, as the pool's `eye`.
   - One instance per effect, not per kind: add the intensities of the kinds that name it, `from` and `full` their mean by intensity, so a crossfade has no dip.
   - Ask again (`Play` under the same key ends the old one) when the eye, its topmost parent (a worldspace is one root: no need of `sf_world_bevy`),
     `WeatherRecords` or `fx.enabled` changed: the pool drops all on each. `fx.enabled` from `Tunables`, as `drawn` in `mw_environment_bevy/src/water_fx.rs`.
   - No other caller sets an `FxKey` yet: hash a prefix and the effect id. Rain cut by the budget does not come back by itself: a known limit.
   - The files' home: `effects` in the patch of `mw_precip/rain` in `base/weather/extra-presets.ron` (the kinds are made in `mw_weather`; blight and ash are others).
2. Rain on `level-fire`, drizzle to storm on the panel: `RainyLevel` makes it fall in a level, `force_everywhere` picks the weather (both in `level/street_life.rs`).
3. Rest of row 2: read shipped games first (no source opened yet); a flame file with its emitter class by name (`emitters.md`); a record that says which
   model emitter gets which effect; `soft_m` and wind for the converted ones (both 0 now).

## Lines to add
- ROADMAP: `[~]` Morrowind's emitters on the GPU particles built, headless, off (`mw.particles.gpu`); awaiting a scene and the owner's look.
- visual-checks: FX-2 is in (scene `level-fire`), awaiting owner.
- CHANGELOG: Smoke fades before walls and is lit by lamps (effect files, off with `fx.enabled`). Particle effects can stand and burn on; the models' flames and smoke can run on the graphics card (`mw.particles.gpu`, off).
- DECISIONS: Rain's splashes and drips are born on the GPU from the rain's own shelter map, copied into a plain picture (hanabi's depth slot is broken).
- DECISIONS: Equal standing emitters share one hanabi instance by seats, instead of a higher `fx.max_instances`.
