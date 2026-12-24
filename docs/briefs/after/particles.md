# After particles: rain, smoke and fire on the GPU system

State: **row 1 built, off** (`mw.particles.gpu`). Rows 2, 3 and 4 not begun. CI never ran on this branch; nobody has seen it; no milliseconds.

## Works
- `StandingFx` (`sf_fx`, `sf_fx_bevy/src/standing.rs`): burns at its entity, rests far away, unseen or over budget; up to 16 equal emitters
  within `fx.share_m` share an instance. Counted on llvmpipe: 100 equal torches in view, 9 instances, nothing written in 100 idle frames.
- `mw_assets/src/gpu_particles.rs`: a model's emitter as an effect; the switch moves all emitters live, both ways. What cannot be said
  (`Refusal`) or is steered by an actor's animation stays on the CPU.

Try in the game: a place with torches or a chimney, console `mw.particles.gpu true|false`; `mw.particles.gpu_distance_m`, `fx.share_m 0`.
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
1. Row 4 first, small: the synthetic scene (made-up torches, a chimney, a fire; switch `mw.particles.gpu` on the panel), so the owner can
   compare. Pattern: `mw_exterior_bevy/src/level/effects.rs`, scene `level-particles`.
2. Row 2: soft edge against geometry (needs the depth prepass in hanabi's render stage: check what it binds), light from lamps
   (`light` in `sf_fx_bevy/src/pool.rs` knows sun, moon, sky), wind (`EmitterDef.wind` + `drag` exist; the converter sets 0), effect files.
   Read shipped games first; no sources opened yet.
3. Row 3: is anything gained by moving the drops of `sf_precip_bevy`; then splashes, drips, mist from its strength, wind and shelter map.

## Lines to add
- ROADMAP: `[~]` Morrowind's emitters on the GPU particles built, headless, off (`mw.particles.gpu`); awaiting a scene and the owner's look.
- CHANGELOG: Particle effects can stand and burn on; the models' flames and smoke can run on the graphics card (`mw.particles.gpu`, off).
- DECISIONS: Equal standing emitters share one hanabi instance by seats, instead of a higher `fx.max_instances`.
