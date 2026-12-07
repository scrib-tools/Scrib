# Look research: Cyberpunk 2077 (REDengine 4) and Decima, raster path (2026-12-07)

Current summary, read first: `docs/wiki/industry/cyberpunk-look.md`, `cyberpunk-frame.md` (pass list), `decima-look.md`.

Scope: published sources only, opened in this run. "3P" = third-party frame analysis or review, not the studio.
"Inference" = mine. No recommendations. Not covered here (already in our notes): Cyberpunk sun/local shadows
(Dybisz/Witanowski), Tremblay streaming/animation, Decima visibility, Nubis clouds, GPU placement.

Reality check first: for both engines, very little GI/AO/reflection/material detail is published by the studios.
Most of what exists is below. The Cyberpunk lighting talk (GDC 2022) is members-only; only its abstract is public.

## 1. Global illumination, ambient light, sky occlusion

**Cyberpunk (raster baseline)**
- CDPR (Knapik, NVIDIA interview): the pre-RT GI is "GI Probes", a hybrid system covering only lights within a set
  distance of the camera, at a fixed world-space resolution set by hand per location, typically 1.5 m to 4 m. It gives
  indirect diffuse only; Ultra/Psycho added a more precise indirect diffuse for sunlight. Only a few on-screen lights
  can cast shadows; the rest leak through walls, objects, characters.
  https://www.nvidia.com/en-au/geforce/news/cyberpunk-2077-ray-tracing-overdrive-mode-interview/
- 3P (one RenderDoc capture, High, no RT/DLSS; the author calls it speculation): indirect light read from 64^3 volume
  textures centred on the camera, "very soft/low-frequency", indirect shadows barely visible; applied uniformly to
  moving and static objects. Contents of the volume not decoded.
  http://c0de517e.blogspot.com/2020/12/hallucinations-re-rendering-of.html
- CDPR area-light talk: a "portal light" system lets local lights sample sky energy and colour; one large capsule
  light with a portal gives sky light down an alley or through a window, so low-sky-visibility spaces get enough light
  from a single light. (Cost not given.) See section 6 for the source.

**Decima, Horizon Zero Dawn (studio interview, lead lighting artist)**
- Irradiance volumes replaced lightmaps (no lightmap UVs). Sun bounce was baked at four points in the day/night cycle
  and blended over time. A separate static indirect volume covers non-moving lights. The renderer voxelizes the world
  (albedo, normal, translucency) into a voxel cache that is re-lit per time of day for colour bounce.
  https://80.lv/articles/horizon-zero-dawn-interview-with-the-team (quotes mirrored at
  https://www.resetera.com/threads/guerrilla-games-tech-artists-explain-how-decimas-lighting-and-render-systems-work.54431/)
- A baked sky-visibility term works as a volumetric 3D AO map, masking skylight on static objects (darker forests,
  also at distance). A dynamic skylight lights everything from sky colour in all directions. Same source.
- The irradiance volumes are described as multilayered lightmaps with 3D positions and directions tied to probes,
  used for static and dynamic objects alike (ResetEra mirror above).

**Decima, Death Stranding 2 (3P)**
- Binary Dinosaur (PC/PS5 review, RTX 5060 8 GB / 5800X3D test rig): not ray traced; "samples probes at run time via
  irradiance volumes" with caching; cascaded shadow maps, screen-space shadows, analytical AO; man-made lights are
  area-light spotlights with soft shadows. https://binarydinosaur.co.uk/death-stranding-2-pc-steamdeck-ps5-ps5-pro-technical-review
- Cost listed there: RT reflections, textures (VRAM), LOD and terrain are the largest; clouds vary with screen
  coverage (Very High about 42.8% more costly than High). No per-pass ms.
- A GameGPU summary (search snippet only; page not opened, Steam copy 403/empty on detail) claims probes plus
  screen-space GI; unconfirmed.

## 2. Materials

**Cyberpunk** (CDPR technical art director, Substance article, not a talk)
- Layering is used on nearly all models, terrain included: a library of shared tileable materials (Substance
  Designer templates: albedo, normal, roughness, metalness) blended per object with sparse masks. "More texel density,
  with a fraction of the original disk size." Each pixel flattens its layers at render time; in-engine, compute shaders
  bake visible layers into a runtime texture; masks are stored as compressed data tiles packed by surface coverage.
- "Microblends": heightmap-alpha masks with a dedicated normal map for in-between blending.
- Material overrides per template predefine variants (weathering, wetness for concrete); no parameter values given.
  Variation is tints and microblend masks, not baked variants.
  https://magazine.substance3d.com/cyberpunk-2077-a-world-full-of-substance/
- 3P (capture): G-buffer is a plain deferred layout: normals 10.10.10.2; metalness, roughness, translucency, emissive
  8.8.8.8. Hair looked like multiple depth slices (author unverified). (c0de517e link above.)
- Skin and hair shader parameters are documented only by the modding community
  (https://wiki.redmodding.org/cyberpunk-2077-modding/for-mod-creators/materials/configuring-materials/hair-and-skin-material-properties);
  I did not open it in full, so no claims taken from it.

**Decima** (Horizon Zero Dawn interview): switched from a custom BRDF to GGX; alpha-tested vegetation drawn with a
depth-only early occluder pass that does the alpha test, then a geometry pass with fixed-function depth test ("an alpha
test is incredibly expensive"). Rock faces around 300 m replaced by a voxel-based low-poly mesh reusing landscape
material data. (80.lv link above.)
Decima, Horizon Forbidden West water: breaking waves from Houdini sims baked to localized surface deformation, foam from
vertex colour; she lists foam undersampling/popping as known limits. Not a look-per-ms source.
https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-Water-Malan.pdf (text read, ~31 KB; no ms found)

## 3. Reflections

- Cyberpunk, 3P capture: SSR at full resolution using the packed normal/roughness buffer; "quite a lot of noise" even
  with blue-noise dithering; the composite appears to combine specular probes, SSR, SSAO, diffuse GI and analytic
  lights (c0de517e link). A texture array of unwrapped probes is updated incrementally across frames with mips
  generated on the fly (layout uncertain, per the author).
- Cyberpunk, CDPR: RT reflections are one bounce in the RT presets (Overdrive: two). Not raster.
- Decima HZD interview: "real-time raytraced reflections" (the interview's wording for screen-space/world ray
  marching is unclear; I did not find a definition), with local cubemaps perspective-corrected and global ones
  projected at infinity; outdoor cubemaps renormalized for time of day and weather. (80.lv link.)
- Decima 2017 deck, spherical area lights: Karis' light-bending point-light trick with one Newton iteration on N.H
  gives a more natural sun reflection at low angles; "may be virtually free" relative to the whole light shader. Slides
  5-16 of https://www.advances.realtimerendering.com/s2017/DecimaSiggraph2017.pdf (speaker notes read via pdftotext).

## 4. Ambient occlusion and contact shadows

- Cyberpunk, 3P capture: half-resolution SSAO producing bent normals and aperture cones, bilateral filter plus temporal
  reprojection, "probably something along the lines of HBAO-GTAO" (author hedges).
- Cyberpunk, CDPR (area-light talk): contact-shadow logic was moved out of the deferred lighting shader into the shadow
  mask pass to cut register pressure (VGPRs back to the original count).
  https://history.siggraph.org/wp-content/uploads/2022/06/2021-Talks-Sikachev_Area-Light-Sources-in-Cyberpunk-2077.pdf
- Decima: baked sky visibility as AO (section 1). Death Stranding 2: "analytical AO" and screen-space shadows (3P).
- Decima SIGGRAPH 2017 and the water talk say nothing on AO.

## 5. Fog, volumetrics, local light volumes

- Decima / Kojima Productions (2017 deck, slides 17-27, notes): analytic height fog (single scattering, single scale
  height, closed form derived by the speaker) combined with a Bruneton/Elek-style precomputed atmosphere. Precomputed
  LUTs hold in-scatter plus sun and sky light (the transmittance LUT replaced by sun and sky LUTs) for two weather types
  (sunny, dense fog) so weather needs no runtime precompute. Fog = alpha blend of background sky and (sun + constant
  ambient). Meant for photo-real aerial perspective plus artistic dense/coloured fog in one model. No ms given.
- Decima HZD interview: sunlight uses a volumetric height fog with tweakable god rays, quality adjustable per cascade,
  volumetrics write depth for particles/effects. (80.lv.)
- Cyberpunk, 3P capture: volumetric lighting in a 3D texture with temporal reprojection; ray marching stops at scene
  depth (author's guess: performance), causing disocclusion artifacts and leaks.
- Cyberpunk lighting: clustered deferred, 32x32 screen clusters with 64 z-slices (3P, inferred from the capture).
- Cost hints for Cyberpunk PC settings (search-result snippets, pages NOT opened, rough, launch-era 2020): Tom's
  Hardware said lowering Volumetric Fog Resolution gives roughly 10-15% fps; PC Gamer put SSR off at about 12%.
  Unconfirmed.

## 6. Area lights, light counts, transparency (CDPR, primary)

Area Light Sources in Cyberpunk 2077 (SIGGRAPH 2021 Talks; Sikachev et al.; 2 pages):
- 100% analytical capsule lights (not sampled): representative direction = closest point on the capsule to the
  roughness-weighted ray between normal and reflection; energy attenuated by solid angle ratio, grazing angle and
  sphere radius. Spot-capsule lights add spot attenuation, which avoids leaks and shades fewer pixels with tiled culling.
- Shadows for them: perspective shadow maps for spot-capsules, positioned behind the light so the FOV matches.
- Cost: capsule lights vs point lights about 30% overhead; deferred lighting pass for a scene with about 60 area lights
  took about 2 ms on Xbox One X at 2488x1400 light-buffer resolution; shader 64 VGPRs standard material, up to 84 for
  the most complex. Neon/ads/fluorescents are the use case; "very high numbers" of area lights were used.
- Rectangular LTC lights were rejected: unstable at grazing angles, branchy and expensive.

Transparency Rendering in Cyberpunk 2077 (same group; primary):
- Decoupled particle lighting (compute, lit into a texture then sampled): about 0.5 ms on PS4 with a 1024x1024 DPL
  texture. Dual-source blending for glass tint plus additive. Deferred distortion buffer: under 1 ms resolve plus 0.3 ms
  accumulation on Xbox One X at 2160p in a heavy frame. Parallel-slab refraction approximation for flat glass.
  https://history.siggraph.org/wp-content/uploads/2022/06/2021-Talks-Sikachev_Transparency-Rendering-in-Cyberpunk-2077.pdf

Light counts after RT (CDPR/NVIDIA interview): RTXDI shadows every on-screen light, "a hundred or even more";
Overdrive handles "hundreds or more". Before that, only a few lights could cast shadows. (NVIDIA link in section 1.)

## 7. Exposure, tone mapping, colour grading

- Cyberpunk: CDPR's material article says Substance Painter got a custom tone mapper matching the in-engine one
  (no curve given). c0de517e lists "tone-mapping and auto-exposure" in post only.
- Decima HZD: an "Ambience Manager" drives colour correction (2D and 3D LUT), exposure and post effects over time
  (80.lv). Decima 2017 deck: tonemapping happens before AA; output encoded sRGB or PQ into a 10-bit format (slide 62).
  Killzone: half-float baked lighting for HDR range (ResetEra mirror).
- Cyberpunk lighting goal "a living, digital film set", fully dynamic 24 h cycle with living weather, physically
  accurate lights (GDC 2022 abstract, only the abstract is public):
  https://www.gdcvault.com/play/1027959/Advanced-Graphics-Summit-Cyberpunk-2077

## 8. Antialiasing and upscaling

**Decima 2017 deck (slides 29-64, primary; PS4 / PS4 Pro)**
- SMAA took up to 2 ms looking down at Horizon grass, 3x slower than looking at sky; target for AA was under 1 ms.
- Final: FXAA plus a custom 2-frame TAA plus UI composite, at most 1 ms per frame on PS4 at 1080p. Camera jitter between
  pixel centres (horizontal on odd, vertical on even frames), FXAA then resample with a sharpening 4-tap kernel. It
  reuses only the previous frame's AA input (not accumulated output), so no long ghost trails; history reject outputs
  the unsharpened current pixel. Reasons given: thin geometry, AA after VFX/DoF/vignette, half-res motion buffer, some
  objects without motion vectors.
- Checkerboard 2160p on PS4 Pro: rendering pixel corners (not centres), no native-res hints, everything including
  alpha-tested/blended and post at checkerboard res, FXAA before the corner resolve via a 45-degree "tangram" layout;
  resolves in under 2 ms. "Values detail over sharpness."
- Decima, Death Stranding 2 PC (3P): Nixxes port has Pico (TAA reconstruction), FSR 3.1, XeSS, DLSS 4; DLSS 4 judged
  best; consoles show shimmer on thin edges, distant geometry, grass, hair. Binary Dinosaur link above.
- Cyberpunk (3P capture): temporal reprojection "solid and coherent" with occasional swimming; TAA mask seen but unclear.

## 9. Capturing the retail game ourselves (checked 2026-12-07, not done)

- Reported on the retail game: RenderDoc and PIX (2020, the two captures in `cyberpunk-frame.md`), Nsight Graphics GPU
  Trace (April 2026, RTX 4090: whole-frame timeline, no pass markers, so pass limits are inferred;
  https://wccftech.com/how-to/how-to-profile-modern-pc-games-with-nvidia-nsight-graphics/). None confirmed on game 2.5
  or a 4060 Laptop. RenderDoc's FAQ says capture changes timings (https://renderdoc.org/docs/getting_started/faq.html).
- User agreement (https://regulations.cdprojektred.com, same clauses in https://store.steampowered.com/eula/1091500_eula_0):
  point 21 forbids to "reverse engineer, or attempt to obtain or use source code of, decompile, or disassemble our
  Games" unless the law allows it; point 22 forbids "unauthorised third party programs that collect information about
  our Games and/or Services"; point 25 forbids text and data mining. Whether a frame capture falls under these is the
  owner's call; the recommendation given was not to capture.
- No published breakdown gives ms per pass. Alternative: the built-in benchmark, one setting changed per run.

## Not found

- Any CDPR or Guerrilla/Kojima publication with ms per pass for GI probes, SSR, SSAO, volumetric fog, or tone mapping.
- Cyberpunk GI probe layout, update cost, or a primary description of its raster GI beyond the NVIDIA interview.
- Cyberpunk skin/hair/wetness shader internals and rain/wetness cost (only modding docs and the material article).
- Horizon Forbidden West / Burning Shores / Death Stranding 1 GI, AO, reflection, fog, material talks; Guerrilla's
  SIGGRAPH 2022 Real-Time Live page lists no technical content (https://guerrilla-games.com/read/siggraph-live-decima);
  the Guerrilla publication list (first page of 55) had only clouds, UI, AI, tools entries.
- Content of the GDC 2022 "Bringing Light to Night City" session (members-only).
- Digital Foundry primary text on Cyberpunk raster lighting or Decima rendering; searches returned only forum
  summaries and settings guides. The Digital Foundry HFW PC interview (Nixxes/Guerrilla) was seen only via a forum
  summary, not read.
- Death Stranding 1 and Death Stranding 2 Kojima Productions talks on lighting (only the 2017 fog segment).
- Per-setting GPU ms on an RTX 4060-class GPU for any of these effects.
