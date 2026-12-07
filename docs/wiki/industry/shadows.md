# Shadows

## The standard technique
- **Sun: cascaded shadow maps** with a practical log/linear split, stabilised by sphere fit and texel snapping,
  blended at borders, softened by PCF or PCSS
  ([GPU Gems 3 ch. 10](https://developer.nvidia.com/gpugems/gpugems3/part-ii-light-and-shadows/chapter-10-parallel-split-shadow-maps-programmable-gpus);
  [MJP](https://therealmjp.github.io/posts/shadow-maps/)).
- **Current UE5: Virtual Shadow Maps.** A huge virtual map per light, split into pages rendered only where visible
  pixels need them, with **page caching** so static geometry is not redrawn; Nanite geometry renders into it
  ([UE VSM](https://dev.epicgames.com/documentation/en-us/unreal-engine/virtual-shadow-maps-in-unreal-engine)).
- **Cached static shadows** for far cascades and local lights; only movers redraw (Doom 2016, HDRP, UE).
- **Local lights: a budget.** A few shadowed lights chosen by screen contribution, distance fade, an atlas with
  per-light resolution; the rest unshadowed (UE, HDRP, Frostbite).
- **Contact shadows**, a short screen-space ray for small detail
  ([UE](https://dev.epicgames.com/documentation/en-us/unreal-engine/contact-shadows-in-unreal-engine); Days Gone, SIGGRAPH 2023).
- **Far shadows** past the last cascade: distance-field or heightfield shadows, or ray-traced shadows on top tier.
- **Caster culling by projected size** per cascade (UE `r.Shadow.RadiusThreshold`).

## Who ships it
| Engine | What it does | Source |
|---|---|---|
| UE5 | VSM with page cache, distance-field far shadows, contact shadows, optional hardware RT shadows | UE docs above |
| Cyberpunk 2077 | Sun and moon: up to 4 per-frame cascades (interval-based selection, culling shape of up to 8 planes, main-view and shadow-view occlusion) plus up to 4 "distant" cascades refreshed over several frames, the last covering the whole 256 km2 map. Offline time-of-day visibility (12 steps, 2 h) drops casters wholly inside others' shadows. Local lights: a fixed shadow-map budget per frame picked by visibility and distance, throttled refresh, static and dynamic slices per map. RT shadows are optional (NVIDIA). Map sizes seen in captures: [cyberpunk-frame](cyberpunk-frame.md) | [Dybisz and Witanowski, CDPR, SIGGRAPH 2021](https://history.siggraph.org/wp-content/uploads/2022/06/2021-Talks-Dybisz_Shadows-Optimizations-in-Cyberpunk-2077.pdf); [NVIDIA](https://www.nvidia.com/en-us/geforce/news/cyberpunk-2077-ray-tracing-dlss-geforce-now-screenshots-trailer.md) |
| RDR2 | Sun: 4 cascades in one atlas (1024 px tiles at medium). Local lights: spot and point shadow arrays in three resolution tiers (up to 2048x3072 spot at high); most static point lights use baked shadow cubemaps, runtime maps only near the player | [imgeself, RDR2 graphics study, 2020](https://imgeself.github.io/posts/2020-06-19-graphics-study-rdr2) (frame capture, third party) |
| Decima | Shadow technique not found in public slides we could read; talks cover area lights and AA ([Guerrilla/Kojima, SIGGRAPH 2017](https://www.advances.realtimerendering.com/s2017/DecimaSiggraph2017.pdf)). Visibility queries for shadow maps are separate from the camera query and skip occlusion ([Guerrilla, GCAP 2017](https://www.guerrilla-games.com/read/decima-engine-visibility-in-horizon-zero-dawn)). Death Stranding 2: cascades + screen-space shadows (third-party, [decima-look](decima-look.md)) | see links |
| Unity HDRP | Cached shadow maps with an On Demand update mode; point and area lights have their own cached atlas, directional cached shadows share the directional atlas | [HDRP shadow update mode](https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@16.0/manual/shadow-update-mode.html) |
| bevy_terrain | Heightfield-raymarched terrain shadow, called "RDR2-style" in its source | `docs/research/bevy-open-world-projects-2026-11-12.md` |

## Key numbers
- Bevy 0.20: at most 4 cascades; ours: 3 cascades to 205 m on High, 4 to 280 m on Ultra
  ([engine/shadows](../engine/shadows.md)).
- Bevy `ContactShadows` default: 16 steps, 0.3 m ray.
- Mudcrab (Bevy, Skyrim data): 4 cascades at 2048 squared, `maximum_distance` fitted to the streamed radius; its doc
  names distance, then cascade count, then map size as the levers (`superfargoth/docs/research/perf/README.md` Q5).
- Our local lights (local-shadows v2 presets, 2026-11-30): Medium and High 48 shadowed lamps in one 2D atlas, tiles
  128-1024 px by screen size. Godot's default atlas holds ~44 omni shadows (88 slots, 2 per omni); HDRP's code default
  is 128 shadow requests (`HDShadowManager.cs` `k_DefaultMaxShadowRequests`).
- Bevy 0.20 point light defaults: near plane 0.1 m, depth bias 0.08 m, normal bias 0.6 (`bevy_light` 0.20.1
  `point_light.rs:150-154`); ours sets near 0.25 m on the default arm (`mw_assets/src/lights.rs:279`, BG-79).

## Local-light shadow policy (sourced 2026-11-30)
| Question | Standard | Source |
|---|---|---|
| Which casters are cached as static | Author-set: UE4 Mobility Static/Stationary; HDRP per-Renderer "Static Shadow Caster" + "Always draw dynamic". UE5 VSM decides at runtime: "a Movable mesh that isn't updating" goes into the static cache | [UE movable lights](https://dev.epicgames.com/documentation/en-us/unreal-engine/movable-light-mobility-in-unreal-engine), [HDRP shadows](https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.0/manual/Shadows-in-HDRP.html), [UE VSM](https://dev.epicgames.com/documentation/en-us/unreal-engine/virtual-shadow-maps-in-unreal-engine) |
| What invalidates (VSM) | Light moves; casters move, are added or removed (pages under their bounds); WPO; skeletal animation every frame. Per-primitive Auto / Always / Rigid / Static | UE VSM |
| HDRP update modes | Every Frame, On Enable (also past a translation threshold), On Demand (script) | [HDRP update mode](https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.0/manual/shadow-update-mode.html) |
| Atlas too full | URP: one power-of-two factor halves every tile, repack, lights under the minimum dropped; never upgrades. HDRP: uniform `LayoutResize`. Godot: no free slot = no shadow, least-recently-used stealing | URP `AdditionalLightsShadowAtlasLayout.cs`, HDRP `HDDynamicShadowAtlas.cs` (Graphics master); Godot 4.3 `light_storage.cpp` |
| Resize hysteresis | Godot: time, `shadow_atlas_realloc_tolerance_msec` 500 (`light_storage.h:368`), no size ratio | Godot 4.3-stable |
| Update budget | S&box: `(frames since drawn) * exp(6 * screen size)`, 8 updates per frame, new and moved lights bypass; HypeHype: a priority queue over frames | [sbox-public 8f20bf9](https://github.com/facepunch/sbox-public/commit/8f20bf944f72b0e527e818a54ea936449fc9dc32), [HypeHype 2025](https://advances.realtimerendering.com/s2025/content/s2025_stb_lighting_v1.1_notes.pdf) |
| Light over the count cap | Dropped (HDRP, Godot) or every tile shrunk (URP, HDRP atlas); no engine found fading on a count cut. Godot fades shadows by distance (`distance_fade_shadow`) | as above |
| Lamp's own model | Per-light caster masks exist (Godot `shadow_caster_mask`, HDRP custom shadow layers, UE Cast Shadow); a written rule "exclude only the fixture" not found | [Godot Light3D](https://docs.godotengine.org/en/stable/classes/class_light3d.html) |

## Where Scrib stands
Match: shadowed-light budget with importance and hysteresis, selection all around the viewer, on screen or not;
lamp faces in one 2D atlas with per-light tile size by screen size (default since 2026-11-20). Local-shadows v2
(behind `shadow.lamp.v2`, 2026-11-30) adds the standard cached static layer + dynamic over a copy, author-marked
statics and an aged priority queue; its non-standard parts (upgrade pass, shrink reserve, queue floor, count-cut fade)
are listed in `docs/reviews/local-shadows-audit-2026-11-30.html`. The importance is range over distance, with no sun
or ambient term. Gaps against UE5/RDR2: no per-cascade size-based caster culling, no distance-field far shadows beyond
terrain, no static cascade cache (far cascades are held up to 4 frames).
Contact shadows: sun and moon, lamps on High and Ultra. Screen-space shadows for the lamps beyond the budget
(Days Gone's Bend SSS; no extra views, fits our CPU-bound frame): [Crimson Desert](crimson-desert.md). See
[engine/shadows](../engine/shadows.md), [engine/lights](../engine/lights.md) and [ledger/shadows](../../ledger/shadows.md).

## Sources
- `superfargoth/docs/specs/shadows.md` "Industry comparison"; `superfargoth/docs/research/shadows/README.md` s3;
  `superfargoth/docs/specs/industry-audit.md` rows 13-14.
- Web research done 2026-11-12. Not found: RDR2 cached far-cascade detail, Decima shadow cascade and local-light detail, HDRP max shadowed lights.
- Research 2026-11-29: [shadows-literature-2026-11-29](../../../superfargoth/docs/research/shadows-literature-2026-11-29.md) (HypeHype 2025 persistent atlas, static/dynamic maps, octahedral omni via cube-then-convert; Hitman atlas; Bo Li static cache 0.84 ms for 2,507 lights on PS4; RAGE: GTA V/RDR2 only, no Rockstar talk); [shadows-ecosystem-2026-11-29](../../../superfargoth/docs/research/shadows-ecosystem-2026-11-29.md) (Makepad local_shadows.rs policy, DynamicLighting-Bevy, Godot, Wicked redraws all, SPUD/Mudcrab 4 lights per frame, OpenMW sun only; Bevy #26161 closed). Gap: HPG/EGSR/JCGT blocked (403/404).
- Sourced review 2026-11-30 (UE, HDRP/URP source, Godot 4.3 source, S&box, Bevy 0.20.1): table above;
  `docs/reviews/local-shadows-audit-2026-11-30.html`. Not found: UE physics sleep and caching, HDRP per-quality max shadows.
