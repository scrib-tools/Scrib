# After particles: rain, smoke and fire on the GPU system

State (2026-12-25 00:30 Bangkok): **row 1 built, off** (`mw.particles.gpu`); **row 2 half**: soft edges and lamp light in the engine, one new smoke
file; no modern flame. **Row 3, slice A built**: births where rain lands; no file uses them yet, so nothing shows in the game. **Row 4 half**: no rain in the scene. CI and `cargo hakari`
never ran on this branch (a dev-dependency came in: `sf_precip_bevy` for `sf_fx_bevy`'s tests); nobody has seen it; no milliseconds. Merges clean with main 01880ee3e.

## Works
- `StandingFx` (`sf_fx`, `sf_fx_bevy/src/standing.rs`): burns at its entity, rests far away, unseen or over budget; up to 16 equal emitters
  within `fx.share_m` share an instance. Counted on llvmpipe: 100 equal torches in view, 9 instances, nothing written in 100 idle frames.
- `mw_assets/src/gpu_particles.rs`: a model's emitter as an effect; the switch moves all emitters live, both ways. What cannot be said
  (`Refusal`) or is steered by an actor's animation stays on the CPU.
- Soft edges: `soft_m` in an effect file (`SceneDepth`, `sf_render_order_bevy/src/scene_depth.rs`, copied only while something soft runs).
  `Lit` particles take the point lights near them (`lamp_light`). Both proven on llvmpipe. `records/fx/smoke_column.ron` uses both, and the wind.
- `shape: Landing(half_m, on: Ground | Water | Edge | UnderEdge, angle_deg)`: born where rain lands, read from its shelter map (`Landing`, `sf_render_order_bevy/src/landing.rs`).
  The map is copied only while such an effect runs. `FxRequest::Amount` scales a stream. Tested on llvmpipe, real rain on a real roof too.
- Scene `level-fire` (FX-2): made-up emitters played as a model's own, the switch on the panel, no game data needed for the fires. Any level
  can say `standing: [...]`; a loaded effect stands there by its name (needs `fx.enabled`).

Try: `bevyrrowind scene level-fire`, Insert, "On the graphics card". In the game: a place with torches or a chimney, console `mw.particles.gpu true|false`; `mw.particles.gpu_distance_m`, `fx.share_m 0`.
`fx.enabled` is not needed. Budget: `fx.max_instances` 64, `fx.max_particles` 20000.
Tests: `cargo test -p mw_assets --lib gpu_particles`; `cargo test -p sf_fx_bevy --lib -- --include-ignored --test-threads=1`
(needs a Vulkan adapter; Linux: package `mesa-vulkan-drivers`).

## Look at first
- How many real emitters are refused, and why: run with `RUST_LOG=mw_assets=debug`, lines "stays on the CPU". Never counted: no install here.
- Whether the texture shows on the cards, and the same way up as on the CPU path: only tested by its path.

## Differences to expect
Smoke right over a strong lamp may be too bright (no cap at "fully lit"). One instance is one depth among glass and water, its particles unsorted. The rest: wiki particles.md.

## Next
1. **Row 3, slice B: spec particles.md "Rain on the ground", points 5 to 7.** Moving bodies out of the map (`NoPrecipOcclusion`, beside `NoSurfaceShelter` in
   `mw_exterior_bevy/src/shelter_casters.rs`); `PrecipKind.effects` for its unused `splash` (`sf_weather/src/records.rs:815`) and who plays them, following the eye, with `Amount`
   (`sf_weather_bevy/src/fx.rs`), behind `weather.precip.landing` (off); the files `rain_splash`, `rain_water`, `rain_drip`, `rain_drip_splash`, `rain_mist`.
   Limits: `Precip::floor` is the water under the camera only; a drip's life leaves drag out; the whole instance sorts at the eye, so over other translucents.
2. Rain on `level-fire`, drizzle to storm on the panel: `RainyLevel` makes it fall in a level, `force_everywhere` picks the weather (both in `level/street_life.rs`).
3. Rest of row 2: read shipped games first (no source opened yet); a flame file with its emitter class by name (`emitters.md`); a record that says which
   model emitter gets which effect; `soft_m` and wind for the converted ones (both 0 now).

## Lines to add
- ROADMAP: `[~]` Morrowind's emitters on the GPU particles built, headless, off (`mw.particles.gpu`); awaiting a scene and the owner's look.
- visual-checks: FX-2 is in (scene `level-fire`), awaiting owner.
- CHANGELOG: Smoke fades before walls and is lit by lamps (effect files, off with `fx.enabled`). Particle effects can stand and burn on; the models' flames and smoke can run on the graphics card (`mw.particles.gpu`, off).
- DECISIONS: Rain's splashes and drips are born on the GPU from the rain's own shelter map, copied into a plain picture (hanabi's depth slot is broken).
- DECISIONS: Equal standing emitters share one hanabi instance by seats, instead of a higher `fx.max_instances`.
