# Swash port map: how the water and its foam are drawn

Source: `D:/Gamedev/swash`, commit 3ff9796 (MIT), read locally. All paths below are relative to that clone. `file:line` was read in this run. "Hand-computed" = arithmetic done by the author of this map, not executed. Bevy-side remarks are unconfirmed (Bevy source not read for this map). Part of the port map for the look side only: the solver (`src/sim/*`), sand, sky, post and underwater internals are named as dependencies, not documented.

## 1. Draw path of the water

### 1.1 Frame order (View.render, `src/render/View.ts:335-424`)
1. `View.ts:366-378` one encoder `view.pre`: sky tables (`sky.encode`), wind-wave FFT (`world.waves.encode`), caustics (`caustics.encode`, centre = eye + 8 m forward), sun shadow, extras, sky occlusion (`occlusion.encode`), underwater begin. Submitted before the colour passes.
2. `View.ts:384-385` opaque scene (sand land patches, sky fullscreen triangle at renderOrder 100, solids) into target `opaque`, which is LARGER than the picture (guard band, `View.ts:105,260-269`). Camera has a view offset so the band shows extra pixels (`View.ts:357-358`).
3. `View.ts:389` `copyTextureToTexture` of colour and motion from `opaque` (offset left/top) into target `wet` (picture size).
4. `View.ts:391-395` water mesh (`this.sea` scene) drawn into `wet` with `autoClearColor=false` (colour and motion are kept, depth of `wet` is cleared by `autoClear=true`, `View.ts:382-383`). Camera has the sub-pixel jitter only (no band) (`View.ts:391`).
5. `View.ts:400-418` spray onto the finished water image, `under.encodeMedium` (water in front of the lens), then post (TAA/exposure/bloom/AgX).

### 1.2 Depth/blend
- NodeMaterial, `side = DoubleSide`, no blending (opaque), depth write on, reversed-Z (`surfaces.ts:127-170`, `View.ts:124,138`). Outputs two attachments: colour rgba16f and motion (`surfaces.ts:59-65`, `View.ts:140-147`: HalfFloat RGBA, `count: 2`, depth `FloatType`).
- The water does NOT depth-test against the opaque depth: `wet` depth is empty. It reads `opaque` depth by `textureLoad` and discards: `water.wgsl:162-163` (`if (opaque > pixel.z) { discard; }`, reversed-Z, so larger = nearer). Equivalent in plain WGPU: bind the opaque depth as a sampled texture and keep this discard (or use it as read-only depth attachment with `GreaterEqual`, unconfirmed).
- Final composition is in the shader: `col = mix(base, col, cover) * (1 - white.w) + white.rgb` (`water.wgsl:323`), `base` = the opaque pixel already in `wet` re-read as `scene` (`water.wgsl:170,197`), then `sky_hazed` (`water.wgsl:324`).

### 1.3 Mesh (`src/render/Patches.ts`, `View.ts:150-152`, `surfaces.ts:127-170`)
- CDLOD quadtree patches (Strugar), instanced: one shared grid of `resolution` quads per edge (`Patches.ts:44-60`), instance attribute `patchRect = vec4(originX, originZ, size, level)` (`Patches.ts:5-6,111`). Diagonal alternates by `(i+j)&1` (`Patches.ts:54-57`).
- Options: `resolution = quality.patch` (32/48/64/64), `baseSize 1.6 m`, `baseRange 5 m`, `levels 14`, `maxPatches` default 1600, `top = scene.top` (6 for beach) (`View.ts:150`, `Patches.ts:48`, `beach.ts:`top: 6`). Root size = `1.6 * 2^13` = 13107.2 m (hand-computed from `Patches.ts:83`), four root squares around the origin (`Patches.ts:84`).
- Constraint: `baseRange / baseSize >= 2.9` else throw (`Patches.ts:46`).
- Selection (`Patches.ts:93-114`): frustum test of a box y in [-14 (or -2 if size>400), top]; split while `dist < baseRange * 2^(level-1)`, `dist = hypot(dx, dz, cam.y)` (ground treated as y=0). Two sets from one grid: `land` (limit `world.scene.reach` = 140 for beach) for sand, `water` (limit Infinity) for water (`View.ts:151-152`). Sets share patch lists; `reach` test at `Patches.ts:108-111`.
- Morph (no stitching): `patch_position` (`Patches.ts:120-134`) collapses odd vertices to even ones, with `k1 = clamp((d/range - 0.7)/0.3, 0, 1)` and `k2` at `2*range`; `patch_spacing` (`Patches.ts:136-143`) = `rect.z/res * (1 + k1 + 2 k1 k2)`. WGSL is generated with `resolution` and `baseRange.toFixed(4)` baked in as literals (`Patches.ts:117-143`). Sand and water use identical triangles so the film cannot z-fight (`Patches.ts:2-3`).
- Vertex source textures: `water_vertex` (`water.wgsl:123-153`) reads `surf` (level, depth), `slopes` (z channel only, for roller), `heights` + `farMap` (bed), `foamTex`, `drift`, `lace` (via `foam_lift`), `oceanMove` (wind-wave displacement array), `rollers`, with samplers `smp`, `foamSmp`, `oceanSmp`. Result:
  - `xz` = morphed patch position; `spacing` = `patch_spacing`.
  - `s = water_level_at(surf, smp, xz, spacing)` (`water.wgsl:88-94`): cubic-B-spline `sample_smooth` when `lod = log2(spacing * texels / DOMAIN_SIZE) <= 0.5`, else mip `lod` blended by `smoothstep(0.5, 1.0, lod)`.
  - `near = select(s.x, max(s.x, bed_shape(...) + 0.0008), s.y < 0.02)` (`water.wgsl:130`): on dry beach the mesh rides 0.8 mm above the sand.
  - Beyond the square (`k = domain_mask < 1`): `far = sea level + sea_at(xz, spacing).height` plus optional reef surf bump (`water.wgsl:131-143`, `scene_surf` is 0 in the beach scene, `beach.ts:` `scene_surf`), `depth = mix(far - bed_farAt, s.y, k)` (`water.wgsl:145`).
  - Wind waves: `d = ocean_displace(oceanMove, oceanSmp, xz, spacing, ocean_attenuation(depth, 0, 1))` (`water.wgsl:146`); horizontal shift `d.xz * smoothstep(0.35, 1.0, depth)` (`water.wgsl:148`).
  - Foam relief `lift = foam_lift(...)` (`water.wgsl:150-151`, function `67-82`).
  - Output `vec3f(xz.x + shift.x, mix(far, near, k) + d.y + lift, xz.y + shift.y)` (`water.wgsl:152`).
- Extra vertex outputs (varyings): `vFlat` = undisplaced `patch_position` (used as the world xz for ALL fragment texture lookups, so the sim textures are read at the undisplaced point), `vFarY` = `bed_farAt` only within 8 m of the rim else 0 (`surfaces.ts:140-149`; the fragment stage has no spare sampler), `vCarrier = water_carrier(...)` = roller velocity `r.xy / max(r.w, 0.01)` from `rollers` (`water.wgsl:116-121`, `surfaces.ts:155`), `vWater` = world position.

### 1.4 Fragment inputs (signature `water.wgsl:155-158`; bindings `surfaces.ts:159-165`)
| name | resource | format / producer |
|---|---|---|
| `surf` | `world.water.surface` | rg32float (level, depth), 6 mips (`SURFACE_MIPS`, `Water.ts:32,185`); mip 1 from `faces`, mips >= 2 from `reduce` (non-linear `front_coarse`, `surf.wgsl:769-777`, `Water.ts:443-446`). Needs `float32-filterable` (required feature, `src/gpu/device.ts:15,29`). |
| `slopes` | `water.slope` | rgba16f: xy surface slope, z local roller intensity, w propagation speed (`Water.ts:97-98`; z used `water.wgsl:22,150`). |
| `flow` | `water.flow` | rgba16f: xy velocity, z breaking, w rise rate (`surf.wgsl:~199` `flowOut`; `water.wgsl:30,330`). |
| `foamTex` | `water.foam` (ping-pong) | rgba16f: see 2.1. |
| `drift` | `water.drift` (ping-pong) | rgba32f (two drift phases), `Water.ts:182`. |
| `rollers` | `water.rollers` (ping-pong) | rgba16f per block of 4 or 8 cells (`Water.ts:190-194`): xy velocity, premultiplied by w coverage; strength channel. |
| `heights` | `sand.height` (ping-pong) | sand heights (format not read). |
| `lace, raft, dome, response` | foam bake | see 2.3. |
| `scene`, `sceneDepth` | `opaque` target colour and depth | rgba16f; depth Float32 reversed; with guard band (`View.ts:140-147,276`). Colour alpha = wet-film amount used at `water.wgsl:171,198-204`. |
| `oceanSlope` | `waves.slope` | 6 layers (3 cascades x 2), rgba16f, 9 mips (`WindWaves.ts:161-162`). |
| `oceanMove` (vertex) | `waves.displacement` | 3 layers rgba16f, 9 mips. |
| `shadowMap` | `SunShadow` | depth array, 2 cascades, `shadow_sun` (`SunShadow.ts:176-215`). |
| `occlusion` | `SkyOcclusion.texture` | r32float, 1 = open sky (`SkyOcclusion.ts:56-58`). |
| `skyMap` | `sky.reflection` | octahedral rgba16f with `log2(size)-3` mips, prefiltered by roughness (`tables.ts:122,128,180-182`). |
| `caustics` | `Caustics.texture` | r16float (`Caustics.ts:39`). Only read on the underside branch and by `bed_lit`/`water_light`. |
| `landing` | spray landing map | `landing-sample.wgsl:4-12`: xy extra slope, z extra foam density, w sand moisture. |
| `farPoint`, `canopy` | far map | `farGround` nearest; `farCanopy` r32float; only for mirrored ground/trees; unused in the beach scene (`FarMap.ts:36-41`, `SCENE_COVER=false`, `beach.ts`). |
| `smp` | sampler of the `surface` texture | linear, clamp, trilinear (6 mips) (`surfaces.ts:78`, `textures.ts:62-65`). |
| `foamSmp` | `sampler(lace)` | repeat, trilinear, aniso 8 (`View.ts:192`, `foamTextures.ts:193-196`). |
| `oceanSmp` | `sampler(oceanSlope)` | repeat, trilinear, aniso 16 (`View.ts:215`, `WindWaves.ts:163-166`). |

Hard limit: 16 samplers per stage (`surfaces.ts:141-143`).

Frame uniforms read (`src/render/Frame.ts:11-45`): eye (xyz, w = time), sun (xyz, w = drift mix = foam phase-B weight), sunLight (rgb illuminance, w = sea level), grid (w = frame index for noise), view, guard, caustic/caustic2, shadow, water (rgb absorption, w scatter scale), scatter (rgb tint, w murk), look.x (glitter), lens (near, far, dt), haze (rgb extinction/m, w gust travel), tail, swell/swellWave/swellAmp (12 components), landing, ambient (9 SH rgb), viewProj, invViewProj, shadow0/1, fire/fireLight/mood (campfire and plankton, optional). `viewProj` in the shader is the JITTERED picture matrix (`View.ts:380,317`).

## 2. Foam look, end to end

### 2.1 Inputs (from the simulation)
- `foamTex` (`src/sim/surf.wgsl:87-228`): x = bulk foam density 0..2 (clamped `surf.wgsl:~173` `min(f.x, 2.0)`), y = second foam channel (aeration/bubbles, cap 1.5; `fm.y` in `water.wgsl:237,269`), z = suspended sand/"murk" (cap 1; `fm.z`), w = height to which solid things got wet (wet line). Foam decay `f.x * exp(-dt * pace * (0.11 + 0.45 f.x)) - 0.012 dt`.
- `drift` rgba32f: xy = material offset of phase A, zw = phase B. Material position of the pattern = `xz - drift`. Reset period `DRIFT_PERIOD = 2.4 s`, phases half a period apart; `driftMix = |1 - 2*phase|` (`Water.ts:26,364-365`) arrives as `frame_sun().w` (`View.ts:285`).
- `foam_input` (`foam.wgsl:1060-1073`): reads both textures with `foam_spline` (`foam.wgsl:1037-1057`, quadratic B-spline in 4 bilinear taps, with exact gradient). `posA = xz - d.value.xy`, `posB = xz - d.value.zw`, Jacobians `jacA = mat2x2f((1,0) - d.dx.xy*cells, (0,1) - d.dz.xy*cells)` (and B with zw), `cells = texels per metre = foamTex.width / DOMAIN_SIZE` (`water.wgsl:41`), `density = f.value.x`, `densitySlope = (f.dx.x, f.dz.x) * cells`.
- `foam_at` (`water.wgsl:38-61`): multiplies density and slope by `domain_mask` (0 beyond the square), optional reef foam (`scene_surf`, zero for the beach), fills `depth`, `dx`, `dy` (pixel footprints: `dpdx/dpdy(flat_xz)`, `water.wgsl:160-161`), `sun`, `time`, `view = (0,1,0)` (overwritten later `water.wgsl:208`). Fragment adds roller: `fo.roller = vec3f(carrier, s.roller)` (`water.wgsl:169`).
- Density adds: `fo.density = max(fo.density, waves.whitecap) + land.z` (`water.wgsl:207`) (wind-wave whitecaps and spray landing).

### 2.2 Function chain (all in `src/shaders/foam.wgsl`)
Per pixel: `water_fragment` -> `foam_at` -> `foam_surface` (783-982) -> `foam_shade` (987-1027).

`foam_surface` order:
1. Early out `density < 0.004` (791).
2. `foam_pattern` (731-771): `foam_strain` (303-313) for A and B; `foam_phase_weight` (137-144) blends phases with weight start `0.04 + 0.52*...`, switch width 0.4; `foam_likeness(apart) = exp(-pow(apart/0.112, 1.3))` (690); weights `kA`,`kB` with `1 - smoothstep(5, 13, strain.big)` (745-746); roller turning branch `foam_turn_share` (39: `smoothstep(0.025, 0.58, intensity)`) + `foam_turn` (702-711, `foam_TURN_SCALE 2.4`, `foam_TURN_SPEED 1.22`, `foam_TURN_PERIOD 0.40`); lace sum `foam_lace_add` (645-670) with `foam_lace_octave` (636-639), `foam_warp` (124-128), crumbs (`foam_CRUMB 0.46`, `foam_CRUMB_SCALE 4.5`, `foam_CRUMB_RELIEF 0.22`); `calm` (765), `lacing = mix(1.12, 1.0, smoothstep(0.004, 0.05, depth))` (767); `foam_profile(D, lacing)` (158-166); **T = profile.mean - profile.spread * lace.G** (769).
3. `foam_profile`: `k = 1/(1+0.22 d)`, `amount = d k`, `mean = 1.25 amount - 0.12 + 0.3 log(d/(d+0.15))`, `spread = 0.28 + 0.32 amount lacing` (159-163).
4. Relief: `foam_relief(T,G,lump)` (171-174) with `foam_RIDGE 0.040`, `foam_LUMP 0.0125`, `foam_lump = foam_LUMP*smoothstep(0.35,1.5,D)` (168); slope `foam_relief_slope` (177-181); `o.height = relief * calm`, `o.slope` (800-803).
5. Far response: table lookup `st = ((T - T_MIN)/(T_MAX - T_MIN), spread/SPREAD_MAX) * (63,15) + 0.5) / (64,16)` from `responseTex` (811-817) gives `white, film, pit, dim` for sub-pixel structure.
6. `foam_phase` (329-349), `px` = metres per pixel over bubble size, `blur = smoothstep(0.25*RAFT_BUBBLE, 0.8*RAFT_BUBBLE, px)` (819-820).
7. Raft (837-877): `foam_raft` (365-380) reads `raftTex` with `textureSampleGrad` (footprints scaled by `foam_SHARP 0.55`), `foam_micro` (270-294) with helpers `foam_alive` (195), `foam_level` (203), `foam_fine` (208), `foam_closed` (220), `foam_covered` (262), `foam_bubble` (228-244), `foam_scatter` (214-217); resolved fine foam beads `foam_froth` (397-417), constants `foam_FROTH_SCALE 0.3`, `foam_FROTH_BUBBLE 0.0016`, `foam_FROTH_TURN`, `foam_FROTH_PITS 0.12`.
8. Large bubbles (879-921): `foam_dome` (433-464) (sphere cut by view ray, `foam_DOME_SINK 0.25`, `foam_DOME_COVER 0.34`, `foam_DOME_BUBBLE 0.018`), `foam_bubble_large` (251-259), thin-film tint `foam_iridescence` (518-523).
9. Glints (927-946): `foam_glitters` (612-624), `foam_glitter` (562-598), `foam_glare` (490-492), `foam_poisson` (537-549), `foam_pcg2` (525-534), `foam_GLINT_CELL 6.0`, `foam_GLINT_RATE 0.5`, `foam_FACETS 0.35`, `foam_FACET_TILT 0.45`, `foam_FACET_BIN 0.1`. `o.sparkle = g / (4 max(view.y, 0.15))`.
10. Self shadow (951-976) with `foam_lace_tap` (673-687), two taps at 0.020 m and 0.055 m towards the sun; `o.shadow *= 1 - 0.80 block`. Occlusion (979): `1 - 0.28*smoothstep(-1.2,2.2,G)*smoothstep(0.4,1.0,T) - 0.12*(1 - solid)`. `coverage = clamp(white + film + pit + dim, 0, 1)` (980).

`foam_shade` (987-1027): premultiplied radiance; albedos `white (0.66, 0.655, 0.645)`, `film (0.55, 0.545, 0.535)`, `pit (0.26, 0.265, 0.265)`, `dim (0.17, 0.17, 0.165)`, all times `inv = 0.31831` (1/pi); soft terminator `direct = 0.5 (nl + sqrt(nl^2 + (0.024, 0.018, 0.013)))` (995); glint `sunE * min(rf * mirrors, 4)` plus sheen (1016-1021); `foam_film_fresnel` (498-501); `foam_spot` (509-512). Output `vec4(rgb, coverage)`.

Light passed in (`water.wgsl:206-213`): `FoamLight(sun, E * vis, sky * openSky)` with `E = frame_sunLight().rgb`, `sky = frame_ambient((0,1,0))`, `vis = shadow_sun(...) * shade`, `openSky = mix(1, max(occlusion(domain_uv), 0.5), s.k)`.

Foam as normal: foam slope enters via `foam_shade` (`normal - (slope.x, 0, slope.y)`), and the water normal below it keeps its own `N`. Foam roughness is not a single value: it is the shape in `foam_spot`/`gloss`, sheen in `foam_shade`; no PBR roughness channel exists. Foam relief for geometry: `foam_height` (777-781) via `foam_lift` (`water.wgsl:67-82`): `keep = 1 - smoothstep(2, 4, cells)` where `cells = spacing * foamTex.width / DOMAIN_SIZE`; box-average of density from 4 taps when `cells > 1`; result `foam_height * smoothstep(0.1, 0.3, density) * keep`.

### 2.3 Baked textures (`src/render/foam/foamTextures.ts`, `foamBake.wgsl`)
Baked once at start-up, independent of the sim, one stage per submission (`foamTextures.ts:90-99,147-189`); quality size `water >= 1536 ? 2048 : 1024` (`View.ts:190`). Constants: `foamConst('foam_RAFT_TILE'|'DOME_TILE'|'LACE_TILE')` read from the .wgsl by regex (`foamTextures.ts:39-43`), so tile sizes live only in `foam.wgsl:16-18`: `RAFT_TILE 0.78 m`, `DOME_TILE 1.4 m`, `LACE_TILE 6.4 m`.

| texture | format | size | channels | bake entries |
|---|---|---|---|---|
| `raft` | rgba8unorm, full mips (`foamTextures.ts:148`) | 2048/1024 | x bubble cap height 0..1, yz position inside bubble `*0.5+0.5`, w pop-order rank | `seed`, `relax` x24, `raster_raft` (136-169), `histogram`/`cumulate`, `finish_raft` (294-297), `mip` |
| `dome` | rgba16float, mips | 1024 always (`layers.dome.size`) | xy offset to bubble centre (mm), z distance to edge (mm, >0 inside), w luck | `seed`, `relax` x60, `separate` (114-131), `raster_dome` (175-200), `mip` |
| `lace` | rgba16float, mips | 2048/1024 | x Gaussian rank G (mean 0, sd 1), yz dG/dm per metre, w G^2 | `seed`, `relax` x60, `raster_lace` (207-248), `histogram`, `rank_lace` (311-318, `foam_SKEW 0.020`, 6 damped iterations), `finish_lace` (326-347), `mip` |
| `response` | rgba16float | 64 x 16 | white, film, pit, dim for thickness T (x) and spread (y) | `respond` (364-383), `respond_table` (394-406) from raft level 0 |

Layer parameters (`foamTextures.ts:59-79`): raft grid 120, rMin .26, rMax .66, rPow 1.7, keep .95, contact .80, attract .15, reach .4, roam 1.6, cluster 0, solidOnly 1. dome grid 52, rMin .16, rMax .62, rPow 1.3, keep .9, contact 1.0, attract .35, reach .5, roam 1.2, cluster .4, clusterFreq 9. lace grid 48, rMin .20, rMax 1.45, rPow 2.2, keep 1, contact .97, attract .1, reach .3, roam 1.2, cluster .4, smoothing 12. Uniform struct `FoamBake` fields at `foamTextures.ts:45-50`. Raw temporaries are rgba32float, histogram `foam_BINS 4096` (`foamBake.wgsl:24`), cdf smoothed over +-48 bins (268). The bake WGSL is `foam.wgsl + FoamBake struct + foamBake.wgsl` with `OUT_FORMAT` string-replaced (`foamTextures.ts:81`); `respond` calls `foam_micro` and `foam_alive` from the runtime library, so the response table always matches the runtime function (`foamBake.wgsl:359-379`).
Mip: box filter over all four channels (`foamBake.wgsl:349-354`); lace variance is recovered at runtime as `t.w - t.x*t.x` (`foam.wgsl:661`).
GPU-memory note: `bytes` estimate `foamTextures.ts:197-198`.

## 3. Lighting model of the water (`water.wgsl:155-358`)
Scene-referred HDR: radiance in units where illuminance is "10 klx" (`src/render/sky/constants.ts:22`); the half-float `wet` target is never tone-mapped by the water; post meters and applies exposure + AgX (`Post.ts:75,193`, `final.wgsl:26-35,94`).

- Normal: `slope = s.slope + waves.slope + land.xy*(1 - 0.8*clamp(density,0,1))`; `N = normalize(-slope.x, 1, -slope.y)` (`water.wgsl:188-189`). Wind-wave slopes `ocean_slope(...)` (`water.wgsl:184-185`) with `keepWaves = ocean_attenuation(depth, density, 1) * gusts * s.ripple`; gusts `ocean_gusts(w, tail.zw, haze.w, footprint, 0.3)` (183, `ocean.wgsl:251-259`); ripple modulation `s.ripple` (`water.wgsl:24-33`).
- Reflection: `ocean_reflection(V, slope, variance)` (`ocean.wgsl:323-338`) returns two mirror directions a, b with weights (half Fresnel each, `ocean_fresnel` 266-272, `ocean_mirror` 313-321) and `transmitted = 1 - a.w - b.w`. Each direction is read with `sky_reflection(skyMap, smp, dir, blur)` (`water.wgsl:288-291`, `sky.wgsl:118-127`), `blur = sqrt(sqrt(2 max(spread, 0)))`. Screen-space reflection `screen_reflection` (`common.wgsl:99-154`: 26 steps, growth `max(1.28, ...)`) blends over it only when `dist < 60 || SCENE_COVER` (`water.wgsl:300-308`); for the beach, near water only. The sky map must NOT contain the sun disc (`ocean.wgsl:303`, `sky.wgsl:115-116`).
- Sun glitter: `E * vis * min(ocean_glitter(V, sun, slope, variance) * frame_look().x, 4.0e3)` (`water.wgsl:309-310`); Cox-Munk lobe with masking `ocean_glitterOf` (`ocean.wgsl:352-373`), solar disc `5.4e-6` (349). `look.glitter = 0.25` default (`View.ts:89`).
- Refraction and transmission: `T = refract(-V, mirror.normal, 1/WATER_IOR)` (`water.wgsl:243`, `WATER_IOR 1.333` `common.wgsl:3`); hit point `p + T*(depth/dive)`, projected, `scene_reach` (`common.wgsl:76-87`) keeps it inside the guard band; `ruv`, `rz` fallbacks (`water.wgsl:246-262`); `bed = mix(plain, scene.rgb * shadeGround, known)`; `bed_plain(depth)` (`sand.wgsl:237-245`) when the scene does not show the place; `bed_lit` (`sand.wgsl:248-253`) for rays beyond the band.
- Absorption and scattering: `absorb = frame_water().rgb` (default `[0.42, 0.075, 0.055]`/m, `View.ts:89`), `scatter = frame_water().w + murk*(0.9,0.75,0.55) + fm.y*0.8 + bubbles` (`water.wgsl:264-271`), `trans = exp(-sigma path)`, single-scatter volume term `((scatter - bubbles)*source + bubbles*foamLight)*(1 - exp(-c path))/c` (273-283), `tint` from `frame_scatter()` (default `[0.35, 0.75, 0.72]`, murk 1.6), `water_beam(sun)` (`sand.wgsl:232-235`). `clarity` setting writes `scattering = 0.30*(1-clarity)^1.4 + 0.012` (`src/app/App.ts:284-285`).
- Shadows: `shadow_sun` (`SunShadow.ts:176-215`, two cascades, PCSS-like 8 blocker + 12 PCF taps) and the water's own shade `water_shade` (`water.wgsl:99-112`, 7 steps `0.06*k^2` m toward the sun). Only evaluated `dist < 80` (`water.wgsl:192`).
- Caustics: not drawn on the surface. A render pass projects a grid over the water along the refracted sun onto the bed (`Caustics.ts:44-80`: grid `causticGrid` quads, additive blend `one/one`, gain `min(area ratio, 24)`, `extent 26 m`, snapped to texels `Caustics.ts:95-98`), r16float map sheared along the refracted ray. The sand/bed shader (not the water) reads it through `water_light` (`sand.wgsl:260-282`) and `caustic_uv` (`Caustics.ts:119-123`). The water sees it only via the opaque `scene` texture (refraction) and underside.
- Foam over the body: `col = mix(base, col, cover)*(1 - white.w) + white.rgb` (`water.wgsl:323`); `cover = smoothstep(0.0012, 0.0045, s.depth)`.
- Underside (`face < 0`, `water.wgsl:217-233`): Snell window via `under_*` functions in `src/render/underwater/{optics,surface}.wgsl`. Out of scope for the first port; the branch can be dropped (single-sided water first).
- Optional: campfire glitter (`water.wgsl:313-321`) and plankton glow (`339-356`): drop.
- Motion vector (second MRT output) `water.wgsl:326-337`: only foam moves, `velocity * frame_lens().z * smoothstep(0.02, 0.2, white.w)`.
- Haze: `sky_hazed` (`common.wgsl:182-195`) = `mix(sky_reflection(skyMap, horizon dir at y=0.002), c, exp(-haze.rgb*dist))`.

### Dependencies on Swash's own sky and post (name precisely)
- Sun: direction + illuminance = `sky.key` via `View.relight` (`View.ts:325-329`; `sun.y` clamped to >= 0.015 and normalised), supplied as `frame_sun().xyz`, `frame_sunLight().rgb`.
- Sky radiance for mirrors: `sky.reflection` octahedral prefiltered map and `sky_octahedral` (`sky.wgsl:74-83`), `sky_reflection` level choice `lod = roughness^(2/3)*(levels-1)` (`sky.wgsl:119`). Sun and moon discs are excluded by contract.
- Ambient light: 9 SH coefficients `sky.ambient.irradiance` already including the cosine lobe, `frame_ambient` (`Frame.ts:56-63`); `frame_ambient((0,1,0))` is "sky" everywhere in the water.
- Haze extinction per metre `sky.extinction` (`sky.ts:296`; `View.ts:297`).
- Exposure/post: water writes linear HDR half-float; constants `4.0e3` glitter cap and `4` foam glint cap (`foam.wgsl:1021`), the `1/pi` albedo conventions, and `foam_SHARP`/`foam_glare` all assume the "10 klx" unit system plus TAA (`foam.wgsl:40,486-489` mention TAA and `post.wgsl` squashing bright pixels). Rescale caps if the target engine uses other units.
- Post-owned needs: jittered camera (`View.ts:352-357`, Halton 2,3 over 16 phases), motion vectors from MRT 1, spray and underwater medium composited before post.
- Occlusion by solids: `SkyOcclusion` reads the sand height and the solid map (`SkyOcclusion.ts:72-84`), 4 passes of 8 rays x 6 steps, quarter refreshed per frame.

## 4. Wind waves (`src/ocean/*`)
- FFT: 3 cascades (4 allowed), tile 256 (ultra 512), `rgba16float` array textures with 9 mips (`WindWaves.ts:161-162,78`). Tile edges `PATCHES[3] = [61.7, 10.13, 1.637]` m (`WindWaves.ts:68`), rotations `TURNS = [0.37, -0.61, 1.12, -1.43]` rad (72), `FINEST = 3` pixels/wavelength (74), `cutoff = 8` m (above is swell, `WindWaves.ts:158`). Band split `layoutBands` (97-109): `pixels = sqrt(size/(2.6*patch/next))`, `to = 2 pi size/(pixels patch)`. Hand-computed for size 256: band k in [0.785, 6.49], [6.49, 39.8], [39.8, 327.5] rad/m.
- Tile table in WGSL per cascade `vec4(cos(turn)/patch, sin(turn)/patch, patch/size, sqrt(from*to))` (`WindWaves.ts:112-123`) = `ocean_tiles`; `ocean_cascades` constant.
- Spectrum (`spectrum.ts`): fetch-limited JONSWAP form after Elfouhaily et al. (1997) (`:7`), level of the capillary range solved so total mean-square slope equals Cox-Munk (`:8-11,126-151`, `coxMunk` 57-61); `K_FILM 33` (22), `K_MIN_SPEED 370`, `C_MIN_SPEED 0.23` (25-26); `typicalFetch(speed) = clamp(2500 (speed/4.5)^3.3, 300, 200000)` (67-69); `whitecapCover` Monahan (72-74); one-sided spreading `s/spread^2` (184-188). Per-band stats `integrate` (191-210) and a 1024-entry GPU table `table()` (217-226).
- Defaults `Wind` (`WindWaves.ts:132`): speed 4.5, direction pi/2 - 0.3, fetch 0 (typical), spread 0.75, film 0.8, choppiness 1, depth 12, whitecaps 1. The app overrides speed (default setting 3.2 m/s) and direction (60 deg) (`App.ts:275-277`, `settings.ts:42-43`).
- GPU: `bake` writes `h0(k)`, `conj(h0(-k))` only when wind changes (`windwaves.wgsl:73-79`; `initial_amplitude` 48-71, 40 % Rayleigh randomisation); `rows` and `columns` Stockham radix-4 (+ one radix-2 for 512) whole line in one workgroup of `N/4` lanes (190-252); time evolution with `omega = sqrt(g k (1 + k^2/136900) tanh(min(k depth, 20)))` (174) and integer cycles per `LOOP_SECONDS = 1024` (176). `assemble` (214-236): displacement `vec4(chop*Dx, h, chop*Dz, fold)`, slope `vec4(slope, slope^2)` plus layer `C + c`: `(sx*sz, fold, whitecap cover, height)`. Fold clamp `max(fold, 0.3)`, slope softening `/sqrt(1 + dot*0.35)` (223-224). Breaking: `crest` thresholds from stats (`WindWaves.ts:257-264`), decay `FOAM_LIFE 3.85 s`, `ACTIVE_SHARE 0.12`, only cascade 0 breaks. Mips: `mips.wgsl` box filter, 4 levels per dispatch, two dispatch groups base 0 and 4 (`WindWaves.ts:206-216`); second moments stored so variance = mean(s^2) - mean(s)^2.
- Sampling: anti-repetition blend of 3 random-offset tiles per cascade on a triangle grid, weights `max(w - 0.22, 0)` normalised (`ocean.wgsl:54-71`); last cascade not blended (57). Vertex `ocean_displace` (82-96): level `log2(max(1.6 spacing/texel, 1))`, skip above 7.5. Fragment `ocean_slope` (156-207) with `textureSampleGrad`, cubic-B-spline magnification `ocean_magnified` (133-148) when footprint < tile texel (`closeness = 1 - smoothstep(0.6, 1.1, footprint/texel)`), squeeze `clamp(1 + 1.5(1 - fold), 0.5, 2)`, whitecap = sum of attenuation^3 * cover, unresolved ripple variance from `tail` (199-204).
- Attenuation (`ocean.wgsl:222-233`): Kitaigorodskii depth factor, foam blanket `exp(-foam sqrt(k/27))`, lee `min(0.75 k^-0.39, 1)`, glassy swash `1 - exp(-depth/0.08)`.
- Combination with the simulation: additive. Height `+ d.y`, horizontal `+ d.xz * smoothstep(0.35, 1, depth)` (`water.wgsl:146-152`); slope `s.slope + waves.slope` (188); variance goes into reflection and glitter (`water.wgsl:238`); waves vanish with depth below ~8 cm via attenuation; foam density damps them; whitecaps feed foam density (`water.wgsl:207`). The wind waves are not clipped at the square rim (attenuation depends only on depth); the swell beyond the rim is separate (5).

## 5. Far sea and the seam
- Same mesh. The water set has no radius limit (`View.ts:152`), the 14-level quadtree reaches ~13 km. Beyond the square: `domain_mask(xz) = smoothstep(0.1, 3.0, 0.5*DOMAIN_SIZE - max(|x|,|z|))` (`common.wgsl:7-10`), so a 3 m blend zone inside the rim. `DOMAIN = 72` (`contracts.ts:7`).
- Level and slope there come from `sea_at(xz, footprint)` (`seaSample.ts`, 12-component cnoidal swell: `SWELL_COUNT 12`, `SWELL_PEAK 0.15`, `longwaves.ts:83,108`), used both by the vertex (`water.wgsl:134`) and the fragment (`water.wgsl:14`). `r.level = mix(sea, a.x, k)`, `r.slope = mix(far.yz, s.xy, k)`, `r.variance = far.w*(1 - k)`, `r.depth = mix(sea - ground, a.y, k)` (`water.wgsl:15-23`). The `footprint` argument filters harmonics the pixel cannot hold (`seaSample.ts` loop with `keep = exp(-0.5 k^2 f^2)`).
- The seam is closed by construction: the simulation's rim relaxes to the same `sea_at` (`seaSample.ts:1-12`: "one function for the rim of the shallow water solver (continuity in sim/water.wgsl) and for the open sea"; `Water.ts` `rim = 6`), so level/slope agree at the square edge; the blend zone only hides the last cell. Depth beyond: `sea_depth_far(r) = SHELF_DEPTH + (FAR_DEPTH - SHELF_DEPTH)*smoothstep(0, 150, r)` (`seaSample.ts`; `SHELF_DEPTH 2.2`, `FAR_DEPTH 11.2`, `contracts.ts:13,15`), swell height and wavelength follow shoaling (energy flux gain `sqrt(kd n0/(k0 nd))`) and crests stretch only in front of the beach (WKB stretch, z < -DOMAIN/2).
- Ground below the far water: `scene_far` (`beach.ts:` falls to FAR_DEPTH over 150 m) cached in `FarMap.ground` only when the scene has `farMap` (`FarMap.ts:36-67`; beach has `SCENE_MAP w = 0` unless `farMapWgsl()` says otherwise, `beach.ts:` `${farMapWgsl()}`; 1x1 stand-in otherwise). Shelter of the island on the swell: `scene_shelter` (`beach.ts:29-37` region), called inside `sea_at`.
- Foam beyond the square is zero (`foam_at` multiplies by `k`), except the optional reef band (`scene_surf`, unused for beach). Wind waves and gusts continue everywhere.

`FarMap` (`src/render/FarMap.ts`) is a baked 1024^2 rgba16f map of (scene_far, canopy, trees-rock, canopy light) plus a 512^2 r32f canopy; for a beach-only port it reduces to the analytic `scene_far`.

## 6. three.js specifics and plain-WGPU equivalents
| Swash/three construct | where | plain WGPU / Bevy equivalent |
|---|---|---|
| `NodeMaterial` with `vertexNode` / `fragmentNode`, `outputStruct(colour, motion)` | `surfaces.ts:59-65` | Custom render pipeline with 2 colour targets (rgba16f colour, motion). In Bevy, a custom Material with own vertex/fragment (unconfirmed). |
| `wgslFn` + `library()` includes + `shader()` that injects `frame_: vec4` and `FrameData` uniformArray | `wgsl.ts:10-25`, `Frame.ts:46-47` | One uniform buffer with the 25 named vec4 slots (`Frame.ts:11-45`) and the `frame_*()` accessors; plain WESL modules. Declare the same `const` lists (`WORLD_WGSL` `contracts.ts:22-27`). |
| `split(code, name)` extracts entry fn so the rest is the library | `wgsl.ts:38-48` | Not needed: real `@vertex`/`@fragment` entry points calling `water_vertex` / `water_fragment` bodies. |
| `varying(shader(...))` for vFlat, vFarY, vCarrier, vWater | `surfaces.ts:140-158` | Vertex outputs. `vFarY`/`vCarrier` exist only because of the 16-sampler limit (`surfaces.ts:141-143`): in plain WGPU compute them in the fragment or keep as varyings. Note: `vCarrier` is interpolated, the coverage still comes per pixel (`surfaces.ts:153-155`). |
| `fragCoord` node = `@builtin(position)` (xy px, z depth, w 1/clipW) | `wgsl.ts:27-35` | `@builtin(position)`; `pixel.z` is reversed-Z depth, used for the discard. |
| `faceDirection` | `surfaces.ts:164` | `@builtin(front_facing)` (`face = select(-1, 1, front)`; sign convention checked only by use at `water.wgsl:217`). |
| `ExternalTexture` wrapping raw GPUTextures, ping-pong by assigning node `.value` | `textures.ts:42-60`, `View.ts:359-362` | Rebuild bind groups after the solver's `swap()`. Texture formats `rg32float`, `rgba32float`, `r32float` sampled filtered: requires `float32-filterable` (`device.ts:15-29`). |
| `sampler(textureNode)` per texture | `surfaces.ts:78,157-158,161` | Explicit samplers: clamp-linear-trilinear (`smp`), repeat-aniso-8 (`foamSmp`), repeat-aniso-16 (`oceanSmp`). |
| `InstancedBufferGeometry`, `patchRect` attribute, `DynamicDrawUsage`, `instanceCount` | `Patches.ts:62-73,85-90` | Instance vertex buffer (vec4), indexed draw, CPU quadtree select, no frustum cull by the engine (`mesh.frustumCulled = false`, `surfaces.ts:168`). Cookbook trap: don't set `DynamicDrawUsage` (cookbook sect. 5) although `Patches.ts:67` does. |
| `RenderTarget(count: 2, HalfFloat, depthTexture Float)`, `renderer.setRenderTarget`, `autoClearColor=false` | `View.ts:140-147,381-395` | Second pass into the wet target with `loadOp: load` on colour and motion, `clear` on depth. |
| `copyTextureToTexture` opaque -> wet | `View.ts:389` | Same, it is raw WebGPU already. Needs the opaque target to be a distinct texture from the one the water draws into (cookbook sect. 4: depth cannot be sampled while attached). |
| Guard band: opaque target bigger than the picture; camera `setViewOffset` for band and jitter; `frame_guard()`; `scene_texel`/`scene_uv`/`scene_reach` | `View.ts:105,252-279,348-358`, `common.wgsl:66-87` | Render the opaque pass with a widened projection (band 0.1 below, 0.03 sides, 0.015 above, in picture heights, scaled up to x3 for narrow lenses, `View.ts:105`). If not available: clamp refraction UVs to the picture (visible smear near edges). |
| `camera.setViewOffset` jitter, `jittered` matrix to shader | `View.ts:348-358,380` | Projection jitter in the engine; supply the same matrix as `frame_viewProj`/`invViewProj`. |
| Compute mip chains (`mips.wgsl`, `surf.wgsl reduce`, `foamBake mip`) with `generateMipmaps = false` | `WindWaves.ts:206-216`, `Water.ts:443-446`, `foamBake.wgsl:349-354` | WGPU has no automatic mip generation: port the compute kernels (storage textures, `rgba16float`/`rgba8unorm` write). |
| `textureSampleGrad` / `textureSampleLevel` / `dpdx` on the undisplaced xz | foam and ocean | Plain WGSL; derivatives first, uniform control flow: `water_fragment` computes `dx, dy` before the discard (`water.wgsl:159-161`). |
| `renderer.compileAsync`, Dawn worker threads | `View.ts:228-248`, `kernel.ts` | Pipeline pre-warm (not a look matter). |

## 7. Constants and per-quality settings (all read)
Quality table (`src/app/quality.ts:30-34`):
| | low | medium | high | ultra |
|---|---|---|---|---|
| `water` (sim size, `Water.ts:3` says quality sets `size`; `World.ts` not read) | 768 | 1024 | 1536 | 2048 |
| foam bake size (`View.ts:190`) | 1024 | 1024 | 2048 | 2048 |
| sky reflection map size (`View.ts:187`) | 256 | 256 | 512 | 512 |
| sky occlusion size (`View.ts:185`) | 512 | 1024 | 1024 | 1024 |
| `fft` | 256 | 256 | 256 | 512 |
| `patch` quads | 32 | 48 | 64 | 64 |
| `caustics` map / `causticGrid` | 1024/384 | 1536/512 | 2048/768 | 2048/1024 |
| `shadow` | 2048 | 3072 | 4096 | 4096 |
| internal `scale` | 0.6 | 0.75 | 1 | 1 |
Front block (rollers): 8 cells when size >= 1536 else 4 (`Water.ts:190`).

World: `DOMAIN 72`, `SHELF_DEPTH 2.2`, `FAR_DEPTH 11.2`, `ISLAND_CENTRE (1, 9.5)`, `GRAVITY 9.81` (`contracts.ts:7-17`). Default look `[0.42, 0.075, 0.055]` absorption, `scattering 0.06`, `tint [0.35, 0.75, 0.72]`, `murk 1.6`, `caustics 1`, `glitter 0.25` (`View.ts:89`).

Water shader constants: `WATER_IOR 1.333` (`common.wgsl:3`); `sample_smooth` cubic B-spline (19-36); ripple modulation `1 + 5*clamp(forward, -0.1, 0.1)*(1 - bore)*smoothstep(0.35, 0.9, depth)` (`water.wgsl:33`); `cover` thresholds `0.0012, 0.0045` (167); discard `cover < 0.004 && density < 0.004 && ground.a < 0.004` (171); hand-depth `water_shade` steps `0.06 k^2`, `k = 1..7`, block `smoothstep(0, 0.015 + 0.01 d, ...)` (106-110); refraction `known` `smoothstep(1.4, 2.2, fall/(depth+0.05))` (258), `path` clamp `min(fall, 1.5 depth + 0.05)` (259), `plain` shade `mix(0.4, 1, vis)` (260), `down = absorb*1.15 + 0.25 scatter` (275), `c = sigma + down*max(-T.y, 0.05)*1.35` (276), `source` 0.085 and sky 0.075 (281), `foamLight` `0.50/pi` (282); `shadeGround = mix(0.37, 1, shade)` (194); `dist < 80` shade, `dist < 40` film reflection (192,198).

Foam constants (`foam.wgsl`): `RAFT_TILE 0.78`, `DOME_TILE 1.4`, `LACE_TILE 6.4` (16-18); `T_MIN -0.6`, `T_MAX 3.4`, `SPREAD_MAX 0.8` (21-23); `RIDGE 0.040`, `LUMP 0.0125` (26-27); `RAFT_HEIGHT 0.0027`, `RAFT_BUBBLE 0.0053` (29-30); `CRUMB_SCALE 4.5`, `CRUMB 0.46`, `CRUMB_RELIEF 0.22` (32-34); `TURN_SPEED 1.22`, `TURN_PERIOD 0.40` (36-37), `TURN_SCALE 2.4` (696); `SHARP 0.55` (41); `DOME_SINK 0.25`, `DOME_R2 = 1 + 0.0625` (43-44); `DOME_COVER 0.34` (46); `FROTH_SCALE 0.3`, `FROTH_BUBBLE 0.0016`, `FROTH_TURN mat2x2f(0.8, 0.6, -0.6, 0.8)` (52-54); `FROTH_PITS 0.12` (56); `GLINT_CELL 6.0`, `GLINT_RATE 0.5` (481-483); `DOME_BUBBLE 0.018` (495); `FACETS 0.35`, `FACET_TILT 0.45`, `FACET_BIN 0.1` (601-604); `RAFT_FOLLOW 0.8` (1097, solver). Sim: `DRIFT_PERIOD 2.4`, `SURFACE_MIPS 6`.

Wind waves: see section 4 constants; `FOAM_LIFE 3.85`, `ACTIVE_SHARE 0.12`, `GUST_DRIFT 0.6` (`WindWaves.ts:80-87`), `LOOP_SECONDS 1024`, `TABLE_SIZE 1024`, `MIPS 9` (76-78). Gust noise scales `0.0071/0.0163`, `0.021/0.047`, `0.071/0.13`, weights `0.55, 0.4, 0.22` (`ocean.wgsl:254-258`).

## 8. Open questions
- `src/render/underwater/*` (Snell window, medium, lens drops), `src/render/post/*` (TAA, exposure, bloom), `sky/*` internals, `Water.ts`/`World.ts` sizes and `sim/water.wgsl` rim relaxation were not read in full; their interfaces are named above only.
- Hand-computed band edges and root patch size have not been executed.
- The `scene` colour alpha written by the sand pass (wet-film amount, `water.wgsl:171,198-204`) is a hidden contract with `sand_fragment`; the format/semantics of the sand pass were not read.
- Bevy-side feasibility of the guard band, the opaque-depth discard and the MRT motion output is unconfirmed.
