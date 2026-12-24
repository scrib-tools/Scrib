# Particle effects from text files (CHAIN-2b)

Slices 2-6 built, off. (D) = the agents' choice, owner to confirm. `H/` = `bevy_hanabi-0.20.0/src/`, `W/` =
`sf_water_fx_bevy/src/`, `R/` = `mw_rpg_bevy/src/cast/`. Presentation only.

## Reuse check
- **bevy_hanabi**: kept (owner). Its RON loader (`H/asset.rs:1105`) takes any registered modifier, but expressions are numbered
  (`"#1"`) and modifiers full type paths (`examples/effects/init/*.effect`): not for hands.
- **bevy_sprinkles** 0.4 (github.com/doceazedo/sprinkles `e3efa41`): a second GPU runtime, no froxel fog. **bevy_enoki**: sprites. **bevy_firework**: CPU (READMEs).

## Industry comparison
- OpenMW: ids on the magic effect (cast, bolt, hit, area; `mwmechanics/spellcasting.cpp:66,443,521`, `mwworld/projectilemanager.cpp:153`).
- Source: surface type to effect (source-sdk-2013 `fx_impact.cpp:219`).
- Godot: shape, velocity, damping, scale (`particle_process_material.h:51-91`).

## File
(D) Own RON, record kind `sf.fx.effect` (readable, patchable), a file each in `records/fx/` (`sf_mods/src/adapter.rs:149`).
```ron
[define(kind: "sf.fx.effect", id: "ember_puff", value: (max_distance_m: 60, emitters: [(
  spawn: Burst(40), // Rate(per_s) | PerMetre(n)
  shape: Cone(radius: 0.1, angle_deg: 35), // Point | Sphere(radius: r) | Disc(radius: r) | Box(half: (x, y, z)); +Y = dir
  speed: (1.0, 4.0) /* below 0: backwards */, life_s: (0.4, 0.9), gravity: 0.3, drag: 1.5, wind: 0.0,
  size_m: [(0.0, 0.06), (1.0, 0.0)], // (life 0-1, value), up to 4 keys
  color: [(0.0, (1.0, 0.8, 0.4, 1.0)), (1.0, (0.9, 0.2, 0.0, 0.0))], // linear
  blend: Add, // Blend
  light: Glow(nits: 600, on_screen: 1.0), // Lit; emitters.md
  facing: Velocity, stretch_s: 0.02, // Camera
  texture: None, capacity: 64, inherit_tint: true, inherit_size: true,
)]))]
```
- Also: shape `Aimed(half, tilt_deg: (a, b), turn_deg: (a, b))`; `pull: (x, y, z)`, m/s² in the emitter's axes; `grow_s`, `fade_s`; `start_deg: (a, b)`,
  `spin_deg_s`; `clings: true` (goes with the emitter). `color` takes up to 8 keys.
- A wrong record is an error at its line, the rest apply (`sf_mods/src/native.rs:14`). `EffectDef::check`
  refuses NaN, negatives (gravity apart: smoke rises), no emitters, > 4 keys, capacity > 4096: `error!`, skipped. A bad reload keeps the last good one.
- Numbers are effect properties; only blend, facing, texture or not, and capacity class (64, 512, 4096) pick an `EffectAsset`: a
  new file rarely compiles a shader. `texture` = an asset server path. `soft_m`: metres over which a card fades before what is solid
  (`SceneDepth`, a shader of its own).

## Crates
- `sf_fx` (Bevy-free): `EffectDef`, `Emission::tick(def, amount, dt, moved_m)`, `Budget`, `Library`, `register_kinds`, `TUNABLES`. `sf_fx_bevy`: `FxPlugin`, pool, shaders.
- **Shared** in `sf_render_order_bevy`: `light.rs` (`light_of`, `light_pairs`, `view_ambient`, `LightTransmittance`) and
  `particle_fog_text`, which `sf_water_fx_bevy` uses too. `Add` takes the
  transmittance only.
- `mw_fx_bevy`: `GameFxPlugin`, `FxLibrary` from the loaded records, then `LiveRecords`.

## Request
```rust
enum FxRequest { Play(PlayFx), Stop(FxKey) } // the one Message; FxKey(u64), the caller's
struct PlayFx { effect: RecordId, at: FxPlace, dir: Vec3, tint: Vec3, size: f32, key: Option<FxKey> }
enum FxPlace { World(WorldPos), Follow { entity: Entity, offset: Vec3 } }
```
`sf_fx`, feature `bevy`: who asks needs only that (no hanabi).
Emission stops on `Stop` or with the followed entity; particles live on. A key asked again stops what it named. One queue keeps a
frame's order. `Rate` or `PerMetre` at `World` without a key: refused, logged. `size` scales cards, shape and speeds.

## Running
- **Origin shift** breaks hanabi's `Global` space. So `Local`: particles count from a still anchor, the entity stands at the emitter's
  current place (hanabi sorts by it) and the shader takes the difference off. Past `fx.anchor_reach_m`: a new anchor, new instance.
- Only the eye's worldspace.
- **Spawning**: spawner inactive; we write `spawn_count` after `EffectSystems::TickSpawners` (`H/spawn.rs:662`), only once
  `CompiledParticleEffect::is_ready`. A shader's first burst waits for the drawing pipeline too (`ready.rs`).
- **Pool** per asset and texture: idle = hidden, reused once its particles are dead. A new fog volume: new instances, particles lost.
- Off screen it simulates on, undrawn (`Aabb`). `DrawBand::Sorted`. Beyond `max_distance_m`: never starts.
- **Over budget** the lowest `size / distance` goes at once, then the oldest.
- **Reload**: what runs takes new numbers; another asset: a new instance.

- **Standing** (`standing.rs`): component `StandingFx { effect: Record(id) | Made(Arc), offset, turn }`. hanabi batches only the dispatch of
  instances of one asset; each still costs extraction and a draw. So one instance serves up to 16 equal emitters in a cube of
  `fx.share_m`: a seat each (place, size, turn, three masks), births go round the seats by `particle_counter`. Hidden: `WhenVisible`, frozen.
  New on a seat: `steady()` births with an age, the life weighted by its length. Gone: its mask bit, the particles die.
  Gets what plays leave of the budget.

Tunables (`Group::Effects`, Live, `Guess`): `fx.enabled` false (master; the level sets it), `fx.amount` 1, `fx.distance_scale` 1,
`fx.max_instances` 64, `fx.max_particles` 20000, `fx.anchor_reach_m` 500, `fx.sky_fill` 0.25, `fx.share_m` 12.

## Who asks
Kinds in `sf_fx`; no own record = id `default`.
- **`sf.fx.spell`** (built, `R/fx.rs`), id = magic effect key as in `projectiles.ron`: `cast`, `trail`, `burst`, `hit`; per field own,
  else default; `"none"` = nothing. Tint = its colour. (D) Cast also on a fizzle, not a refusal: OpenMW plays it before the roll
  (`character.cpp:1590`, roll `spellcasting.cpp:343`). (D) Struck body: burst and hit; OpenMW: hit alone without an area
  (`:51`). Hit: `Applied.class` cast, power, item.
- **`sf.combat.hit_feel`** (built, `mw_player_bevy/src/hit_feel.rs`): row per class, tier, material; `vfx` = effect id. From
  `HitLanded`, feel on or off. Guard: its weapon's type; creature: blood type.
- **`sf.fx.surface`** (built, `sf_combat_bevy/src/swing_world.rs`), id = surface name (`SurfaceNames`): `hit`. A ray a tick, body axis to
  tip; once a swing, none after a body. Baked statics, terrain: `default` (unnamed). A breakable: by
  its material's name (`BlowLanded`), and not as a wall as well.
- **`sf.fx.water`** (built, `mw_environment_bevy/src/water_fx.rs`), id `default`: `splash: [(from_j, effect)]`, `max_size`; ½mv², highest
  step. Size `(E/from_j)^¼`: the hollow costs π/4·ρgR⁴. Things: `EnteredWater`, once per floater, all its mass; people:
  the dry-to-wet edge, the last dry fall. Speed: the lesser of its own and that against the surface.

## Rain on the ground (points 1 to 5 and `Amount` built 2026-12-24, in no file yet; 6 and 7 to do)

**Do the falling drops move to hanabi? No.** They are closed-form in the vertex shader (`sf_precip_bevy/src/shaders/precip.wesl`): no memory, no
compute pass, no birth or death, and they already read the occlusion map. hanabi would add an init and an update pass to draw the same.
**Splashes, drips and mist do go on `sf_fx`**: their look belongs in a file. An earlier handoff doubted that a birth can read the map. It can: hanabi
0.20.0 gives all passes the effect's pictures (depth ones only on paper: point 2) ([changelog](https://github.com/djeedai/bevy_hanabi/blob/v0.20.0/CHANGELOG.md), "from all
passes", `SlotDimension::DepthD2`; bound for compute in its `src/render/property.rs`). Read in its source, not run yet.

**How others do it** (code opened 2026-12-24): Source SDK 2013 moves drops on the processor, traces a share (20 %) of those that end and puts at most 20 water
ripples in its queue ([c_effects.cpp](https://github.com/ValveSoftware/source-sdk-2013/blob/master/src/game/client/c_effects.cpp)). Skyrim Community Shaders draws splashes and
rings into the wet surface itself, a hashed grid with a time step per cell
([WetnessEffects.hlsli](https://github.com/doodlum/skyrim-community-shaders/blob/dev/features/Wetness%20Effects/Shaders/WetnessEffects/WetnessEffects.hlsli)); our puddles have such rings. OpenMW
hides rain under roofs with a depth map from above, 256 texels ([precipitationocclusion.cpp](https://github.com/OpenMW/openmw/blob/master/apps/openmw/mwrender/precipitationocclusion.cpp)).
Tatarchuk 2006, Lagarde 2012 and fxguide on Remember Me could not be opened from the cloud (hosts blocked): not cited.

1. **`Shape::Landing { half_m, on: Ground | Water | Edge | UnderEdge, angle_deg }`** in `sf_fx`: born where what falls from the sky lands, within `half_m` of the place, leaving
   along the surface's normal. As many at each distance from the place (radius = `half_m` x random), so that most are near the eye.
2. **The resource `Landing`** (`sf_render_order_bevy/src/landing.rs`): the map, its matrix, the water's height, written by `sf_precip_bevy`. So `sf_fx_bevy` knows no rain, and
   `sf_precip_bevy` no hanabi. hanabi 0.20's `DepthD2` slot writes invalid WGSL (`texture_depth_2d<f32>`, `H/lib.rs:855`): the map is copied into an `Rg16Float` picture, once
   a redraw and only while such an effect runs; the depth in two halves, since one half float is 8 cm wrong over 160 m. The matrix goes to the anchor's space with `WindOrigin`.
3. **Birth** (`Variant::lands`, `Lands`: four more properties, `shaders/landing_init.wgsl`): a random texel in the map's plane, its depth back to a place; normal and height
   from the neighbour texels nearer in height. None within 0.5 m on an axis (a leaf, a twig): nothing is born. `Water`: the ray meets the floor first. `Edge`: up to
   24 tries for a texel with a neighbour over 0.5 m lower; a drip's life ends where it meets that ground (drag left out). `UnderEdge`: the ground there, for its splash.
   Found nothing: dead before it is drawn.
4. **The map lags a frame** (simulated before the shadow pass draws): no births until matrix and origin were the same for two frames (`HeldMap`).
5. **Bodies that move leave the map**: it is redrawn every 6 m, so splashes would stand in the air where somebody was. Skinned meshes by themselves; what a body wears or
   holds, loose items and debris by `NoPrecipOcclusion` (`mw_exterior_bevy/src/shelter_casters.rs`). Doors and arrows in flight stay in it until the next redraw.
6. **How much:** `FxRequest::Amount(FxKey, f32)` (built), times a running stream's births (`Emission::tick` takes an amount already). `sf_weather_bevy/src/fx.rs` plays the effects a
   precipitation kind names, following the eye, by that kind's intensity: `PrecipKind` gets `effects: [(effect, from, full)]` in place of its unused `splash`. Only while `Precip::enabled`
   (roofless interiors, under water: none), behind `weather.precip.landing` (off) and `fx.enabled`.
7. **Files:** `rain_splash`, `rain_water`, `rain_drip` with `rain_drip_splash`, `rain_mist` (wide `Lit` cards, `soft_m`, wind, from heavy rain on). Snow and ash name none.
8. **Tests on llvmpipe:** a box over a floor, a made-up map: births on the box's top and round it, none under it; drips only at its rim; none while the map is new or empty.

## Slices and tests
2. **Files, pool, game**: built; tests in the three crates (llvmpipe too).
3-5. **Spells**, **hits**, **splashes**: built; `R/fx_tests.rs`, `tests_{hit,surface}_fx.rs`, `water_fx_tests.rs`.
7. **Standing**: built (`standing_tests.rs`). A model's emitters as `EffectDef`: built, `mw_assets/src/gpu_particles.rs`, off (`mw.particles.gpu`).
6. **Level** `particles`: built, a stand per loaded effect; `level/effects_tests.rs`. Left: look, cost.
