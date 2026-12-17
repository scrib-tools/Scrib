## Clouds

**Model** (Nubis 2017, Megalophobia math). The weather map (R coverage, G type, B wetness/darkness,
A anvil) is a 2D texture that weather writes (below). The shape volume is 128³ RG8 (Perlin-Worley,
Worley FBM) and the detail volume 32³ R8 (Worley FBM). Both tile and come from the `atmos.noise` bake
step, which is deterministic and cached. Type height profiles follow Nubis/Megalophobia
`combine_density`/`erode_density`.

**Geometry.** A spherical shell around the planet center that `Atmosphere`'s transform defines
(`inner_radius` + base/top from `CloudLayers`). Rays intersect it analytically. Morrowind's flat world
under a curved shell gives the correct horizon falloff, as in HZD. Up to two layers (low cumulus/stratus
deck, high cirrus as a 2D textured layer at 6-8 km: one fetch, as in Nubis/UE).

**Coordinates.** Shaders see origin-relative positions (big_space). Noise is sampled at
`rel + WorldOrigin.phase_16384`. Tile sizes divide 16 384 m (weather 16 384 m, shape 4 096 m, detail
256 m). Wind scroll offsets are wrapped **per texture in its own tile** on the CPU in f64. That is the
Megalophobia rule; one shared offset makes coverage jump.

**Driving from weather.** The weather map is not a static texture. A small compute pass synthesizes it
each time weather changes enough (or every N frames): base coverage noise (2 octaves, advected by
`WindState` at cloud altitude) thresholded by `clouds.coverage`, type from `clouds.type`, plus storm
cells (a tiling cellular pattern whose density follows precipitation intensity). Transitions are then
smooth, because only scalars change, and clouds visibly build up before rain. Storm cells can also be
anchored by the adapter (an ash plume over a volcano: a coverage boost around a world position).

**Rendering.** An `sf_atmos_bevy` render-graph node after Bevy's `render_sky`:
1. Raymarch at **quarter resolution** (half each axis), updating one pixel of each 2×2 block per frame
   (Ultra: every pixel at half res) with per-frame blue-noise jitter. 48-96 primary steps, adaptive:
   big steps in empty space, small inside cloud. Early out at transmittance < 0.01. 5-6 light samples
   with growing steps (cone-like), 3 multiple-scattering octaves.
2. Lighting: sun radiance × atmosphere **transmittance LUT** at the sample's altitude (sunset clouds
   turn red for free), ambient from the **sky-view LUT** (upper hemisphere) and a ground-bounce term
   (ground albedo × sun irradiance), Beer-powder, two-lobe HG. The moon works the same way through the
   second directional light. Lightning adds emission inside the strike's cloud.
3. Aerial perspective between camera and cloud: aerial-view LUT up to its range (32 km), transmittance
   LUT segment beyond. Clouds then fade into the same haze as the far field behind them.
4. Depth: the march stops at the scene depth from the **main depth texture** (bound like Bevy's
   `render_sky` does; no prepass). Mountains and far-field proxies cut into low cloud correctly.
5. Temporal reprojection (cloud motion + camera reprojection by the cloud's depth-weighted distance,
   neighborhood clamp), then a depth-aware upsample to full resolution. Composite: `color × T + L`.

The far fog raymarch (below) runs in the same node and resolution, so the two share reprojection.

**Cloud shadows.** A compute pass writes a **512² R8 cloud shadow map** covering 16 km around the
camera, projected along the sun direction (optical depth through the layer, 8 samples, low detail).
It updates 1/4 of the texels per frame. Three consumers:
- every PBR material, through `DirectionalLightTexture` on the sun (and moon). The light's
  `Transform` is re-centered on the camera each frame and scaled to the coverage, and `tiled: false`;
- froxel fog and far fog (shafts under cloud gaps: the RDR2 look);
- the surface model (rain under the clouds, not under a clear hole).

Past its coverage it reads as "average cover" (the weather map's mean), never black. That is
Megalophobia's out-of-range-is-lit rule, generalized.

**Interaction with the far field.** The far field is opaque geometry in the depth buffer, so clouds,
cloud shadows and aerial perspective need nothing special from it. Proxies receive cloud shadows
through `DirectionalLightTexture` (`StandardMaterial`) or the shared WESL (impostors). Clouds cast no
CSM shadows (`NotShadowCaster`). Cloud shadows come only from the shadow map.

**Solari path:** the same cloud pass composites after Solari's output. Cloud shadows reach ray-traced
lighting only through the sun's `DirectionalLightTexture`, if Solari honors it (unverified; open
question 5).

### Nubis look and decks below the peaks (CL-1..CL-8, specced 2026-11-26)

Source: `superfargoth/docs/research/clouds-nubis-2026-11-26.md` (§2 path:line, §6 costs). Slice IDs CL-1..CL-8 are build
slices; the closed 2026-10 visual checks of the same names live in the archive. Owner answers (2026-11-26): towering
2-4 km cumulus; Nubis-contrast undersides with a floor; strong silver lining with a live A/B arm; **some decks sit
below the peaks**, so a player on a summit can stand inside a deck (fog-like view) or above it (sea of clouds). No
free-flight volumes, envelope SDFs or voxels (Nubis³ stays the hard-problem class). Reopened for a trial 2026-12-17:
[cloud-forms.md](cloud-forms.md).

**Why ours does not look like Nubis** (research §5, by impact): (1) shape: value-noise lattices, 128-512 m cells, no
curl, vertical axis = layer height fraction (squash `thickness / shape_tile`, Fair 0.49), one smoothstep profile;
(2) shape and erosion at mip 0 and full strength to 50 km (`cloud_density.wesl:132,143`): mush and shimmer far
away; (3) flat unoccluded ambient (`cloud_trace.wesl:652`) and an uneroded straight light march (`:53-84`): no form
on the shaded side; (4) weak forward lobe (g 0.6, `cloud_common.wesl:224`); (5) 1/16 px per frame, weight 0.06;
(6) decks not authored (no 11 % stratus, no 2-4 km cumulus, every Morrowind deck above Red Mountain's 271 m).

**Reuse check.** Bevy 0.20: no volumetric clouds (`bevy_pbr` atmosphere = LUTs; `VolumetricFog` = froxels).
Crates: `bevy-volumetric-clouds` (MIT, Bevy 0.18 HZD port, 12 steps) is below ours on every axis. Godot HZD demo
(MIT) gives constants; HDRP (Unity Companion Licence) technique only; Hillaire's `TileableVolumeNoise` is the
Perlin-Worley reference (licence unread: we write our own). Ours stays ours (composited with the fog split).

**Port source: cloudscape (owner 2026-11-29: "reuse as much as possible, settings and values included").**
github.com/Fishypants/cloudscape, MIT (c) 2026 Michael Cook, commit `3bd765e12016e016c66c17efe46278ca639da3a3`: one
WebGL2 file (`index.html`, GLSL in JS strings) with the full HZD/Nubis density and lighting we lack, tuned and
working. CL-1..CL-5 **port its functions and defaults**; we keep our pipeline around them (map layers, storms S3/CW-1,
trace pattern, S1 history, resolve, WE12-FIX composite, far weather). Its units are km on a 6 360 km planet: values
below are converted x1000 to game metres, no world scale; tiles take the nearest divisor of 16 384 m (origin phase
rule). Not ported: its sampling (every pixel at 0.5-0.75x per frame, 120-150 steps, full haze march per pixel: several
ms, our row is 0.9 ms; CL-6 revisits step counts only), its weather map (ours is the world map), its atmosphere (the
same Hillaire 2020 LUTs and Earth constants as Bevy's, nothing to take) except the cloud ambient irradiance (CL-4),
terrain, trees, cascades (ours already do more), lens effects. Line refs below are `index.html` at that commit.
Every ported file cites it in its header and `superfargoth/THIRD_PARTY_NOTICES.md` gets its MIT entry in CL-1.

**Industry comparison** (research §2.4, §4).

| Component | Industry | Ours after CL | Match |
|---|---|---|---|
| Base noise | gradient Perlin-Worley + 3 Worley octaves RGBA 128³, curl 128² (HZD, Frostbite) | CL-1 cloudscape port (+ Alligator, Nubis 2017) | match |
| Vertical axis, profile | world altitude; 4-knot profile per genus (HZD), UE5 height profile per type | CL-2 | match |
| Distance LOD | noise mip by distance (Nubis, HDRP), erosion fade 3→100 km (HDRP) | CL-3 mips by pixel footprint (cloudscape), no separate erosion fade | match (footprint, not metres: our tiles scale with the world) |
| Ambient | profile x density above (Nubis 2022/3), SH x AO (HDRP), scale + desaturate (Hillaire 5.5.1) | CL-4: irradiance at 2 heights x in-scatter probability (Nubis 2017, cloudscape), floor 0.4 | match; density-above occlusion (Nubis 2022) not ported |
| Light march | 6 cone samples + far sample, cheap LOD at T 0.3 (HZD); eroded (HDRP) | CL-4: 6 growing steps to 3.3 km, first 2 eroded (cloudscape), our cheap LOD | match (one ray, no cone) |
| Phase | dual-lobe HG (Frostbite eq. 18), HDRP 0.7/-0.7; HG+Draine (Jendersie & d'Eon 2023) | CL-5 dual lobe | gap: Draine later (fits unread) |
| Sampling | 1/16 px + 16 frames (HZD); 1080p, 96-180 samples (Nubis PS5) | 1/16, CL-6 option 1/8 | match HZD |
| Camera in or above a layer | fixed-altitude layers, mountains poke through, low deck + fog under it (Nubis, ledger 2026-11-12); UE5 marches from the eye inside the layer (unverified detail) | CL-7 + CL-8 | match; envelope fly-through (HFW) not built |
| Fog with clouds | fog split at the cloud's weighted depth (UE5, Frostbite) | WE12-FIX kept | match |

**Design.**
1. *Noise v2 (CL-1), port of cloudscape `NOISE_LIB`, `FS_SHAPE`, `FS_DETAIL`, `FS_CURL` (:546-653).* `sf_atmos::noise`
   in Rust (CPU twin = the generator; WGSL never regenerates): `pcg3d` hash, periodic quintic Perlin, Worley (1 -
   distance), **Alligator** (per cell a sphere cap, radius 0.75-1.35, strength 0.45-1, combined by max, softened
   x(1 - 0.35 d)). Shape 128³ RGBA8: R = Perlin-Worley (`remap(perlin fbm 4/8/16, 0, 1, cell fbm, 1)`, Perlin
   rescaled `/1.75 x1.4 + 0.5`), GBA = cell FBMs 0.625/0.25/0.125 at periods 4-8-16, 8-16-32, 16-32-64; shape cell
   noise Worley (`sky.clouds.noise.shape_kind` = `perlin_worley` | `perlin_alligator`, Reload). Detail 64³ RGBA8:
   RGB = cell FBMs 4-8-16, 8-16-32, 16-32 (0.75/0.25), cell kind Alligator (`detail_kind` = `alligator` | `worley` |
   `billow`, Reload). Curl 128² RG16F: curl of a Perlin potential (4/8/16, /8), B = signed potential for y (we keep
   XZ curl + Y). Generated off-thread as today (rayon); past 1 s it goes through the `atmos.noise` bake step.
2. *Shape (CL-2), port of `cloudWeather`/`cloudProfile`/`cloudBase`/`erodeOctave`/`cloudDetail` (:383-437).* World
   space for every deck (no height-fraction squash). Base: `remap(R, fbm(GBA) - 1, 1, 0, 1)` sampled at `p - wind +
   wind_dir · h · lean_m` (tops lean downwind) at shape mip `lodS` (CL-3); x genus profile, 4 knots `smoothstep(k0,
   k1, h) · (1 - smoothstep(k2, k3, h))`: stratus 0/0.07/0.12/0.25, stratocumulus 0/0.12/0.35/0.55, cumulus
   0/0.10/0.55/1.0, type 0..1 lerps st→sc→cu (preset data, our map's `kind`); **coverage narrows to the top**
   `cov' = cov · mix(1, 0.5, hn²)`, `hn = (h - k1)/(k3 - k1)` (domes, not extruded slabs), then `remap(base, 1 -
   cov', 1, 0, 1) · cov'`. Our map's coverage is the input (its own pipeline unchanged); cloudscape's
   `smoothstep(1 - 1.3c, +0.45)` map mapping is not ported. Detail, two stages: `p` offset by curl x
   `curl_m · (1 - 0.7h)`; mid octave (tile `mid_tile_m`, offset (17.3, 5.1, -9.7) km → (17 300, 5 100, -9 700) m,
   amount `mid_amount`) then, if > 0.003, fine (tile `fine_tile_m`, `fine_amount`); each `n = dot(detail.rgb,
   octave_weights(roughness))`, `m = mix(n, 1 - n, saturate(8h))` (wispy base, billowy above), `saturate(remap(b, m ·
   erosion · amount, 1, 0, 1))`. Octave weights: `k = 0.15 + 0.85 r`, `(1, k, k²)/(1 + k + k²)`. Sharpness:
   `saturate((d - 0.05 s)/mix(1, 0.03, s^0.6))`. Extinction `sky.clouds.extinction_per_m` x the map's density. S3's
   storm terms stay on top. The CPU twin follows; the shadow map reads base only (cloudscape `FS_CLOUDSHADOW`
   :762-786: 20 steps through the layer along the sun, shape mip 2, optical depth x `shadow_softness` 0.35).
3. *Distance LOD (CL-3), port of the footprint mips (:1109-1117, :418-420).* `pix` = angle of one traced pixel
   (full trace target, not the 1/16 subset); shape `lodS = clamp(log2(t) + log2(pix · 128 / shape_tile) - s, 0, 5)`,
   detail per octave `clamp(log2(t · pix) - s + log2(64 / tile), 0, 5)` (`s` = sharpness: one level crisper at 1).
   Light-march samples: shape mip 1, detail mip 0 (mid octave only). The erosion fade by footprint is dropped: the
   mips do it (cloudscape keeps full erosion amounts to 180 km). `noise_mip_bias` adds to both.
4. *Light and ambient (CL-4), port of `lightOD` and the in-scatter terms (:1066-1080, :1132-1150, `FS_IRR` :725-760).*
   Light march `light_steps` (Low 4, Medium 5, High 6, Ultra 6) from `light_step0_m` 80 m growing x1.8 (6 steps
   reach 3.3 km: HZD's far sample, no extra one), first 2 samples base + mid erosion, the rest base x0.8; our T < 0.3
   / far cheap LOD stays. **Nubis in-scatter probability** (dark creases, bright rims): `depth_p = 0.05 +
   saturate(1.5 d₀)^clamp(remap(h, 0.3, 0.85, 0.5, 2), 0.5, 2)`, `vert_p = clamp(remap(h, 0.07, 0.14, 0.1, 1),
   0.1, 1)^0.8`, `in = mix(1, saturate(1.6 depth_p · vert_p), crease)` (d₀ = density before sharpness); sun x `in`,
   ambient x `mix(1, in, 0.6)` (floor 0.4 by construction: the owner's floor). Ambient = **hemisphere irradiance** /
   π at 200 m (bottom, x0.55) and 3 km (top), lerped by h, x `ambient.scale` — replaces today's zenith *radiance*
   from the sky-view LUT (`cloud_trace.wesl:572`, wrong at sunset: blue zenith, orange horizon). A 2-texel pass per
   LUT update: 48 Fibonacci directions x 16-step march over Bevy's transmittance + multiscattering LUTs (cloudscape
   `skyRadiance`), + night floor (0.0002, 0.0004, 0.0009) in cloudscape's scale, re-derived in nits in our exposure.
   Powder `mix(1, 1 - exp(-σ · 150 m), 0.6 · saturate(0.5 - 0.5 cosθ) + 0.2)`. Ground bounce stays (`bounce`,
   additive, unchanged). `od_up`, cone offsets and the far sample of the 2026-11-26 design are dropped.
5. *Phase and multiple scattering (CL-5), port of `cloudPhase` + the 3-term Beer (:438, :1137).* `phase(c, k) =
   mix(HG(c, g_back · k), HG(c, g_fwd · k), fwd_weight)`; `beer = phase(1)·e^{-τ} + 0.5 phase(0.5)·e^{-τ/2} +
   0.25 phase(0.25)·e^{-τ/4}` (Wrenninge 2013, a = b = c = 0.5). `silver_lining` = `strong` (cloudscape: g_fwd
   0.82, g_back -0.25, fwd_weight 0.72) or `subtle` (today's 0.6 / -0.3 / 0.35), live. T < 0.01 renormalisation:
   ours already (`cloud_trace.wesl:675`).
6. *Sampling (CL-6).* Trace pattern choice (1/16 today, 1/8 = 2x1 checker, 1/4 = Ultra) + history weight; keeps
   S1's depth-window semantics. Ships on High only if `perf ab` keeps clouds + far fog ≤ 0.9 ms.
   Also A/B cloudscape's per-ray step rule `steps = mix(0.4 N, N, saturate(seg / 12 km))`, empty space at 2 dt
   (N: Low 48, Medium 80, High 120, Ultra 150; :1100) against our `ds0 + g·t` rule (`cloud_trace.wesl:587`).
7. *Decks below the peaks (CL-7).* Fixed-altitude layers, no terrain anchoring (CLOUD-RESEARCH): one volumetric deck
   per climate (WE4b local base/thickness from the map); a low deck is a low base and thickness in that weather's
   preset, so summits poke through or stand in it. Genus presets gain the profiles (cloudscape's default deck: cumulus,
   coverage 0.51, base 1 500 m, thickness 2 900 m, the `clouds-cumulus` scene's start values); cumulus 2-4 km in game metres (Cloudy ~2 km, cumulus ~3.5 km; meta-4 2026-11-26: a look value
   the owner scales live in WE-20 through the per-weather `mw.cloud.<weather>.thickness_m` tunables, never asked; the game's
   thickness cap becomes `mw.cloud.max_thickness_m`); per-weather Morrowind values in `weather-adapter.md` "Cloud
   decks". A second simultaneous layer (stratus under cumulus) is not planned.

   **Per-weather shapes (CL-7, decided 2026-12-14; owner: "per-weather shapes like RDR2").** *Industry:* RDR2
   (Bauer, SIGGRAPH 2019 Advances, `s2019/slides_public_release.pptx` slides 14-18) keeps a 2-layer cloud map and a
   *cloud height LUT*: 1x128 RGBA8 slices copied from an atlas, "slice determined by weather parameters", the LUT
   offsetting the density smoothstep per altitude; cirrus is a 2-D layer at 8 km (slide 64). HZD (Schneider 2015)
   blends 3 height-gradient presets by the map's type channel (R coverage, G precipitation, B type); Nubis 2017: type
   0 / .5 / 1 = stratus / stratocumulus / cumulus shifting the gradient's remap points, stratus knots 0/.1/.2/.3; anvil
   `pow(cov, remap(h,.7,.8,1,lerp(1,.5,bias)))` (ours: S3). No source gives a per-weather table or per-genus
   thicknesses: those are ours to author. *Design (RDR2's LUT, data-driven):* (1) a framework record kind
   `weather.cloud_genus` (`sf_weather`): `position` on the type axis 0..1 (stratiform → cumuliform, the v1/S3 sense
   of `kind` kept), `profile` [k0..k3], and multipliers on the global look tunables `sharpness`, `wispiness`
   (`curl_m`), `erosion` (`noise.erosion`), `top_narrow`, plus `variety` (x cloudscape's ±0.35 field type jitter);
   (2) `CloudTerms.genus` (record id) on each weather preset: the book resolves it to `cloud_type = position` (unknown
   id: warning, `cloud_type` kept); (3) the genus records, sorted by position, resampled on the CPU into a 33-entry
   table (x3 vec4, 1.6 KB, in the `Clouds` uniform; entry i at i/32 so the default table reproduces cloudscape's
   st/sc/cu kinks exactly); empty = today's three cloudscape anchors, all multipliers 1 (twin equal to today);
   (4) the v2 density looks the table up at the sample's jittered `kind` (map layer A.y): profile in `cloud_base`,
   top x, erosion x in both octaves, curl x, sharpness x in the trace; zero extra texture fetches (uniform reads),
   so per region and per transition it blends with A.y as today. Storm cells keep v1/S3 (`storm > 0`), unchanged.
   *Rejected:* a fifth map layer with explicit knots per region (+1 fetch per primary and per light sample,
   ~+0.05-0.15 ms, and the map's CPU/GPU twin to widen) and camera-weather uniforms (wrong shape on far regions).
   Cost: 0 ms by construction; shape-driven only (towers more samples, below). *Data:* the Morrowind genera and
   every weather's deck (`clouds.genus`, coverage, base, thickness, density, wetness, cirrus) live in
   `bevyrrowind/base/weather/clouds.ron` (weather mod, after the generated records, like `extra-presets.ron`);
   hot reload rebuilds the `WeatherBook` on `RecordsChanged` when the preset and climate ids are unchanged. Lab:
   kit `levels/cloud-lab.kit.ron`, a key that steps through every preset in the book (forced live, the C key's
   path, pin released) and one line naming the live weather and genus. Status: built 2026-12-14 (`sf_atmos::genus`, `weather.cloud_genus`, `clouds.genus`, `bevyrrowind/base/weather/clouds.ron`; WE-22 awaiting owner)
   (cloud-shapes session stopped at its context limit, `.sessions/cloud-shapes.md`). WE-22 run 1 failed (decks were still Morrowind's halved ones; storm on S3): 2026-12-14 every weather's deck moved into `clouds.ron` and a genus `anvil` (0..1, Nubis's anvil bias `pow(cov, remap(h, .7, .8, 1, 1 - .5 anvil))`, `density2::anvil_exponent`) draws Thunderstorm as v2 cumulonimbus (`clouds.storm` 0).
8. *Camera inside or above a deck (CL-8).* As built already: `shell_segment` (`cloud_common.wesl:267-293`) starts
   the march at the eye inside the envelope shell and at the top hit above it, ending at the base; the local deck
   comes per sample from the map, so density is integrated from the eye, never from the layer bottom; the march ends
   at scene depth, so near terrain inside a deck gets only the cloud in front of it. Added: `eye_in = ramp` of the
   eye's height fraction in the local deck at the camera column (map at the eye, soft 10 % edges) x local coverage.
   With `eye_in > 0`: steps start at `inside.near_step_m` and grow to `ds0` (`cloud_trace.wesl:587`) by
   `inside.near_m`; the resolve's fresh weight rises to `inside.history_weight` (near wisps parallax under one
   mean reprojection distance). Above the deck: the eye is outside the local deck, empty space is coarse-skipped to
   the top, tops lit by the short light march and the near-zero `od_up` (CL-4); the valley fog and WE4d far weather
   below sit behind the cloud through WE12-FIX, seen through holes only. Lamps do not light the deck (froxels do the
   near lit fog): kept gap.

**Against the ledger** (`docs/ledger/sky-weather.md`).
- WE12-FIX (fog split at the clouds' depth, `cloud_composite.wesl:181-196`, trace far-weather order `:729`): **kept**.
  Its two distances cover both new views: inside, `tc` is small and the fog to it is the near column (the cloud is
  integrated from the eye); above, the front fog is the thin air to the deck top and the valley fog is behind. No
  third case: inside a deck fog and cloud interleave, but one split errs by the fog/cloud extinction ratio at deck
  altitude (calc ≤ 6 %: rain fog 3 km at sea level, falloff 250 m, deck at 250 m, against 0.0075 /m cloud); CL-8's
  test bounds it against an interleaved reference.
- CLOUD-RESEARCH (fixed altitude layers, mountains poke through, low deck + fog under it): **kept and extended**:
  CL-7 brings decks below the summits by data; the separate low stratus layer (+0.2-0.4 ms) stays unbuilt.
- WE12-DIAG (clouds missing below the horizon with the camera above or in the deck): **closed by WE12-FIX**, extended
  by CL-8 (near steps, inside history weight). Its cited `cloud_composite.wesl:112-135` and fog.md:73-76 now hold the
  tap loop and the split description.
- Other cloud lines respected: S1 silhouette history (CL-6, CL-8 keep its window and distance accumulation); the
  2026-11-06 history weight 0.06 stays the default outside a deck; CW-1/S3 storm terms unchanged.

**Tunables** (framework `sky.clouds.*`, `Net::Presentation`, `Lifetime::Live` unless noted; *look* rows are
`Scope::Player` on the options page Image, section Clouds; the rest Advanced).

| Name | Default | Range, unit | Source | Row |
|---|---|---|---|---|
| `sky.clouds.noise.v2` | false (true after WE-20 + `perf ab`) | bool, Live (built: generates on first on, ~0.75 s + mips off-thread) | Industry (cloudscape) | Advanced |
| `sky.clouds.noise.shape_kind` | `perlin_worley` | perlin_worley / perlin_alligator (Live: regenerates) | Industry (cloudscape) | Advanced |
| `sky.clouds.noise.detail_kind` | `alligator` | alligator / worley / billow (Live: regenerates) | Industry (cloudscape) | Advanced |
| `sky.clouds.noise.shape_tile_m` | 2 048 | 1 024-16 384 m, divides 16 384 | Industry (cloudscape 2.0 km) | Cloud size (look) |
| `sky.clouds.noise.mid_tile_m` | 1 820 | 512-8 192 m, divides 16 384 | Industry (cloudscape 1.85 km) | Advanced |
| `sky.clouds.noise.mid_amount` | 0.11 | 0-1 | Industry (cloudscape) | Advanced |
| `sky.clouds.noise.fine_tile_m` | 420 | 128-3 000 m, divides 16 384 | Industry (cloudscape 0.42 km) | Advanced |
| `sky.clouds.noise.fine_amount` | 0.78 | 0-1 | Industry (cloudscape) | Advanced |
| `sky.clouds.noise.erosion` | 0.45 | 0-1 | Industry (cloudscape "Detail") | Detail (look) |
| `sky.clouds.noise.roughness` | 1.0 | 0-1 | Industry (cloudscape) | Advanced |
| `sky.clouds.noise.curl_tile_m` | 2 341 | 512-8 192 m, divides 16 384 | Industry (cloudscape 2.5 km) | Advanced |
| `sky.clouds.noise.curl_m` | 180 | 0-400 m | Industry (cloudscape 0.18 km x turbulence 1) | Wispiness (look) |
| `sky.clouds.shape.lean_m` | 600 | 0-1 500 m over the layer | Industry (cloudscape 0.6 km) | Advanced |
| `sky.clouds.shape.top_narrow` | 0.5 | 0-1 (coverage x at the top) | Industry (cloudscape) | Advanced |
| `sky.clouds.shape.sharpness` | 1.0 | 0-1 | Industry (cloudscape) | Edge sharpness (look) |
| `sky.clouds.extinction_per_m` | 0.00855 | 0.001-0.135 /m (cloudscape Density 0.1-3) | Industry (cloudscape 45 x 0.19 /km) | Advanced |
| `sky.clouds.shadow_softness` | 0.35 | 0.1-1 x optical depth | Industry (cloudscape) | Advanced |
| `sky.clouds.lod.noise_mip_bias` | 0 | -1..3 levels | Guess | Advanced |
| `sky.clouds.light.steps` | 6 | 2-8 (preset: Low 4, Medium 5, High 6, Ultra 6) | Industry (cloudscape) | Advanced (preset) |
| `sky.clouds.light.step0_m` | 80 | 20-300 m, grows x1.8 | Industry (cloudscape 0.08 km) | Advanced |
| `sky.clouds.light.eroded_samples` | 2 | 0-3 count | Industry (cloudscape, HDRP) | Advanced |
| `sky.clouds.crease` | 0.8 | 0-1 | Industry (cloudscape, Nubis 2017) | Underside darkness (look) |
| `sky.clouds.ambient.scale` | 2.0 | 0-3 x irradiance/π | Industry (cloudscape) | Cloud brightness (look) |
| `sky.clouds.ambient.bottom` | 0.55 | 0-1 x | Industry (cloudscape) | Advanced |
| `sky.clouds.powder.depth_m` | 150 | 0-500 m | Industry (cloudscape 0.15 km) | Advanced |
| `sky.clouds.silver_lining` | `strong` | strong / subtle | Owner 2026-11-26 | Silver lining (look) |
| `sky.clouds.phase.g_fwd` | 0.82 | 0.5-0.9 | Industry (cloudscape) | Advanced |
| `sky.clouds.phase.g_back` | -0.25 | -0.8..0 | Industry (cloudscape) | Advanced |
| `sky.clouds.phase.fwd_weight` | 0.72 | 0.5-1 | Industry (cloudscape) | Advanced |
| `sky.clouds.sample.pattern` | `checker4` | checker4 / checker2 / half (Reload) | Industry (HZD 1/16) | Advanced (preset) |
| `sky.clouds.sample.history_weight` | 0.06 | 0.04-0.15 | Measured (ledger 2026-11-06) | Advanced |
| `sky.clouds.inside.near_step_m` | 4 | 1-50 m | Industry (Nubis 2022 3 m near) | Advanced |
| `sky.clouds.inside.near_m` | 200 | 50-1 000 m | Guess | Advanced |
| `sky.clouds.inside.history_weight` | 0.15 | 0.06-0.3 | Guess | Advanced |

Genus profile knots are preset data (records), not tunables. Switches (`--off <name>` = `set <tunable> off`):
`cloudnoise2` (CL-1/2, = `sky.clouds.noise.v2`, live), `cloudlod` (CL-3), `cloudambient` (CL-4: irradiance + in-scatter off), `cloudcone` (CL-4: today's light march), `clouddecks` (game,
CL-7: old heights), `cloudinside` (CL-8).

**Slices** (one deliverable + its test; crates `sf_atmos` = CPU twin, `sf_atmos_bevy` = WESL/render). GPU ms:
RTX 4060 laptop, High, 1440p + DLSS Quality (traced at 1707x960), calc from research §6, verified with `perf ab`.
Today ≈ 0.3-0.45 ms clouds (trace 0.146 + resolve 0.075 measured 2026-11-06, composite calc) against the High row
"Clouds + far fog" 0.9 ms (weather.md budget) and the 8.3 ms frame.

| Slice | Deliverable | Crates | Depends | Test | GPU ms |
|---|---|---|---|---|---|
| CL-1 | noise v2 textures + upload (cloudscape port: RGBA shape, RGBA detail, curl; THIRD_PARTY_NOTICES entry) | sf_atmos, sf_atmos_bevy | - | exact: deterministic, tiling seams equal, golden texels vs cloudscape's formulas (both kinds), channel mean/range; `#[ignore]` gen time | +0.01-0.02 (RGBA fetch) |
| CL-2 | cloudscape `cloudBase` + two-stage `cloudDetail` (lean, top narrowing, curl, sharpness), genus profiles, shadow map base | sf_atmos, sf_atmos_bevy | CL-1 | twin golden densities vs cloudscape formulas; profiles per genus; storm gate unchanged; shader compiles | +0.05-0.1 (fine + curl fetch) |
| CL-3 | shape + detail mips by footprint (cloudscape) | sf_atmos, sf_atmos_bevy | CL-2 | mips monotone in distance, in 0..5, finite; sharpness 1 = one level crisper | -0.03 to -0.1 |
| CL-4 | cloudscape light march, in-scatter probability, irradiance ambient (2-texel pass), powder | sf_atmos, sf_atmos_bevy | CL-2 | in-scatter in [0.05·0.1, 1] and = 1 at crease 0; ambient ≥ 0.4 x at crease 1; irradiance of a uniform sky = its radiance (±2 %); light OD ≥ uneroded at equal point | +0.05-0.15 |
| CL-5 | cloudscape dual-lobe phase + 3-term Beer, `silver_lining` | sf_atmos, sf_atmos_bevy | - | phase integrates to 1 (both arms), forward peak > back; `subtle` = today bit-exact | ≈ 0 |
| CL-7 | genus presets, cap, Morrowind deck table | sf_atmos, mw_weather | CL-2 | exact preset values; `mw_weather` table test (decks below 271 m where listed) | 0 calm; towers +0.05-0.15 |
| CL-8 | eye-in-deck steps + history weight | sf_atmos, sf_atmos_bevy | CL-7 | twin `shell_segment` cases (inside → 0, above → top..base, up from above → empty); `eye_in` bounds; split vs interleaved reference ≤ 0.06 | 0 outside; see below |
| CL-6 | trace pattern + history weight tunables | sf_atmos_bevy | CL-8 | accumulation twin unchanged; `perf ab` ms per pattern (no pass/fail) | +0.2-0.4 at 1/8 |

Sum CL-1..5, 7: ≈ +0.15-0.4 ms → clouds ≈ 0.5-0.85 ms, inside the 0.9 row with no far fog headroom; CL-6 only if
measured to fit. **Inside-deck worst case** (CL-8, summit in an overcast deck): every traced pixel starts in cloud
(no empty skip), small near steps, full light near the eye; rays end at T < 0.01 within ~300-600 m (mean free path
70-130 m) in ≤ 64 steps: trace ≈ 1.5-2x a fair sky, clouds ≈ 0.7-1.0 ms (calc), at the row; CL-6's 1/8 drops to 1/16
while `eye_in > 0`. Each slice: `test -p sf_atmos -p sf_atmos_bevy`, clippy on both + dependents, a `perf ab` on
`exterior_red_mountain`, a ledger line; look slices end with their visual check (WE-18..WE-21) awaiting owner.
H3: no slice changes pass order, depth or the fog split.

**As built (CL-1..CL-5, 2026-11-29, uncommitted until the owner's WE-20).** All behind `sky.clouds.noise.v2` (off), which
runs only once the v2 shape, detail and curl images are bound (`v2_bound`, `sf_atmos_bevy/src/shape2.rs`); off = today's
expressions in today's order (CPU twin bit-exact, `flag_off_is_todays_twin_bit_for_bit`). Code: `sf_atmos` `noise2.rs`
(CL-1 + box mips), `density2.rs` (shape twin, v1/v2 dispatch, footprint LODs), `light2.rs` (light march, in-scatter,
ambient, powder, irradiance quadrature, phase, Beer), `scroll.rs` (`TileOffsets2`, tiles snapped to 16 384/n);
`sf_atmos_bevy` `noise2.rs`, `shape2.rs` (16 tunables), `light2.rs` (11 tunables), `cloud_irradiance.wesl` (2x1 pass,
irradiance/π at 200 m and 3 km from Bevy's sky march + its night glow, every frame), density group bindings 7 (curl)
and 8 (irradiance), trilinear noise sampler. Golden values from independent Python ports (scratchpad `golden.py`,
`golden2.py`). Deviations from the design above: tiles snap to 16 384/n (1 820.44, 420.10, 2 340.57 m); the v2 calm
path uses the global `noise.erosion`, not the map's per-weather erosion; any local storm or anvil keeps v1/S3 for
density, sharpness and lighting; detail octaves follow the shape's wind (not 1.4x), `rise` stays (x3 on detail), the
light march re-reads the weather per step, light samples read detail mip 0; lean falls back to +X at zero wind;
`sky.clouds.shadow_steps` (20) added; `light.steps` 6 on every preset (game preset rows Low 4 / Medium 5 not wired);
irradiance pass every frame (2 fragments); v2 ground bounce `bounce·(1-h)·ambient`, wetness darkening kept; v2
extinction also reaches the shadow map and the far-weather shadow estimate, softness scales the whole shadow optical
depth; `subtle` = today's `multi_scatter` bit-exact, `strong` = cloudscape's Beer + two lobes. Cost (calc, not
measured): +2 fetches per primary sample, light march 15 → 20 fetches on High, shadow map 24 → 60 per texel
(time-sliced); clouds ≈ 0.9 → 1.1-1.3 ms on High: a `perf ab` on the live toggle is due before it becomes the default.
**Owner check 1 (2026-11-29, WE-20): "a bit better but not there yet": blobs / cotton balls, super vertical,
artificial.** Audit of every stage against cloudscape found four gaps, fixed the same day (all live tunables):
(1) *coverage field*: v2 still took coverage from our v1 weather noise (4 km tile in game, 128 m-1 km
features, contrast-stretched), so each small blob was extruded into one tall cloud; now cloudscape's `FS_WEATHER`
field (`noise2::weather_map2`, 512², `sky.clouds.noise.field_tile_m` 45 km, drifting at 0.6x the wind on an
unwrapped f64 travel) and its `cloudWeather` mapping (`density2::weather_v2`: `smoothstep(1-1.3c, +0.45)`, type ±0.35)
on calm v2 samples in `weather_sample_a`, from the regional coverage/type (layer A); binding 9. The design line
"its weather map is not ported" was wrong: cloudscape's weather texture is the cloud *field*, not a regional map.
(2) *sun:ambient*: cloudscape multiplies both the sun (`uSunBright` 2) and the ambient (`uAmbient` 2); we had only
the ambient, so the sky fill was 2x too strong against the sun (flat shading): `sky.clouds.sun_scale` 2.0.
(3) *light LOD*: past T < 0.3 or 7.5 km our march fell to 2 light samples (224 m reach vs 3.3 km): unshaded
interiors and far clouds; cloudscape has no LOD: `sky.clouds.light.lod` off by default. (4) *primary steps*: ours
thickness/20 (145 m on a 2.9 km deck) vs cloudscape `seg / mix(0.4N, N, seg/12 km)` (~57 m near, N 120): v2 uses
cloudscape's rule, `sky.clouds.march.steps` 120 (twin `light2::march_steps`). Checked equal: base, lean, curl,
two-stage erosion, sharpness, profile (`ramp` = smoothstep), HG normalisation, Beer, powder, in-scatter, ambient
lerp, integration. Left different: tonemapper (ours TonyMcMapface, cloudscape ACES + contrast), the lab's hour
(15:00; cloudscape's demo opens at 07:16), reconstruction (our 1/16 checker vs its 0.5-0.75x per frame). Cost now
higher (steps ~2x near, full light march everywhere): `perf ab` before default. The lab gains key 6, cloudscape's own
deck at real scale (coverage 0.51, base 1 500 m, 2 900 m, wetness 0), its start.
Test scene: `scene level-cloud-lab` (WE-20). Cloud size is absolute metres on v2 (Morrowind's `CLOUD_WORLD_SCALE`
0.5 is not applied): the lab answers it live through `sky.clouds.noise.shape_tile_m`.

### As built (summary)

First build (2026-10-12) and S1 (2026-10-13) in full: [archive/clouds-history.md](../archive/clouds-history.md).
- Crates: `sf_atmos` (Bevy-free: `CloudSettings` = `CloudWeather` + `CloudLook` + `CloudQuality`, nine `CloudPreset`
  genera, noise generators, density/weather CPU twin, `CloudScroll`), `sf_atmos_bevy` (`CloudsPlugin`, `Clouds`,
  `CloudCamera`, `CloudShadowLight`, `CloudsOrigin`; passes `clouds_shadow`, `clouds_trace`, `clouds_resolve`,
  `clouds_composite`, each a GPU span).
- No weather-map pass: a tiling weather-noise texture thresholded by the `CloudWeather` scalars (since WE4b the
  world weather map adds local layers). Noise made at startup off-thread (`atmos.noise` bake step not built).
- Cloud shadows: 1024² R8 toroidal, time-sliced map (High 16 slices) on the sun's tiled `DirectionalLightTexture`
  (needs `pbr_clustered_decals` + `pbr_light_textures`); out of range reads as mean cover.
- Cirrus: 2-D sheet at `cirrus_height` from the weather map's A channel. Sun disk: remainder snapped to zero below
  T 0.01 (Nubis).
- Game: `--off clouds`, `--clouds <genus>`, F10/C in the viewer; Morrowind weather → genus in weather-adapter.md;
  heights x0.5 (`mw_weather::CLOUD_WORLD_SCALE`), thickness cap 1 600 m (`MAX_CLOUD_THICKNESS_M`, WE-5).
- Cost (S1, 2560x1440 native, shared machine): fair 0.95 / cumulus 0.83 / overcast 0.61 / storm 0.71 ms total.
- Test scenes: framework `cargo run --release -p sf_atmos_bevy --example clouds -- --preset <genus>`; app `clouds-*`.

#### Storm cloud shape (S3, `cbshape`, 2026-11-13)

Storm-shape problem, reuse check, industry comparison and design: [archive/clouds-history.md](../archive/clouds-history.md#storm-cloud-shape-s3-cbshape-2026-11-13).

**As built (S3, 2026-11-13).** CPU twin `sf_atmos::density` (`CB_*`, `weather_at_shaped`, `storm_gradient`,
`combine_density_shaped`, `erode_density_shaped`, `shape_height`); GPU `cloud_common.wesl` (same names) and
`cloud_density.wesl` (`weather_sample_a`, `cloud_density`; the coverage early-out lets the anvil through).
`WeatherSample` carries `storm` (the gate) and `anvil`. Switch `sf_atmos_bevy::CumulonimbusShape` (uniform
`Clouds.cb_shape`, last field), game `--off cbshape`. Constants: `T_MIN` 0.35, `TOP_EXP` 1.5, cell shift 0.8,
`ANVIL_WIDEN` 0.15 (0.2 hung the shelf over cells 0.55, too far out), anvil 0.72 + 0.08, lent cover 0.6, rag below
0.1 with up to 2x erosion. Measured (fraction of the shape layer with density > 0.1, 1 600 m deck): old storm
cells >= 0.65 are full columns from h 0.15 to 0.95; new tops ~0.95 / 0.95 / 0.8 / 0.5 / 0 for cell values 1.0 /
0.85 / 0.75 / 0.65 / 0.55, the anvil shelf at h 0.85-0.95 over cells 0.55-0.65; toward the edge (cell 0.8) the
column stays full at storm 1, a 0.65 dome + shelf at 0.85, a low dome at 0.7, nothing by 0.55. The CW-1 rain
shading (`cloud_trace.wesl` far weather) still calls the unshaped `weather_at`. Cost: inferred ±0.1 ms (taller
cell cores, fewer rim hits), not measured. Tests: `storm_shape_leaves_calm_decks_unchanged` (bit-exact gate),
`storm_top_follows_coverage_and_anvil_spreads`, `storm_shape_is_finite_and_bounded`, shader
`storm_cloud_shape_compiles`. Owner check WE-15.


### Temporal accumulation as built (WE-10 fix 1, cloud-history session, 2026-11-06)

The resolve kept a 50/50 history (`mix(history, current, 0.5)`, ≈ 58 % of one sample's noise left) under
a 3×3 min/max clamp, with interleaved-gradient jitter; far-weather steps are often opaque, so a sample is a
coin toss and the deck and curtain shimmered on a still camera. Now (`sf_atmos::CloudTemporal`, CPU twin
`sf_atmos::temporal`, on the `Clouds` resource): fresh weight **0.06** (≈ 16 fresh samples, ≈ 64 frames under
the checkerboard), **variance clip** in YCoCg (+ alpha) to mean ± **1.5σ** of the same-population 3×3,
intersected with min/max and clipped toward the box centre (Salvi 2016; Pedersen 2016), and the march /
bank / far-weather jitter from **spatio-temporal blue noise** (NVIDIA STBN 128² × 32, the texture Bevy 0.20
ships in `bevy_pbr` behind `bluenoise_texture`, read from the vendored file so that feature's other users keep
their noise): one layer per visit of a half-res pixel, a toroidal offset per checkerboard slot (else the four
pixels of a block shared one jitter), a golden-ratio shift per 32-layer cycle. `CloudTemporal::LEGACY` is the
old resolve (the `cloud_history` A/B). Tuning (`scene we3-ridge`, ashstorm forced in the Ashlands, 1280×720,
mean |Δ| RGB between screenshots of a still view, 4 pairs, a debugging aid): legacy deck 3.7 / curtain edge 2.2;
weight 0.15 + 1σ 2.8 / 2.2; 0.1 + 1.5σ 2.05 / 1.5; **shipped 0.06 + 1.5σ 1.55 / 1.54** (legacy in the same run 4.15 / 2.24); a frozen history 1.24 / 1.26
(the floor: TAA jitter and reprojection). The frame-to-frame change scales with the weight, the clip width
matters little. Cost (`--bench exterior_red_mountain` at 1707×960, the DLSS Quality input of 1440p, ashstorm forced, Bevy GPU spans): trace 0.146 / 0.146 ms, resolve 0.075 / 0.074 ms (new / legacy): ≈ +0.001 ms.

#### Stable silhouette history (S1, `cloudedge`, 2026-11-13)

STORM-DIAG (2026-11-12): under the checkerboard the trace's 6×6 furthest-depth window was centred on the
sub-pixel traced this frame, so it moved two full-res pixels with each phase (on top of DLSS-jittered depth) and
a block on a silhouette flipped open/cut (or "cut at the ridge"/"cut at far land") frame to frame; each flip
rejected its history and the block showed one raw STBN sample: a strip along every silhouette that never
accumulated (the horizon shimmer where no fog is behind; WE-10's "shimmer behind fog and clouds"). As built
(`CloudEdgeStable`, `clouds.stable_edges`; CPU twin `sf_atmos::temporal::{depth_window, mismatch_fallback,
accumulate_distance}`): (1) the window covers the whole block, its 4×4 full-res pixels plus the one-pixel
bilinear reach of the composite (`4b−1 … 4b+4`, still 36 loads), and the open/cut class is taken along the
block's centre ray, both phase-independent; (2) a texel whose reprojected history held only the other
population shows the mean of its same-population 3×3 neighbours (colour, far bank, distance), not the raw
sample; (3) the stored cloud distance accumulates like the colour (history clamped to the neighbourhood's
range), so the composite's occlusion test at the horizon (grazing deck ≈ far-land distance) reads a settled
distance instead of the last jittered march; with (1) the composite's set pick (`d.z`) is stable too.
`--off cloudedge`: the old window, raw sample, last-sample distance. Industry: Nubis/HZD (Schneider 2015-2017)
and UE5 Volumetric Cloud reconstruct the cloud layer at a fixed low-res footprint (min/max depth of the
covered pixels) and reject history by depth discontinuity with a neighbourhood fallback, which is what this
does. Expected cost ≈ 0 ms (same loads; one extra shell intersection per traced texel). Risk: a little sky
bleeding at silhouettes from the wider far side of the window (WE-14).

#### Clouds up to the nearest surface (BG-291, 2026-12-15)

- Problem: a trace texel marches to the furthest surface of its window. Over a ridge and the sky that is the sky, whose clouds lie mostly
  behind the ridge, so the composite dropped them for the ridge's pixels; with no other texel of their depth in reach those pixels got no
  cloud. A low deck in front of a far ridge (a foggy region's deck, 40-220 m) ended short of its outline in steps of a texel block.
- Fix, the rule of UE5's volumetric clouds and Nubis (min and max depth per low-res texel; the ground fog has it since FOG-BANK): a window
  holding two surfaces marches the low clouds a second time, to the nearest one, with that ray's own steps. Third target `near`
  (`Rgba16Float`) in trace and history; its surface distance is the near pair in `dist` A (now not cut at the fog's far), its clouds' mean
  distance the fraction of `dist` B (`cut_encode`). The resolve matches its history by the surface's distance; the composite gives a
  geometry pixel its own cut texel first, else the near clouds of one whose nearest surface is at its depth.
- Switch `sky.clouds.near_edges` (on). Off with `--off fogbank` (no pairs) and while the far weather sits in the cloud colour.
- Cost: one short march on texels over a depth edge, one more half-res target. Not measured. The translucent media pass still reads the
  far value only.
- Guards: `sf_atmos::cloud_edges` (ridge in front of sky, hill in front of ridge; the old rule fails it),
  `clouds_up_to_the_nearest_surface_compile`, the switch in `translucent_fog_tunables_reach_the_volume_and_the_frame`.

## Storm light (as built 2026-12-16, BG-288)
Thunderstorm only, as data: `sky.sun_breaks` 1, `sky.deck_shadow` 0.99, `sky.deck_sun` 1, `sky.eye_dark` 0.4. How it works: wiki `sky-atmosphere-weather.md`. Guarded by `mw_environment_bevy` `deck_gaps_tests`; scene `storm-light`.
