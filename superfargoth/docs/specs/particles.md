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
- Fire (read 2026-12-24): noise-eroded cards, no picture sheet, no raymarching, no texture file; our own noise, no code taken.
  - [Unity Bonfire](https://github.com/Unity-Technologies/VisualEffectGraph-Samples/blob/bcd8004/Assets/Samples/BonFire/VFX/Shaders/BonfireFlame.shadergraph) (behaviour only): a still picture bent by noise that runs up, by the height squared, then picture × alpha through a threshold with a feather. Here `erode`.
  - [PYROLUX](https://github.com/kai777123/godot-4-free-fire-vfx/blob/2576f34/addons/pyrolux_fx/shaders/pyrolux_tongue.gdshader) (MIT): tongues without a texture, on their root, leaning with the wind, colour a pixel from heat. Here `Upright`, `lean`, `core`.
  - [Valve SpriteCard](https://github.com/ValveSoftware/source-sdk-2013/blob/20709ee/src/materialsystem/stdshaders/spritecard.cpp) (behaviour only): add over blend, cards that turn only round the vertical. Here `cover`, `Upright`.

- **Flames and smoke from a sheet** (read 2026-12-25; talks and blogs of makers are blocked in the cloud, so code only):
  - Frames blended along motion vectors: Unity [VFXCommonOutput.hlsl](https://github.com/Unity-Technologies/Graphics/blob/master/Packages/com.unity.visualeffectgraph/Shaders/VFXCommonOutput.hlsl)
    `GetFlipbookMotionVectors`: this frame moved by its way times the part gone, the next one back by the rest. Here the same.
  - Smoke lit by how much light gets through from six sides: Unity [SixWayLighting.hlsl](https://github.com/Unity-Technologies/Graphics/blob/master/Packages/com.unity.render-pipelines.core/ShaderLibrary/SixWayLighting.hlsl).
    Here four sides are in the sheet, front and back are reckoned from the cover: one page of four channels instead of two.
  - Before that: Valve's [spritecard](https://github.com/ValveSoftware/source-sdk-2013/blob/master/src/materialsystem/stdshaders/spritecard_ps2x.fxc) lays two frames over each other
    (`ANIMBLEND`), which shows both at once; `book_tests.rs` measures that difference.
  - The flame in the simulation: Mantaflow [fire.cpp](https://github.com/blender/blender/blob/main/extern/mantaflow/preprocessed/plugin/fire.cpp) (`KnProcessBurn`): a reaction falls while fuel burns, the flame is its root.

## Flames and smoke from a sheet (built 2026-12-25)
**Owner**, 2026-12-25, 11:55: "flames and smoke and so on should look realistic yes. right now it looks like shit". That fixes the design (no page of options): the noise-eaten
cards of 2026-12-24 give way to pictures of a simulated fire.
- **Reuse check.** Sheets of others: none with motion vectors and a licence we could open. [MotionFrame](https://github.com/aki-null/MotionFrame) (GPL-3.0) guesses ways from
  finished pictures; we have the fluid's own velocity, which is exact. hanabi's `FlipbookModifier` has neither ways nor sides. So: `superfargoth/tools/fluid_sheet` (Python,
  one file; what it simulates is a JSON file each) and one word in our own card shader.
- **Word** `flipbook: (columns: 8, rows: 8, per_s: 30, motion: 0.1, lit: false)` with `texture`; not with `erode`. `per_s: 0` or absent: once over its life. `motion` is printed by the tool.
- **Sheet**: linear numbers. Page 1: R light, G cover, B and A the way to the next frame. Page 2 (`lit`): light from the right, the left, above, below.
- **Colour**: `color` where the flame is weak, `core` where it is strong; `cover` times G is what it hides.
- **Lit from where the light stands**: `Lights::key` sums sun, moon and lamps to one way and its share of all light; the rest comes from all round. Only sheets with `lit` carry it.
- A card starts at a frame of its own and half of them are mirrored, so few cards in a loop of 2 s do not read as one.
- **Smaller copies** (mip levels, `levels.rs`), made as the sheet arrives, each frame halved on its own and ways and sides weighed by what is seen; read by how many
  texels a pixel covers. PNG has no levels, and a tool's plain averages would mix neighbours and slow the edges.
- **The candle** is drawn, not simulated (`kind: wick`): at that calm our grid gave a spike, and a drop that sways is what a wick's flame is.
- Left: more than one light at a time, the look and the cost.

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
- Built 2026-12-24, optional, absent = the same shader as before: `erode: (cell_m: 0.1, rise_m_s: 1.5, bend: 0.3, feather: 0.2)`, `core: (r, g, b)`,
  `cover: 0.3`; `facing: Upright, tall: 2.0, lean: 0.05`. Their numbers are particle attributes, not constants in the shader: seats of one instance
  differ in size, `core` takes light and tint, and a saved number needs no new pipeline.
- A wrong record is an error at its line, the rest apply (`sf_mods/src/native.rs:14`). `EffectDef::check`
  refuses NaN, negatives (gravity apart: smoke rises), no emitters, > 4 keys, capacity > 4096: `error!`, skipped. A bad reload keeps the last good one.
- Numbers are effect properties; only blend, facing, texture or not, a rich card or not, and capacity class (64, 512, 4096) pick an `EffectAsset`: a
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

- **Standing** (`standing.rs`): component `StandingFx { effect: Record(id) | Made(Arc), offset, turn, size }`. hanabi batches only the dispatch of
  instances of one asset; each still costs extraction and a draw. So one instance serves up to 16 equal emitters in a cube of
  `fx.share_m`: a seat each (place, size, turn, three masks), births go round the seats by `particle_counter`. Hidden: `WhenVisible`, frozen.
  New on a seat: `steady()` births with an age, the life weighted by its length. Gone: its mask bit, the particles die.
  Gets what plays leave of the budget.

Tunables (`Group::Effects`, Live, `Guess`): `fx.enabled` true (master; owner 2026-12-24), `fx.hits.enabled` true, `fx.spells` / `fx.water` / `fx.wading` / `fx.uses` `.enabled` false, `fx.amount` 1, `fx.distance_scale` 1,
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
  the dry-to-wet edge, the last dry fall. Speed: the lesser of its own and that against the surface. Its `wade`: legs that go through water
  (`sf_water_fx_bevy/src/wading.rs`, fed by `mw_environment_bevy/src/wading.rs`).

## Rain on the ground (built 2026-12-24, off; nobody has seen it)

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
6. **How much:** `FxRequest::Amount(FxKey, f32)` (built), times a running stream's births (`Emission::tick` takes an amount already). `sf_weather_bevy/src/landing.rs` plays the effects a
   precipitation kind names, following the eye, by that kind's intensity: `PrecipKind` has `effects: [(effect, from, full)]` in place of its unused `splash`. Only while `Precip::enabled`
   (roofless interiors, under water: none), behind `weather.precip.landing` (off) and `fx.enabled`.
7. **Files:** `rain_splash`, `rain_water`, `rain_drip` with `rain_drip_splash`, `rain_mist` (wide `Lit` cards, `soft_m`, wind, from heavy rain on). Snow and ash name none.
8. **Tests on llvmpipe:** a box over a floor, a made-up map: births on the box's top and round it, none under it; drips only at its rim; none while the map is new or empty.

## Slices and tests
2. **Files, pool, game**: built; tests in the three crates (llvmpipe too).
3-5. **Spells**, **hits**, **splashes**: built; `R/fx_tests.rs`, `tests_{hit,surface}_fx.rs`, `water_fx_tests.rs`.
7. **Standing**: built (`standing_tests.rs`). A model's emitters as `EffectDef`: built, `mw_assets/src/gpu_particles.rs`, off (`mw.particles.gpu`).
8. **Fire**: the words (`rich_tests.rs`), the files `torch_flame` and `campfire`, `standing` on level `fire-lab` beside the old ones: built,
   nobody has seen them. Where their numbers come from, all Guesses:
   - Torch 0.55 × 0.26 m: 4 `Upright` tongues, 8 embers (`Velocity`), 5 smoke as in `smoke_column.ron`. Campfire: 3-7 tongues 1.5 times as tall as wide.
   - Embers live 0.5-2 s and rise at 1-3 m/s; smoke 4-5.5 s, 1-1.5 m/s. sRGB, to be made linear: edge 0.85 0.16 0.02, body 1 0.5 0.08, core 1 0.9 0.55.
   - Light: the numbers of the game's emitter class `flame` (emitters.md E2: `Glow(nits: 115.2, on_screen: 0.25)`).
   - Level `particles` gives `Upright` flames no stand (`has_stand`, `level/effects.rs`): its rounds would put them out, and its budget is full.
   - Next: lamp flicker, heat haze, cloth, motion-vector sheets, six-way smoke light, model emitters mapped to these files.
6. **Level** `particles`: built, a stand per loaded effect; `level/effects_tests.rs`. Left: look, cost.

## Owner
2026-12-25, 11:55, on the flames and smoke in the game (Morrowind's flat sprites), as passed on in `docs/briefs/lanes/touch.md` (branch `claude/orders`): "flames and smoke and so on should look realistic
yes. right now it looks like shit". Nobody has judged the new ones yet: `level-fire` in the game, `cargo run -p sf_sample fire` without it.
