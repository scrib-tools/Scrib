# Foam in shipped games and engines (research brief, 2026-12-18)

Web research only, no code of ours read. Every claim cites a page or file read in this run. "Not found" = the source did not say. Sources read in full or in extracted text are marked (full); the others are search-result summaries and are marked (summary) and are weaker.

## Coverage honesty

Not found / not verified: Red Dead Redemption 2, Horizon Forbidden West, Ghost of Tsushima, Just Cause 3/4, Battlefield/Frostbite, TLOU2, Assassin's Creed Black Flag/Odyssey/Valhalla, Skull and Bones foam internals. Searches returned no foam technique source for any of them. (Horizon FW: only press quotes that waves "break and collapse", https://gamesradar.com/horizon-forbidden-west-dev-explains-why-its-water-looks-so-unbelievably-good, summary.) The Uncharted 4 "Rendering Rapids" SIGGRAPH 2016 slides were not found; only the 2012 Uncharted GDC deck was read. UE Water plugin and Fluid Flux: only forum threads, no authoritative source. Sierra Water: not searched.

## What was read

### Sea of Thieves (Rare, SIGGRAPH 2018 talk, full)
https://history.siggraph.org/wp-content/uploads/2022/09/2018-Talks-Ang_The-Technical-Art-of-Sea-of-Thieves.pdf
- Foam generated at FFT wave peaks (choppiness offset) and around objects crossing the surface via depth-buffer comparison, in a camera-centred window.
- "We progressively blur the result of the foam buffer with feedback to simulate the foam dispersing and to give us a softer mask"; the mask is then "blended with artist-authored textures" for a stylised look.
- Foam generation, dispersion and texture blend change with calm / normal / stormy sea state; calm shows foam only around intersecting objects.
- Not in the text: foam normals, thickness, flow advection.

### Atlas (Grapeshot / NVIDIA, GDC 2019, full slides text)
https://gpuopen.com/gdc-presentations/2019/gdc-2019-agtd6-interactive-water-simulation-in-atlas.pdf
- Foam: Jacobian of displacement per frequency band; above threshold "inject some amount of turbulent energy"; "dissipate it over time (blur + fade)"; sum from all bands at render; "modulate foam texture by turbulent energy".
- Shading: foam colour lerped with water colour by foam density; roughness increased where foam covers.
- Wakes/explosions: foam injected and evolved with same maths as wind-wave foam, wind foam and interactive foam combined (eWave solver prototype). Currently shipped wakes were "foam sprites".
- Whitecap spray particles spawned only where the foam/whitecap texture is above threshold.

### Crest (Unity, MIT; source read)
Sim: https://raw.githubusercontent.com/wave-harmonic/crest/master/crest/Assets/Crest/Crest/Shaders/Resources/UpdateFoam.compute
- Foam texture is advected backwards along the flow velocity (`worldPos - dt*velocity`), then faded `foam *= 1 - fadeRate*dt`; sources: wave Jacobian determinant ("pinch") and shallow-depth band. Same carried-amount idea as ours.
Shading: https://raw.githubusercontent.com/wave-harmonic/crest/master/crest/Assets/Crest/Crest/Shaders/OceanFoam.hlsl
- White foam = `smoothstep(1-foam, 1-foam+feather, tex)`: a threshold cut with an adjustable feather (the "cut" the owner dislikes, softened only by `Foam Feather`).
- The foam texture UV is scrolled with time (`+ _CrestTime/10`), sampled at two cascade scales and lerped, and is offset by the flow vector where flow is on.
- Foam 3D lighting: two extra samples at +dx/+dz give a finite-difference gradient of the thresholded foam, which perturbs the normal (`_WaveFoamNormalStrength`), then NdotL + Phong specular. This gives relief to the edge.
- Separate underwater "bubble" layer: same texture, blurred (mip 3), additive, tinted, with a parallax offset along the view ray, scaled by foam amount. A translucent under-layer.
Docs: https://crest.readthedocs.io/en/stable/user/water-appearance.html (full) lists Foam Feather, Foam Bubbles Parallax/Coverage, Foam 3D Lighting.

### Uncharted series (Naughty Dog, GDC 2012 deck, summary only)
https://www.slideshare.net/slideshow/water-technologyofunchartedgdc2012/12977478
- Foam stored in the flow grid, modulated by wave amplitude, output as vertex colour; foam moves with the flow field; "foam movement using a threshold operation on a gradient field".
- Foam lit on top of reflection/refraction; mixing it into refraction looks "muddy"; one foam-texture channel blends depth colour to "churn" colour for a pseudo-volumetric look.
- Formula details not in the text I could read.

### Portal 2 flow maps (Valve, Vlachos, SIGGRAPH 2010, full)
https://www.advances.realtimerendering.com/s2010/Vlachos-Waterflow(SIGGRAPH%202010%20Advanced%20RealTime%20Rendering%20Course).pdf
- Offsetting a texture's UV by flow*time is only convincing for ~first third of UV space; blend two layers offset by half a phase to hide the restart.
- Remaining problems: repetition and "pulsing" (whole surface beats in a cycle). Fixes: noise texture to offset phase per pixel ("use noise to reduce pulsing"), "offset each phase of animation to reduce repetition". Cost: 2 extra fetches (flow, noise). Written for normals; the same maths applies to any texture.

### Unity HDRP water (docs, summary level)
https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.2/manual/introduction-to-foam.html
- Two foam kinds: surface foam (light streaks/patches) and deep foam (dark streaks/patches below the surface); texture generator: red = surface, green = deep (via search summary of 17.0 pages). Simulation foam has a persistence multiplier that leaves trails. Rendering details: not found.

### World of Warships (Wargaming, SIGGRAPH 2016, summary only)
https://history.siggraph.org/?p=87572 and https://wargaming.com/en/news/siggraph-2016/
- Deformation particles carry height and foam; they also generate foam and subsurface effect. Algorithm detail not found.

### Assassin's Creed III (fxguide, summary only)
https://www.fxguide.com/?p=38193
- Precomputed shore foam, blurred with Gaussian and Perlin noise to expand it. Black Flag/later: not found.

### Offline/research for the volume problem
- Bagar et al. 2010 (TU Wien thesis, abstract read): real-time volumetric foam as separate water and foam volumes, boundary surfaces in depth maps, light attenuation by thickness; formation by Weber-number threshold. https://www.cg.tuwien.ac.at/research/publications/2010/BAGAR-2010-LPB/BAGAR-2010-LPB-thesis.pdf
- Akinci et al. 2013 (WSCG, abstract read): particle foam in screen space, multi-pass; foam looks white because many thin films reflect all light. https://cg.informatik.uni-freiburg.de/publications/2013_WSCG_screenSpaceFoamRendering.pdf
- Pixar, The Good Dinosaur: foam on the surface rendered as volumes (summary): https://history.siggraph.org/wp-content/uploads/2022/09/2016-Talks-Reisch_Simulating-Rivers-in-The-Good-Dinosaur.pdf. Offline, not usable.
- 80.lv foam breakdown (UE, not a shipped game, full): layered bubble sizes by height blending, UV distortion for motion, bubble-ID mask fade to "pop" bubbles revealing smaller ones, a subsurface-scattering volume layer under a reflective bubble layer for thickness. https://80.lv/articles/breakdown-back-approaches-to-realtime-foam-rendering/
- 80.lv Tidal (Unity): layered fractal + Voronoi noise "with added distortion to break up repeating patterns" (full). https://80.lv/articles/procedurally-generated-realistic-sea-foam-in-unity
- Wave particles (Yuksel 2007): no foam advection found. https://cemyuksel.com/research/waveparticles/

## The four problems

1. Hard white border. Found: Crest's `Foam Feather` widens the smoothstep (Crest source). Sea of Thieves blurs the foam buffer with feedback "to give a softer mask" (SoT PDF). Atlas blurs + fades the injected energy (Atlas slides). AC III blurs with Gaussian + Perlin (fxguide, summary). Note Crest's shading is the same threshold cut as ours; its fix is only feather + foam normals + a blurred under-layer.
2. Foam does not move or evolve. Found: Crest scrolls the foam UV with time and by flow, and advects the amount by the flow (source). Vlachos two-phase flow with per-pixel noise phase offset (Portal 2 PDF). Uncharted moves foam with the flow field (summary). Atlas modulates the texture by a sim value that changes every frame.
3. Same pattern at a fixed source. Found only partly: Atlas/Crest sources are wave Jacobian, which varies with the changing wave field. Vlachos' phase offset and the Tidal "distortion". No shipped-game source was found that explains randomising a fixed obstacle source (not found). A fixed pillar in still water has no moving wave field, so those sources are not a proof that games fix it.
4. Volume, not paint. Found: Crest foam normals from the thresholded height gradient plus a parallax-offset blurred bubble layer below (source). Atlas lerps colour by density and raises roughness. Uncharted churn-colour channel blends in depth colour (summary). HDRP deep foam as a dark layer under the surface foam (docs, summary). Bagar thickness attenuation (research, too costly as particles).

## What fits a raster wgpu renderer with a carried amount

Cheap and fit: UV scroll + flow advection of the texture with two-phase noise offset; wider feather; foam-height normals by finite difference; an under-layer sampled blurred with parallax; density-driven colour/roughness/alpha; blur-with-feedback on the carried grid (Sea of Thieves). Costly or off-path: particle foam volumes, screen-space particle foam, wave particles (no foam source), offline volumes.

## Try first (my judgement, not a source claim)

1. Two-phase flow-advected foam texture (Vlachos) with per-pixel noise phase and a second, differently scaled/rotated layer, so the texture slides with the current and never holds one pattern. Attacks problems 2 and 3 at the shading level; no change to the carried amount.
2. Crest-style foam normal from the gradient of the cut plus a blurred, parallax-shifted, translucent under-layer and density-driven roughness/alpha. Attacks 1 and 4.
3. Perturb the threshold with a slowly moving noise (Atlas "modulate by turbulent energy", Tidal distortion) and blur the carried grid with feedback (Sea of Thieves). Attacks 1 and 3. Randomising births with time-varying noise at fixed sources is my inference; no shipped source found.

## Open questions
- Slides of UC4 "Rendering Rapids", RDR2, Horizon, Ghost of Tsushima foam: not found; needs GDC Vault / PDF hunt.
- Crest texture scroll uses `_CrestTime/10`; whether our cut already scrolls is for the owner to check in code (not read here).
