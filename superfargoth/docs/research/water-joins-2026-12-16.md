# Water joins: river to sea, lake, river (research notes, 2026-12-16)

Scope: how engines and games join water bodies. Every claim has a source opened in this run. "Inference" marks my own reasoning. "Not found" marks gaps.

## 1. Shipped engines

### Unreal Water plugin (public docs only; no source read or copied)
- All bodies share one mesh and "blend seamlessly together"; the mesh is a camera-visible quadtree of tiles; a body added to the scene adds or removes tiles. Rivers use transitional materials for River-to-Lake and River-to-Ocean; only manual step is matching colours. https://dev.epicgames.com/documentation/en-us/unreal-engine/water-meshing-system-and-surface-rendering-in-unreal-engine
- River bodies have two extra material slots (ocean and lake transition). Where neither has a transition material, "Overlap Material Priority" (-8192..8191, higher wins) picks the material. Rivers drive motion from spline-point velocity written to a flow map, not from waves; Oceans/Lakes waves "attenuate the more shallow the water is". Each body draws into a Water Info Texture through its Water Info Material; Shape Dilation grows the geometry in that texture. River depth is per spline point. A river that carves a lake's terrain should use Min blend so it does not raise it. https://dev.epicgames.com/documentation/unreal-engine/water-body-actors-in-unreal-engine?lang=en-US
- A Japanese forum answer says tiles are distance-based and, where bodies overlap, each tile is assigned to one body by Overlap Material Priority (read from a search snippet, thread not opened): https://forums.unrealengine.com/t/shallowwaterriver/2738013
- Known weak spots, user reports: hard or sharp seam between river and lake ("often a limitation of the current Water Plugin"), https://forums.unrealengine.com/t/hard-sharp-visual-transition-between-river-and-lake-components/2731263.md ; river-to-ocean in 5.5 does not blend seamlessly; a reply suggests river area should make its own waves rather than receive ocean Gerstner waves, and that multiple river entries need a custom system (distance to nearest water, stencils, render targets). https://forums.unrealengine.com/t/how-to-setup-a-water-material-for-a-river-to-ocean-transition/2660207
- Reading: UE gives one surface mesh, one owning body per tile (priority), per-body material, river = flow map and no waves. Wave attenuation is by depth only in the docs. Not found: documented wave-current attenuation.

### Unity HDRP water
- Surface types Pool, River, Ocean/Sea/Lake; water mask texture attenuates ripples (green) and swell/agitation (red); current map: RG = direction, B = strength, neutral (1, 0.5, 1); ocean sets it in Swell, river in Agitation. Sample scenes: Island uses a mask to remove swells near an island; Glacier uses river water, a deformer for a waterfall, and a current simulation. https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.1/manual/water-create-a-current-in-the-water-system and https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.2/manual/settings-and-properties-related-to-the-water-system.html (via search snippets); current-map page opened.
- The current-map page does not say current changes wave shape, and does not address joining ocean and river. Volume Priority is for underwater rendering when surfaces overlap (snippet from the 17.x properties page). Not found: any HDRP document on river-to-ocean joins. Each HDRP surface is separate; I found no blend between them.
- Reading: HDRP's tool for "calm the sea here" is the water mask (a painted or decal attenuation field), the same idea as our "sea's share".

### Crest (Unity, MIT) - read in source, repo at commit 03cad6837584918bfcc9c8cb54b8888b987178cc (Crest 4 line; README says Crest 5 exists separately)
- One ocean surface everywhere; rivers and lakes are inputs written into it: spline RegisterHeightInput sets the water level, RegisterFlowInput sets flow, ShapeFFT adds waves along the river. Lake at another altitude: height input covering more than the lake. Bordering bodies, including an ocean, work poorly with material override because a tile can overlap two bodies. https://crest.readthedocs.io/en/4.23.0/user/water-bodies.html
- Wave attenuation is by depth only: `Shaders/OceanInputs/GerstnerShared.hlsl:28-31` reads sea-floor depth, `:45-53` ramps waves down when depth < half wavelength via `_AttenuationInShallows`. No flow term in that file (grep for "flow" returns nothing there).
- Flow only advects normal-map sampling and foam: `Shaders/OceanNormalMapping.hlsl:57-82` (`ApplyNormalMapsWithFlow`), `Shaders/OceanHelpersNew.hlsl:115-118` (`SampleFlow`, weighted sum across LODs), `Shaders/Ocean.shader:391,407`.
- Inputs combine additively (flow `Shaders/OceanInputs/FlowAddFlowMap.shader:20` `Blend One One`; waves `AnimWavesGerstnerBatchGeometry.shader:20`), height is set (`AnimWavesSetHeightToGeometry.shader:18` `Blend Off`), a removal input uses `BlendOp Min` (`AnimWavesRemoveGeometry.shader:13`), and a clip-surface discard exists (`Ocean.shader:183-187`).
- Licence MIT: `LICENSE` line 1 and https://github.com/wave-harmonic/crest.

### Games
- Uncharted 3 (GDC 2012): flow shader scrolls normal-map UVs by a vector field; the ocean grid encodes flow, foam and amplitude multipliers, foam as vertex colour; depth-based colour and refraction jitter. No river-to-ocean blending described in the slides. https://www.slideshare.net/slideshow/water-technologyofunchartedgdc2012/12977478
- Far Cry 5: talk exists (river, lake, ocean, waterfalls; half-precision compute); the 80.lv summary has no join details; slides not found. https://80.lv/articles/the-gdc-talk-water-rendering-in-far-cry-5 . Related deck says sloped river water broke planar reflections: https://www.advances.realtimerendering.com/s2018/The%20Challenges%20of%20Rendering%20an%20Open%20World%20in%20Far%20Cry%205%20(With%20Notes).pdf (snippet only).
- Horizon Forbidden West, Sea of Thieves, RDR2, Assassin's Creed, Witcher 3: nothing sourced on river joins. Only interview quotes on HFW wave effort (https://gamesradar.com/horizon-forbidden-west-dev-explains-why-its-water-looks-so-unbelievably-good). Not found.

## 2. Physics a player notices at a mouth
- Waves against a current lose group velocity, grow, steepen, and are blocked when group velocity reaches zero; steepening usually ends in breaking; blocking removes high frequencies first, so the mouth is a low-pass filter on incoming waves (Doppler: omega = sigma + kU). Sources (search excerpts, PDFs not read in full): https://www.frontiersin.org/articles/10.3389/fmars.2021.708258/pdf , https://data-ww3.ifremer.fr/BIB/Suastika_Battjes_WAVES2005.pdf , https://data-ww3.ifremer.fr/BIB/Chawla_Kirby_JGR2002.pdf , https://iris.univpm.it/handle/11566/357219
- Plume fronts are sharp density fronts, often visible as a foam line from surface convergence and downwelling; debris gathers there; fronts can resuspend sediment. Colour and roughness change at the front: not found in sources. https://www.usgs.gov/publications/coastal-river-plumes-collisions-and-coalescence , https://pubs.usgs.gov/publication/70036612
- Published real-time treatment of flow-aware wave attenuation: not found. Engines use depth only (Crest, UE docs). Inference: a game version is a frequency-dependent amplitude scale by the current component opposing wave direction, high frequencies first.

## 3. Lake and river to river
- Lake: Crest sets lake altitude with a height input; UE has a lake transition material slot on the river; both report problems at borders. Inference: lake is flat, so the river's last point must reach the lake level (or end in a drop), and the share field is simpler than the sea (no waves to calm, only ripple).
- River to river: UE needs a custom system for several river entries (forum above); Crest adds flows (`Blend One One`). Not found: a shipped treatment of a tributary at an angle with unequal levels. Inference: blend flow vectors by weight, level by max/lerp over the zone, foam line along the seam.

## 4. Open-source worth reading
- Crest (MIT, read above). Best reference for "inputs into one surface" and depth attenuation.
- tuxalin/water-shader (listing says MIT), Arnklit/WaterGenGodot "Waterways" (licence not confirmed), Boujie Water Shader (listing MIT): found by search, source not read; unconfirmed. None found that joins a spline river to an FFT sea.
- Avoid as port source: Unreal source, anything AGPL/GPL-2.0-only.

## Our code
- `superfargoth/crates/sf_water/src/joins.rs:1-13` states the current design: `river_ness` fades the ribbon over the overlap, citing UE transitions.
