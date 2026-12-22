# Particle effects from text files (CHAIN-2b)

Design 2026-12-22; built: slice 2, in no game yet. (D) = decided by the agents, owner to confirm. `H/` = `bevy_hanabi-0.20.0/src/`, `W/` =
`sf_water_fx_bevy/src/`, `R/` = `mw_rpg_bevy/src/cast/`. Presentation only: gameplay never
reads it; clients play it from events.

## Reuse check
- **bevy_hanabi**: kept (owner). Its RON loader (`H/asset.rs:1105`) takes any registered modifier, but expressions are numbered
  (`"#1"`) and modifiers full type paths (`examples/effects/init/*.effect`): not for hands.
- **bevy_sprinkles** 0.4 (0.20, MIT/Apache, GPU, RON; github.com/doceazedo/sprinkles `e3efa41`): a second GPU runtime, no
  froxel fog. **bevy_enoki**: sprites. **bevy_firework**: CPU (READMEs).

## Industry comparison
- OpenMW: ids on the magic effect (cast, bolt, hit, area; `mwmechanics/spellcasting.cpp:66,443,521`, `mwworld/projectilemanager.cpp:153`).
- Source: surface type to effect (source-sdk-2013 `fx_impact.cpp:219`).
- Godot: shape, velocity, damping, scale (`particle_process_material.h:51-91`). Ours: all three.

## File
(D) Own RON, record kind `sf.fx.effect` (readable, patchable), one file each in `records/fx/` (`sf_mods/src/adapter.rs:149`).
```ron
[define(kind: "sf.fx.effect", id: "ember_puff", value: (max_distance_m: 60, emitters: [(
  spawn: Burst(40), // Rate(per_s) | PerMetre(n)
  shape: Cone(radius: 0.1, angle_deg: 35), // Point | Sphere(radius: r) | Disc(radius: r) | Box(half: (x, y, z)); +Y = dir
  speed: (1.0, 4.0), life_s: (0.4, 0.9), gravity: 0.3, drag: 1.5, wind: 0.0,
  size_m: [(0.0, 0.06), (1.0, 0.0)], // (life 0-1, value), up to 4 keys
  color: [(0.0, (1.0, 0.8, 0.4, 1.0)), (1.0, (0.9, 0.2, 0.0, 0.0))], // linear
  blend: Add, // Blend
  light: Glow(nits: 600, on_screen: 1.0), // Lit; emitters.md
  facing: Velocity, stretch_s: 0.02, // Camera
  texture: None, capacity: 64, inherit_tint: true, inherit_size: true,
)]))]
```
- `deny_unknown_fields`: a wrong record is an error at its line, the rest applies (`sf_mods/src/native.rs:14`). `EffectDef::check`
  refuses NaN, negatives (gravity apart: smoke rises), no emitters, > 4 keys, capacity > 4096: `error!`, skipped. A faulty reload keeps the last good one.
- Numbers are effect properties; only blend, facing, texture or not, and capacity class (64, 512, 4096) pick an `EffectAsset`: a
  new file rarely compiles a shader. `texture` = an asset server path. Round soft edge, no depth fade (D: only if a look asks).

## Crates
- `sf_fx` (Bevy-free): `EffectDef`, `Emission::tick(def, amount, dt, moved_m)`, `Budget`, `Library`, `register_kinds`, `TUNABLES`. `sf_fx_bevy`: `FxPlugin`, pool, shaders.
- **Shared** in `sf_render_order_bevy`: `light.rs` (`light_of`, `light_pairs`, `view_ambient`, `LightTransmittance`) and
  `particle_fog_text`, which `sf_water_fx_bevy` uses too. `Add` takes the
  transmittance only.
- Game: `register_kinds` twice in `mw_mods/src/lib.rs`; `CATALOG`; `FxLibrary` refilled from `MwStats.db`, `LiveRecords`.

## Request
```rust
#[derive(Message)] struct PlayFx { effect: RecordId, at: FxPlace, dir: Vec3, tint: Vec3, size: f32, key: Option<FxKey> }
enum FxPlace { World(WorldPos), Follow { entity: Entity, offset: Vec3 } }
#[derive(Message)] struct StopFx(FxKey); // u64, the caller's
```
Emission stops on `StopFx` or with the followed entity; particles live on. A key asked for again stops what it named. A frame's plays
come before its stops. `Rate` or `PerMetre` at `World` without a key: refused, logged. `size` scales cards, shape and speeds.

## Running
- **Origin shift** breaks hanabi's `Global` space. So `Local`: particles count from a still anchor, the entity stands at the emitter's
  current place (hanabi sorts by it) and the shader takes the difference off. Past `fx.anchor_reach_m`: a new anchor, new instance.
- Only the eye's worldspace.
- **Spawning**: spawner inactive; we write `spawn_count` after `EffectSystems::TickSpawners` (`H/spawn.rs:662`), only once
  `CompiledParticleEffect::is_ready`. A shader's first burst waits for the drawing pipeline too (`ready.rs`).
- **Pool** per asset and texture: idle = hidden, reused once its particles are dead. A new fog volume: new instances, particles lost.
- Off screen it simulates on, undrawn (`Aabb`). `DrawBand::Sorted`. Beyond `max_distance_m`: never starts.
- **Over budget** the lowest `size / distance` goes at once, then the oldest.
- **Reload**: what runs takes new numbers; another asset: a new instance, the old one drains.

Tunables (`Group::Effects`, Live, `Guess`): `fx.enabled` false (master; the level sets it), `fx.amount` 1, `fx.distance_scale` 1,
`fx.max_instances` 64, `fx.max_particles` 20000, `fx.anchor_reach_m` 500, `fx.sky_fill` 0.25.

## Who asks
Kinds in `sf_fx`; no own record = id `default`.
- **`sf.fx.spell`**, id = effect key as in `projectiles.ron` (D: `MGEF` stays untouched): `cast`, `trail`, `burst`, `hit`. New
  `R/fx.rs`: cast at `R/readied.rs:256`; trail follows the look, `R/bolt_look.rs:213`; burst on `ProjectileEnded` (as `land`, `R/bolts.rs`;
  `World`, `Character` only; size `burst_m`); hit on `EffectEvent::Applied`. Tint = `presentation.colour`.
- **`FeelPatch.vfx`** (exists: `sf_combat/src/feel.rs:261`; per class, tier, material) = effect id. `HitFeelCue`
  (`sf_combat_bevy/src/feel.rs:97`), read in `mw_player_bevy/src/hit_feel.rs:144`.
- **`sf.fx.surface`**, id = surface name: `hit`. Later, nothing assigns a `SurfaceId`.
- **`sf.fx.water`**: `splash: [(min_j, effect)]`, ½mv². `EnteredWater` (`sf_buoyancy_bevy/src/lib.rs:256`); people: dry-to-wet edge of
  `person` (`mw_environment_bevy/src/reactive_bodies.rs:36`), new `water_fx.rs`.

## Slices and tests
2. **Files, pool**: built; `sf_fx/src/tests.rs`, `sf_fx_bevy/src/app_tests.rs` (real renderer, on llvmpipe too).
3. **Spells** (after C8c): `cast_trail_burst_ask_once`, `own_record_then_default`, `expired_flight_bursts_nothing`.
4. **Hits**: `feel_row_picks_the_effect`, `guard_uses_its_material`. Along attacker to defender.
5. **Splashes**: `one_splash_per_entry`, `harder_is_bigger`.
6. **Level** `particles`: a stand per effect, switch `fx.enabled`; `every_shipped_effect_is_on_a_stand`.
