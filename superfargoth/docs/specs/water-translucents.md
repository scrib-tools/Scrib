# Translucents underwater: water fog on blended surfaces (WT, M6 underwater follow-up)

Split from `water-underwater.md` (41 KB, over the spec size guideline); that spec's "Later" pointed here ("fog on
translucents underwater"). Owner of the system: Water (`docs/SYSTEMS.md`). Status: research (WT-R, 2026-11-29), rule
(WT-S, 2026-11-29, below "Rule"), reviewed (WT-V, 2026-11-29: the split path now uses the post's near-plane point,
level = `line.y`, camera choice, per-frame upload, non-filterable binding, guard scope, WT-5 waits for nothing but
shows an emitter until WT-6); next the build rows of "Build rows".

## Research (WT-R, 2026-11-29; docs only)

### What happens today (from code)

- **The water fog is a post before the transparent pass.** The underwater post (`sf_water_bevy/src/render.rs:382-384`,
  `PassStage::Medium`: after the `sf_atmos` composite, before `main_transparent_pass_3d`; `water-underwater.md` "Data
  flow today" 5) fogs every pixel over the lens-to-depth distance from the depth buffer. Blended and additive surfaces
  draw after it and write no depth, so they land on top of the fogged image **with no water fog at all**: a translucent
  20 m away in water of ~10 m visibility shows at full strength through murk that hides the opaque wall behind it.
- **They get the air's fog instead.** Every blended NIF `StandardMaterial` is swapped for `FroxelFogMaterial`
  (`sf_atmos_bevy/src/fog_translucents.rs`: blend = dimmed + in-scatter, additive = dimmed only); NIF particles
  (`mw_assets/src/particles.rs:202`, `:298`, `:453`) and `sf_lod_bevy` light sprites and blended proxies
  (`sf_lod_bevy/src/materials.rs:154-182`, `runtime.rs:105-119`) bind `sf_render_order_bevy::TranslucentFog`, the
  shared include `translucent_fog.wesl` (`froxel_fog_lookup`, `froxel_fog_apply`: one scalar transmittance `a` + rgb
  in-scatter). Both read the **atmosphere's** froxel volume (`sf_atmos_bevy/src/transparent.rs:100-140`
  `update_volume`, the only writer of `FroxelVolume` and `TranslucentFog`). Under water that volume is the air's
  (the composite skips an `Under` view via `SkyOccluded`, but the translucents still sample it): wrong medium, wrong
  colour. `water-shafts.md` U6d (parked, sky crate) would give them the 1x1x1 clear stand-in while the view is `Under`,
  which only removes the air fog; it adds no water fog.
- **Two consumer paths, three crates.** `FroxelFogMaterial` reads `FroxelVolume` through its own extension uniform
  (`FroxelFogExt`, bindings 110-112, `transparent.rs`), kept current by `update_volume`; particles and LOD sprites copy
  `TranslucentFog`. Any per-fragment water term reaches the NIF blended meshes only through `sf_atmos_bevy` (the sky
  system's crate; session clouds-cloudscape is live in it, Q6) and the others through `mw_assets` and `sf_lod_bevy`.
- **What is blended in Morrowind content.** `mw_assets/src/lib.rs:336-345` / `cooked.rs:230-237`: NIF alpha-test
  (`NiAlphaProperty` test) -> `Mask` (opaque pass: the post fogs it); blend + "cutout candidate" whose texture is a
  cutout (most foliage, kelp-like plants) -> `Mask` too; remaining blend -> `Blend`; additive -> `Add`. So what stays
  translucent under water: glass and true blends (bottles, windows of sunken wrecks, some `fx` meshes), NIF particle
  emitters (flames of underwater-placed lights in flooded interiors, magic effects: a spell cast or a shield worn while
  swimming, enchant glows), additive light sprites (`sf_lod_bevy`) seen from under the surface. **Count not measured (U):**
  no census of blended/additive meshes below a water level has run; the size of the gap in real cells (Seyda Neen
  docks, Vivec canals, the Underworks) is unknown. A measurement row comes first (see "For WT-S").
- **The water's maths already exists twice.** CPU `sf_water::underwater_colour` (`sf_water/src/underwater.rs:92-100`):
  `scene·T + albedo·(ambient + sun)·exp(−Kd·z)·(1 − T)`, `T = exp(−σt·d)` per channel, and `fog_distance`
  (`:105-116`, the U4b plane exit: a ray leaving through the surface stops fogging there); the post's WGSL twin
  `water_underwater.wesl`. The inputs are `UnderwaterUniform` (`sf_water_bevy/src/medium.rs:270-291`: absorption,
  scattering, sun, ambient, params = eye depth / `Kd` / phase g), extracted only onto the render entity of a camera the
  post draws for (`post_on`, `:360`). The shafts' volume (U6, `water-shafts.md` "Integrate") stores only the in-scatter
  `L` (rgb, spectral σt per channel), its transmittance stays analytic, so a translucent could add `L_vol(d)` too.
- **Correction to the plan:** a particle system does exist: NIF particle emitters (`mw_assets/src/particles.rs`), so
  "bubbles" (water-underwater.md "Later") need emitters, not a new particle system.

### Bevy 0.20 native (from our vendored source)

- `DistanceFog` with `FogFalloff::Atmospheric { extinction, inscattering }` (`superfargoth/vendor/bevy_pbr/src/fog.rs:240-262`)
  is per-channel `input·e^{−d·ext} + colour·(1 − e^{−d·insc})`: the same form as ours (ext = insc = σt, colour = the
  in-scatter colour). It is applied in the forward fragment (`pbr_functions.wesl:1129-1137`, `apply_fog`, gated by the
  material's `FOG_ENABLED` flag), so it would reach transparents. **Not usable as is:** (1) `DISTANCE_FOG` is a view
  bit of `MeshPipelineKey` (`render/mesh.rs:543`, `:3435`): inserting or removing the component at the waterline
  re-specializes every mesh pipeline of the view (compile hitches at each dive, against the no-stall rule); (2) it also
  fogs opaque materials, which the post already fogs (double fog, the U4b bug); (3) no plane exit (a translucent seen
  from under through the surface region) and no split view. Keeping it on permanently at zero density avoids (1) but
  not (2) without clearing `fog_enabled` on every opaque material.
- No other native hook: the mesh view bindings are fixed (patching them is CONTRIBUTING rule 4's "inject" unless a
  vendored patch). Bevy has no water system.

### Crates

None for Bevy 0.20 that fog translucents under a water body (bevy_water, bevy-aqua: surface shading only; checked for
the water spec, `water.md` "Reuse check").

### Industry

| Engine / product | Translucents under water | Source |
|---|---|---|
| Crest (Unity) | **The translucent fogs itself**: include `UnderwaterEffectIncludes.hlsl`, call `CrestApplyUnderwaterFog` on the final colour; the underwater pass can render *before* the transparent pass ("Shader API"), so a transparent already has fog behind it; the default (post after, opaque depth) over-fogs transparents ("as if the transparent object does not exist"); fallback: fade opacity with distance | [Crest 4.16 underwater](https://crest.readthedocs.io/en/4.16/user/underwater.html), [4.17](https://crest.readthedocs.io/en/4.17/user/underwater.html), [4.23](https://crest.readthedocs.io/en/4.23.0/user/underwater.html), [4.23 rendering notes](https://crest.readthedocs.io/en/4.23.0/user/rendering-notes.html) (snippets; function signature U) |
| Unity HDRP water | transparents render under water; "Receive Fog" on a transparent disables the underwater look on it; volumetric fog's multiple scattering only for opaque, sky, water surface; no caustics on transparents (U: mechanism not read in full) | [HDRP 17.2 underwater view](https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.2/manual/water-underwater-view.html), [HDRP 17.0 limitations](https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.0/manual/Environment-Limitations.html) |
| Unreal (Water plugin, Single Layer Water) | **known limitation**: translucency vs SLW ordering, underwater fog is a post on scene depth; Epic support confirms; workarounds: "Scene Depth Without Water", dithered/masked | [UE SLW docs](https://dev.epicgames.com/documentation/en-us/unreal-engine/single-layer-water-shading-model-in-unreal-engine), [forum: translucent underwater](https://forums.unrealengine.com/t/problem-rendering-translucent-additive-and-masked-materials-underwater-water-system/1512149), [forum: SLW + translucent](https://forums.unrealengine.com/t/single-layer-water-translucent-materials/717001) (U: forum threads) |
| Air fog, same problem | UE Volumetric Fog, Frostbite, Decima: each translucent samples the integrated froxel volume at its own position | already ours: `sf_atmos_bevy/src/transparent.rs` docs, `weather.md` "Fog" |
| RDR2, Cyberpunk 2077, GTA V, KCD2 | no published description (U); RDR2/GTA V underwater visibility is short and particles under water (bubbles) are fogged in shots, mechanism unknown | (U) |

**Canonical technique:** the translucent applies the medium in its own fragment shader, from the same analytic model
the post uses, with the medium drawn behind it before the transparent pass (Crest's Shader API; our post already
runs before transparent). Over-fogging with the opaque depth (a post after the transparent pass) is the known wrong
answer; disabling translucents under water is the fallback.

### For WT-S (decisions to make)

1. **Measure first:** a census row (headless, the real install, ignored measurement): blended and additive meshes and
   NIF emitters whose bounds lie below a water level, in Seyda Neen, the Vivec canals and the Underworks, printed. If
   it finds almost nothing, the rule is still cheap, but the owner check needs a real one (or a lab prop).
2. **Where the term lives:** extend the shared include (`sf_render_order_bevy::translucent_fog`) with a water
   function (per-channel `T`, in-scatter colour, eye depth, `fog_distance`'s plane exit) and a small view-medium
   uniform the water crate keeps current from `UnderwaterUniform`; consumers call it after (in place of) the froxel
   lookup on the under-water part. One API, three consumers (`sf_atmos_bevy` FroxelFogMaterial: waits on Q6 / the
   clouds session like U6d; `mw_assets` particles; `sf_lod_bevy`).
3. **Air fog under water:** the air lookup must not apply to the under-water segment (U6d's stand-in does it for whole
   `Under` views from the sky side; the include can do it per fragment from the medium uniform without the sky crate).
4. **Split views (waterline):** the camera is at the surface: apply the water term only to fragments under the surface
   plane along the ray (the CPU `fog_distance` maths), the air term to the rest.
5. **Shafts in-scatter:** add `L_vol(d)` (the U6 volume) or not (translucents unlit by shafts is U3's caveat today);
   a cost/look choice to decide from the industry (Crest: fog only).
6. **Blend modes:** blend = dimmed + in-scatter, additive = dimmed only (as `froxel_fog_apply` already does).
7. **Above water looking down:** unchanged (translucents under the surface fail the water's depth: accepted gap, `water.md`
   "Render order").

## Census (WT-1, 2026-11-29; `mw_world/examples/water_census.rs` section 7, real install, counts only)

Placed refs whose bounds reach below their cell's water (exteriors 0 m, interiors their level): **8323** in 597 cells
(2469 wholly under). By what they carry (a ref counts once per kind): **cutout candidates 8077** (cave plants 2519,
lilypads 1984, Solstheim ice layers and chunks ~1500, saltrice 481: `mw_assets` makes most a `Mask` from the texture's
holes, fogged by the post; soft-alpha ones such as ice may stay `Blend`, which the census cannot tell: U), **true
blend 196, additive 94, particle emitters 208**. Towns: Vivec 114 (blend 6, add 6, emitter 6), Seyda Neen 54 (all
candidates), Ebonheart 5, Balmora 6. Emitter records most under water: **`active_bubbles00`** (Activator, 94 placed,
all 94 under: Morrowind's own underwater bubbles), `furn_moldcave_pool00` (30 of 93), the lava vents, then torches
crossing the surface (`light_tikitorch00` 9 of 671). So the gap is real but small outside the emitters; the bubbles
are the case the player meets most, and WT-5 uses them (plus `light_tikitorch00` above the surface).

## Rule (WT-S, 2026-11-29)

**One line:** while the eye is in a medium (the water), every translucent fogs itself in its own fragment shader with
the same analytic model the underwater post uses for opaque pixels (Crest's Shader API, "Industry"), from a tiny
per-frame **view-medium texture** that the medium owner writes and every translucent binds next to the froxel volume.
The air's froxel fog is skipped on that fragment (the post's water paths carry no air fog either). Framework only:
`sf_render_order_bevy` owns the format and the include, `sf_water_bevy` is the one writer; nothing names a game.

### What a translucent fragment computes

Inputs: `eye` = `view.world_position`, `pos` = the fragment's world position, `d = |pos − eye|`, `dir = (pos − eye)/d`.

1. **Mode** (texel 0 `.w`): `NONE` (0) = no view medium: the froxel path of today, unchanged. `WHOLE` (1) = the view is
   wholly under (U3, `line.x == LINE_WHOLE`): water length `w = d` (the post fogs the whole lens-to-hit distance on
   such a view, sky occluded). `PLANE` (2) = a split view (U4a waterline), the post's split path exactly: the ray's
   near-plane point `p0` at the fragment's NDC xy (reverse Z: NDC z = 1, through `world_from_clip`, as the post's
   `near_point`), `t0 = |p0 − eye|`, `s = p0.y − level` (texel 2 `.x`); `s ≥ 0` (the fragment is
   above the waterline on screen; the post leaves such pixels unfogged) → `w = 0`; else `w = t0 + fog_distance(d −
   t0, s, dir.y)` (`water_underwater.wesl` `fog`, CPU `sf_water::underwater::fog_distance`): a climbing ray stops at
   the plane exit.
2. **Water term** when `w > 0`: per channel `T = exp(−σt·w)` (texel 0 `.rgb`, σt ≥ the post's `MIN_EXTINCTION`) and
   `L = L∞·(1 − T)·view.exposure` with `L∞` = texel 1 `.rgb` = `albedo·(ambient + sun)·exp(−σt·Kd·z)` computed once
   per frame on the CPU from the view's `UnderwaterUniform` (`z` = `params.x`, `Kd` = `params.y`): exactly the post's
   analytic in-scatter (`water_underwater.wesl` `fog`, without `SHAFTS`). **The air froxel lookup is skipped.**
3. **Otherwise** (`NONE`, or `w = 0`): `froxel_fog_lookup` as today, its scalar `a` spread to rgb.
4. **Apply** with the blend mode, per channel (decision 6: the existing `froxel_fog_apply` with a vec3 `T`):
   blend `c·T + L`; premultiplied `c·T + L·α`; additive `c·T`; multiply `mix(1, c, T)`.

What still differs from the post: the post's 1 px ramp along the line (`under`) and, over the ocean, its grid line
(the waves at each near-plane texel) where the translucent has one plane (decision 4); the meniscus film is the
post's alone. (WT-V: the first draft used the eye for `s`; an eye a few cm above the surface with the lower half of
the near plane under water would then have left translucents in the fogged lower part of the screen unfogged.)

### Decisions (from WT-R "For WT-S")

1. **Census first:** WT-1 below, a measurement row; it names the owner check's prop. The rule is built whatever it
   finds (glass, emitters and light sprites exist under water in vanilla content, WT-R).
2. **Where it lives: a texture, not a material uniform.** The medium changes every frame while swimming (eye depth,
   sun); a uniform copied into each material would mark every particle/LOD/precip material changed each frame (asset
   change, bind-group re-prepare per material). A fixed `Handle<Image>` whose GPU texture the render world rewrites in
   place is the froxel volume's own pattern (`TranslucentFog`, written by `sf_atmos_bevy`'s pass): materials bind it
   once. Format: `Rgba32Float`, 3×1 texels, read with `textureLoad` (no sampler): texel 0 = (σt rgb, mode), texel 1 =
   (L∞ rgb, 0), texel 2 = (level, 0, 0, 0); layout and mode values are `const` (format). A **separate resource**
   (`TranslucentMedium { texels }`), not a field of `TranslucentFog`, so the froxel owner's writer (`sf_atmos_bevy`
   `update_volume`, which builds the whole `TranslucentFog`) needs no edit (Q6). Not Bevy's `DistanceFog` (WT-R: view
   key re-specialisation, double fog on opaque); no new mesh view bindings (CONTRIBUTING rule 4).
3. **Air fog under water:** skipped per fragment whenever the water term applies (step 2), so translucents no longer
   need U6d's clear stand-in; U6d stays a pure GPU saving (skipping the froxel passes on `Under` views).
4. **Split views:** the plane exit of step 1 (`PLANE`). Ocean waves: the level is `UnderwaterUniform.line.y` =
   `eye_y + depth` (`medium.rs:307`, the signed depth of the water query at the eye, which follows the waves), one
   plane for the whole view, like the post's flat mode; the post's grid line is a screen texture translucents don't
   bind. A translucent at a wavy waterline far
   from the eye may take the plane's side, not the wave's: accepted (rare; the surface draws over it from below).
5. **Shafts:** analytic in-scatter only, also with `SHAFTS` on. Crest fogs translucents with the fog only; HDRP gives
   transparents no volumetric multiple scattering ("Industry"). The alternative costs a second 3D texture bound in
   every translucent. Effect: in a shaft-shadowed region a translucent's in-front fog carries the unshadowed analytic
   light, a little brighter than the opaque pixels around it; owner check question 3; if seen, a later row samples
   the shafts volume inside `view_fog` (no API change).
6. **Blend modes:** as `froxel_fog_apply` (step 4).
7. **Above water looking down:** unchanged (`w = 0` for an eye above the plane; a translucent under the surface seen
   from above fails the water's depth: `water.md` "Render order", accepted gap).

### API (`sf_render_order_bevy`)

- Main world: `TranslucentMedium { texels: Handle<Image> }`, inserted by `init` beside `TranslucentFog` with a clear
  3×1 image (mode `NONE`). Consts `MEDIUM_NONE`, `MEDIUM_WHOLE`, `MEDIUM_PLANE`, `MEDIUM_TEXELS = 3`; a pure packer
  `medium_texels(sigma_t, light, mode, level) -> [Vec4; 3]`.
- Render world: resource `ViewMedium([Vec4; 3])` (default = the packer's `NONE`), the extracted `TranslucentMedium`
  handle, and `upload_view_medium` (`RenderSystems::PrepareResources`, after `PrepareAssets` has made the GpuImage):
  every frame writes the three texels (48 bytes) with `RenderQueue::write_texture` into the handle's `GpuImage`
  (`RenderAssets<GpuImage>`, as `sf_surface_bevy` `exposure.rs` reads it); a frame whose GpuImage isn't prepared yet is
  skipped. No change tracking: a write costs less than the bookkeeping. The texture and view stay the same objects,
  so material bind groups stay valid (the main-world asset is never modified; even if it were, Bevy's own
  `GpuImage::prepare_asset` reuses the texture and view on a same-descriptor update with `COPY_DST`,
  `vendor/bevy_render/src/texture/gpu_image.rs:122-147`, `:201-209`; `Image::new_fill` sets `COPY_DST` by default,
  bevy_image 0.20 `image.rs:1159-1161`).
- Consumers bind it as `#[texture(n, sample_type = "float", filterable = false)]` (`Rgba32Float` is not filterable
  without `FLOAT32_FILTERABLE`; precedent `sf_water_bevy/src/material.rs:162`). `Rgba16Float` was rejected: the level
  is a render-space y (f16 steps of 0.06 m at 100 m).
- WGSL (`translucent_fog.wesl`): `struct ViewFog { inscatter: vec3<f32>, transmittance: vec3<f32> }`;
  `view_medium_length(medium: texture_2d<f32>, world_from_clip, uv, eye, pos) -> f32` (step 1: `w`, 0 = none);
  `view_medium_fog(medium, w, exposure) -> ViewFog` (step 2); `view_fog(volume, samp, params, medium,
  world_from_clip, uv, eye, pos, exposure) -> ViewFog` (steps 1-3, the one call a consumer makes: `view.world_from_clip`,
  the viewport uv it already passes to the froxel lookup, `view.world_position`, `view.exposure`);
  `view_fog_apply(color, fog: ViewFog, mode) -> vec4<f32>` (step 4, the `FOG_*` modes). `froxel_fog_lookup` and
  `froxel_fog_apply` stay (the scalar path `view_fog` calls).
- **As built (WT-2, 2026-11-29):** `src/medium.rs` + `translucent_fog.wesl` as above; `MEDIUM_FAR` 1e30 stands for
  infinity, the shader's `MEDIUM_EXIT_MIN_RISE` twins `sf_water::underwater::EXIT_MIN_RISE`. Tests (`medium.rs`):
  layout, clear image = `NO_MEDIUM`, the wesl reads texels 0/1/2 with the Rust mode numbers, a headless app gets the
  image. The new WGSL is parse-checked only (consumers' naga checks strip unused functions) until WT-4 calls it.
- Guard (`tests/translucent_guard.rs`): a `Froxel` site must also bind `TranslucentMedium` and call `view_fog(`.
  Its `SITES` are framework sites only (`sf_lod_bevy`, `sf_precip_bevy`, `sf_surface_bevy` are `Froxel` today;
  `:66-68`); `sf_atmos_bevy` (the fog owner's own `FroxelFogMaterial`) and `mw_assets` (game) are not in it, so no
  exception is needed (WT-V: the first draft named one).

### Writer (`sf_water_bevy`)

The extract system that builds `UnderwaterUniform` (`medium.rs:516-560` `extract`: every `Camera3d` with
`WaterCamera` and a `WaterMedium`, the uniform only where `post_on`) also sets the render world's `ViewMedium`
(`ResMut` in the extract system: render-world resources are the plain params there): for the first camera of that
loop the post draws for, `medium_texels(σt, L∞, mode, line.y)` from the uniform it just built (σt = absorption +
scattering floored at `MIN_EXTINCTION`, `L∞ = albedo·(ambient + sun)·light_at_depth(params.x)` with the uniform's
`ambient`, which already holds the sky fill; mode `WHOLE` for `LINE_WHOLE`, else `PLANE`); no such camera, or the
switch off: `NONE`, written every frame. One view only, like the froxel volume (one `TranslucentFog` per app); a
second water camera under water (none today: the game's main camera is the one `WaterCamera`) would get the first
one's medium: named here, not built. (WT-V: the first draft said "highest `order`"; the extract's query carries no
`Camera`.)

**Switch:** `water.translucent_fog.enabled` (bool, default on, `Source::Guess` until the owner check, Group Water,
Scope Player, Live), a `FeatureSwitch` like `sky.froxels.enabled`; off writes `NONE` (today's look: the A/B arm). No
other tunable: σt, albedo and `Kd` are the body's look data; the texel layout and `MIN_EXTINCTION` are format/maths.

**Cost:** per translucent fragment three `textureLoad`s of a 48-byte texture, one vec3 `exp`, a few ALU; under water
the froxel `textureSampleLevel` is skipped. Expected well under 0.05 ms at 1440p even with heavy particle overdraw:
under the ~0.5 ms noise floor, so no bench row.

**Classic seam:** none (a look, not a rule). **Save:** nothing saved. **Net:** presentation only.

### Tests

- `sf_water` (exact, CPU twin of steps 1-2): `translucent_water_length(mode, eye, pos, p0, level)`: WHOLE → `d`;
  PLANE `p0` under, fragment below → `d`; `p0` under, fragment above the surface → `t0` + the exit from `p0`; `p0`
  at or above the plane → 0 (even with the eye under); a level ray (`dir.y ≤ EXIT_MIN_RISE`) → `d`. `underwater_colour` over that length equals step 2 + 4
  (blend, α = 1) computed from the packed texels.
- `sf_render_order_bevy`: `medium_texels` layout (texel indices, mode in `.w`, level in texel 2), the clear image is
  `NONE`; a source test that `translucent_fog.wesl` reads texels 0/1/2 and compares the mode against the same numbers
  as the Rust consts (WGSL cannot import them).
- Shader compile (naga, no GPU): the existing per-consumer checks (`mw_assets` particles.wesl links the include
  against the vendored bevy_pbr; `sf_surface_bevy` kickup) validate the new functions once consumers call them.
- `sf_water_bevy` headless: a camera under a flat pool → `ViewMedium` mode `WHOLE`, level = eye + depth, `L∞` = the
  `sf_water` in-scatter at that depth; a waterline camera → `PLANE`; above water or switch off → `NONE`.

### Build rows (one deliverable + its test each)

- **WT-1 census** (built 2026-11-29, results in "Census (WT-1)") (measurement, real install; a new section of the existing W0 census example
  `mw_world/examples/water_census.rs`, which already walks exterior water heights and interiors with water, counts
  only; no manifest change): every cell with water
  (exteriors at sea level 0, interiors with `water_height`), every placed ref whose NIF has a `Blend`/`Add` material
  (`mw_nif::Material::alpha_mode`; cutout candidates counted apart: `mw_assets` may turn them into `Mask`) or a
  particle emitter (`mw_nif::census::object_types`: the `NiParticleSystemController` family), whose bounds
  (`mw_nif::visible_bounds` through the ref's transform, engine space) reach below the water level; prints totals,
  the top 10 cells and models, Seyda Neen and the Vivec cells by name.
- **WT-2 format + include** (`sf_render_order_bevy`): `TranslucentMedium`, `ViewMedium`, `medium_texels`,
  `upload_view_medium`, the WGSL of "API"; this crate's tests above; no consumer yet (guard unchanged).
- **WT-3 writer + switch** (`sf_water` twin + `sf_water_bevy` writer and `water.translucent_fog.enabled`): the
  `sf_water` and `sf_water_bevy` tests above.
  **As built (WT-3a, 2026-11-29):** `sf_water::underwater` `ViewMediumMode { None, Whole, Plane }` (the writer maps it
  to `MEDIUM_*`) and `translucent_water_length(mode, eye, pos, p0, level)`, the `view_medium_length` twin through
  `fog_distance` from `p0`; tests (`underwater_tests.rs`): WHOLE / NONE / zero distance, PLANE below, above (exit
  1/rise, at two levels), `p0` at or above the plane with the eye under, level rays, packed texels = `underwater_colour`.
  **As built (WT-3b, 2026-11-29):** `sf_water_bevy` `medium.rs`: `view_medium_texels(&UnderwaterUniform)` (σt =
  `optics().extinction()`, `L∞ = albedo·(ambient + sun)·light_at_depth(params.x)`, WHOLE on `LINE_WHOLE` else PLANE,
  level `line.y`); `extract` takes `Option<ResMut<ViewMedium>>` and writes the first post camera's texels, else
  `NO_MEDIUM`, every frame; `WATER_TRANSLUCENT_FOG` / `TRANSLUCENT_FOG` (Player, live) in `TUNABLES`, bound into
  `WaterMediumSettings::translucent_fog` by `mw_environment_bevy` `bind_medium`. Tests: `medium_tests.rs` runs the
  extract on a render world (deep → WHOLE, level, `L∞` = `underwater_colour` at ∞; waterline → PLANE; above, off →
  `NO_MEDIUM` over a stale value); `water.rs` `translucent_fog_switch_registered_and_live`. No `--off` part yet.
- **WT-4 consumers** (`mw_assets` particles, `sf_lod_bevy` light sprite + proxy blend, `sf_precip_bevy`,
  `sf_surface_bevy` kickup): bind `TranslucentMedium`, call `view_fog` + `view_fog_apply`; the guard's new rule; the
  crates' shader compile checks. Too wide for one slice if it fails: split game (`mw_assets`) from framework.
  **As built (WT-4a, 2026-11-29, framework):** `fog_medium` (`filterable = false`) on `BlendProxyExt` (106),
  `LightSpriteMaterial` (4), `PrecipMaterial` (7), `KickupMaterial` (4), from `TranslucentMedium` (fixed handle, set
  at creation); shaders call `view_fog` + `view_fog_apply` at the fragment's world position (light sprites: the
  light's, a new flat varying; kick-up: the lit point on the puff). Guard: `Froxel` crates bind `TranslucentMedium`,
  call `view_fog(`, no bare `froxel_fog_lookup(`. New naga checks `far_translucents_link_the_view_fog` (`sf_lod_bevy`)
  and `kickup_links_the_view_fog` (`sf_surface_bevy`) also validate the include; precip: a source test (no naga dep).
  **As built (WT-4b, 2026-11-29, game):** `mw_assets` `ParticleExt::fog_medium` at binding 114 (`filterable = false`,
  fixed handle from `TranslucentMedium` when the material is made); `particles.wesl` calls `view_fog` at the quad's
  world position and `view_fog_apply` with the particle's blend mode (blend / premultiplied / add / multiply, as before).
  `particle_shader_compiles_per_preset` links + validates every preset plus additive and multiply blend passes and
  asserts the medium is linked; `particle_shader_fogs_through_the_view_medium` pins the binding, call and no bare lookup.
- **WT-5 owner check** (lab level `levels/water-lab.ron`, scene `level-water`, the pool): `active_bubbles00`
  (WT-1: the emitter most placed under water) under the water at ~5 and ~15 m from the ramp's foot, and
  `light_tikitorch00` (flame emitter) above the surface (a blended prop joins with WT-6),
  through the level field `placed` (record id, at, yaw; `sf_level::Level::placed`, resolved by `resolve_placed` in
  `mw_exterior_bevy/src/level/actors.rs:74`, like cell references); a reachability test over the real record db that
  `resolve_placed` yields them, their models carry an emitter, and their bounds lie below
  the pool's water level; the switch on a key. Questions: (1) swimming,
  does the far prop fade into the murk like the wall behind it; (2) does the near one stay readable; (3) no bright
  halo of fog light around a prop in a shaft's shadow; (4) at the waterline, does the prop above the surface keep the
  air's look.
  **As built (WT-5a, 2026-11-29, lab):** `water-lab.ron` `placed`: `active_bubbles00` at (15, -3.55, 0) and
  (25, -3.55, 0) (their mesh 0.45 m under the origin, so on the -4 floor, in line with the shore camera) and
  `light_tikitorch00` at (27, 1.91, 2.5) (pole 1.49 m under the origin, on the dock's +0.42 top). Reachability:
  `mw_exterior_bevy` `level::water_lab::tests::the_lab_translucents_resolve_on_the_install` (real install, skips
  without): all three resolve with a mesh carrying an emitter (1, 1, 3), the bubbles' mesh at -4.0..-3.9 m (under the
  0 m water), the torch at 0.42..2.16 m (above). Particle rise is not bounded by the test (simulated at run time).
  **As built (WT-5b, 2026-11-29, check):** WA-24 in `visual-checks/terrain-water.md`, on its own scene
  `level-water-fog` (not `level-water`: a scene `ab` needs a fixed camera, `look_comparisons_fix_everything_but_the_arm`,
  while the swim checks start the player): lab camera `bubbles` (11, -2, 0.5) under the water looking east, 12:00
  clear, Tab on `water.translucent_fog.enabled` (A true / B false), F11 for the waterline question. App test
  `the_water_lab_scene_is_registered` pins scene, camera under water, check and toggle.
- **WT-6** (`sf_atmos_bevy` `FroxelFogMaterial`, the NIF blended meshes): **PARKED (Q6)** like U6d, until session
  clouds-cloudscape's `.sessions` file is archived; then the material (`FroxelFogExt`) binds `TranslucentMedium` and
  `transparent_fog.wesl` calls `view_fog`. Until then the blended NIF meshes (glass, true blends) keep the air fog
  under water. NIF `Blend` **and** `Add` meshes both go through `FroxelFogMaterial` (`fog_translucents.rs`); before
  WT-6 only NIF particle emitters (`mw_assets`) and `sf_lod_bevy` sprites (far lights, not placeable in a lab) get the
  water fog. So WT-5 checks an emitter; the glass prop joins the check with WT-6.
