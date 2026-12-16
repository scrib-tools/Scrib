# Water foam as one system: what we have, what good foam is, what to build (2026-12-16)

Research only. Nothing run, no code edited. Clones (read in this run) are under
`C:\Users\leogloglo\AppData\Local\Temp\claude\s\902251438995\scratchpad\foam-src\` (crest, cs) and `...\scratchpad\sierra\repo`,
`...\scratchpad\reuse\bevy-fluid`. Own inference is marked **[inf]**. Not found is marked **[not found]**.
Owner, 2026-12-16 (`docs/bugs.md` BG-24): "the foam doesn't look great. never has ! the sea foam at the contact with the shore
and in the rivers was very bad as well".

## 1. What the code does today (facts)

Paths are under `superfargoth/crates/`.

- **One shading, three separate masks.** `sf_water_bevy/src/shaders/water_material.wesl:584-644`: `foam` = whitecap
  (`584`), then `max` with river speed foam (`586-589`: `mask * flow3.x * smoothstep(speed)`), then either the WA-6 shore band
  (`591-600`) or, with `surf_on`, the breaker/swash/contact lace (`605-640`), then `base_color = mix(body, foam_rgb, foam)`
  (`643`) and `perceptual_roughness = mix(roughness, 0.9, foam)` (`644`). `foam_rgb` starts as the constant `vec3(0.8)` (`585`);
  only the surf path tints it by age (`626-633`). Foam is lit by the same `apply_pbr_lighting` as water (`745`; below path `741`).
  No bubble layer under the surface; no foam albedo from a texture.
- **No foam texture exists.** `grep foamtex` finds only the spec text (`docs/specs/water.md:297`); `bevyrrowind/assets` holds only
  `animation/`. FL-1 (texture + layered sampling), FL-2 (foam lighting), SF-3 (foam buffer) and RF-4 (carried foam,
  `docs/specs/water-river-flow.md:119-130`) are specced, never built.
- **What draws the pattern.** The shore/surf pattern is a Worley `F2-F1` lace, one cell size
  (`water_common.wesl:218-250` `sw_cells`; `lace_cell_m = 1.4` m, `sf_water/src/shore.rs:118`), thresholded with
  `foam_lace` (`water_common.wesl:264`) and given a relief normal from its gradient (`water_material.wesl:636-639`).
  Rivers use `flow_normals` mask B ("thin crooked lines where a second field crosses 0", `sf_water/src/flow_normals.rs:6-7,48`).
  Whitecaps are the FFT Jacobian value (`water_fft.wesl:189-191`).
- **How it moves.** Shore lace is fixed to the water's Lagrangian points (comment `water_material.wesl:607`). FFT foam persists
  in cascade texel space only: `f = max(foam * exp(-dt/decay), fresh)` at the same texel (`water_fft.wesl:190`), decay 2.5 s,
  threshold 0.35, gain 1.5 (`sf_water_bevy/src/lib.rs:322-324`). Nothing is carried by a current: "Today speed foam is computed
  in place; nothing travels" (`water-river-flow.md:121`).
- **Contact foam** off the surf path is a constant 0.7 line from the depth test (`water_material.wesl:601-604`).
- **Rivers get no memory and no agitation.** The network gives every vertex a current and `agitation = (lost*depth)^(1/3)`
  (`sf_water/src/network/mod.rs:400`), but the drawn mesh only gets `ATTRIBUTE_WATER_FLOW` = the current
  (`bevyrrowind/crates/mw_environment_bevy/src/water_network.rs:203`); agitation is only painted as a debug view (`:208`).
  River foam is therefore speed-only (ledger 2026-11-24: "owner: rivers pure white", p50 5 m/s = cap).
- **Why it reads painted [inf, with the doc's own diagnosis]:** one pattern scale, flat 0.8 albedo inside a mask, no memory, no
  bubble layer (`docs/research/foam-look-2026-11-17.md` Summary, agrees). Added here **[inf]**: `F2-F1` cells are the shape of
  *dry* foam (Voronoi-like bubbles; Wretborn et al. 2022, `weta.pdf` section on wetness: "When foam is dry ... patterns resembling a
  Voronoi diagram"); sea foam is wet: "the bubbles look roughly spherical and ... similar in size" (same section, Fig. 10).

## 2. What real and shipped foam is made of

- **Wet bubble foam, not cells.** Weta: sea foam from a Hawaii reference photo is roughly spherical, similar-size bubbles; wetness
  = liquid/gas ratio; drained top layers are drier (Wretborn, Flynn, Stomakhin, TOG 41(4) 117, 2022, https://www.wetafx.co.nz/assets/Uploads/PDFs/2022-Guided-Bubbles-and-Wet-Foam-for-Realistic-Whitewater-Simulation.pdf).
- **Two stores, two lifetimes.** Sierra (MIT, `src/foam.js`) keeps film (R), air under the surface (G), relief (B), rate (A) and
  decays them differently: film `exp(-dt*(.93+.87*noise)*...)` (`foam.js:~290`), air relaxes toward entrainment at a rate of bubble
  slip `.058-.23` m/s over a mixing depth `.06-.22` m (`foam.js:~300`); a "returnAir" term lets air feed the film again.
  Measured: individual whitecap decay 0.2-10.4 s, area-weighted mean 1.4-4.8 s (Callaghan et al., JGR 2012, found by search,
  abstract via search result only; the Galway page returned 403: **unconfirmed beyond the search snippet**). Bubble plumes outlast
  surface foam (Derakhti 2024, search snippet only). Crest default fade rate 0.8/s = 1.25 s e-fold
  (`crest/.../Scripts/LodData/Settings/SimSettingsFoam.cs:30`).
- **Pattern = coverage vs. a tiled texture with a feather.** Crest `OceanFoam.hlsl` `WhiteFoamTexture`: two samples of one
  tiling texture at scale s and 2s (lerp by LOD), `smoothstep(1-foam, 1-foam+feather, tex)`; coordinates are the *undisplaced*
  position minus the flow offset and a slow time scroll. So fresh foam (value 1) fills, old foam keeps only the texture's peaks.
- **Lighting.** Crest `ComputeFoam` (`OceanFoam.hlsl`): finite-difference foam normal from the same texture (two extra taps),
  Lambert `N.L * shadow * light colour` plus ambient, Phong specular with falloff/boost; plus a separate *bubble layer under the
  surface* (`BubbleFoamTexture`: low-res mip, parallax, tinted by ambient, coverage from foam value). Sierra `foamIllumination`
  (`src/water.js:812-818`) mixes a dark blue-grey `(.141,.182,.209)` to near-white by light amount (self-shadow: foam is not
  uniformly white), and `water.js:914` `bubbles = mix(dark, light, foamLight) * (.62 + .54*grain + .19*clump)`.
  Atlas: roughness up where foam covers, colour lerped by foam density (Mihelich/Tcheblokov, GDC 2019, `atlas.txt`).
- **Textures or procedural?** Crest ships `foam.png` (751 KB) and `Foam2.png`, whole repo MIT (`crest/LICENSE`; no separate
  texture licence file found). Sierra generates its froth texture by script: seeded noise advected through five bands of vortex
  streamfunctions, packed density / strands / flecks (`sierra/repo/tools/foam_field.py:1-60`, MIT; no reference pixels). Sea of
  Thieves blends the mask with artist-authored textures (SIGGRAPH 2018 talk, `sot.txt`). Atlas: modulate a foam texture by summed
  per-band turbulent energy. Naughty Dog 2012: threshold a gradient field, foam moves with the flow, plus a "churn" texture channel
  that modulates depth colour (slides 12, 21, via slideshare fetch).
- **CC0 sources (corrects the 2026-11-17 note, which said none).** ambientCG assets `Foam001`, `Foam002`, `Foam003` are tagged
  `foam, ocean, sea, soap`, creation method "Height field photogrammetry" (ambientCG API `full_json`); all ambientCG assets are CC0 1.0
  (https://docs.ambientcg.com/license/). Thumbnails show white bubble foam over dark liquid with holes; whether they tile cleanly
  and whether they read as *sea* rather than soap at 2 cm scale: **unconfirmed**, owner's eye. Poly Haven API (876 textures):
  no foam/froth entry. OpenGameArt: only CC0 water tiles, no foam (search results). aitextured.com: own licence, skip.

## 3. Where and how much: the field

- **Crest** (MIT, 03cad68) `Shaders/Resources/UpdateFoam.compute`: per texel, back-trace by the flow velocity
  (`worldPosXZ - dt*velocity`), fall back to the next cascade if outside; `foam *= 1 - fadeRate*dt`; add
  `5*dt*strength*saturate(coverage - det(Jacobian) + foamBase*0.7)`; add shoreline foam
  `strength*dt*saturate(1 - signedDepth/maxDepth)` (defaults depth 0.65 m, strength 2); store saturate. 30 Hz default
  (`SimSettingsFoam.cs:52`). Inputs by shader/spline (`RegisterFoamInput.cs`). The shore term is a depth threshold, not a distance.
- **Sierra** (MIT, f154e61) `src/foam.js`: 240x2880 half-float targets (96x1440 low), 60 Hz (`tick=1/60`), semi-Lagrangian back-trace
  `back = v - stepSize*vel`, then a restoring term against bilinear blur (`filmRestore .44`, `airRestore`), sources: breaking
  packets, rock wake, plunge pool, moored-float collar; film birth `film += (1-film)*(1-exp(-12.8*dt*birth))`. Grid is along one
  river and follows the camera (`foam.js:~190-230`). Already summarised in `water-river-flow.md` RF-4.
- **bevy_fluid** (MIT, 2bfa8d7) `crates/bevy_fluid/src/shaders/whitewater.wgsl:333-364`: Ihmsen-style potentials (relative
  velocity "trapped air" + wave-crest) spawn spray / foam / bubble *particles* off a 3D particle fluid, life `LIFE_MIN..LIFE_MAX`
  (`:464`). Needs a particle fluid we do not have: not for us. `bevy_fluid_ocean/shaders/ocean.wgsl:159-164` is the same Jacobian
  accumulate as ours (`keep = exp(-dt/decay)`, `+ gain*dt*max(threshold - J, 0)`).
- **Weta paper** and Ihmsen 2012 (Univ. Freiburg PDF, search only): offline. Malan names the Weta paper as the next step for
  surface foam: bake offline sims for runtime (`malan/m.txt:453-458`).
- **Shore foam and swash.** Crest has no swash model; foam stays because the field remembers and fades it. Ours already has the
  swash phase (`swash_edge`, `water_common.wesl:274`) and the breaking ratio (`ShoreWave::breaking`); they are the *births*. A
  residue left on the sand needs the terrain side to read the same field (wet sand is BG-24, not built) **[inf]**.

## 4. Games and talks

| Source | Shore / sea foam | River / rock foam | Read as |
|---|---|---|---|
| Horizon Forbidden West, Malan SIGGRAPH 2022 (https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-Water-Malan.pdf, `m.txt`) | breaking wave: foam appears just after the animation curve passes 0.5 (`m.txt:108-117,230-236`); foam is a vertex-colour property, so it cannot be smaller than a triangle and pops on the front (`:439-441`) | rivers' deformations are flat (`:437`) | "Surface foam is another area we'd like to improve. It's a really important part of beach interaction ... but also entity interactions, flow around rocks, and the breaking waves." (`:453-455`) |
| Sea of Thieves (Ang et al., SIGGRAPH 2018, `sot.txt`) | peaks + depth-buffer intersection in a camera-centred window; buffer blurred with feedback; blended with artist textures; per sea state | calm water: foam only at intersections | field + textures |
| Atlas (GDC 2019, `atlas.txt`) | per-band Jacobian -> "turbulent energy", blur + fade, sum, modulate foam texture; roughness up under foam | wakes: foam injected and evolved "same math as wind waves" | field + texture; interactive waves cost 0.6-0.8 ms GPU (all of the eWave sim, not foam alone) |
| Uncharted (Gonzalez-Ochoa & Holder 2012) | n/a | foam map authored, threshold of a gradient field, scrolls with flow, vertex colour from wave amplitude, "churn" | authored + flow scroll |
| Skyrim / Community Shaders (dd2677f) | **[not found]**: `features/` has `Water Effects` (caustics, parallax) and `Unified Water` (mesh cache); no foam code (grep). | | licence: GPL-3.0-or-later WITH Modding Exception AND GPL-3.0 Linking Exception (`README.md:199`, `EXCEPTIONS.md`); nothing to port anyway |
| Ghost of Tsushima, Far Cry 4/5, Uncharted 4, TLOU2 | **[not found]**: no foam detail in any page opened (Far Cry 5 80.lv article has none; the Uncharted 4 talk was not retrievable) | | |
| Crimson Desert | press summaries only (search snippets: foam "most noticeable where water hits rocks and in fast-moving river sections", Shallow Water for rivers): **unconfirmed**, no primary source opened | | |

Plain reading: every shipped example that looks good is *a simulated or advected mask, thresholded against a texture, lit as its
own material*. The one that is weakest by its authors' own words (Malan) is the one that puts foam in vertex colours.

## 5. Fitting us (design, own inference)

One value `F(x, z)` = (film, air) per world point, one definition: **sources -> carried by the current -> decay**, read by one
shader function that every water surface (sea, lake, river) calls.

- **Sources (an input list, as RF-4 already says):** (a) FFT Jacobian whitecap value (exists, `displacement.w`); (b) shore breaker
  birth from `ShoreWave::breaking` at the crest, swash edge, shallow-depth term (Crest's) from our shore distance/depth;
  (c) rivers: `agitation x speed` from the network at each vertex, which already includes rocks, riffles, steps, outlets because it
  is the energy the solver loses there (`network/mod.rs:400`); (d) later: waterfall plunge, wakes (RF-5), object contact depth.
- **Carrier:** the river current (network vertex current -> a flow texture over the grid), the swash and shore drift at the sea.
- **Storage:** camera-centred world-space RGBA16F grid, texel snapped, 30 Hz fixed tick (Crest default; ours is net-ready as
  SF-3 says). Size from SF-3's spec: ~100-130 m at 10-12 cm texels, 1024^2 (`surf-and-foam-2026-11-17.md` SF-3).
- **Rivers beyond the grid:** rivers are solved at rest, so their foam has a steady state: run the same carry/decay equation to
  convergence when the network is baked, store one value per mesh vertex next to the current (the vertex already carries
  agitation). Same equation, evaluated once; the grid is the live version near the camera and blends into it **[inf]**.
- **Shading (the render half):** coverage = F; pattern = a tiled foam texture sampled at two scales along the carried
  coordinates, `smoothstep(1-F, 1-F+feather, tex)`; own normal from two extra taps; wrap/Lambert x shadow + ambient
  (dark-to-bright mix, Sierra) + specular falloff; a lower-mip bubble layer under the surface from `air`; roughness up.

### Build order

1. **Look slice, no simulation (owner can look in `level-river` and on the beach).** The shading function above, fed by today's
   analytic coverage (speed foam, surf coverage, contact), with ambientCG `Foam001-003` (CC0) or a generated tile. Defines the one
   interface `foam_surface(F, air, uv...)`. This is FL-1/FL-2 and tests whether shading is the main fault. Cost estimate from
   Crest's tap count: 2 pattern taps + 2 for the normal + 1 bubble tap; **not measured**.
2. **The field (SF-3 + RF-4 merged):** grid, tick, advect, decay, sources (b) and (c); agitation uploaded as a vertex attribute
   (today it is debug only).
3. River steady state per vertex; far-field blend.
4. Wakes (RF-5) and waterfalls as extra sources; terrain-side residue on sand.

## 6. Costs known from sources

- Crest: 30 Hz, no ms given in the repo (**not found**). Atlas interactive-wave sim 0.6-0.8 ms (includes FFT eWave, not just
  foam). Sierra: 240x2880 half-float at 60 Hz in a browser, no ms stated. Our own estimate in SF-3: +0.05-0.10 ms (Guess).

## 7. Open

- Do `Foam001-003` tile and read as sea foam? Owner's eye decides. Fallback: generate (Sierra `foam_field.py` pattern, MIT).
- Foam-on-sand residue needs the terrain shader to read the field: a cross-system step, unspecced.
- Whether the lace's Lagrangian coordinate in rivers actually follows the current is unconfirmed (not read to the end).
- Crimson Desert, Tsushima, Far Cry, Uncharted 4, Skyrim mods: no primary foam source found.
