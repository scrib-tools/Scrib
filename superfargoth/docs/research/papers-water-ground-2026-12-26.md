# Papers against our code: water and ground (2026-12-26)

For agents. Outside claims are from documents opened on 2026-12-26 (PDF, slide or page text), or, where marked "(via ...)", from our
own research file that records the reading. "p." = slide number; otherwise a section or equation. "Ours" from code and specs read the
same day; nothing was run, so no new ms. Paths under `superfargoth/crates/` unless stated. "Game off" = `bevyrrowind/base/records/tunables.ron`.
A paper's ms are on its hardware, not the RTX 4060 laptop.

Links: [Elf97] https://archimer.ifremer.fr/doc/00091/20226/17877.pdf . [Horvath15] https://cdn.shopify.com/s/files/1/0134/1131/9867/files/EmpiricalDirectionalWaveSpectra_DigiPro2015_Jun20_2015_Optimized.pdf .
[DB12] https://liris.cnrs.fr/Documents/Liris-5812.pdf . [SoT18] https://history.siggraph.org/wp-content/uploads/2022/09/2018-Talks-Ang_The-Technical-Art-of-Sea-of-Thieves.pdf .
[Atlas19] https://gpuopen.com/gdc-presentations/2019/gdc-2019-agtd6-interactive-water-simulation-in-atlas.pdf .
[UC4] https://advances.realtimerendering.com/s2016/Rendering%20rapids%20in%20Uncharted%204.pptx . [JW23] https://research-explorer.ista.ac.at/download/14240/14725/2023_ACMToG_Jeschke.pdf .
[Lag3b] https://seblagarde.wordpress.com/2013/04/14/water-drop-3b-physically-based-wet-surfaces/ . [Hex22] https://jcgt.org/published/0011/03/05/paper-lowres.pdf .
[JW17] https://www.cg.tuwien.ac.at/research/publications/2017/JAHRMANN-2017-RRTG/JAHRMANN-2017-RRTG-draft.pdf . [Nanite] https://dev.epicgames.com/documentation/unreal-engine/nanite-foliage .

## 1. Open sea and storm sea

**Short waves and wind.** Ours: JONSWAP + TMA + Donelan-Banner at all wavelengths (`sf_water/src/spectrum.rs:145-204`), so the 8-2 m band
barely grows with wind (`docs/research/storm-drama-2026-12-25.md` 1). In game.
- Best published: [Elf97], unified long + short spectrum. §5.2.2 eq. 40-44: short-wave curvature `B_h = 1/2 alpha_m (c_m/c) F_m`, c_m =
  0.23 m/s, `alpha_m` a two-regime logarithmic law of friction velocity over c_m, so short waves hear the wind. §6 eq. 49: spreading
  `(1 + delta(k) cos 2phi) / 2pi`, directional again for very short waves. §2 lists the Donelan-Pierson and Apel spectra as disagreeing with
  Cox-Munk slopes; fig. 7-8 give theirs. (OCR text: take the constants of eq. 41, 44 from the page image before coding.)
- Difference: missing. Player: a gale looks oily, only the long hills grow. Cost: CPU `h0` rebuild only, no per-frame cost.
- Verdict: **build** (storm-sea D2 with [Elf97] as the law; refit the fold threshold 0.71). This was that doc's missing source.

**Cascade count and roughness.** Medium evaluates 3 cascades (`sf_water_bevy/src/lib.rs:357-363`): nothing under 2 m; roughness ignores wind
(storm-drama 2, 3). [Atlas19] (band slide) splits into 4 bands. Verdict: **small change** (D1, D3); D1 needs its ms.

**Directional spectrum.** [Horvath15] §6 adds a "swell" parameter that elongates waves into parallel trains. `water.md` "Ocean surface" lists
it; `spectrum.rs:176-204` has Donelan-Banner only: **unbuilt**. [Atlas19] ships two fetch-limited JONSWAPs (wind sea + swell) for art
control. Player: no long ordered swell under a local chop, no crossing seas. Cost: `h0` only. Verdict: **small change**.

**Whitecaps.** Ours: fold of the summed cascades, held and decayed, mip-averaged (`sf_water/src/whitecaps.rs`, `shaders/water_whitecaps.wesl`;
game off). [DB12] eq. 5-8: coverage = erf of the Jacobian's filtered mean and variance, foam Lambert 0.4; it handles no decay (§5). Under
10 ms at 720p on a GTX 560 Ti, whole ocean. Ours filters accumulated coverage, which keeps decay. Verdict: **keep**.

**Breaking crests and spray.** Ours: no overturning crest; no spray at sea. [Atlas19] "Wave top sprays": emit across the view, sample the
foam map per particle, kill those off whitecaps, then simulate. [UC4] p.17 spawns from a grid "strain" value. Player: a storm without blown
water is calm water made tall. Cost: particle budget, unmeasured. Verdict: **build** (slice 9 as approved; Atlas confirms the design).

**Sea of Thieves.** [SoT18] §1.1 (2-page abstract, no timings): colour from view angle, sun direction and a peak mask from the horizontal
offsets; foam at peaks, **blurred with feedback**, blended with authored textures, set by calm/normal/storm; area sun highlight
(sphere closest point) for a low sun. Ours: crest light built (`water.crest_light`, game off); foam spread not built; sun as a point on water
not checked. Verdict: foam spread **small change** (slice 8).

## 2. Foam look

Ours: default `water.foam.style = cut` (a picture thresholded by amount, `sf_water_bevy/src/foam.rs:159`); `swash` and `rayengine` selectable;
`water.foam.look` and `.field` game off. Owner failed "painted" three times (ledger water 2026-12-18): "hard border, always the same place,
not moving". Already compared in `docs/research/foam-in-games-2026-12-18.md` (Crest, SoT, Atlas, Portal 2 flow); not redone.
- What shipped foam has that the failed looks lacked: (1) the **carried amount** itself blurs and fades over time, so borders are soft
  because they are old ([SoT18]; [Atlas19] "blur + fade"); (2) the texture is **modulated by a value that changes every frame** ([Atlas19]
  "modulate foam texture by turbulent energy"); (3) roughness up and colour lerped by density ([Atlas19]), which we have
  (`water_material.wesl`, cover roughness); (4) motion with the flow in two phases (via foam-in-games).
- Difference: (1) missing on whitecaps (`water_whitecaps.wesl` decays in place); (2) unconfirmed for the `cut` path.
- Verdict: **small change** (feedback blur, a few texture reads per foam texel), then judge `swash` against it before any new look.

## 3. Shore surf

Ours: Swash solver window 72 m, levels only (`sf_shore`, `specs/shore-sim.md`; default on where a level asks); in game analytic shore waves and
`terrain.sand_look.style = off`.
- [JW23]: splits each step into bulk flow (shallow water) and dispersive surface waves (Airy), so wakes, beach run-up and dam breaks share one
  grid. CUDA, 512x512, RTX 2080 Max-Q: about 100 fps simulation alone (§5); 87 % of it is the wave split. §4/5.2: it cannot break waves.
- Difference: ours is shallow-water-like inside the window with analytic swell at the rim. Player: better wakes and reflections offshore only.
  Cost: several ms. Verdict: **reject** for now. No paper opened gives a heightfield an overturning lip.

## 4. Rivers, rapids, falls

Ours: solved network, fall sheets, foam from lost energy, spray by `sf_water_fx_bevy`; rapids are words that shape the ground
(`specs/water-falls-rapids.md`); rapids look unanswered by the owner.
- **[UC4], now opened** (was blocked): wave-particle displacement grids (32x32, about 300 particles, p.16), four composited at different scales
  (p.29), slowed low-frequency grids as **standing waves** and fast high ones as the current (p.23), moved by a flow map with two-phase blend
  (p.37), painted amplitude maps, offline FLIP for flow and height (p.45, 80), CDLOD quads (p.55). p.70: PS4, fullscreen ocean: grids
  0.8 ms async, mesh under 4 ms, render about 3 ms.
- Difference: our river surface is flat with flowing normals; **no displacement**, so rapids read as painted flat water. Their flow and height
  come from artists and FLIP; ours from the solver, which is better for us.
- Player: large (humps behind rocks, standing waves, a surface that is not flat). Cost: one small displacement tile + vertex tessellation on
  river meshes; our estimate only, needs measurement.
- Verdict: **build** (option "standing waves" of the rapids page): flow-advected displacement, amplitude from solved speed and slope.
- Unreal's river page returned only a table of contents; Montgomery and Buffington: see Blocked.

## 5. Wet, puddles, snow, trails, wading

**Wet surfaces.** Ours: Lagarde's model, porosity from roughness, albedo `lerp(1, 0.2, porosity)` (`sf_surface_bevy/src/layer.wesl:135-139,270`),
puddles with flat normal and rings. [Lag3b]: the same factor; wet `DoWetProcess` darkens diffuse and raises gloss; thin film blends the normal to
the vertex normal, puddles fully flat. **Matches.** Verdict: **keep**. The visible gap is reflections (papers-light §5: no SSR on opaque).

**Snow, trails, prints, wading.** `specs/ground-snow.md`, `wading.md`, `research/deep-snow-2026-11-16.md` compare against shipped code; no paper
added here. Snow slowing and plants under snow are designed, unbuilt. Verdict: **keep**; needs no more research.

## 6. Terrain

**Tiling.** Ours: hex tiling after Mikkelsen 2022, on by default (`terrain.hex_tiling`; ledger worldgen 2026-11-20). [Hex22] is that paper:
it drops histogram preservation and restores contrast on the blend weights (r = 0.75 albedo/roughness, 0.5 normals). Verdict: **keep**.

**Layer blending.** Height-based, built (`surface.wesl`, spec "Canonical technique"). Verdict: **keep**. Object-terrain blend: built, game off
(cost unmeasured): **needs measurement**, visible on every rock base for work already done.

**Relief, far.** `docs/research/terrain-pom-2026-12-14.md`, `terrain-relief-industry-2026-12-14.md` cover it; not redone.

**Erosion and landforms.** Ours: analytic gradient erosion filter at runtime, a Veloren stream-power port, placed landforms
(`sf_worldgen/src/filter.rs`, `landform.rs`; ledger worldgen 2026-11-18). Schott 2023 (abstract only, via `landforms.md`) and Tzathas 2024
(analytical stream power) could not be opened: **unconfirmed** whether either beats ours. Verdict: **keep** pending.

## 7. Grass, moss, small plants

Ours: GPU-batched meshes (on); blade carpet on vendored `bevy_grass`, off, never seen by the owner (`specs/groundcover.md`); moss off.
- [JW17]: Bezier blades built in tessellation, wind/gravity/collision per blade on the GPU, orientation, frustum, occlusion and distance
  culling; §7 measured on a GTX 780M at 1024x768. A far-blade width rule makes sub-pixel blades quads. Older than Ghost of Tsushima's
  method, which we could not open.
- Verdict: **needs the owner's look** at `gc-blades` before more research. Moss: **keep** (no paper searched).

## 8. Trees and rocks

**Trees.** Ours: cooked meshes near, cluster cards middle, canopy lift far; all `bigworld.*` off; no trees in the game
(`research/tree-impostors-2026-12-22.md`).
- [Nanite]: near-pixel "aggregate voxels" replace billboards and LODs far away; assemblies instance branches (a 41 M triangle tree, 3.5 GB to
  29 MB); skinned wind, about 0.1 ms for 100,000 bones (no hardware given); marked **Experimental**.
- Difference: needs a Nanite-class virtual geometry renderer. Verdict: **reject** (keep cards and canopy); measure what is built first.
- Not searched deeply: 2024-26 impostor papers (one search found none). **Unconfirmed** that nothing newer is better.

**Rocks.** `specs/rockgen.md`, `research/rock-*.md` cover generation and placement; no paper added. Rocks are not in the game. Verdict: **keep**.

## Ranking (seen most for least cost)
1. Foam spread and soften by feedback (slice 8). 2. Medium's 4th cascade + wind roughness (D1, D3). 3. Elfouhaily short waves (D2).
4. Spray off whitecaps (slice 9). 5. Swell parameter / second spectrum. 6. River displacement and standing waves (largest, dearest).
Already built and waiting for a look or a measurement costs less than all of these: the storm-sea switches, object-terrain blend, grass blades.

## Blocked: open in Chrome
- Wohllaib, Ghost of Tsushima grass (GDC Vault, members): https://gdcvault.com/play/1027214/
- Montgomery and Buffington 1997, step-pool spacing (connection timed out): https://fs.usda.gov/rm/boise/publications/watershed/rmrs_1997_montomeryr001.pdf
- Unreal river actor (body did not load): https://dev.epicgames.com/documentation/en-us/unreal-engine/water-body-river-actor-in-unreal-engine
- Tzathas et al. 2024, analytical erosion (403): https://diglib.eg.org/handle/10.1111/cgf15033

## Addendum: Schott et al. 2023, opened later the same day
https://hal.science/hal-04049125/document . Uplift painted by hand or by primitives, stream-power erosion on the GPU with an approximate drainage
area. §7.2 and table 1, GTX 1080 Ti: 512 x 512 settles in 1.3 s, 1024 x 1024 in 9.1 s, 2048 x 2048 in 128 s. The authors state real-time editing at
1024 x 1024. It is an authoring and bake-time method, no per-frame cost. Ours runs a stream-power port too (§6). Gain for us: a landscape editor that
answers at once, not a better picture. Verdict: **keep**; take the parallel drainage step if the bake of large worlds becomes slow.
