# renzora/engine survey (2026-12-25)

Read: https://github.com/renzora/engine at `b16ad202f5aa20ae0511da8dcd427518962b246c` (2026-12-24, shallow clone; nothing
built or run). Ours: `250c1871c`. Theirs below is relative to their `crates/`, ours to the repo root, unless a path says
otherwise. Most findings come from module docs plus targeted reads, not a line-by-line review.

## Facts

- **Licence:** MIT or Apache-2.0 (`/LICENSE-MIT`, `/LICENSE-APACHE`, `/README.md`): both usable in GPL-3.0-or-later with a
  `THIRD_PARTY_NOTICES.md` entry. `vendor/{bevy_oxr,egui-wgpu,vleue_navigator}` and `renzora_ui/src/markup/parse` carry their
  own MIT/Apache files. Terrain textures and rock/plant models: CC0 Poly Haven (`/assets/terrain/LICENSE.md:1`,
  `/assets/models/nature/LICENSE.md:1`). SSIL: Intel ASSAO, MIT (`renzora_ssil/src/ssil.wesl:8`). The post shaders, moon and
  particle assets showed no third-party header; their provenance is **unconfirmed**. DLSS is proprietary, opt-in.
- **Bevy:** `0.20.0-dev`, `main` as a patched git subtree (`/bevy/Cargo.toml:3`). We are on released 0.20 (`Cargo.toml:97`),
  so ported code needs API checks.
- **Size:** 367 MB with `.git`, 7264 files, 112 entries under `crates/`. Activity before the last commit was not read.

## Candidates, ranked by gain

**1. Clouds in the environment cubemap.** A second cube per camera: atmosphere sky with the cloud deck marched over it, used
as the environment light (`renzora_clouds/src/probe.rs:1`, `probe.wesl:1`). One face per frame under ray tracing, otherwise
rewritten only while the filter runs. Ours: env map is the clear-sky LUT, no clouds
(`superfargoth/docs/specs/archive/exposure-tonemap-2026-11-26.md:36`); our reflection snapshot is taken before the clouds
(`superfargoth/docs/specs/render-order.md:57-59`). Gain: overcast skies show in water fallback, wet ground and metal; ambient
light agrees with the sky. Take: port the design, calling our `cloud_density.wesl` march. ~500 lines. Risk: GPU ms,
refresh hitch (we already spread env refresh, `sf_sky_bevy/src/env_refresh.rs`), and our exposure feed assumes a clear cube.
Check in game first that it is still missing: the source doc is archived.

**2. Sun glare that spills over silhouettes.** A post pass before tonemapping measures how much of the disc is visible
(disc texels against a ring of sky, `renzora_atmosphere/src/glare.wesl:10`, `:99`) and adds the haze over the whole frame.
Ours is depth-tested and only touches sky pixels (`superfargoth/crates/sf_sky_bevy/src/shaders/night.wesl:1-6`, `:235`).
Gain: a low sun bleeds around trees, roofs and ridges. Take: port (`glare.rs`, `glare.wesl`, ~700 lines). Risk: low; it must
not double our sky-pixel glare. Bevy bloom caps a sun disc (their note, `glare.wesl:4`), so bloom does not give this.

**3. Sphere colliders on spring chains.** Tails, hair and ears are pushed out of spheres
(`renzora_ik/src/solve/spring.rs:92`, `:141`; `SpringCollider` in `renzora_ik/src/components.rs:317`). Ours has length and
cone limits, no collider (`superfargoth/crates/sf_anim_graph/src/secondary.rs:178`; op fields in `asset.rs:1223`). Gain:
tails and hair stop passing through legs and shoulders. Take: idea only, reusing the posed capsules our cloth already has
(`secondary.rs:409`). Under 100 lines plus a rig-profile field. Risk: low.

**4. Generated ground that keeps hand sculpting.** Each chunk stores what the last build wrote; sculpt = current minus that,
and a rebuild re-adds it (`renzora_terrain_graph/src/apply.rs:1`, `:41`, `:108`). The graph has 30+ nodes: erosion, rivers,
lakes, snow, masks (`eval/mod.rs:299-332`). Ours: richer erosion (Veloren port, `docs/ledger/worldgen.md`), but I found no
hand-edit layer in `worldgen.md`/`landforms.md` (unconfirmed for `scrib-worldgen`). Gain (maker): regenerate without losing
touch-ups. Take: idea only, for when the worldgen lane reopens. Small format change. Risk: AGPL generator side; MIT in is fine.

**5. In-game sampler and Windows kernel trace.** Stacks of every thread at 250 Hz, waits included
(`renzora_profiler/src/sampler/mod.rs:1`), ETW context switches and CPU counters, admin only (`etw.rs:1`), and bench
scenarios writing a profile file (`bench.rs:1`). Ours: traces plus `tools/trace_critpath.py` (`docs/ledger/perf.md`, P12
line) and a Tracy feature. Gain (maker): says why a system waits, in a file an agent can read. Take: first try Tracy's own
sampling and context switches (**unconfirmed** here); else port `sampler/windows.rs` + `etw.rs` (~900 lines) plus PDB naming.
Their measured cost: 118 to ~112 fps at 250 Hz (`sampler/mod.rs`, "Cost"). Risk: medium (unsafe Windows code).

**6. Raycast vehicle** (`renzora_physics/src/vehicle.rs:1`, 778 lines, on their own physics). Ours: none built
(`superfargoth/docs/specs/interaction-vehicles.md`). Gain only when land vehicles are scheduled. Take: read then; port the
suspension and tyre maths onto our `rapier3d` queries (`docs/wiki/engine/physics.md`). Not for ships.

**7. SSIL, screen-space bounce light** (`renzora_ssil/src/lib.rs:1`, `render.rs`, `ssil.wesl`; half-res, last frame's colour).
Ours: probe GI needs ray tracing; Low/no-RT gets ambient + GTAO (`superfargoth/docs/specs/gi.md:53`). Gain: colour bounce
without RT hardware. **Blocker:** theirs is deferred only (`/docs/r1-alpha9/rendering/ssil.md`, "When a camera draws it");
our raster path is forward (`sf_sky_bevy/src/path.rs:293`). Their Medium tier turns it off for cost (same page), and SSAO
stands down under it. Take: only if we want a High-tier bounce and accept a forward rework. ~1500 lines. Risk: high.

**8. Face rig and auto skin weights** (maker tools). Jaw, lids, lips and brows from 4-5 clicked points
(`renzora_rig/src/face.rs:1`), generated blinks (`expressions.rs:5`), weights for an existing skeleton
(`weights.rs:47-83`), humanoid skeleton from 7 points (`lib.rs:1`). Ours: blink and talk from authored morphs
(`bevyrrowind/crates/mw_actors_bevy/src/faces.rs:1`). Gain: any modded head can talk. Take: port into an offline tool; fits
the parked character-creator work. Medium-large.

**9. Lens effects.** `/assets/shaders/rain/rain.wesl:1` (drops and runnels on the camera), heat haze, underwater, and ~45
others, one folder each. Gain: rain on screen in storms. Take: port the one wanted; check provenance first. Small.

**10. Effect recipes.** ~250 `.particle` files in `/assets/particles` (fire, smoke, weather, magic). Ours: `bevy_hanabi`
effects from text (`docs/wiki/engine/particles.md`). Gain: starting numbers for more spell and weather effects. Take: by
hand into our `records/fx/`; the formats differ. Quality unjudged.

## Contradicts their README (`/README.md:211-214`)

- "Avian 3D and 2D bundled": Avian was removed; physics is their own engine (`/Cargo.toml:51`,
  `renzora_physics/src/engine/mod.rs:1`).
- "cloth, parkour traversal": no implementation in this tree, only shared hooks (`api/renzora_physics_api/src/slide.rs:5`
  names a "parkour plugin"). "Ragdolls" likewise points to an outside plugin. "Hair strands": only spring chains found.
- "Spectral FFT ocean water": no FFT or ocean-spectrum code found (grep of `crates/`, `assets/`, `vendor/`; only comments).
- "Gaussian splatting": a scene component and importer kind (`api/renzora_scene_api/src/components.rs:896`); no renderer
  found in `crates/` or `vendor/`.
- True but narrow: virtual geometry shadows draw the ordinary mesh (`renzora_virtual_geometry/src/lib.rs:19`); network is
  unencrypted (`renzora_network/src/transport/mod.rs`); CPU sampling is Windows only (`renzora_profiler/src/sampler/mod.rs`).

## Seen, not worth it (owner decides)

| Theirs | What it is | Why not |
|---|---|---|
| SSAO, SSR, bloom, DOF, motion blur, OIT, auto exposure, tonemap, fog, decal crates (~80-350 lines) | thin wrappers over Bevy | we call Bevy directly |
| `renzora_animation` | RON state machines, blend trees, layers, name retarget, root motion on Bevy's graph | ours has inertialization, ops, LOD, sync groups (`docs/wiki/engine/animation.md`) |
| `renzora_ik` two-bone, look-at, foot, limits | small solvers | ours has these plus full-body IK |
| `renzora_physics` engine (14k lines) | own solver | we run `rapier3d` (`docs/wiki/engine/physics.md`); unproven replacement |
| `renzora_particles` (23k) | node graph to CPU/GPU, `renzora_particles/src/lib.rs:1` | `bevy_hanabi` works |
| `renzora_clouds` march | HZD/Frostbite deck, half-res | ours has temporal resolve, weather map, shadows; only candidate 1 |
| `renzora_virtual_geometry` (7.7k) | GPU cluster LOD, visibility buffer | would cut across our static scene and LOD; revisit if dense meshes become the limit |
| `texture_stream.rs`, `renzora_rmip` | full/low swap, RGBA8 container | ours cooks compressed textures with residency |
| `mesh_lod.rs`, `world_partition.rs`, `gpu_culling.rs` (`renzora_engine/src`) | `VisibilityRange`, cell streaming, `NoCpuCulling` | we have all three |
| `renzora_planar_reflection` | mirrored camera per surface | water spec chose SSPR (`water.md:56`); Ultra-only idea for mirrors |
| `renzora_network` (own UDP) | replication, RPC, interpolation | we planned lightyear/replicon (`net.md:365`), no prediction here |
| `renzora_navmesh` | wraps `vleue_navigator` | ours is Recast with tiles |
| `renzora_audio(_backend)` | own mixer on cpal/symphonia | ours runs; revisit only if effects/buses fall short |
| `renzora_ui` (74k), editor, gizmos, undo, inspector, shell | their editor on bevy_ui | we have no editor planned; a reference if one is |
| material and shader graph editors | node materials to WESL | no editor lane |
| Rust hot scripts, plugin dylibs, marketplace | recompiled native plugins | conflicts with content-as-data; dylib ABI cost |
| `renzora_import` (24k; `ufbx`, USD, BVH) | asset import | our clips and meshes come through bake; a source if FBX mods are wanted |
| `renzora_export`, updater, companion | packaging, remote tools | later, when we ship |
| `renzora_test_harness` | headless `App` builders | `mw_testkit` covers it |
| `renzora_live_link` | injects input, screenshots | we have BRP |
| Solari glass and denoiser, DLSS glue | patches inside their Bevy | read if Ultra is worked on; not audited |
| moon eclipse (`moon.wesl`) | Earth's shadow on a procedural moon | cheap later extra for `night.wesl` |
| XR, tilemaps, 2D, video, themes, languages | other targets | outside our scope, or already ours |
