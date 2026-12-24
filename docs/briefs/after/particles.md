# After particles: rain, smoke and fire on the GPU system

State: **row 1 built, off** (`mw.particles.gpu`); **row 4 begun**: the scene has torches, a chimney and a fire, no rain and no modern fire yet. Rows 2 and 3
not begun. CI and `cargo hakari` never ran on this branch; nobody has seen it; no milliseconds.

## Works
- `StandingFx` (`sf_fx`, `sf_fx_bevy/src/standing.rs`): burns at its entity, rests far away, unseen or over budget; up to 16 equal emitters
  within `fx.share_m` share an instance. Counted on llvmpipe: 100 equal torches in view, 9 instances, nothing written in 100 idle frames.
- `mw_assets/src/gpu_particles.rs`: a model's emitter as an effect; the switch moves all emitters live, both ways. What cannot be said
  (`Refusal`) or is steered by an actor's animation stays on the CPU.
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
Smoke is lit by sun, moon and sky only (the CPU path adds lamps). Particles of one instance are not sorted among themselves. One
instance is one depth among glass and water. A flame that turns does not turn its `clings` particles.

## Next
1. Row 2, on `level-fire` (put each new effect beside its old one in `fire-lab.ron`, without `as_model`):
   - Lamps on smoke: `light` in `sf_fx_bevy/src/pool.rs` knows sun, moon, sky; add the point lights near an instance, only for `Lit` ones in view.
   - Soft edge: hanabi 0.20 binds no depth when it draws; its group 0 is the view, and pictures come in by `EffectMaterial`. Idea, not tried: a
     pass that writes the distance into an `Image` given as one more texture slot, as the fog volume is, run only while something soft is seen.
   - Wind: effect files use `wind` + `drag` already; the converter sets 0.
   - A flame that takes its emitter class (`emitters.md`) by name in the file; then a record that says which model emitter gets which effect.
   - `level-particles` shows every file on a stand and its test holds them to `fx.max_instances` 64: 48 are taken.
   Read shipped games first; no sources opened yet.
2. Rain on `level-fire`, drizzle to storm on the panel, with row 3.
3. Row 3: is anything gained by moving the drops of `sf_precip_bevy`; then splashes, drips, mist from its strength, wind and shelter map.

## Lines to add
- ROADMAP: `[~]` Morrowind's emitters on the GPU particles built, headless, off (`mw.particles.gpu`); awaiting a scene and the owner's look.
- visual-checks: FX-2 is in (scene `level-fire`), awaiting owner.
- CHANGELOG: Particle effects can stand and burn on; the models' flames and smoke can run on the graphics card (`mw.particles.gpu`, off).
- DECISIONS: Equal standing emitters share one hanabi instance by seats, instead of a higher `fx.max_instances`.
