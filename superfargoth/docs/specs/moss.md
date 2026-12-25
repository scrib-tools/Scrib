# Moss on stones, walls and trunks

Status 2026-12-25: slices 1 and 2 (rules, shader, switch) built; no scene and no look in the game yet (`docs/briefs/after/moss.md`). Switch `surface.moss.enabled` (off in the game), scene `level-moss`.
Part of [surface-weather.md](surface-weather.md) "Shader integration": one more look in the cover layer, which never comes and goes with the weather.

## Goal
Moss on the top and the shady side of stones, walls and trunks where the place is damp. How mossy a place is, is data of its climate. Stone and ground beside each other agree. None on
people, on things that move, on leaves, or deep under a roof.

## Industry comparison
Code opened on 2026-12-25, at these commits. Articles on 80.lv, slides on slideshare, Valve's wiki and pages on github.io were blocked; nothing is claimed from them.

- **Skyrim's projected material**, in [Community Shaders `package/Shaders/Lighting.hlsl`](https://github.com/community-shaders/skyrim-community-shaders/blob/b0451bf/package/Shaders/Lighting.hlsl):2200-2261 (GPL-3.0):
  the weight is the normal against one direction, times the vertex alpha, less a threshold, less world-fixed noise read from three sides. Off for skinned meshes (:71). No damp, no shade.
- **Blade & Sorcery's SDK**, [`Lit_Moss.shader`](https://github.com/KospY/BasSDK/blob/736d210/Assets/SDK/Shaders/Lit_Moss.shader):878-915 (a licence of its own: ideas only): how far the detailed normal looks up, times a filter on
  the stone's own height (in the hollows or on the bumps), times noise. Amount and angle are set by hand per material.
- **Unity**, [rock sample, "Deposition Moss"](https://github.com/Unity-Technologies/Graphics/blob/09e812d/Packages/com.unity.shadergraph/Documentation~/Shader-Graph-Sample-Production-Ready-Rock.md):43-46 (ideas only): moss on the tops of rocks; the same module takes sand, ash or snow by other pictures.
- **[Terrain3D `auto_shader.glsl`](https://github.com/TokisanGames/Terrain3D/blob/ea9067b/src/shaders/auto_shader.glsl)** (Godot): the ground's second picture by slope, less with height. Ground only, so a rock on it does not follow.
- **[Blender ground cover `cover.py`](https://github.com/alexderbin/sketch3d-blender-ground-cover/blob/2b699f7/components/grass/cover.py)**:421 (MIT): moss = shade^0.5 x a ramp on the water in the soil x (1 - trampling)^2. The only one that asks where moss would grow.

| | Skyrim | Blade & Sorcery | Terrain3D | Blender cover | Ours after this |
|---|---|---|---|---|---|
| Faces that look up | yes | yes | yes | ground only | yes |
| Shady side | no | no | no | shade | yes |
| Damp of the place | no | by hand | no | yes | yes, data |
| Stone and ground agree | no | no | ground only | ground only | same function |

## Reuse check
- Bevy 0.20: nothing that lays a second material by direction; no crate was found. Decals would have to be placed by hand.
- Ours: `apply_surface_layer` (`layer.wesl`), the cover array (`cover.rs`), record `surface.layer`, `surface_cover_height` and `surface_cover_blend`, the noise atlas, the shelter with its leaves. All used again.
- Look: ambientCG's Moss003 or Moss004 (the Blender project names them CC0; check at the source), or a made-up picture for the test scene.

## Owner
2026-12-25, on a list of ideas: "let's do 1-2-3 and moss on stones + archers and mages that take cover".
How much moss, and whether on houses too: `docs/reviews/sheet-moss-2026-12-25.html`, no answer yet. Every option needs slices 1 to 3.

## Design
**The look.** `CoverChannel` gets `Moss` (`sf_surface/src/cover.rs`); the arrays of two become `CoverChannel::ALL.len()` in `ActiveLayers`, `CoverLayers`, `pack`, `cover_slots`. The array has slices 4 and 5 only when a moss look is loaded.
Code that means weather cover (raise, trails, kick-up) keeps to snow and ash by name.

**How mossy a place is.** `Climate` (`sf_weather/src/records.rs`) gets `moss: f32` (0 to 1, default 0), blended over borders by `ClimateRaster::site_at`. A cell's value is worked out when it enters the window; it is no state and not saved.
Snow, ash, wet and puddle fill the cells texture, so binding 44 becomes an array of two layers (layer 1, R = moss): no new binding, the same torus and sampler. A generated world may later multiply it by its soil moisture.

**The mask,** one function `surface_moss_amount` with a CPU twin in `sf_surface/src/layer.rs`, called alike for terrain and statics:

    facing = max(ramp(up), side_share x ramp(dot(n, shade_dir)) x (1 - |up|))     0 on faces that look down
    damp   = place x (1 + leaf_gain x leaves overhead) x dry_under_roof(exposure)
    amount = saturate((damp x facing x age x patch noise - threshold) / (1 - threshold))     noise multiplies: a dry place stays bare

`shade_dir` is the side of the sky the sun never reaches, one value per world, not today's sun (moss does not wander during the day). `age` and the patches are world-fixed noise. Then the height blend of snow: moss starts in the hollows.
Pictures are read from above and from the stronger side, blended by the normal, so a wall shows no stretched stripes.

**Order and shading.** Base, moss, snow, ash, wet, puddles. Moss counts as porous, has no glints, moves no geometry. Past the look's detail only its mean colour is mixed in; the same for `CLASS_FAR`, so a rock does not change colour when its far form takes over.

**Where not.** `CLASS_DYNAMIC` never. What stands still is marked (`SurfaceGrowthReceiver`, `MeshFlags::SURFACE_GROWTH` in the `bevy_pbr` patch SW), not what moves: a forgotten mark leaves a wall
bare instead of a door green. Leaves: only opaque materials take moss, not cut-out ones.

**Ground.** The record field `ground_share` (0 to 1) scales the terrain's amount. At 1 there is no step where a stone meets the ground; below 1 the patch noise is shared, so the edge falls inside a patch.

**Cost.** `FLAG_MOSS` is set only with the switch on, a look loaded and moss in the window. Today a dry place leaves the layer at its first branch; with moss it does not. That is the number to measure: milliseconds in dry weather, on and off.

**Tunables** (`surface.moss.*`, group of the surface layer): `enabled`, `amount` (over the climates), `threshold`, `side_share`, `leaf_gain`, `patch_m`. The look's picture, tiling and `ground_share` stay in its file.

## Slices
1. `sf_surface`: channel, mask twin, `Climate.moss`, cell values. Tests: down-facing 0, people 0, the same place and normal give stone and ground the same amount at `ground_share` 1, a border blends.
2. `sf_surface_bevy` and the patch: cells array, slices 4 and 5, uniform slots (after those of the footprints), flag, shader, switch. Test: with the switch off, slots and picture are unchanged.
3. Scene `level-moss`: boulders, a wall on all four sides, a trunk, a stone half in the ground, a crate that is carried; left half damp, right half dry; panel with switch, amount, side share.
4. After the page's answer: values of the chosen option; the values of Morrowind's regions, in its own files.
