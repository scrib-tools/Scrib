# Swash shore port audit (2026-12-20)

Scope: commits 1a9e88e2 + 04a46d9f (`git diff b26fd18c 04a46d9f`), 218 files, +46.8k lines, built in 28 headless builder
runs with no look until the end. Owner look 2026-12-19 20:30, `scene level-coast`: "totally broken" (details not yet given).
Four read-only Opus reviews (solver/window, water draw, terrain/level, Swash fidelity), plus the owner run's log and CI.

## Verdict

The Swash kernels are ported faithfully (solver, surf, sand, spray, foam and sand looks, bakes, audio constants match
339d120 function by function). The breakage is in the plumbing around them: what the level asks for, when outputs are
published, and how our water draw uses the map. The design itself (solver -> map -> our clipmap) drops parts of Swash's
look that its own mesh did (findings W1-W3).

## Most likely causes of the broken picture (fix first)

| # | Where | Defect | Fix direction |
|---|---|---|---|
| L1 | `coast-lab.ron:37,42` | Layer names `tx_ai_grass_01`, `tx_sand_01`, `tx_ac_rock_01` are texture file names, not LTEX ids (`sand`, `ai_grass_02`, ...). Unknown id -> slot 0 (`sf_terrain_bevy/src/lib.rs:1619`): the whole level draws the default layer, no sand layer, so the sand look can never show. Warning at `level/terrain.rs:86` fires only when the layer table loaded; it did not fire in the owner's run (not confirmed either way) | Real LTEX ids; reach test against the real layer table from `mw_testkit` (today's `coast_lab_tests.rs:170-212` runs on an empty store) |
| M1 | `water_material.wesl:716-720` | Fragment still discards where the sea's shore field says land. Lake and river beds are above 0 m, so they are discarded; river meshes are now off by default (`water.network.draw = map`). Lake and river draw nothing in any level with a sea | Skip the discard where the map weight > 0 |
| S1 | `sf_shore_bevy/src/render.rs:1295-1306, 1827-1852` | The map gets the solver's textures at fade 1 before the solver has ever stepped (bed fill waits for terrain level 0 to cover the square; cameras `open-sea`, `overview`, `upstream` never cover it). Result: a 72 m square of zero-depth water at full weight | Gate map, foam look and ground window on "solver has stepped"; log once when it starts |
| W1 | `water_material.wesl:866-889`, `water_common.wesl:431-444` | Inside the window the shading normal ignores the solver's slope and adds the local swell at full weight (Swash: solver slope only, `render/materials/water.wgsl:188`). Bores show in the outline, not in the light; an unbroken swell is lit across the beach | Mix solver slope by map weight, local swell x (1 - weight) |
| W2 | `water_material.wesl:672, 718` | No thin-film cover: dry cells sit at bed + 0 and the opaque water lies on the sand (z-fight / water sheet over the beach). Swash fades by depth, discards dry cells, lifts 0.8 mm (`water.wgsl:130,167,171,323`) | Cover term from map depth |
| M2 | `water_common.wesl:752-790` | `map_sample` never checks the point is inside the chosen level's window: toroidal wrap reads other places; past 6.5 km copies of the lake/river/window tile the far sea every 13.1 km as flat patches | Pick the first level containing the point, weight 0 past the coarsest |
| G1 | `render.rs:886-892`, `shore_ground_window.wesl` | Ground window fade = 1 whenever sand is on, not when sand has been simulated; an uninitialised publish could lift the 72 m square by minus the bed (~4 m); no publish leaves a dry square in a wet beach | Fade 0 until the first sand step is published |

## Should fix

- S6 (WITHDRAWN 2026-12-20): not a bug. `ShoreSettings::read` stores `shore.swell.angle` as an offset (-9 deg,
  `sf_shore/src/tunables.rs:204`), so `swell_for` gives pi/2 - 9 deg = Swash's `PI/2 + swellAngle` (`App.ts:273`); pinned by a test.
- S2 bed fill on its own encoder, submitted before the terrain's height fill of the same frame: flat/stale bed, never
  refilled (`render.rs:1866-1881` vs `gpu_fill.rs:230-237`). Timing-dependent.
- S3 pinned warm-up always discarded (`render.rs:1284` then `1548-1565`); its test only checks the ledger returns.
- S4 / M4 nothing clears map texels an input stops covering: shore off or window moved leaves frozen water (breaks the
  `shore.enabled` A/B).
- S5 shore camera maths ignore the floating origin (`render.rs:898-901, 1201-1218, 2385`, `audio.rs:141`): spray, surf
  listener and moving-window eye 256 m off when the origin cell changes (coast-lab spawn z 132 is past the z 128 cut).
- M3 map-drawn lakes and rivers are perfectly flat (rest share 0 zeroes FFT slopes; flow ripples computed then dropped
  outside `@if(WATER_CURRENT)`, `water_material.wesl:805,856`). Regression from the mesh path.
- W3 Swash's `foam_lift` and shallow chop damping (`water.wgsl:67-82,148,151`) not ported.
- W4 test level breaks Swash's scene contract: rim ~1.15 m deep vs 2.2 m (`contracts.ts:13`), 1:40 beach vs ~1:10, swell
  0.42 m tuned for 2.2 m; side rims cross the surf zone. Judge the port on a level that meets the contract.
- T1 C1/C4 changed the real game with no look: `TERRAIN_SAND_LOOK` default on, every vanilla sand LTEX (and
  `ma_sandstone02`) now draws Swash's procedural sand; ~133 MiB of ground-window and sand maps allocated always.
- Moving window only (not used on coast-lab): strip `write_texture` lands before the copy-shift in the encoder; warm-up
  encoders submitted out of order; foam index lags a frame at random.
- Perf: rest input redraws all levels 512² every frame (`rest.rs:416`); each level shift copies a full layer twice.
- `sg.water` preset change now needs a restart (clipmap tunables became `Restart`).
- `swash` foam style draws no foam outside the window (until F2); falls still draw RayEngine under it
  (`water_material.wesl:1138` lacks the `< 1.5` guard).

## Rule breaks

- Content name in Rust: `terrain_shading.rs:19` matches `"sand"` (sandstone included). Carry the look on `sf.surface`.
- Tunables census up by 111 candidates (sf_audio 21->54, sf_shore 0->14, sf_shore_bevy 0->24, sf_terrain_bevy 31->39,
  sf_water_bevy 18->20): most are layouts missing `// tunables: const`, real ones include `SandSettings` defaults,
  `DAMP_*`/`FRONT_*`, sand map sizes, `FOAM_SWASH_SIZE`, `GROUND_WINDOW_TEXELS`, warm-up `1/60`, block rule copied 5x.
- camera-census: 3 queries without a camera.
- Tests check self-consistency only; none compares with recorded Swash output (`lab/physics/headless.ts` could provide it).

## CI of 04a46d9f (run 50495368307): new failures

- `sf_terrain_bevy tests::shader_param_slots_match_rust`: stale test (layout matches), fix the test.
- `sf_water_bevy` contact foam + current ripples source-text tests: intended edits, but M3 shows the map path lost ripples.
- `mw_exterior_bevy river_lab_rests_as_one_water...`: stale expectation (mesh view hidden by `draw = map`).
- `graphics_page ... picks_apply_live`: `sg.water` now restart-only (above).
- `sf_shore_bevy sand_tests::a_blind_gap_between_lobes...`: not diagnosed.
- Pre-existing: `foam_tunables_bind_live`, `every_lane_tunable_is_registered...` (`water.sea_wind_mps`), `river_labs_panel`.

## Process

The spec planned "one owner look at the end" of ~25 slices, against CONTRIBUTING rule 3 (the owner looks early). Every
blocker above would have shown at the first look after J1/M4/C1.

## Follow-up research

Swash scene contract (for the showcase level) and golden-test plan: `superfargoth/docs/research/swash-contract-and-golden-2026-12-20.md`.

## Root cause of the flat water (2026-12-20, read-only trace)

Plumbing sound (compose every frame, mips rewritten, order right, no double swell). Causes: W2 (no dry/thin cover: a sheet at
sand height over the whole dry square) and W1 (normals from FFT, not the sim slope); no test proves the drawn surface moves.
