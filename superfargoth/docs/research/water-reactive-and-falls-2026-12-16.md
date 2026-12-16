# Water that reacts to the player, and waterfalls (research, 2026-12-16)

Two features, in build order. Everything here was opened in this run. Repos were cloned to a scratch folder: `bevy-fluid` 2bfa8d7, Crest 03cad68, Sierra Water f154e61, bevy_hanabi e5d3279 (0.20.0 plus one unreleased fix, CHANGELOG:6-10), bevy-aqua 98d755f. "Inference" marks my own reasoning. Not repeated, already sourced elsewhere: Crimson Desert (`water-simulation-2026-12-16.md`), iWave and the R2/R3 emitter table (`water-ripples-2026-11-17.md`), RF-5 (`specs/water-river-flow.md`).

---

## A. Water that reacts to the player and objects

### A1. What the sources do

**`bevy_fluid` 2bfa8d7 (MIT, Bevy 0.20.1, wgpu 30; read, not run).** Judged on code only.
- `bevy_fluid_ocean` `Heightfield` (`src/plugin.rs:88-97`) holds a GPU shallow-water solver. Scheme: Kurganov-Petrova central-upwind with MUSCL reconstruction (`shaders/swe.wgsl:229-321`), a two-stage Heun step (entries `update_first`/`update_second`, `swe.wgsl:556-575`), the time step chosen on the GPU (`choose_dt`, `:437`), drain limiter against negative depth (`:457-508`), Manning friction (`:539`), dry cells (`:549`). Unknowns per cell: depth and two flux components.
- Grid: one uniform rectangle (`SweParams.nx/nz/dx`, `src/swe.rs:9-30`). It does not follow a camera. The only `follow_camera` (`plugin.rs:513-530`) snaps the FFT ocean mesh, not the SWE grid. No recentring code exists (I searched `recent|scroll|follow|camera` in `bevy_fluid_ocean/src` and `bevy_fluid_wave/src`).
- Passes: about 15 compute entries (`swe.rs:105-123`), several indirect, plus mass-ledger reductions (`swe.wgsl:664-910`) that exist for its 3D-liquid hand-over.
- Bodies: none inject. The `source` buffer (`swe.wgsl:43`, consumed in `finish`, `:608-662`) is zeroed after use and written only by the 3D liquid coupling. `Body{center,radius}` (`bevy_fluid_wave/src/promotion.rs:28`) only decides where to promote to particles. A body-to-height or body-to-momentum stamp is ours to write.
- Boundaries: `finish` relaxes toward a stored ambient state through a sponge layer (`swe.wgsl:653-659`, `shaders/sponge.wgsl`), a good pattern for "window edge returns to the baked state". Fixed/open sides are in `bevy_fluid_wave/src/swe.rs` (`Boundaries`).
- Cost: no GPU timing for the SWE crates in the repo (grep of `ms|bench` found only the 3D liquid bench, `bevy_fluid/examples/bench.rs`). Not found.
- Verdict (inference): sound solver, the wrong shape for a live window. It is a general-purpose, ledger-heavy solver for coupling to a 3D liquid; for a ripple window we would port ~3 files and write the rest. Portable: `sponge.wgsl` relaxation idea (47 lines), `central_upwind` (`swe.wgsl:303-321`) only if we choose SWE. It needs Bevy default features (`Cargo.toml: bevy = "0.20.1"`), so as a dependency it breaks our shared Bevy; port, never depend.

**Crest (MIT, `LICENSE`) dynamic waves.** Plain wave equation, height and velocity in an RG texture array.
- `Shaders/Resources/UpdateDynWaves.compute`: speed from wavelength `c = sqrt(wavelength*g/2pi)` with wavelength = 2 texels (`:27-34, 65`); clamped by Courant `c <= C*dx/dt` (`:70`); zero where depth <= 0, so shores and solids reflect (`:74-83`); **semi-Lagrangian advection of the whole field by the flow texture** (`:85-87`), which is exactly "window drifting with the current"; 5-point Laplacian (`:97-118`); damping `1 - min(1, damping*dt)` (`:121`); edge feather to 0.95 (`:89-94, 124-128`); optional shallow attenuation (`:130-139`).
- Defaults `SimSettingsWave.cs:35-41`: 60 Hz, damping 0.05, Courant 0.7. Substeps: `LodDataMgrDynWaves.cs:134-137`.
- Injection `DynWavesSphereWaterInteraction.shader:88-140`: a force into the **velocity** channel, up ahead of a moving body and down behind, from the body's signed distance (`SphereSDF` `:98-103`), band-limited falloff `ax/(1+(ax)^6)` (`:88-95`), signs balanced inside vs outside so no net volume. `SphereWaterInteraction.cs:144-160`: the body's velocity **relative to the surface current** drives it, so a body at rest in the water stops acting (the "objects drop out" rule). Several spheres approximate a hull.
- Cost: not stated in the repo.

**Sierra Water `src/wake.js` (MIT per our spec; f154e61).** The same equation for boats, built for a drifting window.
- 384x384 over 22.5 m (5.9 cm texel), 192 over 15 m low (`:41-42`); fixed 1/60 s; RG half-float, two ping-pong targets plus a second RG target carrying a drift offset (`:44-63`).
- Window moves by whole texels (`shift`, `:70, 97, 436`); old waves are kept because the update reads the previous texture at `uv+shift`; old data outside 0.499 of the window is dropped (`:102`).
- Wave equation `velocity = damp*v + c2*flux` (`:158`, damp 0.9855/step, less in shallows), finite-depth face conductance with **harmonic mean depth** and `tanh` (`:140-153`), Courant limit enforced by throwing at `>= 1/sqrt(2)` (`:370-373`), outer rim absorbs (`rim`, `:136, 270`), dry (`h<.03`) zeroes the cell (`:92-93`).
- Sources are zero-sum pressure shapes `(r-1)exp(-r)` (`:77`), so a push adds no water. No GPU timing stated.

**Others read.**
- bevy-aqua 98d755f: no interactive ripples (searched `ripple|interaction|wake|dynamic wave`; only capillary normal detail). Not a source.
- Sea of Thieves, SIGGRAPH 2018 talk (`history.siggraph.org/.../2018-Talks-Ang_The-Technical-Art-of-Sea-of-Thieves.pdf`, section 1.2): shallow splashes on deck use a GPU water simulation after Mei et al. 2007; foam around intersecting objects in a camera-centred window from depth comparisons, blurred with feedback. No numbers.
- Chentanez and Müller 2010 (`matthias-research.github.io/pages/publications/hfFluid.pdf`): wave equation "only works with a vertical velocity field", so no whirlpools or river flow; they use SWE for that. Table 2, GTX 480, 2010: the height-field step of a 128x128 all-absorbing-boundary case is **0.78 ms**; beach 0.75 ms; ocean 128-256 grid 1.28 ms. Also an absorbing layer (PML) for open edges.
- Müller-Fischer GDC 2008 (`archive.org/stream/GDC2008Fischer/...djvu.txt`): explicit wave equation, stability by Courant, `maxOffset = maxSlope*h` clamp, open-edge ghost column, "simulate active and visible regions only (sleeping)". Goal "small fraction of 15 ms"; no solver ms.
- OpenMW draft MR 2641 (compute ripples) lists the same problems (fade near the player, smoother wakes). Seen only through a search summary; not opened.
- Not found: any shipped-game talk giving GPU ms for a wading window. Crimson Desert has no talk (see the earlier note).

### A2. The question: wave equation or shallow water in the window?

**Recommendation: the plain wave equation, on the perturbation only, in a window that drifts with the baked current.** Reasons:

1. **Starts at rest by construction.** The field is the departure from the baked level (zero at rest). A SWE window must reproduce our baked state exactly, and ours does not rest: the network solver "never rests, swings 2-5 mm a step" (`docs/ledger/water.md`, line 9). A SWE window started from it would visibly settle, the very thing Crimson Desert shows after a pause (`water-simulation-2026-12-16.md`). The wave equation cannot.
2. **No seam.** Edge feather and rim absorb to zero (Crest `:89-94`, Sierra `:136`); the SWE needs a relaxation layer onto a state it cannot hold still.
3. **Cost and risk.** One stencil on two channels versus about 15 passes, indirect dispatches and ledgers (bevy_fluid). Both are small at 256x256 (inference); the maintenance gap is large.
4. **Shipped precedent for exactly this job.** Crest (dynamic waves, hulls and spheres), Sierra (kayak and motorboat wakes, finite depth, current), SoT (splash and foam in a window).
5. **The current is already ours.** RF-1/RF-6 bakes it; RF-2 deflects it round static rocks; RF-4 carries foam. A SWE window would recompute what the bake already holds.

What the wave equation does not do (Chentanez 2010): change the horizontal current. The owner's "water parts round obstacles" then becomes: waves reflect and diffract round the obstacle (solid mask, Crest `:79-83`), a bow wave and a Kelvin-like wake appear from a moving body, foam and the existing RF-2 deflection handle the rest. A swimmer or log does not bend the current. FL-7's owner rule ("a wader never changes the flow") agrees. **Upgrade if the owner's look wants real parting:** make the window linearised shallow water (add `u',v'` perturbation channels, same 5-point stencil, about 1.5x ALU), still zero at rest. Only then consider KP07; never first.

### A3. Recommended build

Slices, each commit-sized; the first is visible alone.

1. **A-1 grid (`sf_water_bevy`).** 256x256 at 0.125 m = 32 m (High; 128 at 0.25 Medium), RG16F `(height, velocity)` ping-pong, fixed 60 Hz, cap 3 substeps per frame (R2 numbers, `water-ripples` "Recommendation"; Crest default frequency `SimSettingsWave.cs:35`). Update per Crest `UpdateDynWaves.compute:97-128` rewritten in WGSL/WESL; depth-dependent speed instead of Crest's wavelength-only speed: `c^2 = (g/k)*tanh(k*h_face)` with `k` a tunable representative wavenumber, `h_face` the harmonic mean of both sides (Sierra `wake.js:140-153`, `370-373`), clamp `c <= 0.7*dx/dt` (Crest `:70`, Courant 0.7 `SimSettingsWave.cs:39`). Damping 0.05/s (Crest). Test: still water stays zero; one bump's volume stays 0 (zero-sum stamp); a wave never exceeds the Courant limit; no NaN; 1 m/s drift moves a ring 1 m in 1 s (RF-5 test).
2. **A-2 window motion.** Move by whole texels with the camera/player (Sierra `:70, 97, 436`), world-anchored so floating-origin shifts do not slide ripples. Advect by the baked current per texel each step, semi-Lagrangian (Crest `:85-87`). Risk (inference): bilinear advection diffuses; at 2.4 m/s and 1/60 s a step moves 0.3 texel. Use a cubic or MacCormack read on the advect only if rings blur visibly; Sierra's drift-texture route (`:63, 294`) is the alternative.
3. **A-3 bodies.** One `WaterDisturbances` list (R3). Per body: radius, velocity **relative to the local current** (Crest `SphereWaterInteraction.cs:144-160`), written as a force into the velocity channel with Crest's signed-distance falloff and inside/outside balance (`DynWavesSphereWaterInteraction.shader:88-140`). Zero-sum pressure shapes for hulls (Sierra `:77`). A body whose relative speed is under a threshold for `settle_s` stops writing: this is "drops out once settled". Stamp along the segment from last tick when speed*dt exceeds a texel.
4. **A-4 obstacles and shores.** A solid mask (static from the baked data, dynamic from the same list): height and velocity forced to zero (Crest `:79-83`). Rim absorb over the outer 8 m (Sierra `:136`; Crest feather `:89-94`).
5. **A-5 sleep.** Skip the pass when no body is active and the max amplitude is under epsilon (Müller 2008 "sleeping"; R2 spec).
6. **A-6 coupling.** Normals first (R2 "Coupling to our water"); foam seed from `|grad h|` into FO-2/RF-4; displacement later.

**Parameters and their sources:** grid, rate, substeps (R2 research); Courant 0.7, damping 0.05, falloff constants 1.67/1.43 (Crest, `Guess` for us until looked at); `k`, `settle_s`, rim width: `Guess`, to declare in `tunables.md`. Port sources, all MIT: Crest compute and sphere shader (file:line above), Sierra `wake.js` (read, port the idea; its constants fit one boat). No GPL-2.0-only or AGPL source used.

**Expected cost:** wave equation at 256x256 about 0.02-0.05 ms on the 4060 (inference, from R2's iWave 0.02-0.04 ms estimate with a smaller stencil); comparable height-field steps measured: 0.78 ms for a 128x128 SWE on a GTX 480 (Chentanez 2010, Table 2), 0.29 ms for three 13x13-kernel cascades with 8 bodies (bevy_elements PR 4, from the older research note, not re-opened). Measure ours with `perf ab` and log it in `docs/ledger/perf.md`.

---

## B. Waterfalls: mesh plus Hanabi spray

### B1. What the sources do

- **Crimson Desert:** falls are effects; the simulation ends at the lip and starts again below (earlier note, [08:50]).
- **Horizon Forbidden West:** waterfall impacts are a library of localised 2D water effects simulated in Houdini, placed procedurally and retouched by artists (Malan, SIGGRAPH 2022 slides 31-32, text extracted from the PDF). Regret: too few triangles, foam per vertex undersamples (slide 34). The fall body itself is not covered ("unfortunately we aren't going to be able to cover them", slide 2).
- **Sea of Thieves:** for waterfalls and streams the camera depth buffer is projected into the shallow-water texture space, so a character intersecting a fall occludes the stream and a character in a stream gets foam at the feet (talk section 1.2, link above).
- **Chentanez and Müller 2010:** a height field cannot hold waterfalls; they detect them and turn the water into spray, splash and foam particles (abstract; criteria around the "falling" test; bevy_fluid_wave keeps the same four indicators, `promotion.rs:34-39`). Supports "mesh for the sheet, particles for the breakup".
- **Community practice (not shipped-game sources):** an Unreal forum answer splits a fall into a vertical, slightly irregular mesh with a downward-flow material, a Niagara system at the base for splash and mist, and a foam material on the pool (`forums.unrealengine.com/t/creation-waterfall/2702803`, a user answer, not Epic). Search snippets only, not opened: Unity tutorials with a scrolling mask and hard alpha cut for breakup.
- **Open code:** Godot waterfall shader `CaptainProton42/GodotWaterfallShader` (MIT): a unit cube with depth-camera masking; not usable as a sheet generator. Not found: an open-source sheet-along-arc generator with strand breakup, in Bevy or any engine. I searched GitHub for waterfall shader/mist/curtain/spline in Godot, Unity and Bevy.
- **Not found:** a talk or paper on how strand breakup scales with fall height, and mist lighting for a shipped fall. The breakup law below is inference.

### B2. bevy_hanabi (checked in the repo and upstream)

- The repo already declares `bevy_hanabi = "=0.20.0", default-features = false` at `Cargo.toml:81`, no crate uses it (`grep hanabi **/Cargo.toml`). Needs feature `3d` (comment `Cargo.toml:77-79`). Hanabi's CHANGELOG `[0.20.0] 2026-11-01`: "compatible with Bevy 0.20", wgpu 30, MSRV 1.97.1 (`CHANGELOG.md:12-35`); our toolchain is 1.98.1 (`rust-toolchain.toml`). Its own Bevy features are only `bevy_core_pipeline, bevy_render, bevy_asset, bevy_log` (`Cargo.toml:75-86` of hanabi), so the shared Bevy should not change (check with `tools/bevy_variants.sh`). MIT or Apache-2.0.
- Fits spray: position `SetPositionBoxModifier` (new in 0.20; `modifier/position.rs:363`) for a thin box along the lip, `SetPositionCone3dModifier` (`:253`) at the foot; velocity `SetVelocitySphere` (`velocity.rs:113`); gravity `AccelModifier` (`accel.rs:36`); `LinearDragModifier` (`force.rs:250`); size/colour over lifetime (`output.rs:403, 279`); texture + flipbook (`output.rs:69, 752`); orient along velocity for streaks (`output.rs:455-551`); `KillAabbModifier` (`kill.rs:112`); `KillFrustumModifier` (`kill.rs:201`).
- Runtime control: spawner settings are overridable per instance (`EffectSpawner.settings`, `spawn.rs:646-649`), so lip and foot rates can follow the simulated flow, width and drop. Same-effect instances are batched in 0.20 (`CHANGELOG.md:40-44`), so one asset per kind and many falls is the cheap shape.
- Gaps (README feature list, `README.md` "Collision": plane/cube/sphere/**depth buffer** unchecked): no collision and no soft particles. I found no depth read in `render/vfx_render.wesl` (searched `depth|fog|prepass`). Mist will cut hard into terrain and the pool unless we kill by height (`KillAabb` at the pool level) and fade near the ground by our own modifier (inference).
- **Lighting of mist:** hanabi ships a custom render modifier example with Lambertian lighting from a directional light (`examples/demo/puffs.rs:23-60, 225`). Mist can be lit by the same pattern: sun colour times a wrap term plus sky ambient, from our sky state (inference; no shipped-game source found).
- No performance numbers in the repo (searched README, docs, CHANGELOG). Cost unknown until measured.

### B3. Recommended build

Spec text for the sheet already exists (FL-6b, `specs/water-bodies.md:213-217`); RF-6 puts spray and mist on hanabi (`specs/water-river-flow.md:176-180`). The steps:

1. **B-1 hanabi in, one smoke effect.** Use `bevy_hanabi` with feature `3d` through the shared Bevy (no new Bevy features), a plugin in `sf_water_bevy`, one `EffectAsset` "fall mist". Check: `cargo_turn` test of the effect asset building (naga compile in hanabi's own `shader_contract_tests.rs`), `bevy_variants.sh` unchanged, hakari. This is also the first use of the ROADMAP's "particles on hanabi" item; tell that session's owner.
2. **B-2 the sheet (FL-6a/6b as written).** Mesh from lip to foot: horizontal lip speed `v0` from the baked flow, arc `x = v0 t, y = -g t^2/2`, vertical speed at the foot `sqrt(v0^2 + 2 g h)` (physics, not a game source). Where the arc hits terrain, hug the slope `offset_m` above it. UV along the arc length, flow-mapped scroll at the local speed with FL-2's two-phase texture (RF-3 contrast fix reused). **Breakup with height (inference):** thickness falls as 1/speed (continuity); mask alpha with a noise threshold that rises with `h/h_break`, edge-first, so strands and holes appear on the way down, then the curtain ends in spray. `h_break`, strand count per metre: tunables, `Guess`, set by look. Water source level, width and discharge from the RF-6 network at the lip.
3. **B-3 spray and mist (hanabi).** Emitters per fall, all driven from the same numbers: (a) lip: thin box, low rate, small fast droplets thrown forward; (b) sheet: a few boxes along the arc, rate rising with breakup; (c) foot: cone upward plus a wide ground-hugging ring, large soft cards, long life, slow, drag, drift with wind; rate and size from `Q`, width and `h`. Lit by the custom modifier above. Kill below pool level with `KillAabb`. Particle budget per fall and number of lit falls: tunables.
4. **B-4 plunge pool.** Foam disc on the receiving water through FO-2's foam field (the foot is a source in RF-4) and a ripple source into A's window while the player is near; Sea of Thieves' depth projection for a character crossing the sheet is an optional later step (talk section 1.2).
5. **LOD.** Full (sheet, three emitters, lighting) for the nearest `max_full` falls inside `far_m`; beyond: sheet only, no particles, then a fixed foot-foam disc; hanabi `SimulationCondition` whenVisible and `KillFrustum` for off-screen; simulation space Global (`lib.rs:494-505`) so spray detaches from a moving emitter.
6. **Not taken:** a 3D liquid for falls (owner: "extremely expensive"; HFW and Crimson Desert both use effects). Particle-based falls from the height-field (Chentanez 2010) need a particle fluid we do not have.

**Port sources (licences):** hanabi (MIT or Apache-2.0) used as a dependency, its `puffs.rs` pattern for lighting; Sierra `src/aerated-dive.js` and the Godot waterfall shader were not read for this and are not recommended. Nothing GPL-2.0-only or AGPL.

**Tests:** headless: fall detection and arc sanity per FL-6 (monotone downward, ends at the foot level +- 1 cm, no NaN); emitter rate is a pure function of `Q,w,h` (exact test); spawner settings override takes effect (`EffectSpawner.settings`); asset build and naga compile. Owner look: one scene with a fall, a toggle for spray/mist, fixed hour and camera; registered in `visual-checks/terrain-water.md`.

**Expected cost:** unknown for hanabi on our hardware (no source); sheet is one mesh and one scrolling material (FL-6 budgets); particles scale linearly in count, so start at a few thousand per lit fall and measure with `perf ab`.

---

## Open points and risks

- A: the plain wave equation cannot bend the current; if the owner wants visible parting by a swimmer, the upgrade is a linearised shallow-water window (A2). Advection blur in fast current is unmeasured.
- A: no measured GPU ms for a wading window found for shipped games; our figure is an estimate until `perf ab`.
- B: hanabi lacks depth collision and soft particles; mist edge quality is a risk. No source for breakup vs height or for mist lighting in shipped games.
- B: first hanabi use touches the shared build (manifests, hakari); batch with the owner's "crates" pass.
