# Swash port map, part 1: the simulation core (2026-12-18)

Source: D:/Gamedev/swash at 3ff9796 (MIT, (c) 2026 Zicore, `LICENSE:1-3`). Every `file:line` is under `src/` of that clone unless it starts with `docs/`. Line numbers were taken from the files as read in this run. "Mine" marks arithmetic I did, not a number from the repo. Port by function name; do not paraphrase the maths.

Scope: WebGPU compute only, no three.js in the solver. The sand solver (`sim/sand/`), body pool, render materials, foam look and physics are other parts; section 9 names the seams.

## 1. Frame order and passes

`App.simulate(dt)` (`app/App.ts:637-682`): `physics.update(dt)` (CPU, queues `water.addImpulse/addSource`), then ONE encoder `sim`:

1. `World.step` (`sim/World.ts:34-41`): `swellGain = min(1, swellGain + dt/ramp)`, ramp 6 s (`World.ts:21`); `pool.flush()`; `solids.encode`; `water.step`; `sand.step`.
2. `physics.encode` = probes pass (`physics/Physics.ts:374-380`, `sim/Probes.ts:129-165`).
3. `spray.step` (render part), then `surf.encode` = SurfSense (`App.ts:677`), then `queue.submit`, then the post-submit callbacks (ledger map, probes map, sense map).

Frame dt: `Math.min(0.05, interval/1000)` (`App.ts:475`); warm-up `world.advance` uses 1/60 steps (`World.ts:44-49`, `App.ts:211,224`; WARM_UP 24 -> 12 x 2 s, 6 s wall budget, `App.ts:71,73`). First step has `needsReset = true` (`Water.ts:159`): `prepare` sets still water at `seaLevel` (`water.wgsl:107-110`), drift reset code 3.

### 1.1 `Water.step` (`Water.ts:341-452`), in encoder order

| # | Pass / kernel | file:fn | Dispatch (invocations; wg 8x8 -> ceil(/8)) | Reads -> writes |
|---|---|---|---|---|
| 0 | `clearBuffer(ledger, 16, 16)` (Water.ts:386) | | words 4..7 only | |
| 1 | pass `water`: `prepare` x1 (Water.ts:388-392) | water.wgsl:85-198 | n x n | S0=state.read, sandHeight, solids, loadIn=load.read, seepage, I, Q, P=params[0] -> S1=state.write, loadOut=load.write, ledger. then `state.swap(); load.swap()` |
| 2 | for s in 0..steps: `momentum` (Water.ts:396-398) | water.wgsl:203-288 | n x n | S0, loadIn (the NEW load.read), P=params[s] -> S1. swap |
| 3 | `continuity` (Water.ts:400-402) | water.wgsl:293-324 | n x n | S0, U=swells[s], P=params[s] -> S1. swap |
| | end pass; `ledgerBack.copy` (Water.ts:406) | | 32 B | |
| 4 | `copyTextureToTexture(surface -> surfaceOld)` mip 0, n x n (Water.ts:408) | | | |
| 5 | pass `surf`: `damp` (Water.ts:410-413) | surf.wgsl:373-399 | n x n | S=state.read, damp0 -> damp1, sandHeight. swap damp |
| 6 | `compose` (414-417) | surf.wgsl:464-513 | n x n | S, sandHeight, load, surfOld -> baseOut(surfaceBase), frontOut(fronts) |
| 7 | `spread` (420-425) | surf.wgsl:546-620 | blocks x blocks | S, frontIn, zonePrev, rollerPrev -> zoneOut, rollerOut. swap zones, rollers |
| 8 | `faces` (427-431) | surf.wgsl:744-767 | n x n | S, sandHeight, base, zone=zones.read, roller=rollers.read -> surfOut(mip0), slopeOut, mipOut(mip1) |
| 9 | `foam` (433-437) | surf.wgsl:86-226 | n x n | S, foam0, drift0, slopeIn, base, sandHeight, raftIn, roller, I -> foam1, drift1, flowOut. swap foam, drift |
| 10 | `raft` (442) | surf.wgsl:234-262 | rafts x rafts | S, flowIn=flow -> raftOut |
| 11 | `reduce` for m = 2..5 (443-446) | surf.wgsl:770-777 | max(1, n>>m) square | mipIn=level m-1 -> mipOut=level m |

Dispatch count per frame: 1 + 2*steps (pass `water`) + 10 (pass `surf`: damp, compose, spread, faces, foam, raft, reduce x4). Plus the solids render pass(es), sand passes, probes (<=3 dispatches), sense (2).

Order dependencies: `foam` reads `slopeIn` and `roller` from step 8 of THIS frame, `raftIn` and `drift0` from the LAST frame (raft is written after foam, Water.ts:440). `compose` reads `surfOld` = last frame's drawn surface (membrane inside stones, surf.wgsl:314-322). The solver never reads the drawn surface (surf.wgsl:11).

### 1.2 Substeps and time step (`Water.ts:348-356`)

```
deepest = max(SHELF_DEPTH + seaLevel + 0.9*swell.height + 0.3, 1.08*measured + rise)   // deepestAhead, 325-332
dtMax   = min(0.62*dx/(sqrt(GRAVITY*deepest)+1.6), (FLOW_COURANT_DEEP*dx)/max(1.1*fastest,1e-3))   // FLOW_COURANT_DEEP=0.3 (Water.ts:24)
steps   = min(MAX_STEPS=20, max(1, ceil(frameDt/dtMax)))
dt      = min(frameDt/steps, dtMax)
```

`this.time += dt*steps` (449): past MAX_STEPS the sim clock runs slower than the frame clock. `measured`/`fastest` are GPU read-backs (ledger words 4/5, section 8); `rise` is the sum of this and earlier frames' source "centre depth" over a 16-frame ring (`POUR_FRAMES`, 22; `pourRise`, 153, 293, 330).
Mine, default swell 0.42 m, tide 0, no flood: deepest 2.878 m, dtMax and steps at 1/60 s: low 8.41 ms / 2; medium 6.31 ms / 3; high 4.20 ms / 4; ultra 3.15 ms / 6. At frame 0.05 s: 6 / 8 / 12 / 16 substeps.

Per-substep uniforms: `params[s]` (one WaterParams buffer per substep, 20 of them, Water.ts:173) and `swells[s]` = `swell.stage(s, time + dt*(s+1), swellGain)` (Water.ts:375; `longwaves.ts:263-267`). A single buffer would hold only the last `writeBuffer` value for the whole submit (comment `longwaves.ts:203`). Bevy port: separate buffers or dynamic offsets per substep. Only `prepare`, `foam`, and all surf kernels read `params[0]`.

### 1.3 Ping-pong pairs (`gpu/textures.ts:31-43`, `read`/`write`/`swap`)

`state` (swaps 1 + 2*steps per frame, so parity flips every frame), `load`, `damp`, `zones`, `rollers`, `foam`, `drift` (all one swap/frame). Bind groups are cached per parity key (Water.ts:335-339, keys at 388-445); a port can rebuild bind groups per frame instead.

## 2. Textures and buffers

n = `quality.water`: low 768, medium 1024, high 1536, ultra 2048 (`app/quality.ts:58-62`); dx = DOMAIN/n (Water.ts:172). All made with TEXTURE_BINDING|STORAGE_BINDING|COPY_SRC|COPY_DST (`textures.ts:17-28`).

| Name (Water.ts) | Format | Size | Channels | Written by | Read by |
|---|---|---|---|---|---|
| `state` PP (180) | rgba32float | n | x depth h; y velocity through the +x face of the cell; z velocity through the +z face; w effective bed (sand or top of grounded solid). Staggered grid (water.wgsl:1-5) | prepare, momentum, continuity | all solver kernels, all surf kernels, probes (indirectly), sand, SurfSense |
| `load` PP (184) | r32float | n | pressure head of floating/falling solids (`press`, m) | prepare | momentum (head), compose, compose_guess |
| `foam` PP (181) | rgba16float | n | x foam density (0..2), y aeration (0..1.5), z turbidity/suspended sand (0..1), w height up to which solids are wet (`WaterTextures.foam`, contracts.ts:40) | foam | foam (advected), render, probes, sense, sand |
| `drift` PP (182) | rgba32float | n | xy drift phase A, zw phase B (metres since last reset) | foam | foam (relax), render |
| `damp` PP (183) | r32float | n | wetness of stones water ran over: 1+<=0.08 while running, down to 0 (contracts.ts:45) | damp | damp, render (rocks) |
| `surface` (185) | rg32float, SURFACE_MIPS=6 mips | n (mips n>>m) | x drawn level, y depth; negative y = exposed stone (-1 - depth) in base only | faces (mip0, mip1), reduce (mip 2..5) | render, probes, copy to surfaceOld |
| `surfaceOld` (187) | rg32float | n | copy of last frame's surface | copyTextureToTexture | compose |
| `surfaceBase` (188) | rg32float | n | surface before faces; y<0 means exposed stone | compose | faces (front_face), foam |
| `fronts` (192) | rgba16float | blocks | per block: x highest level, y lowest level of steep drops (init -1e4, 1e4), z steepest slope, w facing angle | compose | spread |
| `zones` PP (193) | rgba16float | blocks | premultiplied (height*w, dir*w, w) | spread | spread (prev), faces |
| `rollers` PP (194) | rgba16float | blocks | `vec4f(next,1)*coverage` (surf.wgsl:619): xy velocity, z breaking strength, w 1, all times coverage | spread | spread, faces, foam |
| `slope` (195) | rgba16float | n | xy surface slope (Sobel), zw = (roller intensity, propagation speed m/s) | faces | foam (`.zw`), render |
| `flow` (196) | rgba16float | n | xy cell-centred velocity, z max(breaking, 0.8*slam), w rise rate | foam | raft, probes, sense, render |
| `raft` (199) | rgba16float | ceil(n/raftBlock) | xy velocity*wet, z wet (premultiplied) | raft | foam (front_smooth) |
| `ledger` (176) | storage buffer 32 B, 8 x atomic<u32> | | see section 8 | prepare | CPU |
| `solids` / `solids.fixed` (SolidMap.ts:42-44) | rgba16float, RENDER_ATTACHMENT too | n (same as water: `textureLoad(solids, i)` is unclamped, water.wgsl:91) | r top, g resting top, b negated moving bottom, a bottom (clear -1000,-1000,-1000,1000) | SolidMap render pass | prepare, probes (.xw), sand |

`blocks = ceil(n / frontBlock)`, `frontBlock = n >= 1536 ? 8 : 4` (Water.ts:190-191): 192 / 256 / 192 / 256 for low/medium/high/ultra; a block is 0.375 m or 0.281 m.
`raftBlock = max(2, round(0.375/dx))` (198): 4 / 5 / 8 / 11; `raft` width 192 / 205 / 192 / 187 (mine).
Memory of the solver set, mine: about 91 / 162 / 365 / 649 MB at low/medium/high/ultra.
External inputs bound by name: `sandHeight` (r32float, owned by Sand, any size, sampled bilinear with `uv=(i+0.5)/n`, water.wgsl:81-83), `seepage` (r32float 1024^2 from Sand, m/s, + = ground water rising, `sand/SandNext.ts:30,91`).

## 3. Uniforms

Layout rule (`gpu/struct.ts:10-18,20-76`): fields in declaration order, std140-like alignment f32/u32 4, vec2 8, vec3/vec4 16, `array<vec4f,N>` 16*N; total rounded up to 16. WGSL text is generated from the field list; the host writes f32/u32 views of one ArrayBuffer.

**WaterParams** (`Water.ts:70-75`, 64 B, rewritten per substep `Water.ts:368-373`):

| Field | Type | CPU value |
|---|---|---|
| dt | f32 | substep dt (1.2) |
| dx | f32 | DOMAIN/n |
| time | f32 | `this.time + dt*(s+1)`; used only in surf.wgsl:717 as `P.time - P.dt + P.frameDt` |
| frameDt | f32 | frame dt (clamped 0.05 upstream) |
| seaLevel | f32 | `Water.seaLevel` = setting `tide` (App.ts:283) |
| g | f32 | GRAVITY 9.81 |
| manning | f32 | 0.021 (Water.ts:109) |
| calm | f32 | 0.01 m^2/s (Water.ts:111) |
| rim | f32 | 6 m (Water.ts:113) |
| swellGain | f32 | 0..1 ramp; NOT read by any WGSL (grep `P.swellGain` empty); the gain reaches the GPU through `amp` in SwellParams |
| foamGain | f32 | setting `foam`, default 1 (App.ts:292, Water.ts:107) |
| foamLife | f32 | 5.5 s (Water.ts:108) |
| driftReset | u32 | 0, 1 (A), 2 (B) at half-period boundaries, 3 on reset (Water.ts:362) |
| reset | u32 | `needsReset` |
| driftCycle | f32 | `floor(now/2)`, unused by the code path (`foam_drift_reset` ignores it, foam.wgsl:1087) |
| seep | f32 | `seepGain` 1 (Water.ts:120); 0 holds drops on surface |

Drift clock: `driftClock += frameDt`, `half = DRIFT_PERIOD/2`, DRIFT_PERIOD = 2.4 s (Water.ts:30,358-365); `driftMix = |1 - 2*phase|` is a render input (`render/View.ts:285`).

**Impulses** (`Water.ts:174`, 784 B): `item: array<vec4f,48>`, `count: u32`. MAX_IMPULSES 24 (Water.ts:19), two vec4 each: (x, z, radius, lift), (pushX, pushZ, radial, foam) (Water.ts:377). Queue drained every frame (378-379); applied once per frame in `prepare` (water.wgsl:143-155) and `foam` (surf.wgsl:157-163).

**Sources** (`Water.ts:175`, 528 B): `array<vec4f,32>`, `count: u32`. MAX_SOURCES 16 (46). Two vec4 each: (x, z, r, centre depth m), (vx, vz, orb flag 0/1, 0) (Water.ts:291). `packSources` (265-295): `r = max(radius, 0.8*dx)`, reach = sqrt(6)*r, `weights` = analytic `PI r^2 (1 - 7 exp(-6)) / dx^2` when inside the square and r > 3dx, else a CPU sum of `max(exp(-d2/r^2) - exp(-6), 0)` over cells (281-287); `centre = volume/(weights*dx*dx)`. Shader weight `source_weight` (water.wgsl:79) with constant 0.0024787522 = exp(-6). Extra sources beyond 16 wait for the next step (`splice(0,count)`).

**SwellParams** (`longwaves.ts:193`, 400 B): `wave: array<vec4f,12>` (kx, kz, omega, phase wrapped to [-pi,pi)), `amp: array<vec4f,12>` (amplitude*gain, c/h velocity factor, dirX, dirZ), `heading: vec2f` (cos, sin of `swell.direction`). Filled by `pack(time,gain)` (250-260). Bound as `U`, with accessors `sea_wave/sea_amp/sea_heading` (273-279).

**ProbesParams** (`Probes.ts:73-75`): domain f32, film f32, points u32, rays u32, rayLimit u32, pointBase u32, mapSize u32, mapStep u32, mapRow u32. **SenseParams** (`SurfSense.ts:22`): listener vec2f, domain f32, stride u32.

`WORLD_WGSL` (contracts.ts:22-29) injects `const DOMAIN_SIZE=72.0, SHELF_DEPTH=2.2, FAR_DEPTH=11.2, ISLAND_CENTRE=vec2f(1.0,9.5), ISLAND_AXES=vec2f(21.5,12.5)`. Shader head order in Water.ts:202: `WaterParams + Impulses + Sources + WORLD_WGSL + SwellParams/accessors + scene.shelter + SEA_WGSL + water.wgsl`. Surf head (203,205): `WaterParams + Impulses + noise.wgsl + foam.wgsl + surf.wgsl`.

## 4. Constants and tunables (verbatim)

World (`contracts.ts:7-18`): DOMAIN 72 m, GRAVITY 9.81, SHELF_DEPTH 2.2 m, FAR_DEPTH 11.2 m, ISLAND_CENTRE [1, 9.5], ISLAND_AXES [21.5, 12.5]. Domain centred on origin, open sea towards -Z, uv = xz/DOMAIN + 0.5 (contracts.ts:1-6). Cell centre of (i,j): `(vec2f(i)+0.5-0.5*n)*dx` (water.wgsl:48-50).

water.wgsl: DRY 0.0004 (9); STONE_DRYING 0.00005 m/s (12); WAVE_COURANT 0.66 (16); FLOW_COURANT_THIN 0.45, FLOW_COURANT_DEEP 0.3 (21-22); `deep_share = smoothstep(0.6,1.5,h)` (23). Prepare: `rate = 5.0*frameDt` (111), bed limits `s.w-20*rate .. s.w+rate` (129), stone/solid gap thresholds 0.01/0.03 (95-103), press clamp 0..3 (103), impulse cut r2<6 and `s.x>0.002`, wet-min `min(1, s.x/0.05)` (148-150), source book units 1e9/1e8/1e6 (169). Momentum: `calm = min(P.calm, 0.07*dx^2/dt)*dt/dx^2` (243), `smoothstep(0.015,0.12, min(C.x,E.x))` (258), friction `1 + dt*(g*manning^2*speed/hf^(4/3) + 3e-6/hf^2)` (262), `hm` floor 0.004, `hf` floor 0.002, speed cap `min(mix(0.45,0.3,deep_share)/k, 3.2*sqrt(g*(hf+0.02)))` (263). Continuity rim: `e = 0.5*dx*n - max(|p.x|,|p.y|)`, if `e < P.rim`: `q = 1 - e/rim`, `f = (1 - exp(-dt*14*q*q)) * smoothstep(0.1, 0.6, seaLevel - C.w)` (313-317).

Water.ts: MAX_IMPULSES 24, MAX_STEPS 20, POUR_FRAMES 16, FLOW_COURANT_DEEP 0.3, DRIFT_PERIOD 2.4 s, SURFACE_MIPS 6, MAX_SOURCES 16, SOURCE_REACH2 6 (19-48). Defaults: seaLevel 0, swellGain 0, foamGain 1, foamLife 5.5, manning 0.021, calm 0.01, rim 6 (105-113). Ledger units: section 8.

surf.wgsl: DRY 0.0004, STONE_FILM 0.004 (46-47); DAMP_WET 0.0001, DAMP_FILM 0.08, DAMP_SPREAD 0.45, DAMP_FILM_TIME 7 s, DAMP_DRY 300 s (358-366); FRONT_WET 0.004, FRONT_REACH 1.1 m, FRONT_SPREAD 5, FRONT_TAPS 20, FRONT_SLOPE 0.2, FRONT_LIFT 64 (407-430); `front_width` (416-418), `front_profile` (422-425). Foam rates in `foam` (86-226): breaking = `smoothstep(0.10,0.36,rise/celerity)*smoothstep(0.10,0.34,steep)*smoothstep(0.004,0.03,h)` (111); `direct*foamGain*9 + slam*2.2 + tip*1.6` (151); decay `pace = 5.5/foamLife*mix(2.2,1,smoothstep(0,0.05,h))`, `exp(-dt*pace*(0.11+0.45 f.x)) - 0.012 dt`, caps 2.0/1.5/1.0, f.y tau 1.6 s, f.z tau mix(1.2,5,..) (167-172); capacity fill tau 0.05 s, `1.1*foamGain` (143-144); wet-line sink 0.004 m/s (195). Spread memory tau 0.048 s (zones) and 0.12 s (rollers) (579, 617).

Foam-library items surf.wgsl calls and where they are defined (all pure functions, `foam.wgsl` header line 2: "no bindings"):

| Symbol | Defined | Value / note |
|---|---|---|
| `foam_RAFT_FOLLOW` | shaders/foam.wgsl:1097 | 0.8 |
| `foam_drift_reach(dt)` | foam.wgsl:1100 | `0.094*sqrt(dt*60)` |
| `foam_drift_relax(c,e,w,s,n,reach)` | foam.wgsl:1109-1117 | uses `foam_strain` |
| `foam_drift_reset` / `foam_drift_restart` | foam.wgsl:1087 / 1082-1084 | extra args ignored; bit0=A, bit1=B reset to 0 |
| `foam_strain`, `struct FoamStrain` | foam.wgsl:303-313, 297-301 | |
| `foam_turn`, `struct FoamTurn` | foam.wgsl:702-710, 698 | |
| `foam_TURN_SPEED`, `foam_TURN_PERIOD` | foam.wgsl:36, 37 | 1.22, 0.40 |
| `gnoise` (and `hash21`, `noise_grad`) | shaders/noise.wgsl:2-26 | |
| `front_smooth`, `front_roller`, `front_eddy`, `front_face`, `front_width`, `front_profile`, `front_coarse`, `front_motion` | defined IN surf.wgsl (623, 643, 649, 657, 416, 422, 735, 524) | not in foam.wgsl |
| `sample_sharp`, `face_depth`, `on_stone`, `exposed_stone` | surf.wgsl:62, 53, 267, 271 | `face_depth` is duplicated in water.wgsl:30 |

The port can extract just those foam.wgsl symbols; the rest of the 1139-line file is the render-side foam look (other part).

Quality-scaled: only n (and its derived frontBlock/raftBlock/steps) and `quality.sand` (not mine). `override FRONT_BLOCK` (surf.wgsl:406) and `override RAFT_BLOCK` (49) are pipeline constants set from Water.ts:206-211 (`faces`/`spread`/`compose` get FRONT_BLOCK; `foam`/`raft` get RAFT_BLOCK).

## 5. Swell forcing

**Components** (`LongWaves.set`, `ocean/longwaves.ts:211-243`): `SWELL_COUNT = 12` (83) = 1 groundswell + 11 younger-swell components. Default `Swell` (196): height 0.42 m (significant, on the shelf), period 7.7 s, direction `PI/2 - 0.16`, spreading 25, peakedness 7, regular 0.9, crossing `PI/4`, youngPeak 1.15. Settings map (`App.ts:272-273`): `direction = PI/2 + swellAngle*PI/180` (default swellAngle -9 deg; range -40..40, `settings.ts:41`); `swellHeight` 0..1 default 0.42 (`settings.ts:39`); the beach scales it by `scene.distantSurf` only for audio (`App.ts:604`).
Steps in `set`: `side = clamp((direction-normal)/SIDE_BLEND,-1,1)` with SIDE_BLEND 0.05 (98); groundswell direction `core`, younger mean `mean`, both clamped to +-LIMIT = PI/4 around the normal PI/2 (93, 219-221). Younger frequencies = `equalEnergyFrequencies(peakedness, 11)` over SWELL_BAND [0.85, 1.25] x its own peak (85, 168-181) with `jonswap` (143-147); directions = `spreadQuantile(spreadingAt(f, spreading), ((j*step)%young + 0.5)/young)` with `step = round(11*0.61803398875)` (225-227, 150-165), scaled by `narrow` to respect LIMIT (228-230). Each component: `omega = 2 pi f/period`, `k = wavenumber(omega, SHELF_DEPTH)` (Newton from Eckart, 111-121), amp `(height/4)*sqrt(2*share)` with share `regular` (i=0) or `(1-regular)/11` (239-240), phase0 `2 pi * ((i*0.5698402909 + 0.17) % 1)`, speed factor `omega/(k*SHELF_DEPTH)`, dir (cos, sin) (241). Stored as `[kx,kz,omega,phase0,amp,speedFactor,dirX,dirZ]` (202).
**Time and phase**: `pack(time, gain)` forms `phase = c[3] - c[2]*time` in f64 on the CPU, wrapped to [-pi,pi) (253-255); GPU never multiplies omega by time. Amp = `c[4]*gain`. Gain ramp 0 -> 1 over 6 s after start (`World.ts:21,35`).
**Cnoidal profile**: CPU `swellShape(height,k,depth)` (129-140) and GPU `swell_shape` (`ocean/seaSample.ts:48-63`) must match: `L = 2pi/k`, `ursell = H L^2/d^3`, `q = min(mix(ursell/210, exp(-19.7392088/sqrt(3 max(ursell,1e-6))), smoothstep(10,40,ursell)), SWELL_PEAK)`, SWELL_PEAK = 0.15 (longwaves.ts:108), 6 harmonics normalised so the odd sum is 1 (`odd = a.x + a.z + b.y`, seaSample.ts:62). `SWELL_HARMONICS = 6` (100).
**`sea_at(xz, footprint) -> SeaSample{height, slope, lost, velocity}`** (`seaSample.ts:82-168`), the single swell function (the docs' `swell_at`/`swell_shelter` in `docs/notes/ocean-scales.md:26-27,138` are the pre-refactor names; the code now has `sea_at` + `scene_shelter`, so trust the code). Steps: `gain = scene_shelter(xz, sea_heading())` (84); inside the square `depth = SHELF_DEPTH, ratio = rho = 1, stretch = 0` (85-89); outside (`square_distance > 0`, 20-22): `depth = sea_depth_far(r)` (26-28: shelf -> FAR_DEPTH over 150 m, smoothstep), `gain *= sqrt(kd*n0/(k0*nd))` (shoaling, energy flux), `ratio = kd/k0`, and for `xz.y < -DOMAIN/2` a WKB stretch of z with 8-step integral, `rho = kd/k0` (91-110); then sum all 12 as complex `z = sum a e^(i phase)` with derivatives `zx, zz`, linear sum `lin`, footprint filter `keep = exp(-0.5 k^2 f^2)`, `lost` (120-134); local amplitude `A = |z|`, early return when `A < 1e-6` (135-136); shaped output with harmonics 2..6 via complex powers (138-159); velocity `v = shape.a.x*vel + (s.x - shape.a.x*lin.x)*a0.y*along` (162-167). The solver calls it with footprint 0.
**Rim relaxation** (`water.wgsl:310-322`, in `continuity`, once per substep, with `U` = that substep's SwellParams): `w = sea_at(p, 0.0)`; `s.x = mix(s.x, max(seaLevel + w.height - s.w, 0), f)`; `s.y = mix(s.y, w.velocity.x, f)`; `s.z = mix(s.z, w.velocity.y, f)` with the f from section 4. Applied on ALL four edges; the `smoothstep(0.1,0.6, seaLevel - C.w)` factor switches it off where the bed is not at least 0.1 m under sea level (comment 310-312: the lagoon's beach crossing the rim). Velocity is sampled at the cell centre for both u and v (no half-cell offset), unlike the plan in `docs/notes/ocean-scales.md:140`. Rim width 6 m = ~85 cells at low, ~170 at ultra (mine). Domain edges are walls: `u = 0` at last column, `v = 0` at last row (water.wgsl:284-286) and `W.y = 0`/`N.z = 0` at the first (302-303); the rim absorbs outgoing waves.
**Open sea outside the square** uses the same `sea_at` string with different accessors: `render/common.wgsl:156-160` (`sea_wave(i)=frame_swellWave(i)` etc., `render/Frame.ts:34-35,85`), filled in `render/View.ts:310-316` from `world.swell.pack(world.time, world.water.swellGain)` (same clock `water.time`, same gain). Seam: `render/common.wgsl:7-10` `domain_mask = smoothstep(0.1, 3.0, 0.5*DOMAIN - max(|x|,|z|))`; `render/materials/water.wgsl:11-14` (`surface_at`) and 125-145 (vertex) mix solver and `sea_at` by that mask, i.e. over the outer 3 m, which is inside the 6 m rim zone where the solver is pinned to the formula. Phase agreement is by construction (same function, same time, same gain, and island.wgsl forces the floor to SHELF_DEPTH over the last 8 m, `island.wgsl:55-56`, `docs/notes/ocean-scales.md:26-29`).
**Scene hook** `scene_shelter(xz, heading) -> f32` is the only scene-specific input of the swell (types.ts:35-37; beach: `beach.ts:27-37`, a lee of the cay down to 0.2). For a scene without land in the swell's path return 1.0.

## 6. Solids

`SolidMap` (`sim/SolidMap.ts`): a top-down orthographic RENDER pass per body into rgba16float n x n. Vertex: `w = M[i]*vec4(p,1)`, `clip = (w.x/DOMAIN*2, -w.z/DOMAIN*2, 0.5, 1)`, passes `w.y` (15-22); no depth buffer, cull none (54). Blend: colour `max`, alpha `min`, factors One (50-53). Fragment (24-29): free body writes `(y, -1000, -y, y)`; resting body (`RESTS` override true) writes `(y, y, -1000, -1000)` so it is a wall down to the sand. Clear value `[-1000,-1000,-1000,1000]` (63). Static bodies are drawn once into `solids.fixed` when `pool.fixedVersion` changes, then copied into `solids` and moving bodies drawn over it (74-85). Geometry = `shape.low` meshes of `BodyPool` (`render/BodyPool.ts`; instance matrices in a storage buffer, vertex = float32x3 at stride from `vertexLayout`).
Use in `prepare` (water.wgsl:91-132): `solid = (top, resting top, -moving bottom, bottom)`; `bed = solid.y if solid.y > sand+0.01 else sand`; if `solid.x > bed+0.01`: if `bottom <= bed+0.03` then bed = top (grounded), else if water or old press: `press = clamp(min(top, previous+h) - bottom, 0, 3)` (floating/falling). Bed and press follow with `follow = 1 - exp(-frameDt*sqrt(g/depth))`, clamped to +-`rate` (112-127). `stone = bed > sand` triggers the drying (136-138). `press` goes to `load` and is added to the head in `momentum` (224, 257, 275). Fixed rock outlines in the water map need no solver change.
Beach-only? No: generic. A scene without bodies still needs a `solids` texture; with `top = -1000` everything is a no-op (`solid.x > bed + 0.01` false). Stub it with a constant clear-value texture to start.

## 7. Scene contract

`Scene` (`world/scenes/types.ts:42-73`) provides, as WGSL strings concatenated into the shaders that need them: `terrain` (requires noise.wgsl + WORLD_WGSL): `scene_height`, `scene_shore`, `scene_far`, `scene_cover`, `scene_farSplit`, `SCENE_COVER`, `SCENE_TOP`, `SCENE_MAP`, `scene_surf` (doc comment 1-35); `shelter`: `scene_shelter`; plus layout (stones), `view`, `reach`, `top`, `farMap`, `distantSurf`, `flora`, `mood`, `sky`.
The water solver itself uses ONLY `scene.shelter` (Water.ts:202). Ground height reaches the water through the sand solver (`Sand` takes `scene`, `sand/SandNext.ts:111` concatenates `scene.terrain`, bakes `scene_height` into `sand.height` and `sand.origin`) and, for the open sea, via render (`FarMap`, `surfaces.ts:77`).
Hard requirement of the contract: where there is water within 8 m of the square's rim, `scene_height` must reach -SHELF_DEPTH (types.ts:11-13) because the swell wavenumbers and the rim are made for 2.2 m.
Beach specifics (`beach.ts:10-50`, `island.wgsl`): a sand cay in open water (ellipse centre [1,9.5], axes [21.5,12.5], domain-warped, `island_distance` 5-19), foreshore slope + berm + dunes on land (`island_height` 21-62), floor curve with `ramp = 0.100 s + 0.0052 max(s-4,0)^2`, depth 3.05*(1-exp(..)) then a Hermite to SHELF_DEPTH at s2 = 34 m (35-48), final rim forcing `mix(y, -shelf, (1 - smoothstep(0,8,rim)) * smoothstep(5,8,s))` (55-56), undulation and cusps (58-60); `scene_far` shelf -> 11.2 m (beach.ts:15-18); shelter (27-37); `reach` 140, `top` 6. Everything about the cay, ISLAND_* constants, `scene_shelter`, `layout` and `view` is beach-specific; DOMAIN/SHELF/FAR constants and WORLD_WGSL are shared with the lagoon scene (`world/scenes/lagoon.ts`, not read).
For a straight shore scene in Bevyrrowind: give a `scene_height` that reaches -2.2 m by the sea-side rim, a shelter of 1.0, and keep the sea at -Z. The rim code treats all four edges as sea only where the bed is below sea level, so a land-side edge needs no special case.

## 8. Readbacks

All are asynchronous rings; nothing waits (`gpu/readback.ts:6-39`: 4 staging slots, `copy` returns a map-after-submit closure, null when all busy, `latest` is 1 to 3 frames old).
- **Water ledger** (`Water.ts:298-318`, buffer `water.ledger` 32 B, `water.wgsl:67-74`): u32 words: 0 pail volume taken (micro litres), 1 pail added (micro litres), 2 orb taken (units of 10 micro litres), 3 orb added (millilitres), all cumulative and wrapping (CPU takes `(v - last) >>> 0` per word, scale 1e-9, 1e-9, 1e-8, 1e-6); 4 deepest water this frame (f32 bits via `atomicMax`, valid because positive floats sort as u32), 5 fastest deep flow (`max(|u|,|v|)*deep_share(h)`), cleared every frame (`clearBuffer(ledger,16,16)`); 6,7 unused. Why: mass accounting for bucket/orb, and the CPU time step must know the deepest water and fastest deep flow (section 1.2). Workgroup-level `atomicMax` first (water.wgsl:75-76,190-197), then one global atomic per workgroup. For a first port skip words 0-3 (sources) but keep 4-5 or fix steps by hand.
- **Probes** (`Probes.ts`, `probes.wgsl`): answers about sand, water, solids at CPU-chosen points, rays and a coarse map. Caps: MAX_POINTS 1024, MAX_RAYS 4, MAP_SIZE 144, MAP_STEP 8 (14-18) so one row-eighth of the 144 x 144 map per frame (`probes_overview`, probes.wgsl:52-63; dispatch `MAP_SIZE x ROWS=18`, Probes.ts:~144). Six staging slots, answers 2 to 3 frames later with the frame's `time` and a copy of the queries. Layout: rays 4 vec4 each, map 2 vec4 per cell, points 4 vec4 each (`physics/Ground.ts:17-22`; STRIDE 16/16/8/4/8). Point answer (probes.wgsl:21-50): (level, depth, flow.xy), (sand, dsand/dx, dsand/dz, moisture), (foam, breaking, dlevel/dx, dlevel/dz), (rise, loose sand, solid top, solid bottom). Ray march `probes_rays` (80-135): up to 360 steps with adaptive step then 12 bisection steps, FILM 0.015 m (Probes.ts:21), `probes_side` returns 0 open, 1 below sand, 2 other side of the water. Reads `surface`, `flow`, `foam`, sand height + state, `solids` (sampled linear, `textureLoad` for solids). Consumer: game physics (stones, walker, picking), not the water. A first port can skip this entirely.
- **SurfSense** (`SurfSense.ts`, `surfsense.wgsl`): eight 45-degree sectors around the camera for sound. 128 B buffer, 8 sectors x (breaking, swash, foam, distance-weighted) in fixed point ONE = 1048576 (`surfsense.wgsl:13`), `FULL = {breaking 0.08, swash 4, foam 2.8}` (SurfSense.ts:10), stride `max(1, round(n/512))` (33), dispatch ceil(n/stride) squared. Audio only; skip.
- `Water.measure` (Water.ts:238-262) is a test helper (full-texture copy + map).

## 9. Dependencies and seams

Not WebGPU compute (browser/three.js): `gpu/textures.ts:1-2,421-440` `wrapTexture` (three.js `ExternalTexture`, render side only); `gpu/kernel.ts` is a raw-WebGPU wrapper with a regex `@group/@binding` parser and auto layout (28-88): not needed in Bevy. `Profiler` (timestamps) optional. `App.start` rAF loop and pacer. No DOM in the solver.
Seams to other Swash modules: (a) **Sand**: `sand.height` (r32float PP), `sand.seepage` (r32float 1024^2), and Sand consumes `water.textures` (`state, surface, flow, foam, drift, damp`, `WaterTextures`, contracts.ts:34-47) and `solids` + `BodyPool` (`World.ts:40`). Minimal stub for the first test scene: a static r32float sand height baked from `scene_height`, a zero seepage texture, no Sand step. (b) **BodyPool/SolidMap**: stub as above. (c) **Render**: needs `surface`(+mips), `slope`, `flow`, `foam`, `drift`, `damp`, plus `View.ts:310-316` swell slots and `domain_mask`; `Frame` slots are render-part. (d) **noise.wgsl** (`gnoise`) for surf and island. (e) **foam.wgsl** subset (section 4). (f) **Physics** for impulses/sources and probes. (g) **Spray** reads `water`, sand and solids textures after `world.step` (`App.ts:673-676`).

## 10. Porting risks (wgpu / WESL / Bevy 0.20)

1. **float32-filterable.** `textureSampleLevel` with a linear sampler on rgba32float (`state` in surf.wgsl:219-222, 528-529; `drift0` 214-222; `base` rg32float 688) and r32float (`sandHeight`, `seepage`, water.wgsl:82,139). Device creation requires it (`gpu/device.ts:18-27,32-33`; throws `float32-filterable-missing`). Bevy must request `FLOAT32_FILTERABLE` and the sampler/texture bindings must use `Float { filterable: true }`; else the code needs manual bilinear (`textureLoad` x4). The render side also needs `float32-blendable`? (listed device.ts:19; the solver does not blend f32.)
2. **Storage texture formats.** Write-only `rgba32float`, `rg32float`, `r32float`, `rgba16float` (surf.wgsl:16-43; water.wgsl:57,60). `rg32float` and `rgba16float` storage are core in WebGPU; in wgpu native on Vulkan/DX12 they are fine, but the mip views (`surface` mip 0 and 1 and 2..5 bound as separate single-mip storage views, Water.ts:186,429-445) need `TextureViewDescriptor{base_mip_level, mip_level_count:1}` per level and the full texture as TEXTURE_BINDING with all mips for the mesh. `surfaceOld` copy is mip 0 only. Check that Bevy's `Image` asset path lets you create these with STORAGE_BINDING and per-mip views; otherwise create raw wgpu textures in the render world.
3. **Auto layouts and one big shader file.** surf.wgsl declares 32 bindings in group 0 and each entry point uses only some (`Kernel` filters by call-graph, kernel.ts:58-88). WGSL/naga allows that per entry point, but Bevy needs one explicit `BindGroupLayout` per pipeline (or `layout: auto`-style reflection). `maxStorageTexturesPerShaderStage` is capped at 8 (device.ts:44); the biggest user is `foam` (3 storage + ~8 sampled), well under. Declare each kernel's layout by hand from the table in section 1.1.
4. **Override constants.** `override FRONT_BLOCK`, `override RAFT_BLOCK`, `override RESTS` (surf.wgsl:49,406; SolidMap.ts:25) are set through pipeline `constants` (Water.ts:205-211; SolidMap.ts:51). Whether Bevy 0.20's `ComputePipelineDescriptor`/WESL path passes pipeline-overridable constants is unconfirmed; fall back to `shader_defs`/WESL conditionals or generate one shader text per quality. The values per quality are in section 2. `compose` writes 4 slots only when FRONT_BLOCK = 4 (`local.xy / FRONT_BLOCK`, slot = bx + 2*by, surf.wgsl:493-494); `spread`/`compose` assume n and `blocks` are multiples of 8 (true for 768/1024/1536/2048).
5. **Multiple compute dispatches inside one pass with state ping-pong.** The solver relies on WebGPU's implicit storage-texture barriers between dispatches in one pass (`water` pass with 1+2*steps dispatches; `surf` with 10). wgpu inserts them per dispatch; but a Bevy render-graph node must keep the whole thing in one pass or encoder, and must not reuse the same texture as sampled and storage in one dispatch (the code never does: read PP.read, write PP.write). Per-substep uniform buffers (section 1.2) and bind-group churn (a few dozen per frame) are the usual cost.
6. **Atomics on workgroup and storage memory.** `atomic<u32>`/`atomic<i32>` workgroup arrays zero-initialised (`front_*`, `deepestHere`, surf.wgsl:432-436,518; water.wgsl:75-76). Zero-init of workgroup memory must stay on (Bevy `zero_initialize_workgroup_memory`, default true in naga). `atomicMax(bitcast<u32>(f32))` relies on non-negative floats (water.wgsl:191-192, surf.wgsl:496-498 with FRONT_LIFT 64 keeping levels positive). `front_dir` accumulates `i32(round(x*1e6))`; `sum` in SurfSense can wrap above 4096 units.
7. **Workgroup memory** is bounded: `spread` uses 400*16 + 324*16 + 324*4 + 4 = 12 884 B (surf.wgsl:515-518), the largest; under the 16 384 B default, but do not add to it. `raft_sums` 100 x vec3f = 1 600 B (vec3f array stride 16), `front_final` 1 600 B. Workgroup barriers sit after non-uniform early outs only in `spread` and `raft` where the barrier precedes the `return` (surf.wgsl:575-578, 255-257); keep that order in WESL.
8. **Numerical semantics.** Positive-float atomics and `finite()` via exponent bits (water.wgsl:46,185). `exp`, `pow(hf, 4/3)` and `smoothstep` with `edge0 > edge1` (e.g. `smoothstep(0.6, 0.03, h)` surf.wgsl:154, `smoothstep(0.12, 0.015, s.x)` surfsense.wgsl:35, `smoothstep(0.35,1.5,..)*smoothstep(0.6,0.03,h)` surf.wgsl:154; also surf.wgsl:111 is normal order) are used deliberately; WGSL leaves them undefined when edge0 >= edge1 (spec says result undefined), so on wgpu/naga replace by `1 - smoothstep(...)` forms to be safe. Unconfirmed on this device; test it. The f32 state texture has no f16 loss, but `foam`, `slope`, `flow`, `raft`, `zones`, `rollers`, `fronts` are rgba16float: levels of `fronts` are stored as 16-bit floats (surf.wgsl:506-511 stores levels around -1e4/1e4 sentinels, which fit f16 max 65504).
9. **D3D12/driver traps in comments:** none found in the files I read (grep for d3d/fxc/dxc/tint/dawn/driver/nvidia/amd/intel/vulkan over `sim/`, `ocean/`, `gpu/`, `foam.wgsl`, `island.wgsl`, `scenes/` found nothing relevant). The only environment comment is the Dawn async-compile note (`gpu/kernel.ts:9-15`). Static analysis I could not run here: the 360-iteration ray loop and the 20-tap `front_face` loop have dynamic bounds (`taps`, `reach`) that D3D12 compilers may unroll slowly; test shader compile times.
10. **The Swash beach is a cay with sea on three sides.** Terrain, shelter and DOMAIN=72 m are baked in WORLD_WGSL; a straight Bevy "shore" level must supply its own `scene_height` meeting the -2.2 m rim rule (section 7) or the swell wavenumbers and rim forcing are wrong. DOMAIN is a compile-time number in 4 places (contracts.ts:7, WORLD_WGSL, SolidMap vertex shader, Probes/Sense params): make it a uniform/define once.

## Sources read

`src/sim/{World,Water,SolidMap,Probes,SurfSense}.ts`, `src/sim/{water,surf,probes,surfsense}.wgsl`, `src/ocean/{longwaves,seaSample}.ts`, `src/app/{contracts,quality,settings}.ts`, `src/app/App.ts` (640-682, 445-480, 205-230, 270-295), `src/world/scenes/{beach,index,types}.ts`, `src/shaders/{island,noise}.wgsl`, `src/shaders/foam.wgsl` (1-45, 297-313, 698-710, 1060-1139), `src/gpu/{kernel,struct,textures,readback,device}.ts`, `src/render/{common.wgsl,Frame.ts,View.ts,BodyPool.ts}` (seam lines only), `src/physics/{Ground,Physics}.ts` (strides, encode), `docs/notes/ocean-scales.md` (sections 2, 3.3-3.5), `docs/notes/look-targets.md` (section 4, 11).

## Look targets for acceptance (docs/notes/look-targets.md section 4, summarised)

Swell period 7.7 +- 0.3 s; run-up v = sqrt(2 a s), a 0.6 on a 1:16 beach (up to 1.4 among stones); run-up last 2-3 m 2.5-2.7 s; pause 0.4-0.7 s; backwash edge 0.4 m below the crest after 1.0 s, 1.0 m after 2.0 s, 1.5 m after 2.3 s; next front reaches the zone 4-5 s after the crest; swash zone 3-3.5 m wide; front height 6-9 cm on entry, 1-1.3 cm mid-run; mirror film 2.4-4.7 s; film edge retreats 0.2-0.45 m/s; sand dries back with tau 2.4 s (table at `look-targets.md:145-179`).
