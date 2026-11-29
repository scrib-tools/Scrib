# Translucents underwater: water fog on blended surfaces (WT, M6 underwater follow-up)

Split from `water-underwater.md` (41 KB, over the spec size guideline); that spec's "Later" pointed here ("fog on
translucents underwater"). Owner of the system: Water (`docs/SYSTEMS.md`). Status: research (WT-R, 2026-11-29); the
rule (WT-S) and its review (WT-V) follow.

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
