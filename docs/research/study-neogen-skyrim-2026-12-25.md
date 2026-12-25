# NeoGen "Skyrim Remaster": what it is, what Scrib could take (2026-12-25)

Studied from its pages, video descriptions and our source. The 164 MB zip was not downloaded (HEAD request only), nothing was run,
no picture or video was judged. The Morrowind page is studied separately.

## What it is
- A free Windows download that is copied next to `SkyrimSE.exe`: no plugin, no SKSE. It calls itself an "engine overlay" changing
  lighting, surface detail, fur/hair/cloth, footprints, leaves, CPU use, memory. Release 2026-12-24, Skyrim 1.6.1170 / 1.6.1179.
  https://www.neogen-gaming.com/skyrim-remaster/
- Maker: "NeoGen Gaming Studio", no person named, no credits. https://www.neogen-gaming.com/about-neogen-gaming-studio/
- No mod list, no ENB or Community Shaders (CS), no texture or mesh replacement claimed ("using the original Skyrim textures").
  Whether the zip holds textures or meshes of its own, and how made: **unchecked**. No AI use is mentioned anywhere read.
- Source "not available yet"; no licence; sharing or putting it in a pack needs permission.
  https://www.neogen-gaming.com/game-remaster-faq/
- Finished? Version 1.1 on release day; one bug report: fur and hair not rendering, carry weight dropping to 0, intro wagon
  flipping, lag. https://www.neogen-gaming.com/community/bug.php?id=1
- No presets, no hardware requirements, no config documented (the developer's reply mentions INI files and a debug.txt).
- Performance claims, all the developer's own: Whiterun market 14-20 -> 23-25 FPS (early build, heavy mods); RAM 9-10 -> 2-3 GB
  (page); "90+ fps average on max quality" (https://www.youtube.com/watch?v=f9L8irXScRg); "about 120 fps max indoors", i9 +
  RTX 5080 (https://www.youtube.com/watch?v=DNaqslRYRn8).
- Their gameplay mods are separate SKSE/Papyrus downloads (witnesses, pickpockets, heirs, ageing, economy, reactions); source
  and licence not stated. https://www.neogen-gaming.com/skyrim-mods/

## What may be taken
Ideas only. No code or asset of NeoGen's is licensed to us. The one open source in the same area is CS: GPL-3.0 text with a
modding and a linking exception (`COPYING.txt`, `EXCEPTIONS.md`), cloned at b0451bf8 (2026-12-24),
https://github.com/community-shaders/skyrim-community-shaders . Licences of its bundled textures: unchecked.

## Worth taking (ranked)
1. **Hair shading.** NeoGen: strand-lit hair. Ours: none; deferred to "a rendering spec"
   (`superfargoth/docs/specs/character.md:27-29`). CS has it: `features/Hair Specular/Shaders/Hair/Hair.hlsli`,
   `HairShading.hlsli` (cites Scheuermann 2004). Code to port. Every character, any game. Medium.
2. **Leaves falling from nearby trees, carried by the wind.** Ours: no hit for leaf emitters in `sf_emitters`, `sf_fx*`,
   `sf_bigworld*`. We have particles and wind. Idea; textures our own. Small.
3. **Moss/damp growing on up-facing surfaces in wet places**, on whatever texture is there. Ours: snow and ash cover already
   mask by slope x shelter (`superfargoth/crates/sf_surface_bevy/src/lib.rs:35-36`), no moss hit there. A third cover kind,
   as data. Idea. Medium.
4. **Prints in mud and soft earth, with a shape per walker.** Ours: an ellipse (`sf_surface_bevy/src/trail.rs:173-176`),
   snow and ash cover only (`trail.rs:8-9`, `lib.rs:37`); vegetation is pressed too. Idea. Small-medium.
5. **Cloth edge sheen and skin shading/fine detail.** Ours: no sheen or skin-scattering hit in character crates; same deferral
   as 1. CS `features/Skin/Shaders/Skin/Skin.hlsli` is code to read; its `skin_detail_n.dds` is not to be taken. Medium.
6. **Dawn mist that knows water and woods.** Ours: valley fog in low ground (`sf_atmos/src/valley_fog.rs:1-8`), banks and an
   hour curve (`sf_weather/src/records.rs:463`). Missing only a water/forest weighting of density. Idea. Small.
7. **Relief on textures without height maps** (pebbles standing from roads, grain on cave rock). Ours: parallax needs a cooked
   height map (`docs/wiki/engine/textures.md:54-55`). Method undisclosed; a bake-time height guess would be our design. Medium,
   uncertain.

## Already equal or better here
- Every lamp lights everything in reach: Bevy GPU clustering (`docs/wiki/engine/lights.md:61`).
- Distant shadows: they redraw at half rate; ours hold until camera or light moves or the map ages
  (`sf_sky_bevy/src/cascade_hold.rs:1-20`).
- Unseen characters updated less: animation tiers with a budget, off-screen frozen (`docs/wiki/engine/animation.md:24-27`);
  AI allocation by distance (`sf_ai/src/alloc.rs:4`).
- "Battle mode" (switches at 20+ fighters): our tiers throttle continuously; combat step measured at 20 fighters
  (`superfargoth/docs/specs/character-shapes.md:276`). A 40+ fighter stress scene would be the useful borrow (small).
- Footprints in snow plus deep deformation (`bevyrrowind/crates/mw_exterior_bevy/src/trails.rs:1-23`); eye adaptation
  (`docs/ledger/sky-weather.md:54`); froxel god rays, height and bank fog (`docs/wiki/engine/sky-atmosphere-weather.md:71-72`).
- CPU threading, script scheduling, memory clearing, physics glitches: fixes for Skyrim's own engine, nothing to take.

## Doubts
- The feature list (light limit, hair, skin-like detail, snow, grass movement) reads much like what CS and its forks offer. Their
  videos say no CS or ENB is *installed*. Whether the binary contains CS or other people's code is **unchecked**; if it did,
  GPL would require the source, which is not published.
- Fur strands (we have none): not found by name in upstream CS; CS forks reportedly have fur shells (search snippet only,
  unchecked).
- One anonymous publisher, released yesterday, an engine injector with no source: not something to run on a machine we care about.
