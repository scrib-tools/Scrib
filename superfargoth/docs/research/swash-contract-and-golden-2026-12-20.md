# Swash scene contract and golden-series plan (2026-12-20)

Source: `D:/Gamedev/swash`, rev 339d120 (read in this run). Paths below are relative to it unless prefixed `bevyrrowind/` or `superfargoth/`.

## 1. The scene contract

Swash states no single contract; it is spread over these places.

- **Domain and frame.** `DOMAIN = 72` m square centred on the origin, sea level y = 0, open sea towards -Z, beach towards +Z (`src/app/contracts.ts:3-7`). Quality grids 768 / 1024 / 1536 / 2048 cells (`src/app/quality.ts:58-62`), so dx = 0.094 m at 768 up to 0.035 m at 2048; the lab default is 2048 (`lab/water/main.ts:17`).
- **Rim depth.** `SHELF_DEPTH = 2.2` m "all along the rim of the simulated square, the swell that drives the rim is made for it" (`contracts.ts:9-13`). The scene rule: where there is water within 8 m of the rim, the bed "has to reach -SHELF_DEPTH" (`src/world/scenes/types.ts:7-9` of the doc block). The beach scene forces it: over the last 8 m to the rim the floor mixes to -2.2 on all four sides where the shore is more than 5 m away (`src/shaders/island.wgsl:51-56`). Beyond the square the shelf falls to `FAR_DEPTH` 11.2 m within 150 m (`contracts.ts:14`, `src/world/scenes/beach.ts:17-20`). The swell's wavenumber is solved for 2.2 m (`src/ocean/longwaves.ts:235`), and its crest shape uses an Ursell number with the same depth (`longwaves.ts:129-139`).
- **Shore distance.** The cay is an ellipse, centre (1, 9.5), semi-axes (21.5, 12.5) (`contracts.ts:17-18`). Its seaward waterline is near z = -3, so the waterline lies about 33 m from the seaward rim (z = -36); the shelf is reached at s = 34 m from the shore (`island.wgsl:37`, Hermite from s1 = 6 to s2 = 34).
- **Underwater profile** (`island.wgsl:35-49`): depth rises 1:10 at the shore, 0.6 m deep at 6 m out, then levels to 2.2 m at 34 m. Computed from the formula: depth at 2 / 4 / 6 / 10 / 14 / 18 / 22 / 26 / 30 / 34 m = 0.22 / 0.42 / 0.62 / 1.03 / 1.37 / 1.66 / 1.90 / 2.06 / 2.17 / 2.20 m. Mean slope seaward of 6 m is about 1:30.
- **Foreshore** (`island.wgsl:26-29`): height 1.05 (1 - exp(-0.118 d / 1.05)), initial slope 0.118 (about 1:8.5), 0.21 / 0.38 / 0.52 / 0.65 / 0.78 m at 2 / 4 / 6 / 8.5 / 12 m inland (computed), a 5 cm berm at 6.2 m, dunes from 4.5 to 10 m on top. Cusps and undulation: amplitude 5.5 cm and 2 cm (`island.wgsl:59-60`).
- **Swell** (`src/ocean/longwaves.ts:196`, `src/app/settings.ts:39-41`): significant height 0.42 m on the shelf (= H/d 0.19 at 2.2 m), peak period 7.7 s, direction pi/2 - 0.16 rad (setting -9 deg: 9 deg off the beach normal), spreading 25, gamma 7, regular 0.9, crossing pi/4, youngPeak 1.15. Twelve components (`longwaves.ts:83`); no component further than 45 deg off the normal (`longwaves.ts:93`). Height range of the setting 0..1 m, period 4..10 s. Cnoidal peak cap `SWELL_PEAK` 0.15 was set against "1D replica of the solver" (`longwaves.ts:101-108`).
- **Rims.** All four edges are solid walls: velocity is zeroed on the last faces and on the first (`src/sim/water.wgsl:298-300, 319-320`). "Open" means only a relaxation zone, `rim = 6` m wide (`src/sim/Water.ts:119`), on all four sides (`e = half - max(|x|,|z|)`, `water.wgsl:327-336`). It pulls depth and velocity to `sea_at` with strength `smoothstep(0.1, 0.6, seaLevel - bed)`, so only cells with 0.1..0.6 m of water over the bed are forced; a dry or shallow rim stays a wall (`water.wgsl:324-326`). There is no other open boundary.
- **Other.** Swell ramps in over 6 s (`src/sim/World.ts:21,35`). Manning 0.021, viscosity `calm` 0.01 (`Water.ts:115-117`). Time step: `dtMax = min(0.62 dx / (sqrt(g deepest) + 1.6), 0.3 dx / (1.1 fastest))`, at most 20 substeps (`Water.ts:20, 360-363`). `scene_shelter` lowers the rim swell in the lee of the cay, 1 in the open (`beach.ts:33-41`).

### Numbers for a level of ours

Coords: x east, seaward = -x, waterline at x 0. The format places the window with `shore: Some((at, size, seaward))` (`superfargoth/crates/sf_level/src/lib.rs:148-157`); size defaults to 72.

- `shore: (at: (3, z0), size: 72)`, so the seaward rim is at x -33 (33 m from the waterline) and the inland rim at x +39.
- Bed as one `Course` along x, `bank: 0.002`, `half` wider than the window, points (x, bed): (-160,-8) (-80,-4) (-40,-2.3) (-33,-2.2) (-30,-2.17) (-26,-2.06) (-22,-1.90) (-18,-1.66) (-14,-1.37) (-10,-1.03) (-6,-0.62) (-4,-0.42) (-2,-0.22) (0,0) (2,0.21) (4,0.38) (6,0.52) (8.5,0.65) (12,0.78) (20,1.3) (40,1.7). More points than this are cheap; piecewise linear steps are below 3 cm.
- `sea: (level: 0, ...)`, swell left at defaults 0.42 m / 7.7 s / 9 deg. If the rim must be shallower, scale the height with depth (H/d = 0.19), never keep 0.42 m. At 1.15 m (coast-lab now: -1.15 at x -46) H/d is 0.37 and the Ursell number is about 3.7 times larger, a near-breaking wave at the rim.
- Beach-lab (1:20 from -3 m at x -60, window at -12) puts the seaward rim at x -48, 2.0 m deep at 1:20 near the shore: close to contract on depth, 2x gentler than Swash on slope.

### What our format cannot express

- Curves: the `Course` is piecewise linear (`superfargoth/crates/sf_level/src/land.rs:186-197`), no exponential or Hermite section; approximated by points.
- Swell height, period, direction, spreading are not level fields; they are `ShoreSettings` tunables (`superfargoth/crates/sf_shore/src/swell.rs:54-70` defaults). A level cannot set "swell made for this depth"; the rim depth is only measured from the bed (`superfargoth/crates/sf_shore/src/frame.rs:63-72`: mean over 64 points on the seaward rim, min 0.25 m).
- Cay ellipse, shelter in its lee, dunes, cusp noise (only global `rough`), `scene_far` beyond the square: no equivalent. Open sides: our lateral rims follow the same x-profile (z-flat bed), so they are wet and forced like the seaward one, which matches Swash's four-side relaxation.
- Check: `plan.rs:20-24` adds `settings.swell.direction` (default pi/2 - 0.16) to the local heading; whether the offset is applied twice is unconfirmed (not read further).

## 2. Headless harness and golden series

- **`lab/physics/headless.ts` is not a water test.** It tests the Rapier rigid-body engine on a `SyntheticBeach` with prescribed water functions (`lab/physics/headless.ts:1-5, 288-298`), run as `node lab/physics/headless.ts [name]` (Node strips types; `walk` needs `--experimental-transform-types`). It needs no WebGPU, but it produces no water solver output. It cannot supply goldens.
- **The solver has no Node path.** Water is WebGPU compute. Its checks are `lab/water/tests.ts` (`runTests`) and `lab/water/swash.mjs`, run in Chrome through `tools/shot.mjs` (`playwright-core`, `channel: 'chrome'`, flags `--enable-unsafe-webgpu --enable-gpu --force_high_performance_gpu`, `tools/shot.mjs:125-127`; a vite dev server). Usage: `node tools/shot.mjs --url "lab/water/?n=1024&stones=0" --script lab/water/swash.mjs` (`swash.mjs:1-4`).
- **This machine** (checked): `node v24.20.0`, Chrome 159.0.8154.112 in `C:/Program Files/Google/Chrome/Application`, no deno. `D:/Gamedev/swash/node_modules` is absent, so `npm ci` is needed first (deps: three 0.187, rapier3d-compat, vite 8, playwright-core 1.66, typescript 7; `package.json`). I did not install or run. Not confirmed: that WebGPU starts headless on this GPU/driver.
- **What Swash records.** `swash.mjs:19-62` steps water+sand with 6 substeps per 0.1 s and reads the state texture column per transect (run-up, front speed, arrival interval). `tests.ts` reads state `[h, u, v, bed]` (rgba32float) and surface. `window.lab` exposes `advance, stats, water, sand, swell, read` (`lab/water/main.ts:149`).
- **Tolerances Swash itself uses** (`lab/water/tests.ts`): lake at rest speed < 1e-3 and level 1e-4; dam break (Stoker) shock within 0.25 m, plateau 0.02 m; Ritter mean depth error < 0.015, no negative depth, mass drift < 1e-3; Thacker bowl mean error < 0.03 after one period; stone tests 1e-4 to 1e-2; rim `sea_at` vs CPU 1e-5. No recorded series, no swell-on-beach number.

### Plan: record reference series

1. Copy the `bench()` pattern (`tests.ts:17-65`; it is not exported) into a new lab page outside Swash's tracked files (or an untracked file in the clone). It builds a `Water` with a bed from a function, `water.rim`, `manning`, `seepGain`, `swellGain` set, and no sand stepping, so the bed is fixed. Use our Course table above as `bed(x, z)` with local axes (seaward = -z, as `lab/water`) so both sides read the same grid.
2. Fixed inputs: n = 128 (our `CELLS`, `gpu_tests.rs:18`) and 512, DOMAIN 72, rim 6, manning 0.021, calm 0.01, `swellGain = 1` from t = 0 (skip the 6 s ramp), `swell.set({height: 0.42, period: 7.7, direction: pi/2 - 0.16})`, no stones, sea level 0, `seepGain = 0`. Frame dt fixed 1/60 and the substep count recorded each frame (`water.steps`): Swash's `deepestAhead()` reads the ledger frames late (`Water.ts:358`), so substeps are not a fixed function of time.
3. Probes: eight columns along x at z = -30, -20, -10, -4, 0, 4, 8 (along the profile) read each frame by `copyTextureToBuffer` (as `swash.mjs:28-44`): h, u, v, bed; derive eta = h + bed. Record 60 s at 0.1 s, store as JSON with the bed table, substeps, dx, and the GPU name. Also record run-up max z and total volume per frame.
4. Fair comparison needs exactly: same bed on the same cell centres, same swell parameters and phases (phases come from `LongWaves.set`, `longwaves.ts:241`, our CPU twin must match to f32), same rim width and `sea_at` inputs, same Manning/calm, and the same dt sequence (feed the recorded substep counts into our planner).
5. Compare statistically, not per cell, because GPUs differ in f32 summation and atomics: eta at rim probes within 1e-3 m for the first 10 s (before breaking), later wave-by-wave crest height within ~5 % and arrival time within one substep; run-up max within 2 cells; volume within 1e-3; these tolerances are proposals, not Swash's.

## Open
- Whether Chrome WebGPU runs headless here; whether `npm ci` succeeds offline (no network use tried).
- Our rim relaxation uses a different `rim` and ramp in `ShoreSettings`; compare against Swash's 6 m / 6 s before recording.
