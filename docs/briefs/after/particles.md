# After particles: rain, smoke and fire on the GPU system

State (2026-12-24 21:20 Bangkok): **row 1 built, off** (`mw.particles.gpu`); **row 2 half**: soft edges and lamp light in the engine, one new smoke
file; no modern flame. **Row 4 half**: no rain in the scene. **Row 3 not begun.** CI and `cargo hakari` never ran on this branch; nobody has seen it; no
milliseconds.

## Works
- `StandingFx` (`sf_fx`, `sf_fx_bevy/src/standing.rs`): burns at its entity, rests far away, unseen or over budget; up to 16 equal emitters
  within `fx.share_m` share an instance. Counted on llvmpipe: 100 equal torches in view, 9 instances, nothing written in 100 idle frames.
- `mw_assets/src/gpu_particles.rs`: a model's emitter as an effect; the switch moves all emitters live, both ways. What cannot be said
  (`Refusal`) or is steered by an actor's animation stays on the CPU.
- Soft edges: `soft_m` in an effect file (`SceneDepth`, `sf_render_order_bevy/src/scene_depth.rs`, copied only while something soft runs).
  `Lit` particles take the point lights near them (`lamp_light`). Both proven on llvmpipe. `records/fx/smoke_column.ron` uses both, and the wind.
- Scene `level-fire` (FX-2): made-up emitters played as a model's own, the switch on the panel, no game data needed for the fires. Any level
  can say `standing: [...]`; a loaded effect stands there by its name (needs `fx.enabled`).

Try: `bevyrrowind scene level-fire`, Insert, "On the graphics card". In the game: a place with torches or a chimney, console `mw.particles.gpu true|false`; `mw.particles.gpu_distance_m`, `fx.share_m 0`.
`fx.enabled` is not needed. Budget: `fx.max_instances` 64, `fx.max_particles` 20000.
Tests: `cargo test -p mw_assets --lib gpu_particles`; `cargo test -p sf_fx_bevy --lib standing_tests -- --include-ignored --test-threads=1`
(needs a Vulkan adapter; Linux: package `mesa-vulkan-drivers`).

## Look at first
- How many real emitters are refused, and why: run with `RUST_LOG=mw_assets=debug`, lines "stays on the CPU". Never counted: no install here.
- Whether the texture shows on the cards, and the same way up as on the CPU path: only tested by its path.

## Differences to expect
Lamps on smoke are summed without the CPU path's cap at "fully lit": right over a strong lamp it may be too bright. Particles of one instance are not sorted among themselves. One
instance is one depth among glass and water. A flame that turns does not turn its `clings` particles.

## Next
1. **Row 3, rain** (named first by the owner). Read in code: the drops of `sf_precip_bevy` are closed-form in the vertex shader (no simulation, no CPU per
   drop) and read the occlusion map there. hanabi moving them would add memory and a compute pass; the sources are still to be read and cited.
   Splashes "on `sf_fx`": hanabi's pictures come in when it draws; check whether its births can read one. If not, a birth cannot ask that map
   where the ground or roof is, and splashes, drips (a spot whose neighbour in the map is much lower) and mist are better closed-form cards
   in `sf_precip_bevy`, strength and wind from `Precip`, mist with `SceneDepth`. That departs from the order: say so in the spec.
2. Rain on `level-fire`, drizzle to storm on the panel.
3. Rest of row 2: read shipped games first (no source opened yet); a flame file with its emitter class by name (`emitters.md`); a record that says which
   model emitter gets which effect; `soft_m` and wind for the converted ones (both 0 now).

## Lines to add
- ROADMAP: `[~]` Morrowind's emitters on the GPU particles built, headless, off (`mw.particles.gpu`); awaiting a scene and the owner's look.
- visual-checks: FX-2 is in (scene `level-fire`), awaiting owner.
- CHANGELOG: Smoke fades before walls and is lit by lamps (effect files, off with `fx.enabled`). Particle effects can stand and burn on; the models' flames and smoke can run on the graphics card (`mw.particles.gpu`, off).
- DECISIONS: Equal standing emitters share one hanabi instance by seats, instead of a higher `fx.max_instances`.
