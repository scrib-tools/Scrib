# Cyberpunk 2077: one frame, pass by pass

**The raster frame is a classic deferred renderer: partial depth prepass, a small G-buffer, screen-space shadow and AO
buffers, tiled compute lighting, then SSR, composite, TAA and post.** This page is the pass list; what each technique
gives the look is in [Cyberpunk: the look](cyberpunk-look.md).

Both sources are third-party captures of the December 2020 launch version, no ray tracing, no DLSS. Neither gives ms
per pass, and later patches are not covered. Both authors mark many names as guesses, kept here as "(?)".

- **[Z]** [Zhang, 2020-12-12][z]: RenderDoc and PIX, 1080p Ultra, GTX 1070; a day street and a night river bank.
- **[P]** [c0de517e, 2020-12-17][p]: RenderDoc, High, GPU and resolution not stated; "wild guesses" in the author's words.

DX12, with one graphics, one compute and one copy queue; about 500k resource descriptors in one heap [Z].

## The frame ([Z]'s order, [P] added)

| Stage | What was seen |
|---|---|
| **1. UI and billboards** | In-world screens drawn first, copied into a "mega texture" [Z] |
| **2. Early maps** | Top view depth, D16 2k, about 400 instanced draws, use unknown (sky visibility or minimap?); two dispatches on a 64x64x64 RGBA16F volume (?); terrain layers at 1k; ocean wave height from a mask and noise [Z] |
| **3. Depth prepass** | D32 + stencil [Z]; partial, only to cut overdraw [P] |
| **4. G-buffer** | RT0 RGB10A2 albedo + object mask; RT1 RGB10A2 world normal; RT2 RGBA8 metallic, roughness, emissive or translucency; RT3 RG16F motion. Stencil marks body, face, hair and foliage. Order: static, ground and emissive, animated, foliage, decals, fur [Z]. Instanced, bindless, few shaders, no GPU culling seen; moving objects in a separate pass [P] |
| **5. Decals** | Depth writes off; mesh decals, and projected decals in tight boxes that skip moving objects by stencil; they read a copy of the normals [P] |
| **6. Derived buffers** | Half-size depth [Z], min-max depth pyramid [P]; dilated mask of moving objects, foliage and fur for TAA; reflection mask; sky mask [Z]; normal + roughness packed into RGBA8 [P] |
| **7. AO** | 960x540, so half of 1080p [Z]; bent normals and cones, bilateral + temporal filter, HBAO/GTAO family (?) [P] |
| **8. Sun shadows** | 4 cascades in a 4k 16-bit array [Z]; a 5-entry array, the fifth close to cascade 0 [P]. Resolved to a full-resolution screen buffer before lighting [Z][P] |
| **9. Local shadows** | Drawn at 1k, converted to 10 slices of RG16 (VSM?) [Z]; 512 and 256 maps, five drawn in the captured frame, arrays of 10 or 20 slices [P] |
| **10. Sky and probes** | Sky cubemap, 7 mips, R11G11B10F; environment probes as 512x256 dual paraboloids, 6 mips, 32 per array, about 6 arrays in the street [Z]; updated over several frames [P] |
| **11. Light lists** | Clusters of 32x32 px with 64 depth slices [P]; compute-built 3D index textures (?) [Z] |
| **12. GI volume** | 64x64x64 around the camera, holding indices to irradiance (?) [Z][P]; very soft [P] |
| **13. Local fog volume** | 240x136 and 120x68, 128 slices each [Z]; temporal reprojection, the march stops at scene depth, which can leak [P] |
| **14. Direct light** | 16x16 tiles, indirect compute [Z][P]; separate diffuse and specular RGBA16 outputs; short contact shadows marched in the light shader [P] |
| **15. SSR** | Full resolution, R11G11B10F + a reflectivity mask, reads the previous frame [Z][P]; blue-noise dither, noisy [P] |
| **16. Composite** | Probes, SSR, AO, GI and direct light, with specular also kept apart [P]; then screen-space skin, eyes, extra darkening, fog, water reflection [Z] |
| **17. Transparents** | Lit through a light chart computed beforehand; glass writes a blur amount, compute makes 3 blurred mips [P] |
| **18. TAA and upscale** | Full screen; transparents at 1/2 and 1/4, then upscale and sharpen [Z] |
| **19. Post** | Bloom in 6 half-size steps, half-resolution lens effects, colour-grading LUT, LDR, GUI with its own compute bloom, film grain [Z] |

## Where the captures disagree

- **Transparents:** [Z] lists them after TAA, [P] before the last temporal pass.
- **Motion vectors:** part of the base pass [Z], or camera motion first and then a moving-object pass [P].
- **Local shadow sizes:** 1k [Z], 512 and 256 [P]. The settings differ (Ultra and High).
- For shadows, CD Projekt's own talk wins over both: [Shadows](shadows.md), Cyberpunk row.

Neither covers exposure, tone mapping, rain and wetness, crowds, GPU skinning or the insides of hair and skin.

## Sources

- [Zhang, Rendering analysis: Cyberpunk 2077][z]; [c0de517e, Hallucinations re: the rendering of Cyberpunk 2077][p]
- Capturing the retail game ourselves (tools, licence clauses):
  `superfargoth/docs/research/look-cyberpunk-decima-2026-12-07.md` section 9.

[z]: https://zhangdoa.com/rendering-analysis-cyberpunk-2077/
[p]: https://c0de517e.blogspot.com/2020/12/hallucinations-re-rendering-of.html
