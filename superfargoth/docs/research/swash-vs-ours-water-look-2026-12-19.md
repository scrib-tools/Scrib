# Swash vs our water: drawing, foam, underwater (design comparison, 2026-12-19)

Read-only comparison before slices S3 and S6 of `superfargoth/docs/specs/shore-sim.md`. Owner (2026-12-19): "thoroughly
check how to neatly incorporate swash code into ours, compare both to take the best option". Swash = `D:/Gamedev/swash` at
`3ff9796` (paths relative to `src/`); its draw path is mapped with file:line in `swash-port-look-2026-12-18.md` (cited as
"look map §n") and its underwater in `swash-port-sand-2026-12-18.md` §5. Ours = `sf_water`, `sf_water_bevy` (owned by the
water session). Agents give no visual verdicts here: "better" means the technique, its coverage and the owner's recorded looks.

## 1. Bottom line

- **One water look everywhere, one underwater system.** Option (b) (Swash's renderer replaces ours) would drop everything
  our water does outside a 72 m square: every body (lakes, rivers, falls, interior pools), SSPR, point lights and probes,
  weather ripples, the visibility gate, DLSS motion vectors, the CPU twin for swimming and buoyancy. Option (a) everywhere
  (Swash's material inside the square, ours outside) puts two light models, two reflection sources and two wind seas side
  by side at the rim. So: **(a) for the parts that only exist because of the simulation** (patch mesh, sim inputs, the
  vertex function, water self-shade, its caustic map), **(c) for shading and foam** (Swash's better terms ported into our
  one material), **(d)+(c) for underwater** (ours stays, gains Swash's better pieces), **(b) only for new pieces we lack**
  (motes and bubbles, and Swash's foam look as the engine's foam look).
- **Surprise 1:** Swash's underwater is square-only by construction. Its level hook samples only the sim texture
  (`render/View.ts:170-176`, `render/underwater/optics.wgsl:28-30`: `textureSampleLevel(surf, ..., xz / DOMAIN_SIZE + 0.5)`,
  clamped at the edge). Swim 80 m out and its waterline, shafts and medium read the rim's last texel. Ours is per body,
  world-wide. Porting S6 as written would give two underwater systems that disagree past the rim.
- **Surprise 2:** the S3 text is self-contradictory. `shore-sim.md` "Draw (S3)" draws Swash's water set to ~13 km with
  `sea_at` + Swash's FFT beyond the square (look map §1.3, §5: `View.ts:152`, `Patches.ts:83`) *and* hides our sea only
  "inside the square": beyond the rim both seas would draw. Decision 5 (the sea around the square is Swash's) needs
  reopening; §4 below gives the seam design.
- **Surprise 3:** Swash's foam look answers both failed owner looks in its mechanism, and the drift kernels it needs
  are already ported (S2, `sf_shore_bevy/src/shaders/shore_foam_drift.wesl`). WA-40 "painted look", WA-42 "big splash of
  white, hard border, never moving" (`docs/ledger/water.md:174-177`, BG-326). Swash's foam moves with the water through
  two-phase material drift (look map §2.1, `Water.ts:26,364-365`) and has no hard edge: a lace rank G thresholded by a
  thickness profile, `T = mean - spread*G` (`shaders/foam.wgsl:158-166,769`). Its sub-pixel response table keeps far foam
  from aliasing (`foam.wgsl:811-817`).
- **A missing contract:** the CPU does not know the sim's water level. Swimming, buoyancy, the camera medium (U1, five
  near-plane points through `WaterQuery`, `sf_water/src/medium.rs:135`) and sound all need it inside the square. Swash
  reads back a 48-byte state with a latency gate (`Underwater.ts` `LATENCY 0.06`, `SURGE 1.4`; `frame.ts STATE_BYTES`). We
  need a small GPU→CPU readback of a coarse `surface` mip into `WaterQuery`. It is in no slice today.

## 2. Per piece

### 2.1 Surface mesh and LOD
- **Swash:** CDLOD quadtree (Strugar), one instanced grid, 14 levels from 1.6 m patches of 32-64 quads (2.5 cm vertices
  near the eye), morph without stitching. Sand and water share identical triangles so the 0.8 mm film over dry sand
  cannot z-fight (look map §1.3, `Patches.ts:2-3,44-143`, `water.wgsl:130`).
- **Ours:** camera-centred geometry clipmap, 7 rings of 128² from 0.25 m, morphed edges, 32 km skirt
  (`sf_water_bevy/src/lib.rs:489-503`, `mesh.rs:1-5`; `water.md` "Mesh").
- **Better:** both are canonical (CDLOD; Losasso-Hoppe clipmaps). For a 4.7 cm sim (72 m / 1536) with 6-9 cm bores and a
  run-up film, ours is 5x too coarse at the eye and has no shared-triangle contract with sand. Swash's wins **inside the
  square**. Ours wins for the open sea: one static mesh, no per-frame CPU quadtree, already culled by the gate.
- **Incorporate: (a).** Swash's patches draw sand and water inside the square plus an overlap of about 1 m. Our clipmap
  discards per fragment inside the exact rim (a "hole rectangle" uniform). Both are opaque and depth-writing, and the
  outer mesh is cut in the overlap, so there is no crack and no z-fight, as long as both evaluate the same height function
  in the overlap (§4). The water set gets Swash's `reach`-style limit, never 13 km.
- **In sf_water_bevy:** a list of hole rectangles in `WaterParams` and one discard in `water_material.wesl`, plus the same
  test in `water_velocity.wesl` (the velocity redraw) and the SSPR plane choice.

### 2.2 Water shading
| Term | Swash | Ours | Better |
|---|---|---|---|
| Reflection | Two mirror lobes from slope variance, prefiltered octahedral sky without the sun, SSR within 60 m (`ocean.wgsl:313-338`, `common.wgsl:99-154`, `water.wgsl:288-308`) | SSPR, then probe, then environment map, GGX sun and moon, clustered point lights, lost variance into roughness (Bruneton 2010) (`water_material.wesl:346-420`; `water.md` "Water pass") | **Ours** for the engine (lights, probes, interiors; SSPR is exact on near-planar water). Swash's two-lobe variance split is a possible later merge, behind a switch |
| Sun glitter | Cox-Munk lobe with masking, solar disc 5.4e-6 sr, cap 4e3 in "10 klx" units (`ocean.wgsl:349-373`) | GGX with slope-variance roughness | Equal in kind. Keep ours; its units are the engine's |
| Refraction | A true refracted ray: `refract(-V, N, 1/1.333)`, hit at `depth/dive`, projected, with fallbacks and a guard band (`water.wgsl:243-262`, `common.wgsl:76-87`) | Screen offset by `N.xz`, rejected when nearer (`water_material.wesl:785-797`) (UE Single Layer Water's form, `water.md:313+`) | **Swash** in shallow water: the bed shifts by the real amount; at 5 cm depth an offset hack smears. Bevy has no guard band; clamp to the picture |
| Absorption and colour | Beer-Lambert plus a single-scatter volume term whose source decays with depth along the refracted path (`down`, `c`), scatter += murk (suspended sand) + aeration + bubbles from the sim's foam channels (`water.wgsl:264-283`) | Beer-Lambert, `body = albedo*(1-T)` plus a crest boost `0.4*height` (`water_material.wesl:816-824`); per-region `WaterLook` optics | **Swash**: physically richer and coupled to the flow (churned water turns milky and sandy). Merge the formula; murk and aeration become optional inputs that any foam source can fill (our foam field could carry them later) |
| SSS / backlit crests | none as such (volume term + foam light) | crest boost (a cheat) | Swash's volume term replaces the cheat |
| Self-shade | Water shades itself, 7 steps on the sim heightfield toward the sun (`water.wgsl:99-112`) | CSM only | Square-only input: (a) |
| Caustics | Projected grid along the refracted sun onto the bed, 26 m around the eye, read by the sand shader (`Caustics.ts:44-123`) | Wallace area ratio from the finest FFT cascade, periodic tile, water material + underwater post; owner passed WA-19 and WA-26 (BG-92 "too fast") | Ours outside. Inside the square, Swash's: our tile method cannot take a non-periodic sim surface. (a) for the map; our receivers read it where the square is |

- **Incorporate: (c).** One material (ours). The shore draws its patch mesh with our `ExtendedMaterial` under a new
  shader def (`SHORE`) that swaps in Swash's `water_vertex` (sim level, bed ride, wind waves, foam lift) and its texture
  inputs. The fragment keeps our light pipeline and gains Swash's refraction ray and volume term **for every water**.
  Swash's constants are calibrated in its "10 klx" unit (`render/sky/constants.ts:22`); they get one scale factor (already
  in the spec's "Contracts").

### 2.3 Foam look
- **Swash:** sim density + aeration + murk, two-phase drift, lace rank G from baked textures (raft, dome, lace,
  response, `foamTextures.ts`, `foamBake.wgsl`), thickness profile, relief, sub-pixel response table, large bubbles with
  iridescence, glints, self-shadow, own shading with albedos (look map §2.2-2.3).
- **Ours:** FO-1 "cut" (texture threshold) is the default and failed WA-40. FO-3 (RayEngine) failed WA-42. The carried
  foam field FO-2 is good physics: foam advected by the current, born from sources (`water_foam_field.wesl:1-7`).
- **Better:** Swash, on mechanism (§1 surprise 3). Industry: Crest thresholds a scrolled texture with a feather (the cut
  the owner rejected), and Sea of Thieves blurs a feedback buffer and mixes authored textures
  (`foam-in-games-2026-12-18.md`). Portal 2's two-phase flow offset (Vlachos 2010, same doc) is the canonical ancestor of
  Swash's drift. Swash goes further: per-pixel Lagrangian drift, a ranked lace and a footprint-aware response.
- **Incorporate: (b) for the look, (c) for the field.** `foam.wgsl` + bakes are ported verbatim as the engine's third
  `water.foam.style` ("swash"). Inside the square it reads the sim's `foam` + `drift`. Elsewhere it reads our carried
  field, which gains two drift channels advected by the same `foam_drift_*` kernels S2 already ported (Swash resets each
  phase every 2.4 s, `Water.ts:30`). Result: one foam look on beach, sea, rivers and falls, with no seam at the rim.
- **In sf_water_bevy:** `water_foam_field.wesl` gains drift (a second rgba32float layer); `water_foam.wesl` gains the
  style; the bakes run once at start-up (Swash: one stage per submission, `foamTextures.ts:90-99`).

### 2.4 Wind waves (FFT)
- **Swash:** wind waves only (below an 8 m cutoff; the swell is analytic `sea_at`). 3 cascades on non-power-of-two
  rotated tiles (61.7 / 10.13 / 1.637 m), Elfouhaily spectrum with the capillary range solved to Cox-Munk mean-square
  slope, anti-repetition blend of 3 offset tiles, B-spline magnification close up, depth / foam-blanket / glassy-swash
  attenuation (`WindWaves.ts:68-123`, `spectrum.ts:126-151`, `ocean.wgsl:54-71,133-148,222-233`).
- **Ours:** JONSWAP + TMA + Donelan-Banner + swell, 4 power-of-two cascades (256-4 m), a CPU twin, weather wind blending,
  floating-origin-exact phases because tiles divide 256 m (`water.md` "Ocean surface"). Open: BG-324 (travels against
  the wind), BG-325 (no storm, no whitecaps).
- **Better:** ours for the engine: storms, swimming and buoyancy need the CPU twin, and Swash's tile sizes break the
  exact origin phase. Swash's sampling tricks are better and generic.
- **Incorporate: (c)+(d).** Inside the square the sim gets **our** chop cascades added on top, through Swash's
  `ocean_attenuation`, so the wind sea is the same on both sides of the rim. Crest does the same: "the dynamic wave
  simulation is added on top of the animated FFT waves" (https://crest.readthedocs.io/en/4.23.0/user/waves.html,
  researcher summary). Port into ours later, each behind a switch: anti-repetition tile blend, B-spline magnification,
  the Cox-Munk-calibrated tail, the attenuation laws. Swash's FFT itself is not ported. That reopens spec decisions 1
  and 5.

### 2.5 Far sea and the seam to our sea
- **Swash:** `sea_at` (12-component cnoidal swell, shoaled, WKB-stretched) is both the rim condition of the solver and
  the far sea, so the seam is closed by construction (`ocean/seaSample.ts:1-12`, `common.wgsl:7-10`).
- **Ours:** near shore, analytic Gerstner shore trains take over where the FFT swell fades, as its exact complement
  (`water_common.wesl:398-530`; `water.md` W-GERSTNER).
- **Incorporate: (c).** `sea_at` takes the shore trains' role **around a shore square** (CPU twin already in `sf_shore`,
  S1a). Our clipmap evaluates `sea_at` + our chop out to `sea_depth_far`'s 150 m ramp (`seaSample.ts`), weighted as the
  FFT swell's complement, as the trains are. Beyond that ramp the trains and the FFT stay ours. At the rim: sim + chop
  inside, `sea_at` + chop outside, and the sim relaxes to `sea_at` (`water.wgsl:304-322`): one function, no seam. The
  open part is the ring where `sea_at` hands over to our swell; it is in deeper water, cross-faded, and the owner judges it.
- **In sf_water_bevy:** an optional "local swell" input (component table + square frame) in `shore_waves`, plus the same
  term in `WaterQuery`.

### 2.6 Underwater medium and optics
- **Swash:** `under_medium` / `under_haze`, a closed-form haze, a sun beam decaying with depth, a sky term, HG + glow,
  clarity and silt; presets fitted to bed colours at 2, 4, 8 and 18 m within 7 % (`optics.wgsl:62-139`,
  `optics.ts:24-57`). One integral for the views from above and below. Square-only level (§1).
- **Ours:** per view and per pixel. Camera medium (U1), analytic fog over min(scene, plane exit) (U4b), per-region
  optics, translucent fog (WT), caustics from below (U5d). Passed WA-11 (soft line) and WA-19 / WA-20 (owner).
  HDRP is also analytic for absorption
  (https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.2/manual/water-underwater-view.html).
- **Incorporate: (d)+(c).** Keep ours. Take Swash's fitted presets as `WaterLook` data rows (a file, not Rust), and its
  depth-decayed sun and sky terms where our fog is flatter, so above and below share Swash's one integral (pairs with the
  §2.2 merge). Inside the square our level source reads the sim (§2.8).

### 2.7 Surface seen from below
- **Swash:** two variance-weighted rays (refraction and mirror), close-up detail, glitter from below, foam seen from
  below. Under TIR it marches the bed heightfield to show the mirrored bed with caustics
  (`render/underwater/surface.wgsl:1-18,105-289`).
- **Ours:** exact Fresnel and TIR (U2), but the TIR mirror shows `medium_at_infinity`, a flat colour
  (`water_common.wesl:758-783`). "View from below" is still awaiting the owner (WA-11).
- **Better:** Swash's.
- **Incorporate: (c).** Port `surface.wgsl` into our back-face branch. The bed march reads our terrain height clipmap
  (generic), or the sand heights inside the square.

### 2.8 Waterline
- **Swash:** a 64x36 near-plane line grid plus a meniscus (`medium.wgsl:60-75`, `waterline.wgsl:1-54`: water pulled up
  by the glass, ripples 1.3-5 cm along the edge).
- **Ours:** a near-plane grid (U4a), the soft line from Sierra Water (U4e). Owner: "waterline is confirmed" (ledger :25).
- **Incorporate: (d).** Ours stays. The one change is a level source: `waterline_s` (`water_common.wesl:738`) and
  the medium read the sim's `surface` + chop inside a shore square, as Swash's hook does (`View.ts:170-176`). The meniscus
  ripples are an optional later merge, if the owner asks.

### 2.9 Light shafts
- **Swash:** a half-resolution march, 14 steps, of a 1024² light map (caustics + foam shade, sheared along the sun).
  "Only the deviation of the light from its mean is marched: no noise where the water is calm"; steps read with a
  footprint as long as the step (`medium.wgsl:104-211`).
- **Ours:** a froxel volume (High+ only, 160x90x48), HG phase, CSM, caustic planes. Owner: "super nice, very pretty, but
  a bit too grainy" (BG-91). No shafts on Low or Medium.
- **Better:** ours for structure (shadows, any body). Swash's two noise rules aim straight at BG-91, and its foam shade
  (dark streaks under foam) is missing in ours. No shipped source on noise handling was found (researcher: unconfirmed).
- **Incorporate: (c).** Into our inject: analytic mean + marched deviation, footprint-long reads, foam shade. Swash's
  half-res march is a candidate Medium tier (a measurement decides).

### 2.10 Water on the lens
- **Swash:** a simulated film (384x128, a 540-row heightfield, 7 mips, life 3 s) and CPU drops that grow, run, swallow
  each other and leave beads, plus mist (`Lens.ts:1-25`, `drops.ts:1-20`, `lens.wgsl`).
- **Ours:** procedural hashed beads and running drops with trails (W-LENS, `water_lens.wesl:1-13`). WA-12 awaits the owner.
- **Better:** Swash's is a physical film. Ours has not been looked at.
- **Incorporate:** a second style in our lens pass (`water.lens.style`), live toggle, owner picks. The drop sim goes into
  `sf_water::lens` (Bevy-free, testable). Not square-bound.

### 2.11 Motes and bubbles
- **Swash:** 16384 motes in three nested boxes round the eye, 4096 bubbles plus bubble clouds from events, GPU kernels.
  Drawn after the temporal resolve "which would otherwise erase anything that is small and moves"
  (`Particles.ts:1-25`, `particles.wgsl:1-3,68-170`).
- **Ours:** none.
- **Incorporate: (b).** Port verbatim, engine-wide, lit by our medium; level from our waterline height. Our equivalent
  slot is after DLSS like the lens pass (`lens.rs:12-15`). The risk is depth at output resolution for occlusion.

## 3. Ownership: what changes in sf_water* (the water session's code)
Hole rectangles (material, velocity, SSPR, gate); an optional local swell (`sea_at`) in `shore_waves` and `WaterQuery`;
a sim level source for `waterline_s`, the medium and `WaterQuery` (with the readback); a `SHORE` vertex def in the
material; refraction ray + volume term; foam style "swash" and drift channels in the foam field; the back-face port; the
shafts inject rules; the lens style. Each is generic (no beach names) and switchable, so the owner's A/B rows work.
Everything sim-specific stays in `sf_shore*`. Sequence these with the water session, never in parallel on the same file.

## 4. Seam rules (the checklist S3 must meet)
1. One height function in the overlap: inside `mix(sim, sea_at, mask) + chop`, outside `sea_at + chop`.
2. One material and one light model on both sides.
3. One foam look, fed by the sim inside and our field outside. Foam crossing the rim keeps its drift (the field reads
   the sim's foam at the rim as a source).
4. One CPU height (`WaterQuery`) for swimming and buoyancy on both sides.
5. One underwater system, with its level source switching at the rim.

## 5. Plan (one deliverable each; owner look after each visible step)
| # | Deliverable | Port |
|---|---|---|
| W1 | Hole rectangles in our water (material, velocity, SSPR, gate) | ours |
| S3a | Swash patches (sand + water set limited to square + overlap), `SHORE` vertex def on our material, sim inputs, our chop through `ocean_attenuation` | patches, vertex: verbatim |
| S3b | `sea_at` as the local swell outside the square (GPU + `WaterQuery`) | `seaSample` verbatim (CPU twin exists) |
| S3c | Sim level readback into `WaterQuery` (swim, buoyancy, medium) | adapted from `measure` |
| S3d | **First owner look**: beach in `level-beach` with our shading, kit toggle Swash shore / today's water | - |
| F1 | Swash foam look + bakes as `water.foam.style = swash` inside the square | verbatim |
| F2 | Drift channels in our foam field; the swash style everywhere (owner look on `level-river` vs WA-42) | kernels from S2 |
| L1 | Refraction ray + volume term (murk, aeration inputs) in our material, switch | adapted |
| U1' | Sim level source for waterline and medium inside the square | adapted hook |
| U2' | Surface from below: Swash's `surface.wgsl` in our back face (terrain heights as bed) | verbatim functions |
| U3' | Shafts: mean + deviation, footprint reads, foam shade (BG-91) | adapted |
| U4' | Lens film + drops as a second lens style | verbatim |
| U5' | Motes and bubbles | verbatim |
| U6' | Swash optics presets as `WaterLook` rows | data |
| W2 | FFT sampling merges (anti-repetition, B-spline, tail, attenuation), each switchable | adapted |

Ported verbatim: patches, the vertex function, `sea_at`, the foam library and bakes, `surface.wgsl`, the lens, the
particles. Adapted: the shading terms (into our pipeline and units), the shafts rules, the level hooks, the readback.
Not ported: Swash's FFT and spectrum, sky, post, octahedral sky map, sun shadow, its underwater medium/compose/line
passes (ours do the job and passed).

## 6. Decisions only the owner can make (player terms)
1. **One look or Swash's exact look?** Should the beach water look exactly like the Swash demo (its own colour, glints
   and reflections), even if the sea next to it looks a little different, or should all water share one look that takes
   Swash's best parts? (Recommended: one look.) This reopens decisions 1 and 5 for drawing only; the simulation stays
   verbatim.
2. **Swash's foam on all water?** If the beach foam passes, should rivers, falls and the open sea get the same foam?
3. **Where does the simulated beach exist?** Only on beaches a level marks (a showcase per level), or later on any coast
   near the player (a square that follows the player; a large separate design)?
4. **Lens water:** after a look at both, which water on the lens: the current drops or Swash's running film?
5. **Underwater life:** motes and bubbles everywhere underwater (sea, lakes, pools), or only at the beach?

## Sources
Swash files at `3ff9796` as cited (opened this run: `render/underwater/{Underwater,Lens,drops,Particles}.ts` heads,
`medium.wgsl:1-75,104-136`, `optics.ts`, `optics.wgsl` outline, `surface.wgsl:1-18` + outline, `waterline.wgsl:1-11`,
`render/View.ts:160-185`); the rest through the look and sand maps. Ours: `water_material.wesl:12-29,776-904`,
`water_common.wesl` outline, `lib.rs:489-503`, `mesh.rs:1-9`, `lens.rs:1-15`, `water_lens.wesl:1-13`,
`water_foam_field.wesl:1-7`; specs `water.md`, `water-underwater.md`, `shore-sim.md`; ledger `docs/ledger/water.md`;
`docs/bugs.md` BG-91/92/93, BG-324/325/326; `bevyrrowind/docs/visual-checks.md` WA-11/12/19/20/26/40/41/42. Web
(researcher, this run): Crest 4.23 waves page (sim added on top of FFT), HDRP 17.2 underwater page (analytic absorption,
froxel volumetrics). Not found: any source on border conditions of a local sim in a global ocean, or on shaft-noise
handling.
