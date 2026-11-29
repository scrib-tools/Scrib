# Shadow literature 2022-2026 and Rockstar RAGE: what one architecture replaces our five? (research, 2026-11-29)

Companion to `shadows-sota-2026-11-29.md` (which already has Bend SSS, Cyberpunk, Insomniac CSM scrolling, id Tech 8, MegaLights, UE VSM docs, Olsson, SDSM, CoD IW cache, HDRP cached shadows, CRYENGINE, EEVEE; not re-researched here).
Rules followed: every claim cites a URL read in this run. `[S]` = I read the page or PDF itself; `[Q]` = only a search-result snippet or abstract was visible (page blocked or not fetched), so treat as weaker. Unsourced claims were dropped. Not-found items are in section 5.

## 1. Verdict

**The evidence points to one pattern, not to virtual shadow maps: a single persistent 2D shadow atlas with per-light slots, each slot split into a static layer and a dynamic layer, a priority/budgeted update scheduler, distance/coverage-based slot sizes, and the shadow term evaluated in a deferred pass.** This is what the most recent shipped, public, mid-range-hardware evidence uses, and it is almost exactly the "2D static+live atlas" we already have, minus the four other mechanisms.

Evidence for it:
- HypeHype (SIGGRAPH 2025, runs down to budget phones): one persistent dynamically managed 16-bit atlas, square pow-2 slots (projected maps for spots, octahedral maps for omni), resized by distance; **static maps** (static geometry) updated only when the light transform or resolution changes; **dynamic maps** (static + dynamic geometry) updated constantly; updates **load-balanced by a priority queue** across frames; shadow term computed in a separate deferred pass at 2x2 pixel quad resolution with 4-tap PCF [S] (HypeHype slides, sec. 2).
- Doom 2016 and Doom Eternal: one big atlas (8k x 8k in 2016; 4096 x 8192 D24 in Eternal), static part cached, dynamic meshes redrawn over a copy, whole map redrawn if the light moves, slot size by importance/distance/screen area [S] (Courrèges Doom 2016; Coenen Doom Eternal).
- Hitman World of Assassination (2026 frame analysis): one 14336 x 9216 D16 atlas holds sun cascades, important local lights (2048^2) and basic lights (512^2 or 256^2); a fourth, fully static sun cascade lives in a separate 4096^2 texture; many lights are rendered once at level load and never updated; about 8 maps rendered per frame [S] (Rodriguez, Hitman).
- Bo Li (Warner Bros. Games Montreal, SIGGRAPH 2019 talk, plus patent): compressed static shadow cache + per-texel dynamic mask + tiled deferred shadow; **2,507 shadowed lights on a base PS4: 0.44 ms shadow depth + 0.40 ms deferred shadow**, "under 1 ms of the whole frame" [S] (Bo Li slides). Older than 2022, but the only source with a measured many-light number on weak hardware, and the FFXVI paper (2023) builds on it.
- Rockstar's own RDR2, as dissected publicly: tiered fixed-size texture arrays per distance/quality, baked cubemaps for static lights, runtime shadow maps only near the player [S] (imgeself). Same family, with baking instead of a load-time cache.

Why not virtual shadow maps for us:
- UE VSM is built around Nanite; Epic says "if your target platform or project does not use Nanite, VSM is likely not a good fit" (search-result quote of the docs) and non-Nanite geometry is "much more expensive" to render into VSMs; a point light is a cube of six 16k VSMs; moving or rotating a light invalidates all its pages; WPO and skeletal deformation invalidate every frame [S] (Epic VSM docs).
- The MegaLights authors state that per-light VSM overhead "can accumulate really quickly pushing the entire technique outside of a reasonable 60hz budget", so even in UE5 they use VSM only for the directional light in the shipping path; with 100s of moving lights "caching schemes break"; their demo with VSM filled the 4 GB virtual page cache [S] (MegaLights slides).
- The only open implementation I found supports directional lights only; for a dynamic time of day it says "all pages would be invalidated every frame" with a moving sun (mitigation: quantise sun rotation) [S] (graphics-programming.org VSM). That removes most of the caching win for our day/night cycle. Its numbers are good for a static sun: RTX 3070, ~4M triangles, 4096^2 cascades: 2.37 ms uncached vs 0.39 ms cached.
- No source shows VSM on a 4060-class laptop with raster-only content of our shape; the only mid-range numbers are the cache-friendly directional case above.

What it replaces: the stock Bevy cube shadows with our patches, the cube-map cache, the batched pass, and the dead cache crate. One allocator, one invalidation rule (per slot: static layer invalid on light transform/resolution change or static-caster change; dynamic layer re-rendered under budget), one eviction rule.

Sun: no source argues for replacing cascades with VSM for a moving sun on this class of hardware. Shipped practice is 3-4 near cascades re-rendered per frame (RDR2/GTA V: 4 x 1024^2 on medium; Hitman: 3 dynamic x 2048^2) plus a static or slowly refreshed far layer (Hitman: static 4096^2; Cyberpunk/CRYENGINE in the prior doc). Our 3 cascades to 205 m with 2048^2 matches Hitman's dynamic setup; the missing piece is a static far layer, not a different architecture. The Hitman atlas also shows sun cascades can live in the same atlas as local lights, which would give "one mechanism" literally.

Mapping to the five symptoms:
1. Blocky: slot size by screen coverage and importance (Doom Eternal, Hitman, HypeHype) and cheap static maps can be larger because their cost is paid once; dedicated tight "closeup" maps for important casters (FFXVI: 2048^2 closeup map, FOV constrained to the character) [S]; oriented depth bias instead of large hardware bias to stop acne/peter-panning (FFXVI sec. 4) [S].
2. Casters missing/popping: a persistent slot per light with explicit priority eviction instead of per-face hashing; a full atlas that silently drops lights is a documented failure (HDRP in prior doc). The load-balanced priority queue (HypeHype) is the published answer to update spikes.
3. Lantern moves, shadow stale: moved light = its static layer is invalid (Doom Eternal: whole scene redrawn; HypeHype: static map updated on transform change). Tag lights static/dynamic at spawn; a carried lantern is a "dynamic" slot (small, updated every frame under budget), town lanterns are "static" slots (rendered once, large, never touched).
4. Sun shimmer: nothing in 2022-2026 literature found beyond what the prior doc has; the VSM write-up confirms the standard recipe: cascades snapped to the page/texel grid, light slides parallel to its near plane [S].
5. Cost: unified atlas gives one budget knob (maps per frame, atlas area). Published costs: Bo Li 0.84 ms for 2,507 lights on PS4 Base; HypeHype 1spp stochastic lighting + shadow adds 0.66 ms on Adreno 610 and ~0.35 ms on Adreno 830/RTX 4070 over sun-only (direct lighting only, excludes shadow-map rendering) [S]; FFXVI reports -31% on its lighting+shadow console cost from deferred shadows [S]. Our own number is still unmeasured (symptom 5 is an instrumentation gap, not a literature gap).

Optional second layer (only if shadowed lights per pixel gets high): evaluate shadow terms in a deferred pass (HypeHype, FFXVI, Bo Li) and, beyond ~tens of shadowed lights, sample lights stochastically (HypeHype STB runs with atlas shadow maps on mobile; MegaLights needs HW RT or VSM fallback). The 2025 CGF paper (ReSTIR-sampled shadow maps) is the only research result that selects which lights get full shadow maps by view contribution; it gives no frame times on its project page [S], so treat as a research option, not a recommendation.

Known limits: static layers cost memory (HypeHype/Hitman keep every static slot resident; Bo Li compresses them 7:1 to 100:1, ~20:1 typical [S]); a moving light never benefits from caching; 2x2-quad deferred shadows show silhouette artifacts mitigated by TAA (HypeHype) [S]; our DLSS jitter interaction is not covered by any source found.

## 2. Per venue / year

Legend: Sym = which of our symptoms 1-5 it addresses. Ship = shipped or research-only.

### 2.1 SIGGRAPH Advances in Real-Time Rendering in Games 2022-2026

I opened every year's index page. 2022 and 2023 pages were truncated by the fetcher (about 100k of 158k and 140k characters read; 2023 remainder read, 2022 tail after the Part III list partly unread). Talk titles that matter:

| Year | Title, authors | URL | Technique | Sym | Ship / cost |
|---|---|---|---|---|---|
| 2025 | Stochastic Tile-Based Lighting in HypeHype, J. Lempiainen [S] | https://advances.realtimerendering.com/s2025/content/s2025_stb_lighting_v1.1_notes.pdf | Persistent atlas (spot projected, omni octahedral), static vs dynamic maps, priority-queue update, deferred 2x2 shadow pass, stochastic light selection | 2,3,5 | Shipped on mobile+PC; +0.66 ms Adreno 610, ~0.35 ms Adreno 830/RTX 4070 vs sun-only (direct lighting only); 500 lights big-tile sampling 0.02 ms |
| 2025 | MegaLights: Stochastic Direct Lighting in UE5, Narkowicz, Costa [S] | https://advances.realtimerendering.com/s2025/content/MegaLights_Stochastic_Direct_Lighting_2025.pdf | Per-pixel stochastic light sampling; ray-traced shadows, VSM fallback for chosen lights | 5 (argument against per-light shadow maps at scale) | Shipped (UE 5.5+); 5.5 ms for 941 lights on PS5 1080p, 1 spp; VSM per-light overhead rejected beyond directional |
| 2025 | Ray Tracing the World of Assassin's Creed Shadows, Leblanc, Conte [S] | https://advances.realtimerendering.com/s2025/content/Advances%202025%20-%20Raytracing%20the%20world%20of%20Assassin's%20Creed%20Shadows.pdf | Mentions CSM plus a secondary 1k^2 shadow map, 128 m coverage, 4x4 tiles, time-sliced over 16 frames, used for RTGI probe lighting; "CSM has optimized occluders" | 2 | Shipped; the shadow content is incidental to GI, not the main shadow system |
| 2025 | Fast as Hell: idTech8 GI, T. Sousa; Assassin's Creed ... | (listed [S]) https://advances.realtimerendering.com/s2025/index.html | GI, not shadow maps | - | - |
| 2022, 2023, 2024, 2026 | No talk on shadow maps in the visible lists (2022: Lumen, UE5 RT, Nubis, Unity Enemies; 2023: HypeHype architecture, Nubis3, CoD terrain, Substrate, Callisto; 2024: Neural light grid, Serac, Caldera, VRS, Frostbite GI, hemispherical lighting, CBT; 2026: ORCA, PSSR, VR ray tracing, Smolder, Roblox SLIM, tessellation) [S] | https://advances.realtimerendering.com/s2022/index.html (and s2023, s2024, s2026) | - | - | - |

### 2.2 HPG, EGSR, I3D, JCGT, CGF 2022-2026

HPG 2025 program page fetched: only keynotes and Hot3D visible, no paper list (detailed schedule not fetched). JCGT index page returned 404 and the diglib.eg.org listing pages were blocked (403). So these venues are covered only by what web search surfaced; see section 5.

| Year / venue | Title, authors | URL | Technique | Sym | Ship / cost |
|---|---|---|---|---|---|
| 2025 CGF (Eurographics) | Many-Light Rendering Using ReSTIR-Sampled Shadow Maps, Zhang, Lin, Wyman, Yuksel [S] | https://graphics.cs.utah.edu/research/projects/restir-shadow-maps/ | Full-res shadow maps only for lights picked by ReSTIR by view contribution; imperfect shadow maps for the rest | 5 | Research. Project page gives no ms numbers |
| 2024 EGSR | Real-Time Pixel-Perfect Hard Shadows with Leak Tracing, Kern, Bruell, Grosch [Q] | https://diglib.eg.org/handle/10.2312/sr20241158 | Filterable shadow maps + selective ray tracing to remove leaks and aliasing, no per-scene parameters | 1 | Research, needs HW RT; 1.19x-1.79x average speedup vs pure RT |
| 2025 CGF | Real-Time Importance Deep Shadow Maps with Hardware Ray Tracing, Kern [Q] | https://doi.org/10.1111/cgf.70178 | Adaptive deep-shadow samples for semi-transparent shadows | - | Research, HW RT, transparency only |
| 2022 SIGGRAPH (arXiv 2023) | Neural Shadow Mapping, Datta, Nowrouzezahrai, Schied, Dong [S] | https://arxiv.org/abs/2301.05262 | Neural extension of shadow mapping for hard/soft shadows without TAA or denoising | 1 | Research, no numbers on abstract page |
| 2025 I3D Companion | Stochastic Lightcuts for Reflective Shadow Maps [Q] | https://dl.acm.org/doi/10.1145/3722564.3728375 | GI from RSMs, not shadow filtering | - | Research, 2 pages |
| 2026 arXiv | Occlusion-Point Reuse for Ray-Traced AO and Shadow, Jin et al. [S] | https://arxiv.org/abs/2607.23122 | RT-only reuse | - | Research, RT, no numbers |

None of these changes the verdict; the many-light item with raster shadow maps is the ReSTIR-sampled one.

### 2.3 Industry papers, SIGGRAPH Talks, GDC, studio reports

| Year | Title, authors | URL | Technique | Sym | Ship / cost |
|---|---|---|---|---|---|
| 2019 SIGGRAPH Talks | A Scalable Real-Time Many-Shadowed-Light Rendering System, Bo Li (WB Games Montreal) [S slides] | https://www.slideshare.net/slideshow/a-scalable-realtime-manyshadowedlight-rendering-system/233099950 (ACM: https://dl.acm.org/doi/10.1145/3306307.3328167 [Q]) | Compressed tiled static shadow cache (32x32 tiles, 7:1-100:1), conservative dynamic mask, tiled deferred shadow | 2,3,5 | Shipped in an "unannounced project"; 2,507 lights PS4 Base: 0.44 ms depth + 0.40 ms deferred; pool 156 MB for 596 textures |
| 2019/2020 patent | Efficient real-time shadow rendering, WO2021021755A1, assignee Warner Bros., inventor Bo Li [S] | https://patents.google.com/patent/WO2021021755A1/en | Same system as claims: static cache, per-texel dynamic mask, tiled deferred | 3,5 | Patent (legal status listed "Ceased") |
| 2023 | Shadow Techniques from Final Fantasy XVI, S. Fatnassi (Square Enix) [S] | http://www.jp.square-enix.com/tech/library/pdf/2023_FFXVIShadowTechPaper.pdf | Tiled deferred shadows (builds on Bo Li), 8x8 shadow tiles, 1024 lights per tile bitfield, closeup shadow maps (one reused 2048^2 target), oriented depth bias | 1,5 | Shipped on console; Table 1 shows the deferred-shadow row about -31% (5.73 to 3.94 ms; table text extracted garbled) |
| 2024 GDC | Open World Rendering Techniques in Hogwarts Legacy, R. Hall (Avalanche) [Q] | https://www.gdcvault.com/play/1034811/Open-World-Rendering-Techniques-in | Abstract: "how to render with hundreds of shadow casting light sources" in UE | 2,5 | Shipped; slides not public as far as the page shows |
| 2025 GDC | Rendering Assassin's Creed Shadows, N. Lopez (Ubisoft) [S abstract] | https://gdcvault.com/play/1035526/Rendering-Assassin-s-Creed-Shadows | Abstract covers GPU-driven pipeline, RTGI; no shadow-map content named | - | - |
| 2026-10 | A frame analysis of Hitman World of Assassination, S. Rodriguez [S] | https://blog.simonrodriguez.fr/articles/2026/10/a_frame_analysis_of_hitman_world_of_assassination.html | 3 dynamic sun cascades 2048^2 in a 14336x9216 D16 atlas + static 4096^2 4th cascade; local lights 512^2/256^2, a few important 2048^2; load-time cached maps; ~8 maps rendered/frame; Poisson PCF + depth-aware blur | 1,2,3,4 | Shipped (third-party capture; "my current settings") |
| Anno 1800 frame analysis | T. Poulet [S] | https://blog.thomaspoulet.fr/posts/anno-1800-frame-analysis/ | Two shadow cameras in one atlas; no local-light/caching detail | - | Shipped |
| Doom 2016 | A. Courreges [S] | https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/ | 8k x 8k atlas, one tile per light, regenerate only changed maps, static part cached then dynamic composited, sizes vary with light distance | 2,3 | Shipped |
| Doom Eternal | S. Coenen [S] | https://simoncoenen.com/blog/programming/graphics/DoomEternalStudy | 4096 x 8192 D24 persistent atlas, static cached, light move = full redraw, slot size by importance/screen area/proximity, 3x3 PCF | 2,3 | Shipped |
| Epic docs | Virtual Shadow Maps in Unreal Engine [S] | https://dev.epicgames.com/documentation/en-us/unreal-engine/virtual-shadow-maps-in-unreal-engine | 128^2 pages, 16k virtual, clipmaps for sun, point = 6 cube VSMs, cache invalidation rules, PS5/XSX + DX12/atomics PCs | 3,5 | Shipped; Nanite-oriented |
| Epic blog | Virtual Shadow Maps in Fortnite Battle Royale Chapter 4 [Q] | https://www.unrealengine.com/tech-blog/virtual-shadow-maps-in-fortnite-battle-royale-chapter-4 | Search snippet only (page returned 403): caching harder for VSM since a new page can be rebuilt only if all source pages were mapped | 3 | Shipped |
| Open implementation | Virtual Shadow Maps (graphics-programming.org) [S] | https://graphics-programming.org/blog/virtual-shadow-maps | Directional-only VSM, 16 concentric 4096^2 cascades, 128^2 pages, GPU-side allocation, cache with dirty bitmask; RTX 3070 Bistro: 2.37 ms uncached, 0.39 ms cached | 4,5 | Open-source hobby/engine project; no local lights |

## 3. Rockstar RAGE (GTA V, RDR2, GTA VI)

Only public, legal sources: published frame-capture studies, NVIDIA's guide, DF coverage. No leaked or decompiled material used or sought.

**GTA V (2015, PC).**
- Sun: "4 shadow maps are generated into a 1024x4096 texture"; frustum culling per cascade; the CSM pass is about 1000 draw calls; sun shadows in the red channel, cloud shadows in red+green; sampled with a dither pattern, then merged into one buffer, depth-aware blurred and written to the specular map alpha; a 1/8-resolution early-out buffer lets the blur skip fully lit pixels [S] (Courrèges, https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/). The study does not cover local light shadows.
- NVIDIA's PC guide: options "NVIDIA PCSS" and AMD "Contact Hardening Shadows" under Soft Shadows; PCSS cost "6.4 frames per second at the very most"; "Extended Shadow Distance" has "a seemingly insignificant performance impact" and turns "a guestimated blurry shadow" into a rendered one (so beyond the real cascades there is an estimated fallback); Grass Quality changes shadows (on High, "the vast majority of shadows" are removed) [S, first 100k chars only] (https://www.nvidia.com/en-us/geforce/news/grand-theft-auto-v-pc-graphics-and-performance-guide/). The Shadow Quality, Long Shadows and High Resolution Shadows sections were in the unread part of the page.
- GTA V Enhanced (2025): the RT shadows on PS5/PS5 Pro are described in secondary coverage of Digital Foundry only [Q] (e.g. https://www.gamepressure.com/newsroom/gta-v-better-on-ps5-than-pc-digital-foundry-analyzes-next-gen-ver/za41ad); I did not read DF's own piece.

**RDR2 (2018 console / 2019 PC).** From imgeself's frame study [S] (https://imgeself.github.io/posts/2020-06-19-graphics-study-rdr2/):
- Directional: "pretty much the same as in GTA5", 4 cascades, each a 1024x1024 tile of a 1024x4096 atlas on medium settings, R16_UNORM.
- Spot lights: D16 texture arrays, one array per quality tier, all slices the same size: 512x768 (distant), 1024x1536 (medium), 2048x3072 (close; high/ultra).
- Point lights: depth cube arrays, three tiers; examples are campfires and the player's lantern.
- Trick: for wall lights the game renders a spot shadow map and copies its memory into the point-light cube array (a 1024x1536 spot map reinterpreted as 512x512 cube faces; local light maps store linear z); the cube then does not cover 360 degrees, "walls behind wall lights are generally covered by baked shadows". In Saint Denis the reverse copy (omni data into the spot array) is seen; the author does not know why.
- "Most of the static point lights in the game have baked shadow cubemaps", and "the game uses baked shadows whenever it can and only generates shadow maps when the player is near a light-volume".
- The G-buffer carries a shadowing channel reused as a shadow mask later. The study does not mention contact shadows.
- Soft shadow cost per community guides: only secondary sources, not used.

**GTA VI.** Rockstar has published no rendering talk on it that I found. Digital Foundry's second-trailer analysis, as relayed by VGTimes [S] (https://vgtimes.com/gaming-news/125777-a-graphics-breakthrough-but-locked-to-30-fps-digital-foundry-breaks-down-gta-6s-second-trailer.html): "Shadows are filtered, similar to the approach used in Red Dead Redemption 2. Full ray-traced shadows may appear in the PC version or on a future PS5 Pro." That is all it says on shadows (no cascade or map details). A later comparison report mentions "improved shadows" in the release version without detail [S] (https://ixbt.games/en/news/2026/11/28/gta-vi-izbezala-graficeskogo-daungreida-digital-foundry-sravnila-igru-s-pervymi-treilerami.html).

**Rockstar talks and patents.**
- SIGGRAPH 2019 Advances: Fabian Bauer (Rockstar), "Creating the Atmospheric World of Red Dead Redemption 2": sky, clouds, fog, volumetrics, ambient sky light; the abstract does not mention shadows [S] (https://advances.realtimerendering.com/s2019/index.htm). The slides (232 MB PPTX) were not read, so any cloud-shadow content in them is unknown.
- Patent searches (Google Patents, Justia, USPTO full text via web search, assignee Rockstar Games / Take-Two with "shadow"): **none found**. Shadow-related hits belonged to Warner Bros., Activision, Sony, Katmai and others.

**What RAGE tells us, and what is not known.**
- Pattern: fixed-size texture arrays per distance tier (so allocation is trivial), baking for static local lights, runtime maps only near the player, a modest 4 x 1024^2 sun with dither + blur softening. It is the same family as the verdict (tiered pool, static vs dynamic), with baking replacing a runtime static layer.
- Not known: PC/high-setting cascade sizes beyond "medium", how RAGE invalidates or schedules local light maps, how many lights are shadowed per frame, cloud-shadow resolution, how the "Extended Shadow Distance" fallback works, anything on GTA VI beyond "filtered shadows". Third-party studies are of 2015-2019 builds and may not match later patches.

## 4. Other engines

- **Decima (Horizon, Death Stranding):** No Guerrilla or Kojima Productions talk on shadows found (2017 SIGGRAPH talk was area lights/fog/AA per search [Q]; the SIGGRAPH 2022 Real-Time Live paper was blocked, 403). Third-party Death Stranding frame breakdown [S] (https://mamoniem.com/behind-the-pretty-frames-death-stranding/): "an average of 10 depth only shadow pass for direct light sources (can go up to 15 in cinematics)", maps mostly 1024^2 or 2048^2 R32, plus a compute "Shadow Caster Height Field (Sun Shadowmap Long Distance)" pass; no atlas/cache details given; the local-light section was left as TODO. The Horizon Forbidden West GDC deferred-texturing abstract notes compute work overlapping "cascaded shadow map rendering" [Q] (https://gdcvault.com/play/1027553/Adventures-with-Deferred-Texturing-in).
- **Frostbite:** nothing public on shadows found; the 2024 Advances talks are Serac and dynamic GI [S]. The only mention is a bare "static shadow cache" in unrelated GitHub issue text [Q].
- **Snowdrop:** no shadow talk found; Massive's Avatar article is about RT lighting [Q] (https://www.massive.se/article/snowdrops-ray-tracing-shines-a-light-on-pandora/).
- **Anvil (AC Shadows):** GDC 2025 abstract and Advances 2025 slides are GPU-driven/RTGI; the only shadow-map content is the CSM + 1k^2 128 m secondary map time-sliced over 16 frames inside the RTGI path [S].
- **Northlight (Alan Wake 2):** Remedy's PS5 Pro article, as summarised by search, says sun shadow rays are packed with atomics [Q] (https://www.remedygames.com/article/alan-wake-2-on-playstation-5-pro---behind-the-scenes); no shadow-map talk found.
- **Ghost of Tsushima:** Sucker Punch's two SIGGRAPH talks (2020 shading, 2021 lighting/atmosphere) do not cover shadows [S] (https://www.glowybits.com/blog/2022/12/18/ghost_talks/).
- **Glacier (Hitman), Anno, Doom, FFXVI, HypeHype, Hogwarts Legacy:** see 2.3. These are the most informative of the "other engines" and all use the atlas + static/dynamic pattern or deferred tiled shadows.

## 5. Not found

- A Rockstar talk, paper or patent on shadows (RAGE, any game); Digital Foundry's own written/video content on RAGE shadow technique (only secondary relays read); any GTA VI shadow detail beyond "filtered".
- HPG 2022-2026 paper lists (HPG 2025 program page lists only keynotes/Hot3D); EGSR 2022-2025 and I3D 2022-2026 full proceedings (diglib.eg.org returned 403 to every request); JCGT 2022-2026 index (404). Search turned up no 2022-2025 HPG/EGSR/I3D/JCGT paper on virtual/cached shadow atlases for many lights beyond the items in 2.2. Absence here is a coverage gap, not proof nothing exists.
- SIGGRAPH Talks 2022-2025 shadow-map talks; Digital Dragons and REAC shadow talks 2022-2025 (one search each, no hit).
- Public Frostbite, Snowdrop, Northlight, Ghost of Tsushima, Decima/Death Stranding 2 shadow talks 2020-2026 (searched; only what is listed in section 4).
- Hogwarts Legacy GDC 2024 slides; Fortnite VSM blog full text (403); MegaLights/HypeHype numbers for shadow-map rendering itself (HypeHype's costs exclude it).
- Any measurement of VSM or atlas shadows on an RTX 4060 laptop, or any source tying shadow-map filtering to DLSS jitter.
- Doom Eternal exact cascade count and cache cost; Doom's atlas tile sizes.

## 6. Sources (all read in this run unless marked [Q])

- HypeHype STB slides (PDF, text extracted): https://advances.realtimerendering.com/s2025/content/s2025_stb_lighting_v1.1_notes.pdf
- MegaLights slides: https://advances.realtimerendering.com/s2025/content/MegaLights_Stochastic_Direct_Lighting_2025.pdf
- AC Shadows RT slides: https://advances.realtimerendering.com/s2025/content/Advances%202025%20-%20Raytracing%20the%20world%20of%20Assassin's%20Creed%20Shadows.pdf
- Advances indexes: https://advances.realtimerendering.com/ , s2022, s2023, s2024, s2025, s2026 `index.html`; 2019: https://advances.realtimerendering.com/s2019/index.htm
- Bo Li slides: https://www.slideshare.net/slideshow/a-scalable-realtime-manyshadowedlight-rendering-system/233099950 ; patent https://patents.google.com/patent/WO2021021755A1/en
- FFXVI shadows: http://www.jp.square-enix.com/tech/library/pdf/2023_FFXVIShadowTechPaper.pdf
- Hitman frame analysis: https://blog.simonrodriguez.fr/articles/2026/10/a_frame_analysis_of_hitman_world_of_assassination.html
- Anno 1800: https://blog.thomaspoulet.fr/posts/anno-1800-frame-analysis/
- Doom 2016: https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/ ; Doom Eternal: https://simoncoenen.com/blog/programming/graphics/DoomEternalStudy
- GTA V: https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/ ; NVIDIA guide: https://www.nvidia.com/en-us/geforce/news/grand-theft-auto-v-pc-graphics-and-performance-guide/
- RDR2: https://imgeself.github.io/posts/2020-06-19-graphics-study-rdr2/
- GTA VI (DF relays): https://vgtimes.com/gaming-news/125777-a-graphics-breakthrough-but-locked-to-30-fps-digital-foundry-breaks-down-gta-6s-second-trailer.html ; https://ixbt.games/en/news/2026/11/28/gta-vi-izbezala-graficeskogo-daungreida-digital-foundry-sravnila-igru-s-pervymi-treilerami.html
- Death Stranding breakdown: https://mamoniem.com/behind-the-pretty-frames-death-stranding/
- Ghost of Tsushima talks index: https://www.glowybits.com/blog/2022/12/18/ghost_talks/
- Epic VSM docs: https://dev.epicgames.com/documentation/en-us/unreal-engine/virtual-shadow-maps-in-unreal-engine
- Open VSM: https://graphics-programming.org/blog/virtual-shadow-maps
- ReSTIR shadow maps: https://graphics.cs.utah.edu/research/projects/restir-shadow-maps/
- Neural Shadow Mapping: https://arxiv.org/abs/2301.05262 ; Occlusion-point reuse: https://arxiv.org/abs/2607.23122
- GDC Vault AC Shadows: https://gdcvault.com/play/1035526/Rendering-Assassin-s-Creed-Shadows
- [Q] Hogwarts Legacy GDC: https://www.gdcvault.com/play/1034811/Open-World-Rendering-Techniques-in ; EGSR 2024 leak tracing: https://diglib.eg.org/handle/10.2312/sr20241158 ; CGF 2025 deep shadows: https://doi.org/10.1111/cgf.70178 ; Fortnite VSM: https://www.unrealengine.com/tech-blog/virtual-shadow-maps-in-fortnite-battle-royale-chapter-4 ; Remedy: https://www.remedygames.com/article/alan-wake-2-on-playstation-5-pro---behind-the-scenes ; Massive: https://www.massive.se/article/snowdrops-ray-tracing-shines-a-light-on-pandora/ ; HFW GDC: https://gdcvault.com/play/1027553/Adventures-with-Deferred-Texturing-in ; GTA V Enhanced DF relay: https://www.gamepressure.com/newsroom/gta-v-better-on-ps5-than-pc-digital-foundry-analyzes-next-gen-ver/za41ad
