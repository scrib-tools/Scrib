# Weather sky references (2026-12-14)

Why: owner rejected the per-weather clouds (Foggy, Overcast, Rain, Snow, Blizzard, Ashstorm, Blight all one grey blanket). "Even overcast
should have some texture. Apart from foggy weather, we shouldn't have a blanket sheet over our heads." Sources read in this run only;
what could not be confirmed is marked *unconfirmed*. Our data: `bevyrrowind/base/weather/clouds.ron`; model: `weather/clouds.md` Design 2, 7 (CL-7).

## Sources and their limits
- WMO Cloud Atlas pages (below) give **definitions and looks, almost no heights or speeds** (stratocumulus, stratus pages: "height not stated").
  Heights come from Wikipedia (secondary).
- RDR2: Bauer, SIGGRAPH 2019 slides (PPTX read in full text, slides 13-20, 36, 57, 64, 66): <https://advances.realtimerendering.com/s2019/index.htm>.
  The slides give the **architecture, not per-weather looks**. No source read describes RDR2 overcast/rain/snow clouds from the ground (searches
  returned only third-party summaries; Digital Foundry coverage not found). So "RDR2 look" below = what the structure implies, flagged as inference.

## RDR2 structure (primary, Bauer slides)
- Slide 14: cloud dome over a 32x32 km world map; 512x512 R16G16 texture, **RG = cloud layer 1 + layer 2**, modulated by texture and weather + time-of-day.
- Slide 16: **height LUT**, "(Alto)Cumulus and stratus", copied from an atlas into a 1x128 RGBA8 texture, **slice chosen by weather parameters**.
- Slide 17-18: detail = 1 3-D Perlin/Worley sample **displaced by 2 x 2-D displacement samples** (xy, xz) + wind; density =
  `smoothstep(shape.xz + lut.xy, shape.yw + lut.xy, map)` then `rescale(noise, lut.z, density)`: the LUT shifts the threshold per altitude and sets how much noise erodes.
- Slide 19: **rain fog below rain clouds**, derived from the cloud map, height falloff. Slide 20: fog map (8x8 km, start height, falloff, density), weather and time dependent (morning mist).
- Slide 36, 66: ambient = sky average without clouds; sky irradiance probes differ Clear vs Overcast. Slide 35: cloud shadow map (ESM) on the ground. Slide 64: cirrus = 2-D layer at 8 km.
- Slide 57: performance "heavily dependent on cloud cover... Artists responsible too".
- Inference (unconfirmed): overcast structure in RDR2 comes from two map layers with different LUT slices, the 2-D displacement, and cloud shadows breaking the ground light; no scud layer is documented.
- Third-party (secondary): clouds not reachable above mountain tops: "climbing high in the mountains takes you above the cloud layer" (<https://twinfinite.net/gallery/10-ways-red-dead-redemption-2s-graphics-set-a-new-bar-for-gaming/> via search summary only).

## Per weather

Heights: WMO/Wikipedia: low clouds surface-2 000 m; stratocumulus base ~500-2 000 m; nimbostratus base near surface to ~2 400 m (<https://en.wikipedia.org/wiki/Cloud>, <https://en.wikipedia.org/wiki/Stratocumulus_cloud>, <https://en.wikipedia.org/wiki/Nimbostratus_cloud>). Our Morrowind-scaled decks (120-250 m) are below any real stratocumulus base; that is a game-scale choice, texture still applies.

### Overcast
- Real: stratocumulus "tessellations, rounded masses, or rolls... almost always has dark parts", elements wider than 5 deg (<https://cloudatlas.wmo.int/en/clouds-genera-stratocumulus.html>). Varieties: undulatus = parallel waves/rolls (<https://cloudatlas.wmo.int/en/clouds-varieties-undulatus.html>); lacunosus = round holes with fringed edges (WMO atlas search summary, <https://cloudatlas.wmo.int/docs/wmo_407_en-v1.pdf>); perlucidus = gaps showing sun, sky or higher cloud; stratocumulus is "the main type that produces crepuscular rays" (Wikipedia Stratocumulus). Usually no precipitation; often precedes or follows worse weather. Thicker/darker areas alternate with lighter ones; the sun is visible as a bright patch or ray in the gaps. Altostratus above can show as frosted-glass sun (<https://cloudatlas.wmo.int/en/clouds-genera-altostratus.html>).
- Our model: stratocumulus genus (variety 0.8) already; but coverage 0.95 + base 220 m + density 1.2 fills everything. Propose coverage 0.65-0.75 (perlucidus: holes), thickness 400-500, density 0.9, wetness 0.15, cirrus 0.15 (higher altostratus hint).

### Rain
- Real: nimbostratus = "dark-grey layer, look blurred by steady rain... low ragged clouds often appear beneath it" (<https://cloudatlas.wmo.int/en/clouds-genera-nimbostratus.html>); "as if illuminated from inside", **no clear underside**, apparent base only at the melting level; pannus forms from turbulence in layers moistened by evaporating precipitation, begins as separate units, may merge up to the Ns; in **heavy** precipitation pannus disappears (<https://cloudatlas.wmo.int/en/explanatory-remarks-nimbostratus.html>). Wikipedia: "dark, nearly uniform, and featureless" but diffuse base; steady precipitation over wide areas, lasting days.
- Take: a real nimbostratus IS fairly featureless; what carries the look is the **ragged scud layer under it, the diffuse base, the haze of falling rain, and brightness variation**, not cell texture. RDR2: rain fog under rain clouds (slide 19).
- Our model: genus ok. Proposed: coverage 0.9, base 300, thickness 600, density 1.2, wetness 0.6. **Gaps: scud layer, rain haze/fog under the deck, soft base.**

### Drizzle / light rain (if we add it)
- Stratus: "generally grey cloud layer with a fairly uniform base, may give drizzle"; sun edge stays sharp if seen through it (<https://cloudatlas.wmo.int/en/clouds-genera-stratus.html>); stratus fractus is a transitional form on formation/dissipation, also as pannus (<https://cloudatlas.wmo.int/en/explanatory-remarks-and-special-clouds-stratus.html>).

### Snow
- Real: same nimbostratus/stratus family (WMO: Ns precipitation is rain or snow). Appearance beyond that: *unconfirmed* (no snow-sky source read). Snow lowers contrast and the sky and ground merge; the apparent base sits at the melt level (WMO explanatory remarks).
- Proposed: nimbostratus, coverage 0.9, base 350, thickness 600, density 0.9, wetness 0.1 (lighter than rain). Gaps: falling snow curtains, diffuse horizon.

### Blizzard
- Real: NWS: wind >= 56 km/h, visibility <= 400 m for 3 h; whiteout = no visible horizon; ground blizzard has no precipitation falling (<https://en.wikipedia.org/wiki/Blizzard>). The sky is not the feature: **visibility is**.
- Our model: cloud deck should be nearly invisible (fog does the work). Proposed: stratus, coverage 0.8, base 60, thickness 300, density 0.6; the look must come from near fog + blown particles. Gap: precipitation/blowing snow, not clouds.

### Foggy
- Real: fog < 1 km visibility; thickness set by an inversion, radiation fog several hundred feet deep; fog lifts into stratus, or breaks into stratocumulus (<https://en.wikipedia.org/wiki/Fog>). Valley fog stays for days. From above it is a sea of cloud (our design). Stratus undulatus is listed in WMO as a variety (undulatus applies to Stratus: <https://cloudatlas.wmo.int/en/clouds-varieties-undulatus.html>), so a fog deck can have gentle waves.
- RDR2: fog map with start height, falloff, density; "morning mist" (slide 20).
- Our model: ok as is; owner accepts a sheet here ("and even then..."): add base undulation, coverage 0.85 so hills show through, thickness 160-200.

### Thunderstorm
- Real: Cb base 200-4 000 m, tops ~12 km, dark base, rain shafts, **arcus (shelf: "dense horizontal roll cloud with ragged edges... dark menacing arch")** at the lead edge, **mamma** hanging pouches, anvil; scud ahead of the storm under a shelf, moving faster than storm cloud in the outflow (<https://en.wikipedia.org/wiki/Cumulonimbus_cloud>, <https://cloudatlas.wmo.int/en/clouds-supplementary-features-arcus.html>, <https://cloudatlas.wmo.int/en/clouds-supplementary-features-mamma.html>, <https://en.wikipedia.org/wiki/Scud_(cloud)>). Often has gaps of blue sky between towers.
- Our model: cumulonimbus genus with anvil is right; keep coverage 0.6. Gaps: shelf cloud, rain shaft, mamma, scud.

### Ashstorm / Blight
- Real references (not clouds): haboob, dust wall "several kilometers high", up to 100 km wide, winds 35-100 km/h, preceding the storm cloud (<https://en.wikipedia.org/wiki/Haboob>); dust storm wall up to 1.6 km high, inversion confines dust to a shallower layer, visibility reduced (<https://en.wikipedia.org/wiki/Dust_storm>); volcanic ash: dark ash, lightning in plumes, falling ash like snow, reduced visibility, finest particles stay days (<https://en.wikipedia.org/wiki/Volcanic_ash>). Colour of haboob/dust sky: *unconfirmed* in sources read.
- Proposed: these are **particulate haze, not cloud decks**: reduce the deck (coverage 0.35, base 400, thickness 500, density 0.6) and move the look into fog colour/density and ash particles. A low ragged stratocumulus at 0.74 is the same blanket the owner rejected.

### Clear / Cloudy / Windy (context)
- Cumulus: flat base, fair weather, bases usually below ~550 m (Wikipedia Cumulus); fractus = ragged, precursor or scud. Our humilis/cumulus decks stand; Windy: undulatus/radiatus rolls (shear-aligned) would read as wind; speed is not sourced (*unconfirmed*).

## Gaps ranked by how much each changes the look
1. **Coverage is a blanket by data, not by model**: 0.95-1.0 everywhere. Lowering to 0.65-0.8 with perlucidus-style holes is a data change (no code) and removes the blanket; check the profile's thickness stays patchy.
2. **Scud / pannus (second, lower, ragged layer)**: the marker of rain/snow/storm skies (WMO). Needs a second simultaneous layer (`clouds.md` Design 7: "not planned").
3. **Base undulation / rolls (undulatus, lacunosus)**: structure in a uniform deck. RDR2's 2-D displacement (slide 17) is the analogue; check if a larger low-frequency `curl_m` per genus suffices.
4. **Precipitation haze under the deck** (RDR2 rain fog slide 19; rain shafts, virga, snow curtains): gives nimbostratus its look; not clouds.
5. Two layers at once (altostratus over stratocumulus; RDR2 has 2 map layers, slide 14).
6. Gaps with sun shafts (perlucidus): follows from 1 plus our light march.
7. Shelf cloud / mamma for thunderstorm.

## Open
- RDR2 per-weather appearance and LUT values: not published in the slides read.
- Real cloud-speed and thickness numbers: not in WMO pages; only Wikipedia base heights.
- Images (owner HTML): Commons names were taken from Wikipedia captions; three were confirmed to resolve, the rest were rate-limited when checked.
