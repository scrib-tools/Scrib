# After particles: Morrowind's emitters on the GPU system (row 1)

State: **the framework half is built, the Morrowind half is not.** Nothing in the game changed: no switch exists yet, every model's
emitter still runs on the CPU. CI never ran; no look, no milliseconds.

## Works (superfargoth, tested on llvmpipe)
- `StandingFx` (component, `sf_fx`, feature `bevy`): burns at its entity, rests far away, unseen or over budget, is born burning when it
  comes into view, goes with its entity at once. Up to 16 equal emitters within `fx.share_m` (12 m, Guess) share a hanabi instance.
- The format gained `Aimed` (box, tilt, turn), `pull`, `grow_s`, `fade_s`, `start_deg`, `spin_deg_s`, `clings`, 8 colour keys.
- Counted: 100 equal torches in view, 9 instances, no component written in 100 idle frames; 50 behind the eye, 0 simulated; 50 far, no
  instance.

Try: `VK_ICD_FILENAMES=<any adapter> cargo test -p sf_fx_bevy --lib -- standing_tests --include-ignored --test-threads=1 --nocapture`.

## Next: the adapter, in `mw_assets` (new dependency `sf_fx`, feature `bevy`)
1. `convert(system, material, controllers) -> Result<EffectDef, Refusal>`, by plain functions:
   - `Rate(birth_rate)`, `capacity: max_particles`; life `(lifespan, lifespan + variation)`; speed `± variation`, not below 0.
   - `Aimed`: half = box / 2 × emitter scale; tilt = declination ± variation, turn = planar ± variation (same handedness as `coords`).
   - `pull` = the sum of the planar gravities turned into the emitter's axes (they act in the particle node's); `size_m` = 2 × radius.
   - `GrowFade` to `grow_s`, `fade_s`; `Rotation` to `start_deg (0, 360)` and `spin_deg_s`; `local_space` to `clings`.
   - Colour: keys (or `initial_color`) × the material's linear base colour. The original stores key colours as they are.
   - Flame with class terms `(scale, weight)`: `Glow(nits: scale × weight, on_screen: scale × (1 - weight))`; unlit: `Glow(0, 1)`; else `Lit`.
   - Seat: `offset`, `turn` = the emitter's rest transform in the node; the node's scale is the size.
2. Refusals, one test each: window (`!emits_throughout`), `EmitFrom::Nodes`, spherical gravity, `animated_emitter`, over 8 colour keys,
   an animated material (`Controller` on it), a texture without a path, a blend that is neither, mirrored; a host with a gate or `LiveEmitter`.
3. Switch `mw.particles.gpu` (off), distance `mw.particles.gpu_distance_m`; both in `mw_assets::TUNABLES`. `start_particles` picks the path
   per system and spawns one child either way. On a flip, or when `emitters::generation()` moves with it on: despawn those children, take
   `ParticlesStarted` off. Only if the resource `StandingFxRuns` is there. An actor's `ParticleRange` becomes its `max_distance_m`.
4. Tests against `Simulation`: number alive, life, extent; the switch both ways.

## Differences to expect
Smoke is lit by sun, moon and sky only (the CPU path adds lamps). Particles of one instance are not sorted among themselves. One
instance is one depth among glass and water: `fx.share_m` 0 is the other arm.

## Lines to add
- ROADMAP: `[~]` standing effects share instances (framework built); Morrowind's emitters on them: open.
- CHANGELOG: Particle effects can stand and burn on (`StandingFx`); not used by the game yet.
- DECISIONS: Equal standing emitters share one hanabi instance by seats, instead of a higher `fx.max_instances`.
