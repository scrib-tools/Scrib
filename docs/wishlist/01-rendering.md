# 01 Rendering: lighting, GI, ray tracing, shadows, materials, post, upscalers, image quality

Written 2026-11-27. Sky, weather and water are in 02; far field, terrain and vegetation in 03; hair and skin on
characters also in 10. Status: `built` / `partial` / `specced` / `missing`. Evidence: `V` = seen in code this pass,
`D` = docs only. **Every web source below was read as a search summary only, so all external claims are U** (not
read in full); several are press coverage or vendor claims.

## Top of the art

- **Path tracing as the top tier.** Cyberpunk 2077 RT Overdrive: ReSTIR direct and indirect light, radiance cache,
  DLSS Ray Reconstruction, shipped 2023 ([NVIDIA GDC 2023](https://blogs.nvidia.com/blog/2023/03/22/cyberpunk-2077-path-traced-visuals-gdc/),
  [GDC 2024 session](https://www.nvidia.cn/on-demand/session/gdc24-gdc1002), U).
- **Ray-traced GI as the baseline, not an option.** AC Shadows: dynamic RT diffuse and specular GI, screen-space march
  first, BVH on miss, a simpler baked fallback ([SIGGRAPH 2025 slides](https://www.realtimerendering.com/advances/s2025/content/Advances%202025%20-%20Raytracing%20the%20world%20of%20Assassin's%20Creed%20Shadows.pdf), U);
  quarter-res RTGI 4.3 ms Series X, 5.0 ms PS5 ([press report of GDC 2025](https://wccftech.com/assassins-creed-shadows-2tb-data-baked-lighting-rt-performance-strong-xbox-series-x/), U).
  idTech 8 ships ray-traced probe GI at 60 Hz ([Sousa 2025](https://www.advances.realtimerendering.com/s2025/content/SOUSA_SIGGRAPH_2025_Final.pdf), U).
- **GTA VI (trailer 2, as shown):** RTGI with no raster fallback look, RT reflections on mirrors, glass and small water,
  SSR on large water, filtered raster shadows, strand hair, 30 fps ([secondary summaries of Digital Foundry](https://vgtimes.com/gaming-news/125777-a-graphics-breakthrough-but-locked-to-30-fps-digital-foundry-breaks-down-gta-6s-second-trailer.html), U).
- **Crimson Desert (BlackSpace):** per-pixel RT diffuse GI, RT ambient occlusion, SSR with RT fallback, lit and shadowed
  volumes, displacement or parallax surfaces ([our industry page](../wiki/industry/crimson-desert.md), U); upscaling and
  frame generation incl. FSR Redstone ray regeneration ([coverage](https://www.pcgamesn.com/crimson-desert/pc-ray-tracing-upgrade), U).
- **UE 5.7 / 5.8:** Substrate layered materials production-ready and default (5.7); MegaLights (stochastic ray-traced
  direct light, many shadowed area lights) production-ready in 5.8; Lumen Lite (probe GI, about twice as fast as
  Lumen High) in beta ([5.7 notes](https://dev.epicgames.com/documentation/unreal-engine/unreal-engine-5-7-release-notes),
  [5.8 notes](https://dev.epicgames.com/documentation/unreal-engine/unreal-engine-5-8-release-notes),
  [MegaLights talk](https://www.advances.realtimerendering.com/s2025/content/MegaLights_Stochastic_Direct_Lighting_2025.pdf), U).
- **Decima (Death Stranding 2 PC, 2026):** DLSS, FSR, XeSS plus its own PICO upscaler, reported competitive on foliage
  ([coverage](https://multiplayer.it/articoli/death-stranding-2-lanalisi-tecnica-della-versione-pc-tra-ray-tracing-e-pico.html), U).
- **Without hardware RT:** KCD2 uses software voxel GI (SVOGI) and runs well
  ([PC Gamer](https://pcgamer.com/hardware/kingdom-come-deliverance-2-is-proof-if-any-was-ever-needed-that-you-dont-need-the-latest-graphics-technology-to-have-a-great-looking-game-that-also-runs-well), U).
  Elden Ring added optional RT AO and shadows only ([patch 1.09](https://techpowerup.com/306396/elden-ring-update-1-09-brings-ray-tracing), U).
- **Upscalers and frames:** DLSS 4.5 (2nd-gen transformer, dynamic multi frame generation up to 6X, Reflex)
  ([NVIDIA CES 2026](https://blogs.nvidia.com/blog/dlss-path-tracing-g-sync-pulsar-ces-2026), U); FSR SDK: ML upscaling
  extended to RX 6000, ML frame generation RX 9000 only ([GPUOpen](https://gpuopen.com/amd-fsr-sdk/), U); XeSS 3
  multi frame generation, Intel only ([report](https://windowsforum.com/news/intel-xess-3-ships-4x-frame-generation-ahead-of-amd.445097/), U).
  FSR 3.1 is MIT ([GPUOpen](https://gpuopen.com/fidelityfx-super-resolution-3/), U).
- **Hardware features:** DXR 1.2 opacity micromaps and shader execution reordering; neural texture compression still
  early ([DirectX blog](https://devblogs.microsoft.com/directx/shader-model-6-9-retail-and-more/), U).
- **Hair:** Indiana Jones and the Great Circle ships strand hair and fur
  ([SIGGRAPH 2025](https://www.advances.realtimerendering.com/s2025/content/Strand%20Hair%20in%20IJGC%20-%20Final%20Slides%20(Post-Conference).pdf), U).
- **Bevy 0.20 itself:** Solari lights from sun, emissive meshes and sky; point, spot and rect lights are not in it
  ([PR #25913](https://github.com/bevyengine/bevy/pull/25913), 0.21 milestone, U); HDR display output is listed as
  future work ([release post](https://bevy.org/news/bevy-0-20/), U).

## Feature table

`sf/` = `superfargoth/crates/`. Size: S days, M 1-2 weeks, L 1-2 months, XL more.

### Lighting, GI, shadows, reflections

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Physical lights, GPU clustered shading | all | built | `mw_assets/src/lights.rs` (records to `PointLight`) | V | no light draw-distance budget beyond shadows | S | |
| Area lights (rect, tube, textured) | UE5 MegaLights | missing | Bevy `RectLight` unused | V | no area light placed or authored | S raster, M shadowed | content hook |
| Sun cascades, soft (PCSS), far-cascade hold | UE5 VSM | built | `sf/sf_sky_bevy` (`cascades.rs`, `cascade_hold.rs`), vendored `bevy_pbr` | V | no static caster caching or virtual shadow pages; no object shadows past 160-280 m | L | caster rules (audit J4) |
| Distant terrain shadow | RDR2, Decima | built | `sf/sf_terrain_bevy/src/far_map.rs` | V | terrain only: far forests and towns cast nothing | M | 03 far field |
| Screen-space contact shadows | Days Gone, UE5 | built | vendored `bevy_pbr` `contact_shadows.rs` | V | screen-only casters | | |
| Many shadowed local lights | MegaLights, RTXDI | partial | 2D shadow atlas + cache: `sf_sky_bevy/src/shadow_atlas.rs`, vendored `bevy_pbr/src/render/point_shadow_atlas.rs` | V | tens of lamps, not hundreds; unmapped lamps light through walls | XL | Solari punctual lights or own stochastic pass |
| Dynamic diffuse GI, raster | AC Shadows, idTech 8, Lumen | partial | probes `sf_gi_bevy`; plugin added only if the session starts in an interior (`exterior.rs:474-481`); ray-query GPU | V | none for a game started outdoors, no exterior cascades; owner GI-1/2: too weak to judge | L | gi.md |
| GI without RT hardware | KCD2 SVOGI, Lumen software | missing | Low tier = cell ambient + sky env map | V | AMD/older GPUs have no bounce light | L | probe atlas tracer swap (gi.md) |
| Path-traced Ultra tier | Cyberpunk Overdrive | partial | Solari switch `sf_sky_bevy/src/path.rs`, feature `solari`; lamps as emissive spheres (`proxy.rs`) | V | no native point/spot lights, DLSS RR only denoiser, known bug DL-4 (black bands at rug edges) | M (wait for 0.21) | Bevy upgrade |
| Sky ambient and sky reflections | all | built | `AtmosphereEnvironmentMapLight`, `env_refresh.rs` | V | one global probe: interiors and shade reflect open sky | | |
| Local reflection probes | UE5, RAGE | missing | gi.md puts them out of scope | D | wrong specular indoors | M | GI, bake or runtime capture |
| Screen-space / RT hybrid reflections | AC Shadows, Crimson Desert | partial | water only: SSPR `sf_water_bevy/src/shaders/water_sspr.wesl` | V | no SSR on wet streets, metal, glass; Bevy `ScreenSpaceReflections` unused | S try, L hybrid | deferred or prepass cost |
| Ambient occlusion (screen space) | all | built | GTAO per preset, `sf_sky_bevy/src/quality.rs` | V | RT AO absent | | |

### Materials and textures

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Metal-rough PBR, pack maps, BC texture cook | all | built | `sf_texture`, `mw_bake`, `mw_assets/src/cooked.rs` | V | vanilla has albedo only | | |
| Albedo de-lighting of legacy art | RTX Remix tools | built | `mw_bake/src/delight.rs` (audit #35 still says missing: stale) | V | terrain layers not de-lit | S | |
| PBR generation for legacy textures | RTX Remix PBRFusion | missing | WISHLIST §10 | D | no height, roughness or metal for vanilla | L | bake step, owner look |
| Texture streaming under a VRAM budget | UE5, id Tech | partial | planner `sf_texture/src/residency.rs`, baked demand data; no streamer (S4) | V | HD packs will exceed 8 GB | L | textures.md S4 |
| Layered materials (coat, wetness, dirt, cloth) | UE Substrate | partial | surface weather layer `sf/sf_surface_bevy`; Bevy coat/anisotropy never set | V | no authored layer stack or material graph | XL | 14 tools |
| Skin, eye and cloth shading | RAGE, Decima, UE | missing | `StandardMaterial` only | V | no subsurface skin, eye or fabric model | M-L | 10 characters; Bevy |
| Strand or good card hair | GTA VI, IJGC | missing | | V | no hair shading at all | L (cards M) | 10, assets |
| Foliage back-lighting | Decima, RDR2 | built | `diffuse_transmission` 0.5, `mw_assets/src/lib.rs:502` | V | | | |
| Parallax / displacement | Crimson Desert, UE Nanite tessellation | partial | POM from `_nh` maps; relief method `matclass.rs` | V | no distance fade, no silhouettes, swims at grazing angles (TX-5) | S fade, L displacement | |
| Decals (blood, scorch, signs, grime) | all | missing | Bevy `ClusteredDecal`/`ForwardDecal` unused | V | no impact marks or dressing decals | M | 09 interaction |
| Virtualized geometry | UE5 Nanite | missing | meshlets rejected (far-field.md) | V | classic LOD + HLOD instead (see 03) | XL | Bevy |

### Frame, post and image quality

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| GPU-driven draws, instancing, bindless | UE5, Anvil | built | stock Bevy 0.20; GPU culling check `sf_world_bevy/src/lib.rs:222` | V | render-thread cost still grows with views (15) | | |
| Occlusion culling | UE5 HZB | partial | `OcclusionCulling` only with `--prepass` (`exterior.rs:1068`) | V | measured no win with default setup | M | prepass cost |
| TAA | all | built | `sf_sky_bevy/src/upscale.rs` | V | | | |
| DLSS Super Resolution + Ray Reconstruction | all PC AAA | built | `upscale.rs`, `plugins/sf_dlss` (opt-in build) | V | DLSS 4.5 model/preset choice not exposed (D) | S | SDK bump |
| Vendor-neutral upscaler (FSR/XeSS/own) | Decima PICO, all PC | missing | ROADMAP 1.24 | V | AMD/Intel get native TAA; MIT wgpu ports of FSR 3.1 reported ([bevy_framegen](https://docs.rs/bevy_framegen/latest/bevy_framegen/), U) | M | check maturity, licence |
| Motion vectors / reactive mask for transparents | all | partial | opaque and water motion vectors; RO-7, audit R3 | D | rain, particles smear under upscaling | M | vendored DLSS node |
| Frame generation | DLSS/FSR/XeSS | missing | | V | | M after upscaler | stable 60+ base, UI split |
| Low-latency mode (Reflex, Anti-Lag) | all PC AAA | missing | | V | needed before frame generation | M | wgpu/plugin hook |
| Exposure and eye adaptation | UE5 histogram + local | partial | sun-elevation EV schedule `sf_sky/src/sky.rs`; E1 night tunables; X1-X3, E3 specced | V | no metering, no weather bias | M | exposure-tonemap.md |
| Local exposure | UE 5.1+ | missing | spec non-goal for now | D | crushed or blown interiors/exteriors | M | Bevy |
| Tonemapper choice and colour grading | all | partial | Bevy default TonyMcMapface; E2 specced | V | no grade, LUTs or per-volume grading | S | |
| HDR display output | all console/PC AAA | missing | not in Bevy 0.20 | V | wgpu exposes surface colour spaces ([docs](https://wgpu.rs/doc/wgpu/enum.SurfaceColorSpace.html), U); UI and tonemap must follow | M-L | Bevy |
| Bloom | all | built | `mw_environment_bevy/src/quality_tunables.rs` | V | | | |
| Depth of field, motion blur, lens effects | all | missing | Bevy has them; unused (a `motion_blur` comfort flag in `sf_camera` has no reader) | V | dialogue and cinematic look | S | 11 cinematics |
| Sharpening, SMAA "crisp" option | most PC | missing | MSAA on Low only | V | | S | |
| GPU VFX system (spells, fire, debris, lit) | UE Niagara | partial | CPU NIF particles drawn by GPU `mw_assets/src/particles.rs`; GPU rain/snow `sf_precip_bevy` | V | no authoring graph, GPU sim, collision, soft depth fade | L | 14; crate check |
| Order-independent transparency | UE5 | missing | Bevy OIT unused | V | sorting errors with layered effects | S try | cost |
| Quality presets, live switches, perf gates | all PC AAA | built | `mw_exterior_bevy/src/quality_presets.rs`, `sf_tunables` | V | no first-run auto-detect or dynamic resolution | M | |
| 120 fps target (8.3 ms, High, 4060 laptop) | | partial | ROADMAP 1.22, 1.25 | D | walk scenes still above target | L | CPU frame plan |

## Christmas list

1. Every candle and window casts a soft shadow (stochastic many-light), so night towns look like Cyberpunk's.
2. One bounce-light system indoors and out: a torch colours a cave, an open door floods a room.
3. A path-traced photo and Ultra mode with all lamps, reflections and ray reconstruction.
4. Wet cobbles and polished metal that reflect the street (screen space first, traced on miss).
5. Faces: skin scattering, wet eyes, groomed hair and fur that move with wind and rain.
6. Persistent decals: blood, scorch, frost, mud on boots and armour, paint and posters from mods.
7. A GPU effects graph where spells light the fog, ignite grass and collide with the ground.
8. HDR output with real highlights, local exposure for doorways, cinematic depth of field and motion blur options.
9. DLSS, FSR and XeSS with frame generation and low latency, plus dynamic resolution holding the frame target.
10. Legacy art upgraded at bake: generated normals, roughness and height for any pack or vanilla texture.

## What's left (priority for this project)

1. **Hold the frame first** (1.22/1.25), then cheap shadow reach: caster size rules and cached far cascades.
2. **Finish what is half-built:** exposure X1-X3 and tonemap E2; owner-visible probe GI, then exterior cascades.
3. **Vendor-neutral upscaler** (evaluate the MIT FSR 3.1 wgpu ports before writing anything) plus translucent motion
   vectors and a reactive mask.
4. **Cheap Bevy-native wins, each measured:** decals, soft particles, SSR trial, depth of field and motion blur
   options, POM distance fade.
5. **Texture streaming S4** before HD packs or 10x worlds.
6. **Character shading** (skin, eyes, hair cards) with area 10; it is the most visible gap in close-ups.
7. **GPU VFX:** check the crate ecosystem, spec once, before magic and destruction need it.
8. **Wait on upstream:** HDR output and Solari punctual lights (Bevy 0.21), then the Ultra tier and, much later, a
   stochastic many-light raster/RT path, frame generation and Reflex.
9. Mods: area lights, decals, material layers and post volumes need record types (everything is a mod).
10. **Far future, optional: neural texture compression** (owner 2026-12-16). Compare what exists then: NVIDIA's work (not
   read yet) and [Intel TSNC](https://github.com/intel/tsnc) (MIT, source read at `36d994a`, not run). Why not now: at 1.13
   bytes/texel our typical BC1 pack set is already as small as its High (1.25) and Medium (1.16) presets, only Low (0.66)
   saves; 10,000 GPU training steps per material, ~3,000 sets on the player's machine; ~1,700 multiply-adds per pixel,
   and no fragment-shader matrix acceleration in wgpu 30. Revisit for a game with its own 4K materials, trained once.
