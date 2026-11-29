# Shadows: who has solved "sun + many local lights, static and moving" with one mechanism (2026-11-29)

Research only; nothing built, no repo changes. Every claim cites something read in this run. Clones were shallow,
read-only, in the session scratchpad (SPUD, DynamicLighting-Bevy, Godot, Wicked; Godot and Wicked were deleted
after reading because the disk filled, so their line numbers below are from the commits named and are not
re-checkable locally without a new clone). Where I only read a header comment or a grep, I say so.

## 1. Verdict

1. **No engine or crate we found does it with a single mechanism in code we can both read and drop into Bevy.**
   Bevy upstream has nothing for it and is not heading there (section 2). Three engines (Filament, Wicked, SPUD)
   simply re-render every shadow map every frame and cache nothing. Godot caches, but only by a per-light version
   counter, with no static/dynamic split. UE5 Virtual Shadow Maps has the full answer (static + dynamic page
   layers, per-page invalidation) but is documented only, not portable.
2. **Best single design for local lights in readable, portable code: Makepad `libs/render/src/local_shadows.rs`
   (MIT, Rust, commit `dfe8373`).** One bounded atlas holds every local light (spot = 1 tile, point = 6 faces).
   Tile size is chosen per light by importance, packed by a buddy allocator, ranked with owner hysteresis. Each face
   is cached and re-rendered only if: its light moved, its tile moved, the static caster set hash changed, or a
   mover is (or was, when last rendered) inside the face frustum. Lights that do not fit get a smaller tile, then
   fall back to unshadowed (never dark). This is exactly the policy our five mechanisms fail to share. Caveat: it is
   built on Makepad's own renderer (not Bevy), so it is an algorithm to port, not code to link.
3. **Best Bevy 0.20 implementation to read: `nippongun/DynamicLighting-Bevy` (MIT or Apache-2.0, pushed
   2026-11-24, commit `96b47fc`).** Its `realtime_shadows/` module is one driver that renders all shadow views in
   one pass, a slot per light in a cube array, per-face dirty tracking against caster bounding spheres (old and new
   bounds), a feedback channel that re-renders views that drew before a caster's pipeline or mesh was ready, and sun
   cascades that snap in 64-texel steps and are cached too. It uses variance shadow maps (VSM), 512 px faces. It
   does not use Bevy's lights or shadow maps at all, but it runs inside Bevy's `RootNonCameraView` driver and
   public `bevy_pbr` preprocessing types, so it shows what is possible without private-state injection.
4. **Bevy upstream:** a caching PR (#26161, "Skip re-rendering unchanged point and spot light shadow maps") was
   closed on 2026-10-30 without a visible review; its prerequisite #26149 (own shadow schedule) closed the same
   minute. The merged work after 0.20 is bug fixes. No virtual shadow map, atlas or retained-shadow work is
   open (searches found none). **Do not wait for upstream.**
5. **Cleanest path for us:** replace the five local-light mechanisms with ONE retained local shadow system written
   as a vendored upstream-style patch (our rule 4), using Makepad's policy (rank, tier, buddy atlas, per-face cache
   key) and DynamicLighting-Bevy's plumbing (single driver entity, slot/face dirty tracking, incomplete-render
   feedback). The sun should become: bounding-sphere fit plus texel snapping (as Godot, Wicked and
   DynamicLighting do) with cascade caching only keyed on snap step plus caster change, not "held up to N frames".
   Our own audit already shows the symptom list matching what these designs make impossible by construction:
   one dirty rule per face, one allocator, one budget.

## 2. Bevy upstream (gh, 2026-11-29; main was `5c485c4`)

Latest releases: v0.20.0 2026-10-08, v0.20.1 2026-10-28 (`gh api releases`).

| PR / issue | State | What it does | Relevance |
|---|---|---|---|
| PR #26161 Skip re-rendering unchanged point and spot light shadow maps (matthewdowns) | **closed 2026-10-30, unmerged** | Hashes visible casters per light in extract; skips the shadow view when texture/layer, view/projection, casters, caster changes, queued-entity count and pipeline readiness all match (`SkipRootViewRendering`, `BinnedRenderPhase::entity_count`). Author's incomplete-render bug (static lights lost shadows while pipelines compiled) is the same one DynamicLighting solves with feedback. Directional untouched. | The closest upstream design to a retained local shadow. Read its diff for the skip conditions. No review comments or stated reason for closing were returned by `gh pr view`. |
| PR #26149 Run point/spot shadow views in their own schedule (`Core3dShadows`) | closed 2026-10-30, unmerged | Shadow views stop running the full `Core3d` schedule; 16 point lights 11.51 to 10.54 ms (-8.5%), 16 spot 2.77 to 2.57 ms (author's RTX 5070 Ti numbers). | Fixes issue #25576; the per-view schedule cost is why 6 cube faces are expensive. |
| Issue #25576 Every point/spot shadow view runs a full Core3d schedule | open | 12 spot casters = 13 schedule runs per frame; a commenter on 0.19.1 sees 9 point lights at 256 px drop 160 to 22 fps ("6x worse per light since every cube face is its own root view"). | Confirms per-face view overhead in stock Bevy (our patched "batched pass" addresses the same). |
| PR #23713 Render point and spot light shadow maps only once, regardless of the number of cameras | merged | Spawns one `ExtractedView` per local light; render schedule rearchitected (it was camera driven). | Foundation for any retained scheme; also why `RootNonCameraView` exists. |
| PR #24625 Opt-in per-camera point/spot shadow maps (kfc35) | open, updated 2026-08-22 | New `Camera` flag gives a camera its own point/spot shadow maps; shader indexing changed. | Opposite direction (more maps), not needed by us. |
| Issue #26059 / PR #26480 Hiding a shadow-casting point light leaks its 6 shadow views | open; PR open (2026-11-10) | Views keep running the full schedule while light hidden; fix removes `PointAndSpotLightViewEntities`. 16+16 lights: hidden 7.6 ms to 1.2 ms. | Check our vendor patch handles light hide/show. |
| Issue #26598 directional/spot shadow array reallocated when visible shadowed spot lights change for 2 frames | open (2026-11-18) | `prepare_lights` takes `directional_light_depth_texture` from `TextureCache`, with `depth_or_array_layers` = cascades + visible spot shadow maps; texture dropped after 3 unused updates, then re-created (512 MiB at 4096x4096x8 Depth32Float, ~7x frame time). | Direct hitch source for the "casters popping / stalls" symptoms if our patches did not change `prepare_lights` here. |
| PR #25727 Prevent directional light shadow views from leaking | merged 2026-09-08 | Hide/show of a directional light left cascade views alive and double-binned. | Only if we hide the sun. |
| PR #25820 allocate 1x1 shadow map textures when no shadow-casting lights | merged 2026-09-20 | Memory saving. | Minor. |
| PR #23834 Optimize shadow material queuing by caching `is_depth_only_opaque` | merged 2026-09-15 | CPU queue cost. | Cheap win, already on main. |
| PR #24936 Custom directional shadow maps | merged 2026-07-16 | `pbr_input.directional_shadow_factor` lets a material supply its own sun shadow (terrain heightfield raymarch, cloud shadows). | A clean hook for terrain/cloud sun shadow without touching cascades. |
| PR #22272 Improve PCSS | open (2026-12-25 created) | Blocker search radius becomes 128 texels / shadow map size per cascade, from SpartanEngine (MIT). | Relevant to our PCSS patch. |
| Issue #25924 Octahedral shadow maps for point lights | open | One render pass instead of six views. Proposal only, no code. | Idea for fewer views; no implementation. |
| Issue #4253 Sample-Distribution Shadow Maps | open | Cascade fit from depth-buffer analysis. | Long-term; no PR. |
| PR #12849 / #26623 cube array fallback | open | Compatibility for downlevel devices. | None. |
| Issue #11647 Shadow performance (PR, open since 2024) | open | Mesh-id sort and material batching for shadow phase (7000 fewer draws in a castle test). | Batching idea only. |
| PR #17951 Occlusion culling for directional shadow maps | merged 2025-02 | Two-phase occlusion culling for cascades. | Already upstream. |

Not in upstream: virtual or sparse shadow maps, a local-light shadow atlas, retained/cached shadows (only closed
PR #26161), cascade texel snapping PRs (the stock file `crates/bevy_light/src/cascade.rs` matched comments on
"numerical and visual stability" and integer texel sizes at lines ~223-290; I read only a grep, not the code).

## 3. Forks and crates

| Project | Bevy | Licence | What it actually does | Verdict |
|---|---|---|---|---|
| **nippongun/DynamicLighting-Bevy** (`dynlight`), commit `96b47fc`, pushed 2026-11-24 | 0.20.0 | MIT / Apache-2.0 | Own lighting system, never uses Bevy's lights/shadow maps. Realtime variance shadow cubemaps with cached faces; 3 sun cascades; one driver for all shadow views ("moving shadows 22.6 to 8.6 ms a frame" in its own README); portal/room culling; light budget "nearest first". A port of Henry de Jongh's Unity Dynamic Lighting. One commit in the clone (`git log | wc -l` = 1), so no history to read. | **Read and borrow plumbing.** Not a drop-in: VSM instead of depth PCF, bespoke material. |
| Mudcrab-Team/mudcrab PR #428 | 0.19.0 vendored | GPL-3.0 | Vendors `bevy_render` and `bevy_pbr` 0.19 with patches: revision counters on pipeline cache, render assets, mesh allocator; "exact shadow-map reuse" for **directional** maps keyed on cascade matrices, light settings, caster transforms/geometry, alpha textures, material state, slice allocation; unknown inputs force a redraw. **Open, unmerged**, author notes no GPU run of the cache. | Good reference for cache keys (GPL-3, portable). Directional only. |
| makepad/makepad `libs/render/src/local_shadows.rs`, commit `dfe8373` (2026-10-31) | none | MIT | See section 4.1; the best local-light policy. | **Port the algorithm.** |
| ChangeCaps/bevy-shadows | old | n/a | Search hit only; not read, age unverified. | Ignore. |
| crates.io `bevy shadow`, `bevy shadow atlas` | | | No relevant crate in the top results (only unrelated UI/voxel crates). | None exists. |
| GitHub `bevy virtual shadow map` repo search | | | 0 results. | None. |

## 4. Engines (architecture, with file + commit)

### 4.1 Makepad `local_shadows.rs` (MIT) - best local-light policy
Source: <https://github.com/makepad/makepad/blob/dfe8373743dffd36dc066ebc3ac99d227553fc8b/libs/render/src/local_shadows.rs>
(1666 lines; I read the header doc and lines 35-112, the function map, and the grep of cache logic at ~680-830; not
every function).
- **One mechanism.** "Bounded realtime local shadow atlas (v2)": spot = one square tile, point = six (cube), tiles
  power-of-two from `resolution` (default 1024) down to 1/8, chosen **per light by importance (brightness and apparent
  size from the eye)**, packed by a buddy allocator (`struct Buddy`) in a 4x2 block atlas (4096x2048 at default; 32 MiB
  D32 plus an R32F colour target). `MAX_FACES = 64`.
- **Allocation under pressure:** a light that does not fit is offered the next smaller tier; only when even the smallest
  fails does it light UNSHADOWED ("never dark"); lowest-ranked lights lose first because allocation runs in rank order.
- **Hysteresis:** ranking keeps last frame's owners (`OWNER_BONUS = 1.5`) so the budget boundary does not flicker; a light
  dimmed to nothing (street lamp at noon) never takes faces.
- **Static vs moving:** faces are cached. A face re-renders only when its light moved, its tile moved, the static
  caster set (`statics_hash`, a hash of geometry and transforms) changed, or a mover is, or was last time, inside its
  frustum (`movers_hash`, order-independent identity of rigid movers inside the face; skinned/morphed movers force
  re-render). Parked movers that do not change keep the face cached. This is the invalidation rule in one place.
- **Partial clear:** re-rendered faces are drawn into a lower depth "generation" of the atlas so one tile can be cleared
  without clearing all (generation g writes depth slice `[(G-1-g)/G, (G-g)/G]`, tile-sized quad at the far end clears the
  tile); after `LOCAL_DEPTH_GENS = 8` rendering frames the atlas is cleared and everything re-rendered once.
- **Seams:** cube faces rendered 2 texels (`CUBE_GUARD`) wider than 90 degrees so filters read real depth at face edges.
- **Stats** include `rendered_faces`, `omitted_lights`, `downsized_lights`: the cost visibility we lack.
- **Fit to Bevy 0.20/wgpu:** the depth-generation trick needs only a depth attachment with LoadOp::Load and a clear quad,
  fine in wgpu. It needs a custom shadow render pass over our own atlas texture and a view/uniform table: that is a
  patch to `bevy_pbr`'s light preparation and shadow pass (our vendored fork), not a plugin on stock Bevy.

### 4.2 DynamicLighting-Bevy `realtime_shadows/` (MIT/Apache) - best Bevy-side plumbing
Source: commit `96b47fc53fc6b228bc9e801ae3d161437a638c00`, files under `src/realtime_shadows/` (4720 lines in module);
read `mod.rs`, `driver.rs`, `tracking.rs`, `slots.rs`, `faces.rs`, head of `cascades.rs`, README sections.
- **One driver.** `driver.rs`: a single render-world entity with `RootNonCameraView(ShadowViews)` runs a single-threaded
  schedule that preprocesses the meshes of every face and cascade in one compute pass (repeating Bevy's
  `early_gpu_preprocess` with Bevy's own `PreprocessPipelines` and bind groups) and draws all views into one command
  encoder. Its stated reason matches issue #25576: a `Core3d` schedule per view costs a schedule run, four command encoders
  and two empty compute passes.
- **Slots:** each shadowed light keeps a slot in a cube array between frames; `slots.rs` keeps `rendered: Option<CubePose>`
  (position, radius, `moving_only`, blur); pose change re-renders all six faces.
- **Dirty rule per face:** `CasterChange { center, radius, baked }` is reported for a caster that appeared, vanished, moved
  (reported at **both** old and new bounds), changed mesh/material/render layers/bake data; a face re-renders only if the
  bounding sphere intersects its frustum (`faces`/`slots`).
- **Incomplete-render feedback:** `ShadowFeedback` (render world to main world) reports faces/cascades that rendered
  without some casters (pipeline compiling, mesh, material or texture not on the GPU yet), plus `SETTLE_FRAMES = 4`.
  Same failure PR #26161 hit.
- **Selection:** `select_shadow_lights`: nearest to viewer first, capped at a budget; lights beyond are not shadowed.
- **Sun:** `cascades.rs`: ortho views along the sun rays per bounding sphere of each camera slice; centre snaps to a grid
  of 64 texels (`SNAP_TEXELS`), depth range snapped to the same step; 1024 px cascades; practical split scheme lambda 0.75;
  cascade is **cached** and redrawn only when the camera passes a snap step or a caster in it changes; half sides rounded
  to 1/64 m so a turning camera does not resize them.
- **Filtering:** VSM with blur 1.5 to 4 texels by light size; moments need Rg32Float. This is a different filtering model
  from our PCF/PCSS, and VSM light-bleeding is its known weakness (README mentions replacing a light-bleeding term).
- **Measured (README, author's RTX 4080 SUPER, D3D12, 1080p):** 15 of 100 lights with realtime shadows, scene moving:
  dynlight 7.99 ms vs Bevy 26.1 ms; cached still scenes "free". Numbers are the author's own, one machine.
- **Fit:** works on stock Bevy 0.20 via public items, but implements a parallel light/material system; for us the value is the
  driver, slot and dirty design, not the shading.

### 4.3 Godot 4 (MIT), commit `7c97c29` (2026-11-26)
Files: `servers/rendering/renderer_rd/storage_rd/light_storage.cpp` (`shadow_atlas_update_light` at line 2625),
`servers/rendering/renderer_scene_cull.cpp`, `.h`.
- **Positional lights: one atlas per viewport, four quadrants with a configurable subdivision** each
  (`shadow_atlas_set_quadrant_subdivision`). `shadow_atlas_update_light(atlas, light, coverage, light_version)` picks the
  quadrant by on-screen `coverage` (from the camera projection of the light's radius, `renderer_scene_cull.cpp` ~3585-3600),
  keeps an existing allocation unless a different subdivision is wanted AND 500 ms elapsed
  (`shadow_atlas_realloc_tolerance_msec`); omni lights take two adjacent slots (dual paraboloid, `OMNI_LIGHT_FLAG`).
- **Invalidation = a version counter.** `light->last_version++` and `make_shadow_dirty()` are called when the light moves
  (line ~1656), when any shadow-casting geometry that overlaps the light (`geom->lights` pair set) moves, changes layer mask or
  shadow ability (lines ~984, ~1746, ~4350), or enters/leaves the pair set (~232, ~357). `shadow_atlas_update_light` returns
  `redraw = (stored version != light_version)` or "newly allocated". Cap `MAX_UPDATE_SHADOWS = 512` per frame.
  `light_culler->prepare_regular_light` skips redraw when the light volume misses the camera frustum; dirty count is 2 (or 1
  if lights are seen by several cameras) to allow tighter culling on the first redraw.
- **No static/dynamic split:** one moving caster inside a light's volume redraws the whole light map each frame.
- **Sun stabilisation** (`renderer_scene_cull.cpp` ~2300-2354): per cascade, radius = max distance from the slice centre to its
  8 corners times `texture_size / (texture_size - 2)`; light-space extents are `Math::snapped` to
  `unit = (radius + soft_shadow_expand) * 4.0 / texture_size`, with the source comment "This trick here is what stabilizes the
  shadow ... at the cost of some wasted resolution."
- **Fit:** the atlas and version logic maps directly onto a Bevy resource plus per-light component; the sun fit is 40 lines of
  maths. Version dirtiness maps on Bevy change detection plus bounds.

### 4.4 Wicked Engine (MIT), commit `6ce28cb` (2026-11-28)
File `WickedEngine/wiRenderer.cpp`: atlas packing at 4084-4165, sun cascades at ~2992-3110.
- **Everything is re-rendered and the atlas is repacked every frame:** the loop at ~4086 starts from `iterative_scaling = 1`,
  clears a `rectpacker`, adds a rect per visible shadowed light (size = `max_shadow_resolution_2D * min(1, range/dist)` for spot;
  six wide for point; `cascade_count * res` for directional), `pack(8192)`, and if packing fails reduces `iterative_scaling`
  until it fits (`> 0.03`). 
- **No shadow caching:** `light.IsStatic()` is `LIGHTMAPONLY_STATIC` (`wiScene_Components.h:1385`), i.e. a light baked to
  lightmaps; it is simply skipped in the shadow packer (`continue`). Dynamic lights re-render always.
- **Sun:** each cascade fits an AABB onto the bounding sphere, then `// Snap cascade to texel grid` with
  `texelSize = extent / shadow_rect.w` and `floor(vMin/texelSize)*texelSize` (lines ~3066-3077).
- **Filtering:** Vogel disk soft-shadow sampling, `shaders/shadowHF.hlsli`.
- **Lesson:** per-frame rect packing with a global downscale-until-fit is simple and flicker-prone; it is the opposite of
  Makepad's hysteresis. Good only when you accept re-rendering everything.

### 4.5 SPUD (MIT), commit `e5f2de4` (2026-11-13)
Files `src/render/renderer_shadows.cpp` (521 lines), `src/render/shadows.hpp/.cpp`, `docs/RENDERING.md`.
- **It mirrors Skyrim SE's own shadow behaviour rather than inventing one:** `shadows.hpp` header: "the split distances, each
  cascade's light-space box ... Everything that decides which texel a point reads is the game's."
  `k_max_cascades = 3`, `k_max_shadow_lights = 4` ("the mask has 4 channels, the sun takes one", `view.hpp:224-225`).
- **Redrawn every frame:** images are created with `Lifetime::frame`, comment "Cleared and redrawn every frame they are used:
  nothing in them outlives the frame"; light maps are 4 layers of D16 at `m_shadow_resolution`; omni = dual paraboloid
  (two passes into top/bottom half of a layer); spot = one layer; sun cascades from per-cascade `DrawList`s culled by hull
  planes (`ShadowCascade::sphere`), caster state bucketed into indirect draws.
- **Sun stability:** the light camera rounds the camera position to whole game units (`shift` comment); sun direction refreshed
  on a timer when the camera is still (`SunShadowDirection`, `fSunStaticTimeUpdateScale`).
- `docs/RENDERING.md` lists "Shadow maps of static geometry redrawn only when invalidated" under **allowed** caching, but I found
  no code doing it in `renderer_shadows.cpp`.
- **Lesson:** Skyrim-compatible limits (4 shadowed local lights) are what a real Bethesda-content renderer ships; not a design
  for many static lights. Nothing here to port beyond bucketed indirect shadow draws.

### 4.6 Filament (Apache-2.0), main (`863e7d7` at time of lookup)
Read via raw URL (not cloned): `filament/src/ShadowMapManager.cpp`.
- Allocates either from an **atlas** (`allocateFromAtlas`, `AtlasAllocator`, larger limit with `mFeatureShadowAllocator`) or a
  texture array (one layer per cascade/shadow map); point light = six independent shadow maps, spot = one.
- The "Prepare Shadow Pass" rebuilds the pass list **every frame** and culls per map (`cullSpotShadowMap`,
  `cullPointShadowMap`, `cullDirectionalShadowCasters`); the fetch found no caching of static shadow content.
- Sun: linear cascade splits from options, culling against the whole camera frustum, silhouette-based culling volume pushed
  "one texel away"; texel snapping lives in `ShadowMap::updateDirectional`, not read.

### 4.7 O3DE (Apache-2.0 / MIT), `7181a26` at time of lookup
Read via raw URL: `Gems/Atom/Feature/Common/Code/Source/Shadows/ProjectedShadowFeatureProcessor.h`.
- Projected (spot-style) shadows live in a shared `ShadowmapAtlas m_atlas` with a separate ESM image; each shadow has its own
  view and `ShadowmapPass`; dirty flags (`m_shadowmapPassNeedsUpdate`, ...) and a `SetUseCachedShadows` flag let a shadow reuse
  its last result. Header only; the policy for when cached shadows are used is in `.cpp` files I did not read. Point lights not
  confirmed from this header.

### 4.8 Fyrox (MIT), `8bd3845`
Only confirmed that `fyrox-impl/src/renderer/shadow/mod.rs` declares `csm`, `point` and `spot` submodules. Per-light shadow
modules, no atlas evidence read. Not analysed further.

### 4.9 OpenMW (GPL-3.0), `b9031b2`
- `components/sceneutil/mwshadowtechnique.cpp`, `selectActiveLights` (line 1618): finds the `LightManager` and pushes **only its
  sun light** into the list. Shadows are sun only; cascades ("Number of shadow maps", default 3), `Maximum shadow map distance`
  8192, resolution 1024 default (settings page <https://openmw.readthedocs.io/en/latest/reference/modding/settings/shadows.html>).
  Interiors: "Only actors cast shadows indoors" without ceiling-shadow. So the Morrowind-reference engine itself has **no local
  light shadows**; ours are a modern addition with no OpenMW behaviour to port.

### 4.10 Unreal Engine 5 Virtual Shadow Maps (documentation only, not portable)
<https://dev.epicgames.com/documentation/en-us/unreal-engine/virtual-shadow-maps-in-unreal-engine>:
16k x 16k virtual maps in 128x128 pages, allocated on demand from depth-buffer analysis; clipmaps for sun; spot = one 16k
map with mip chain, point = cube of 16k maps. Cache on by default: light movement invalidates all that light's pages; moving
or changed casters invalidate overlapping pages only; **two layers per page (static and dynamic)** so moving geometry does not
force static geometry to redraw, with layer assignment determined at runtime for Movable meshes that never update. This is the
target behaviour; Makepad's per-face movers_hash is a coarse version of it. Not readable source for us.

## 5. What I looked for and did not find

- Any Bevy PR/issue for virtual or sparse shadow maps, a local-light shadow atlas, or retained shadows other than #26161
  (`gh search` returned nothing for "virtual shadow", "shadow atlas" PRs; "retained shadow" only unrelated UI #15238).
- Why #26161 and #26149 were closed (no comments or reviews returned), and any rendering working group plan for shadows
  (no document found; not searched on Discord/Bevy Discussions).
- A Bevy fork with a shadow atlas or cached point shadows other than DynamicLighting-Bevy and the unmerged Mudcrab patch.
- Source for Godot/Wicked shadow files was read in this run but the clones were deleted when the disk filled; Filament, O3DE,
  Fyrox and OpenMW were read via raw URLs, partially (OpenMW stabilisation code not found by grep: no snapping keywords in
  `mwshadowtechnique.cpp` beyond splits).
- O3DE point light cache policy; Filament `ShadowMap::updateDirectional`; Makepad's full draw/shader side; whether
  DynamicLighting's driver survives Bevy patch drift (it targets 0.20.0).
- Any benchmark comparing these designs to ours on a 4060 laptop (none exist; the only numbers are authors' own on RTX 4080S
  and 5070 Ti).

## 6. Sources

Bevy (gh, 2026-11-29): PRs <https://github.com/bevyengine/bevy/pull/26161>, `/26149`, `/24625`, `/26480`, `/25727`,
`/24936`, `/22272`, `/23713`, `/23834`, `/25820`, `/17951`, `/11647`; issues `/25576`, `/26059`, `/26598`, `/25924`, `/4253`;
`crates/bevy_light/src/cascade.rs` and commit list of `crates/bevy_pbr/src/render/light.rs`, main `5c485c424a`.
Mudcrab PR <https://github.com/Mudcrab-Team/mudcrab/pull/428>.
DynamicLighting-Bevy <https://github.com/nippongun/DynamicLighting-Bevy> (`96b47fc`).
Makepad <https://github.com/makepad/makepad/blob/dfe8373743dffd36dc066ebc3ac99d227553fc8b/libs/render/src/local_shadows.rs>.
Godot <https://github.com/godotengine/godot> `7c97c297793ce4711679491d34693a5719a79ebe`.
Wicked <https://github.com/turanszkij/WickedEngine> `6ce28cb0bdd3e9bdda62cdf55ae1266be5d38d0d`.
SPUD <https://github.com/chasmlol/spud> `e5f2de4b5a612eef3f2cd15e4a84672e9e0a0f1c`.
Filament <https://raw.githubusercontent.com/google/filament/main/filament/src/ShadowMapManager.cpp> (`863e7d7`).
O3DE <https://raw.githubusercontent.com/o3de/o3de/development/Gems/Atom/Feature/Common/Code/Source/Shadows/ProjectedShadowFeatureProcessor.h> (`7181a26`).
Fyrox <https://github.com/FyroxEngine/Fyrox> `8bd3845`. OpenMW <https://github.com/OpenMW/openmw> `b9031b2`;
<https://openmw.readthedocs.io/en/latest/reference/modding/settings/shadows.html>.
UE5 VSM docs (URL above). crates.io search API, `q=bevy shadow`.
