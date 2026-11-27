# Underwater: camera medium, waterline, surface from below, lens droplets, caustics, shafts (M6 U-slices)

Status: U1 camera medium and U3 post (fully submerged) built (commit `86f4d9fb`); U4a-d, U2, W-LENS specced
2026-11-26, built 2026-11-28; U5 caustics specced 2026-11-28 (research `superfargoth/docs/research/underwater-caustics-2026-11-28.md`);
U6 shafts specced 2026-11-28 (research `superfargoth/docs/research/underwater-shafts-2026-11-28.md`). Parent spec: [water.md](water.md) (optics, water pass, budgets). As-built history:
[water-underwater-as-built-archive.md](water-underwater-as-built-archive.md).
Research: `superfargoth/docs/research/water-line-2026-11-26.md` (waterline cause, Crest read, slices; owner answers §8).
Ledger: `docs/ledger/water.md` (U1, WA-10 diag, WATERLINE-RESEARCH lines). Wiki: `docs/wiki/engine/terrain-and-water.md`.
Crates: `sf_water` (Bevy-free: `medium`, `underwater`, `waterline`, `lens`, new `caustics`, `shafts`), `sf_water_bevy` (`medium.rs`,
`render.rs`, `lens.rs`, new `caustics.rs`, `shafts.rs`; shaders `water_underwater`, `water_common`, `water_material`, `water_lens`, new
`water_caustics`, `water_shafts`); game: tunable bindings only.

<!-- agent-summary -->
> **Agent summary (2026-11-26).** The camera medium is per view (U1); the post fogs a fully submerged view (U3). The
> waterline work makes it per pixel: a near-plane height grid from the drawn cascades (U4a), fog only below the line over
> min(scene, surface exit) from unfogged colour (U4b), a bright thin meniscus film with refraction above the line (U4c),
> the post's band driven by the sea's wave height (U4d), the surface seen from below with Snell's window and TIR (U2),
> lens droplets for ~4 s after the camera surfaces (W-LENS). Same rule in first and third person (the camera's near plane).
> Caustics (U5, 2026-11-28): the sun refracted through the live finest cascade onto a few depth planes each frame (area
> ratio, no bake), multiplied onto receivers in the water material (from above) and the underwater post (from below).
> Shafts (U6, High+): a water-owned froxel volume under the surface (sun × CSM × the same caustic planes, HG phase),
> read by the post in place of its flat sun term.
> Read next: "Canonical technique", then your slice's section, "Tunables", "Performance".
<!-- /agent-summary -->

## Goal

When the lens crosses the water, the frame splits along the drawn, displaced surface: fogged water below, air with its
sky above, a thin bright film on the line; no frame-wide flip, no dead zone, no line that disagrees with the waves. From
below, Snell's window and TIR; coming out, droplets that run down and clear. Owner answers (2026-11-26, research §8):
bright thin film + slight refraction just above the line; droplets yes, ~4 s on exit, downward streaks, default on,
switchable; same effect in first and third person (one near-plane rule).

## Design (moved from water.md "Underwater", 2026-11-26)

- **Camera medium** per frame: the query at the near plane's four corners and centre. All below →
  underwater; mixed → split; all above → above. Hysteresis 1 cm.
- **Medium**: the body's optics. Below the surface, in-scatter and transmittance follow the same
  formula as depth colour, with light attenuated by depth below the surface. **Shafts** (High+, replaced
  2026-11-28 by "U6: froxel shafts"): was froxels below a water-level clipmap's surface (no clipmap exists) with
  cascade-normal shafts in the atmosphere's volume; now a water-owned froxel volume under the camera body's drawn
  surface, the sun × CSM × U5's caustic ratio, read by the post. **Low/Medium**: an analytic full-screen
  pass (homogeneous medium, distance from the depth buffer).
- **Surface from below**: the water material's back face: total internal reflection outside Snell's
  window (reflect the underwater colour/fog), refraction of the sky and scene inside it.
- **Waterline split**: in the underwater post, a per-pixel test of the near-plane point against the
  displaced surface (cascades sampled at that XZ) picks above/below, with a thin meniscus band (Crest's
  approach). No hard horizontal cut when waves cross the lens.
- **Caustics** (replaced 2026-11-28 by "U5: caustics" below; research `underwater-caustics-2026-11-28.md`): was a
  baked 32 × 256² atlas ("photon splatting; Guardado 2004", a wrong attribution: Guardado ray-traces in real time)
  added by the surface hook with × CSM × cloud shadow. Now: real-time area ratio from the live finest cascade, no
  bake step, applied in the water material and the underwater post, × CSM × the sun's direct share.
- **Exposure and cues**: no special exposure; the cue list gets `underwater` (the audio system applies a
  low-pass), `surface_break` on crossings.
- **Plan (2026-11-17, owner go; research `superfargoth/docs/research/underwater-2026-11-17.md`):** Crest's design in our
  own passes. *Reuse check:* Bevy 0.20 has no underwater; `FullscreenMaterial` has no depth input, `VolumetricFog`/`FogVolume`
  can't model a displaced infinite ocean, `DistanceFog` is per material; no crate does underwater (Crest 4 and Abyssal Garden,
  MIT, are references only). Changes to the design above: (a) sky, aerial perspective and the `sf_atmos` composite run after
  the water by depth, so they are **gated off** pixels whose ray starts underwater (a uniform when fully under, the waterline
  mask when split), or the view is fogged twice; (b) the back face samples the sky itself (the sky pass skips water depth);
  (c) **caustics are applied from depth** in the snapshot copy and the underwater post, not by a hook in every material
  (U5 revision: the water material, not the snapshot copy, which knows no water level);
  (d) froxel shafts are an additive in-scatter gain on the atmosphere froxel volume (spectral extinction stays analytic)
  (U6 revision: an own spectral volume in `sf_water_bevy`; the atmosphere's crate is untouched but for the optional U6d).
  Medium colour = the body's own region optics (`WaterLook`), so the swamp is murky and the open sea clear, no extra preset.
  The meniscus line is wanted (owner: "a midline"). Slices, one deliverable each: U1 camera medium (CPU, cues), U2 surface
  from below (Snell + TIR, `--off waterbelow`), U3 underwater post fully submerged (`--off underwater`), U4 waterline mask +
  meniscus (`water.waterline`), U5 caustics raster + apply, no bake (`--off caustics`), U6 froxel shafts High+ (`--off watershafts`).
  Deferred: lens droplets, bubbles/snow particles, fog on translucents underwater, swim physics.
- **Reference for the look (owner 2026-11-15):** [Abyssal Garden](https://github.com/Noniv/abyssal-garden)
  (MIT, one WebGPU HTML file, all procedural): shafts through a moving surface, caustics on the floor, kelp swaying
  in a current with sparkle specks, drifting particles and bubbles, fish schools and mantas, a generated underwater
  soundscape, swim collision that glides along rock, and Low/Medium/High tiers. Mine it for ideas and constants when
  3.6 starts (MIT code can be ported with a notice); calibrate against our own measurements.


The "Waterline split" bullet and the Plan's U2/U4 items above are made precise by the sections below (U4 splits into
U4a-d); lens droplets leave the deferred list as W-LENS (owner 2026-11-26).

## Canonical technique (waterline)

Crest, HDRP and the custom-pass fixes for UE5 converge (research §4.7):
1. Per pixel, decide whether the view ray **starts in water**: displaced height `h(xz)` at the pixel's near-plane point
   `P0` against `P0.y` (Crest rasterises the displaced mesh into a mask; ours: a near-plane height grid from the cascades
   the water vertex shader uses).
2. Keep `s = P0.y - h` (m); `d_px = s / |∇s|` is the signed pixel distance to the line (anti-aliased edge, exact band
   width; Crest keeps the sign and probes 3 neighbour pixels). Jitter moves it sub-pixel, smoothly.
3. Fog only `s < 0` pixels, over `min(scene distance, surface exit)`; sky, aerial perspective and the composite must
   not also fog them.
4. Meniscus: a band `|d_px| < w` (Crest 3 px), shaded and refracted.
5. Cheap path: near plane deeper than the maximum displacement → no per-pixel test (Crest `_FULL_SCREEN_EFFECT`);
   higher → nothing. The horizon fill Crest needs (far-plane quad) is moot for a near-plane test.

## Reuse check (Bevy 0.20 first, then crates, then ours)

- **Bevy 0.20.** `FullscreenMaterial` (`bevy_core_pipeline/src/fullscreen_material.rs`) binds only its uniform and the
  source colour: no depth, no extra texture, so neither the fog nor the lens pass's waterline mask fit. `bevy_post_process`
  (bloom, DoF, motion blur, auto exposure, effect stack in Core3d `PostProcess`) has nothing for droplets or waterline;
  `effect_stack/lens_distortion.rs` is the lens pass's template. `SkyOccluded` (vendored `bevy_pbr/src/atmosphere/mod.rs:224`)
  is per view only; `VolumetricFog`/`FogVolume` can't model a displaced infinite ocean. `ViewTarget::post_process_write`
  gives the source/destination flip the Split post and the lens pass use.
- **Crates.** `bevy_water` (0.17/0.18), `bevy-aqua 0.1` (0.19), `bevy_vfx_bag` (0.9/0.10): no waterline (research §3).
- **Ours.** Extend the U3 pass and the water material; Crest (MIT, `ff0602f0`) read as reference only.

## Industry comparison

| Aspect | Crest (MIT) | Unity HDRP Water | UE5 Water plugin | Ours | Verdict |
|---|---|---|---|---|---|
| Per-pixel "starts in water" | mesh mask R16F + horizon quad | `IsUnderwater` buffer | none: per-view post volume | analytic near-plane grid (U4a) | match (finer) |
| Fog distance | min(scene, ocean depth) | analytic / volumetric | volume | min(scene, plane exit) (U4b) | match |
| Sky / composite gating | by the mask | internal | none ("half in, half out" pops) | overwrite from the unfogged snapshot (U4b) | match (MSAA: small residual) |
| Meniscus | 3 px dark rim (x0.9 per tap) | "a boundary" | none | bright film + refraction (U4c) | match, owner look |
| Cheap path | `_FULL_SCREEN_EFFECT` | - | - | band from Hs (U4d) | match |
| Surface from below | TIR in the surface shader | yes | back face | Snell + TIR (U2) | match |

Sea of Thieves: no public source on the waterline (SIGGRAPH 2018 text covers FFT and foam). Lens droplets: wetness +
procedural drops with trails is the common form (Fluid Frenzy wet lens, Tatarchuk 2006 rain on glass); W-LENS matches.
UE5 is the anti-example. Gaps left: interiors read Above (pools not in the CPU query), no SSR of the underwater scene
under TIR (Crest has none either).

## Data flow today

1. `mw_environment_bevy/src/water.rs:219` `medium` → `WaterMediums::update` (`sf_water_bevy/src/medium.rs:274`): near-plane
   corners from the projection (NDC z = 1, reverse Z; near 0.1 m, all five points within ~0.14 m of the eye).
2. `sf_water/src/medium.rs:135` `CameraMedium::update`: all below → `Under`, all above → `Above`, else `Split`
   (`water.medium.hysteresis_m`, `sf_water_bevy/src/medium.rs:51`); cues at `sf_water/src/medium.rs:84`.
3. CPU height = cascade 0 + shore waves (`sf_water/src/query.rs:323-345`); the GPU displaces every cascade
   (`water_common.wesl:577` `displaced`, from `water_material.wesl:73`).
4. `post_on` (`sf_water_bevy/src/medium.rs:213-214`) only for `Under`: `Split` draws nothing; `extract` (`medium.rs:320`)
   inserts `UnderwaterUniform` + `SkyOccluded`, so sky, aerial perspective (vendored `atmosphere/node.rs:236-254`) and the
   composite (`sf_atmos_bevy/src/render.rs:1207-1213`) skip the whole view.
5. The post (`render.rs:382-384`, `PassStage::Medium` `sf_render_order_bevy/src/passes.rs:46`: after the composite,
   before transparent) fogs every pixel over the lens-to-depth distance (`water_underwater.wesl` `view_distance`).
6. From below the water material only flips the normal (`water_material.wesl:318`; cull off, `material.rs:231`).

## Frame after U4a-d, U2, W-LENS

CPU: medium + cues (U1) → waterline drive (U4d: off / waterline / deep) → lens wetness (W-LENS). Render, per water
camera: water draw (U2 back faces) → composite (unchanged) → `PassStage::Medium`: waterline grid compute (U4a, waterline
mode only) → underwater post (Split path: per-pixel; deep path: today's blend) → transparent → DLSS → `PostProcess`:
lens pass before bloom (W-LENS, only while wet) → tonemapping.

## U4a: waterline in the post (`Split` draws)

- **Grid.** A compute dispatch in the underwater node, before the post's draw, writes `WaterlineGrid`: an R16Float
  texture `grid_w × grid_h` (`grid_w` = `water.waterline.grid`, `grid_h` = ceil(grid_w / aspect)); texel `(i, j)` ↔ NDC
  `-1 + 2·i/(w-1)` (edges inclusive, so bilinear covers the screen). Per texel: `P0` = `world_from_clip · (ndc, 1)` with
  the frame's jittered view (it matches the depth buffer); invert the horizontal displacement by fixed-point steps
  `x0 ← P0.xz - D(x0).xz` (`water.waterline.iterations`, as `sf_water/src/twin.rs:386` on the CPU), then `h` = the
  displaced height at `x0` plus the shore-wave offset. New WESL `surface_at(params, x0, camera)` in `water_common.wesl`
  returns exactly what `water_material.wesl:66-73` computes (shore scales, bed slope, `shore_wave_offset`, `displaced`);
  the vertex shader calls it too, so the drawn surface and the grid cannot drift. The texel stores `s = P0.y - h`, not
  `h`: `P0.y` is linear across the near plane, so bilinear `s` is exact up to the surface's curvature (< 0.03 mm at 3 mm
  spacing, against ~0.12 mm per pixel on the 0.1 m near plane), and half floats are most precise near the line (s ≈ 0).
- **Body.** The post binds its own copy of the camera body's `WaterParams` (`params`, `sf_water_bevy/src/lib.rs:988`; the
  body `body_look` picks) and the shared cascades, sampler, shore field, bed. Flat bodies skip the dispatch (`h` = level).
- **Post.** Per pixel: `s` (grid, bilinear), `d_px = s / max(length(vec2(dpdx(s), dpdy(s))), ε)`
  (derivatives before any branch), `under = saturate(0.5 - d_px)` (1 px ramp). The fog of U3 is weighted by `under`
  (dual-source: in-scatter × under, transmittance `mix(1, T, under)`).
- **Drive.** `post_on` is true for `Split` and `Under`; `SkyOccluded` only for `Under`. U4d refines this with the band.
- **Switch.** `water.waterline` (FeatureSwitch "Waterline", `Effect::Skips`, `Cost::Gpu("water_underwater")`); off =
  today's per-view rule (`Split` draws nothing).
- **Scene.** `wa-waterline` in `bevyrrowind/scenes.ron` (Seyda Neen dock end, camera ~0.1 m above the water, noon, WA-11).
- **Test.** `sf_water::waterline::waterline_s(P0, height_fn)` and `grid_ndc(i, w)`, exact: flat surface (`s` = y − level);
  a camera pitched 30° and rolled 20° over flat water (rows above/below the analytic line); a sine wave across the lens
  (sign changes where `sin` crosses); all above, all below; grid edges at NDC ±1. Shader test: the post and
  `water_material.wesl` both call `surface_at`, the grid layout matches its Rust side; medium test: `post_on` in `Split`.
- **As built:** [water-underwater-as-built-archive.md](water-underwater-as-built-archive.md) "U4a: waterline in the post (`Split` draws)"; current truth in the wiki.

## U4b: no double fog, plane exit distance

- **Exit.** Fog distance `d = min(d_scene, t_exit)`, `t_exit = (h - P0.y) / dir.y` when `dir.y > ε` and `s < 0`, else ∞
  (`h - P0.y = -s` from the grid: the exit plane is the local surface). Covers rays with no surface depth (skirt, mesh-body edges,
  gate off). In `Split` and `Under`.
- **Source.** In `Split` on a non-MSAA target the post becomes a replace pass (`post_process_write`, source →
  destination): a below-line pixel whose snapshot depth (`PassStage::Snapshot`, opaque only) equals the live depth (no
  water in front) is fogged from the **snapshot colour** (before the composite: no air fog on a water path); where the
  water is in front (surface seen from below) it uses the live colour (the composite fogged only the eye-to-surface
  path, metres of air). Output `mix(live, fogged, under)`. Snapshot absent (gate off) → live colour.
- **MSAA views** (the Low preset) keep the blend path: the residual is the composite's air fog over the water segment.
- **Deep `Under`** keeps `SkyOccluded` and the blend path (exact there). The `sf_atmos` composite and Bevy's sky are not
  edited (another lane).
- **Test.** `sf_water::underwater::fog_distance(scene_d, s, h, P0, dir)` and `below_source(live_depth, snap_depth)`,
  exact: upward ray from 1 m below, plane exit at 1/dir.y m; downward ray → scene distance; sky (∞) looking up → exit;
  sky looking down → ∞ (medium colour); equal depths → snapshot, water nearer → live.
- **As built:** [water-underwater-as-built-archive.md](water-underwater-as-built-archive.md) "U4b: no double fog, plane exit distance"; current truth in the wiki.

## U4c: meniscus band

- **Film** (owner: bright thin film). `f = (1 - smoothstep(0, meniscus_px, |d_px|)) × film_strength`; film radiance =
  (ambient + sun at the surface, the U3 uniform) × exposure × `mix(1, medium albedo, film_tint)`; colour
  `mix(c, film, f)`, after the fog.
- **Refraction above the line** (owner: slight). For `0 < d_px < refract_band_px` the source is sampled at
  `uv - n̂ · refract_px · (1 - d_px / refract_band_px)²` (`n̂` = the screen direction of `∇s`, toward the line): the film
  magnifies the strip just above it. Needs the source read, so replace path only (non-MSAA); `refract_px` 0 on
  Low/Medium (`sg.water`) to stay in budget.
- **Test.** `sf_water::waterline::meniscus_weight(d_px, w, strength)` and `refract_offset(d_px, band, px)`, exact at
  `d_px` = 0, ±w/2, ±w, beyond; offset 0 below the line and at `band`, `px` at 0+.
- **As built:** [water-underwater-as-built-archive.md](water-underwater-as-built-archive.md) "U4c: meniscus band"; current truth in the wiki.

## U4d: CPU/GPU agreement, band from the wave height

- **Band.** `band = crest_hs × Hs + shore_amp + margin_m`: `Hs = 4·√(Σ_c variance_c) × WaveTerms.amplitude` from the
  generated cascades (`sf_water/src/spectrum.rs:391` `realized_variance`, recomputed when the sea wind regenerates the
  spectrum), `shore_amp` the shore waves' offshore amplitude. Flat bodies: Hs = 0, band = margin.
- **Drive** (pure `sf_water::waterline::drive(gap_lo, gap_hi, band) -> {Off, Waterline, Deep}`; gaps = lowest and
  highest near-plane point minus the CPU height): `gap_lo > band` → Off (no post); `gap_hi < -band` → Deep (U3 blend +
  `SkyOccluded`); else Waterline (grid + per-pixel, no `SkyOccluded`). So the post also runs where the CPU says
  `Above`/`Under` but chop it does not model crosses the lens. `MediumState` and its cues keep their duties (audio
  low-pass, optics, `surface_break`); the GPU test is the truth for the picture.
- **Test.** `drive` exact for the three cases and both band edges; `Hs` of a single-mode synthetic spectrum = 4·√m0;
  band of a flat body = margin.
- **As built:** [water-underwater-as-built-archive.md](water-underwater-as-built-archive.md) "U4d: CPU/GPU agreement, band from the wave height"; current truth in the wiki.

## U2: surface seen from below (Snell window, TIR)

- In `water_material.wesl`'s `!is_front` branch (`:318`): `N_b` = the flipped normal (into the water), `I` = view ray
  (upward); `t = refract(I, N_b, 1.333)`; critical angle asin(1/1.333) = 48.6°. Exact unpolarised dielectric Fresnel `R`
  from the water side (cos_i, cos_t), `R = 1` under TIR.
- Transmitted `(1 - R)`: air-side radiance along `t`: the snapshot refracted in screen space (as the front face does)
  where its depth is behind the surface (docks, hulls above water), else the environment map / reflection probe along
  `t` (the sky pass skips water depth: Plan (b)).
- Reflected `R`: the medium's radiance at infinity (the post's in-scatter with `T = 0`, WESL twin of
  `sf_water::underwater_colour`, shared in `water_common.wesl`). Foam stays; SSPR and sun glitter are skipped.
- Output is radiance at the surface; the post fogs it by the eye-to-surface distance (U3/U4b).
- Switch `water.below` (`--off waterbelow`; off = today's flipped-normal front shading).
- **Test.** `sf_water::underwater::snell(cos_i)` exact: normal incidence `R` = ((1.333-1)/(2.333))² = 0.0204, transmitted
  straight up; 48.5° transmits, 48.7° TIR (`R` = 1); `R` continuous and rising to 1 at the critical angle.
- **As built:** [water-underwater-as-built-archive.md](water-underwater-as-built-archive.md) "U2: surface seen from below (Snell window, TIR)"; current truth in the wiki.

## W-LENS: lens droplets after surfacing

- **State** (`sf_water::lens::LensWetness`, Bevy-free; `WaterLens` component on each `WaterCamera`, updated after the
  medium from its cues): under water `wet = 0`, `under_s += dt`; on `underwater: Some(false)` `wet = clamp(under_s /
  full_after_s, min_wet, 1)`, `under_s = 0`; above, `wet -= dt / duration_s` to 0 (owner: ~4 s). First and third person
  alike (the camera's cue).
- **Pass** (own node in `sf_water_bevy`, `water_lens.wesl`): Core3d `PostProcess` before `bloom` (after DLSS: output
  resolution, unjittered, so DLSS never sees the drops; HDR, so refracted highlights bloom); `post_process_write`.
  Extracted only while `wet > 0` and the switch is on. Procedural hashed cells (`density` across the screen height,
  aspect-correct): static beads plus running drops that slide down at `trail_speed` with a bead trail above them
  (owner: downward streaks); a cell's drop lives while its hash > 1 − wet, so drops clear one by one; hemisphere height
  → normal; colour = source at `uv + normal.xy × refract` with a 4-tap blur of `blur` inside drops; time from globals.
  While the view is in Waterline mode the drops are masked to `s > 0` (the grid holds `s` per NDC, readable at
  any resolution). `FullscreenMaterial` doesn't fit (no extra bindings).
- **Switch** `water.lens` (FeatureSwitch "Lens droplets", `Cost::Gpu("water_lens")`, `Scope::Player`, default on).
  Options row "Lens droplets" (on/off, graphics page) once tunables.md open question 1 allows per-feature rows;
  until then the feature switch and console.
- **Test.** `LensWetness` exact: 2 s under then out → 1.0; 0.1 s dip → `min_wet`; linear to 0 at `duration_s`; going
  under clears; switch off → never wet.
- **As built:** [water-underwater-as-built-archive.md](water-underwater-as-built-archive.md) "W-LENS: lens droplets after surfacing"; current truth in the wiki.

## U5: caustics

Research and sources: `superfargoth/docs/research/underwater-caustics-2026-11-28.md` (rule 0: nothing in Bevy 0.20 or on
crates.io; Crest 4 apply read, Wallace's area ratio adopted, Guardado re-read). Industry gap UC1 (`industry-audit.md`).
Reviewed against the code (U5-V, 2026-11-28): lookup signs, frame guard, sun share, CSM call, post bindings fixed below.

- **Source.** The finest drawn cascade `f = cascades − 1`, its own grid: High/Ultra `f = 3`, the 4 m tile at 256²
  (`DEFAULT_CASCADES` 256/64/16/4 m, `sf_water/src/spectrum.rs:218`), Medium `f = 2`, the 16 m tile at 128² (3 cascades:
  the shortest dropped, `sf_water_bevy/src/lib.rs:155, 179`), Low off. `L` its period, `N` its grid; texel `(i, j)` ↔
  tile point `x0 = (i, j)·L/N`, render-space `x0 − phase_f` with `phase_f = cascade_phase(water, f)`
  (`water_common.wesl:567`: `cascade_uv = fract((phase + xz) / size)`; `phase23.zw` on High, `.xy` on Medium).
  Displacement `D` (dx, η, dz; `water_common.wesl:593`) and slopes from layer `f` of the cascade arrays (`textureLoad`, no
  filtering). Normal as the material builds it (`water_material.wesl:360`): `n = normalize(-s.x / max(1 + s.z, 0.2), 1,
  -s.y / max(1 + s.w, 0.2))`.
- **Refraction.** `ℓ` = unit direction toward the sun, `ℓ.y > 0`; `t = refract(-ℓ, n, 1/n_w)` (n_w = `WATER_IOR` 1.333);
  flat `t0 = refract(-ℓ, up, 1/n_w)`. Plane `k` at depth `z_k` below the mean level: landing
  `q_k = x0 + D.xz + t.xz · (z_k + η) / (-t.y)`, stored anchored `u_k = q_k - t0.xz · z_k / (-t0.y)` (flat water lands
  every point on itself: the pattern is fixed to the surface; the apply adds the sun offset back).
- **Ratio (Wallace).** The grid's two triangles per texel are drawn at their landed `u_k`: a non-indexed draw of
  `2N²` triangles where each vertex invocation lands its triangle's three corners (`vertex_index / 3`), so the area needs
  no derivatives; each fragment writes `A0 / |A|` (A0 = (L/N)²/2, A the landed triangle's signed area, flat), additively
  blended into an `R16Float` target, clamped at `water.caustics.max_ratio`. Cull mode none: a triangle inverted past a
  focus (A < 0) still draws with `|A|`. Each triangle carries A0 of light over its landed area, so the tile's mean is 1
  (energy conservation) wherever the clamp is not hit; only near-degenerate triangles that cover no texel centre lose
  their light (Wallace does the same).
- **Planes.** `P` planes (`water.caustics.planes`: High/Ultra 4, Medium 2), geometric depths
  `z_k = depth_min · (depth_max / depth_min)^(k/(P-1))` (defaults 0.5 → 1.5, 4.2, 12 m on 4). Physics check (research
  "Technique"): focus ≈ `n_w/((n_w - 1) a k²)` ≈ 4 R, 3-16 m for the 4 m cascade's waves. Receiver depth `d`: lerp in
  `log d` between the two planes around it; `d < z_0` lerps from 1 at `d = 0`; `d > z_{P-1}` uses the last plane.
- **Wrap.** Landings stray at most `margin_m` from their texel: the target is `(R + 2m)²` texels with `m =
  ceil(margin_m · R / L)`; each triangle is drawn at its `u_k` (its `x0` in [0, L), shifted by `m` texels), then a resolve
  folds the margins back modulo `R` into the `R × R` array layer (sum of its aliases: ≤ 4 while `margin_m ≤ L/2`, ≤ 9 up to
  `L`; `margin_m` is clamped to `L`) and clamps. `R` = `N` (one texel per cascade texel). Light landing past the margin is
  lost; `margin_m` 1.5 covers slopes up to ~0.35 at 12 m (12 × (1 − 1/n_w) × 0.35 ≈ 1.05 m, plus `D.xz`).
- **When.** Once per frame, after `fft_pass`, before `Core3dSystems::MainPass` (`render.rs:381`). `fft_pass` itself has
  no frame guard: it is a `ViewQuery<&WaterView>` node (`render.rs:760`) and runs once per view `extract` tags
  `WaterView` (every `WaterCamera`, `render.rs:409`; the game has one). The caustics node clears its targets on each run
  (a repeat only costs time, never doubles light) and keeps the render world's `FrameCount` (extracted by the vendored
  `bevy_render/src/globals.rs:32`) of its last run, so a second water view skips it. Skipped when the switch is off, on
  Low, with `ℓ.y ≤ 0`, or while `WaterRender::fft_run` is false (no view sees water, `render.rs:762`). Output:
  `CausticsArray` (`texture_2d_array`, `P` layers) + its sampler (repeat, linear).
- **Lookup** (`caustics_at(xz, d, ...)` in `water_common.wesl`, twin `sf_water::caustics::lookup_uv`):
  `uv = (xz + phase_f − t0.xz · d / (−t0.y) − d · (1 − 1/n_w) · ∇η_long) / L` (`xz` render-space; `+ phase_f` as in
  `cascade_uv`), `∇η_long` the sum of the other drawn cascades' slopes `s.xy` (= ∂η/∂x, ∂η/∂z) at `xz` (the swell tilts
  the light and breaks the 4 m tile). Sign: for an overhead sun, `refract` through `n ≈ (−∇η, 1)` gives
  `t.xz ≈ +(1 − 1/n_w) ∇η`, so a ray lands `d (1 − 1/n_w) ∇η` from where it entered (toward uphill: flanks focus under crests), and the receiver
  at `xz` reads the anchor it came from, `xz − d (1 − 1/n_w) ∇η`. Returns `c − 1`.
- **Apply.** `colour *= max(0, 1 + k · (c − 1))`, `k = strength · look.caustics · chop · s_dir · V_csm · fade(d) · fade_view`:
  - `strength` (`water.caustics.strength`, 1 = physical: direct irradiance × the area ratio); `look.caustics` the body
    or region's `WaterLook::caustics` (`sf_water/src/records.rs:152`; game swamp 0.2, `mw_water/src/lib.rs:133`), packed
    in the look table's free `c.z` (`sf_water_bevy/src/lib.rs:293`) and the body's own in a new `WaterParams::caustics`.
    The field is `WaterOptics::caustics` (`records.rs:152`); `WaterLook` (`sf_water_bevy/src/lib.rs`) has no such field
    yet: U5c adds it and `from_optics` copies it.
  - `chop`: the body's chop scale (`WaterParams::waves.y`, `lib.rs:1073`; the raster is the unscaled ocean cascade, and
    `c − 1` is linear in wave amplitude to first order: `≈ −d (1 − 1/n_w) ∇²η`). Shore chop scales: Later.
  - `s_dir = |S| / (|S| + |A|)` (luminances), `S` = Σ `sf_water::sun_term` (`underwater.rs:88`: illuminance × ℓ.y / π,
    already cosine-weighted: do not multiply by ℓ.y again), `A` the view's ambient + sky fill: the inputs
    `UnderwaterUniform::sun` / `::ambient` already use (`medium.rs:276-278`). The multiply scales the whole radiance, so
    overcast and night fade it. CPU, `sf_water::caustics::sun_share`; into `WaterParams::caustics` and the post's uniform.
  - `V_csm`: Bevy's CSM at the receiver (the water is `NotShadowCaster`, `lib.rs:951, 984`: hulls, piers, cliffs shadow).
    The sun is not directional light 0 (the moon is one too): find its index as `sun_vis_march.wesl:39` does (the light
    whose `direction_to_light` matches ℓ, passed in the uniform). ℓ is the **key light** (U6-V: the water crate had no
    sun pick): CPU `sf_water::caustics::key_light`, the directional light whose `sun_term` has the largest luminance
    (the same `(DirectionalLight, GlobalTransform)` query `surface_sun` sums, `medium.rs:372`; by day the sun, at night
    the moon). Clouds (U6-V; U5-R's "only as a mean" was wrong): the cloud shadow reaches the ground per point as Bevy's
    `DirectionalLightTexture` on the sun (`sf_atmos_bevy/src/lib.rs:16`, applied in vendored `pbr_lighting.wesl:902-921`),
    so `V_csm` is × that cookie at `r` too (U6's `cookie_at`), else the pattern shows on the cloud-shadowed floor.
  - `fade(d) = smoothstep(0, fade_in_m, d) · (1 − smoothstep(fade_start_m, depth_max_m, d))`;
    `fade_view = 1 − smoothstep(view_fade_start_m, view_fade_end_m, view distance)` (Abyssal Garden 35-100 m).
- **From above** (U5c, `water_material.wesl`): on `behind` after the refraction (its `textureLoad`, `:390`), when
  `depth > 0`: receiver `r = scene_point(vec2(rpx) + 0.5, depth)`, `d = in.world_position.y − r.y`, `V_csm =
  fetch_directional_shadow(sun, vec4(r, 1), up, (view.view_from_world · vec4(r, 1)).z, vec2(rpx))`
  (`vendor/bevy_pbr/src/render/shadows.wesl:389`: `frag_position` is a vec4, `view_z` the receiver's own for the cascade
  pick, the normal only sets the bias: `up` stands in for the bed's). The material already has Bevy's mesh view bindings
  (lights, shadow maps): no new binding. The snapshot is opaque only, taken before the sky, clouds and fog
  (`render.rs:387`): no fog to brighten.
- **From below** (U5d, `water_underwater.wesl`): receiver from the scene depth the post already reads (`:152`);
  `d = level − r.y`, `level` the camera's body's rest level in render space, written by the CPU into the post's uniform
  (the post binds no `WaterParams`; the ocean's `WaterFrame` level, a flat body's the level `line.y` carries; waves
  ignored: they shift the focus by less than a plane step). Blend path (`render.rs:1067`): the factor multiplies the
  per-channel transmittance (`@blend_src(1)`, dual-source) or, without dual-source, the mean transmittance in alpha
  (`SrcAlpha`); both reach `scene × T · (1 + k(c − 1))`. A factor > 1 needs the float HDR target (Rgba16Float: blend
  factors are not clamped on float targets, U: recalled); a non-HDR camera clamps it at 1 (caustics only darken there).
  Replace path: on the scene sample. Where the depth is the water's own back face, `d ≈ 0`, so `fade = 0`.
  New bindings (the post binds only view, medium, depth, grid and the replace inputs today, `:25-40`): `CausticsArray` +
  sampler; the slope array + its sampler (for `∇η_long`); a `Caustics` uniform (ℓ, `t0`, the sun's light index, the
  `k` factors without `V_csm`, `level`, the drawn cascades' phases and sizes, `f`); Bevy's `GpuLights`
  (`LightMeta::view_gpu_lights` at the view's `ViewLightsUniformOffset`) + `ViewShadowBindings` directional depth
  texture + `ShadowSamplers` comparison sampler, bound as `sf_atmos_bevy/src/sun_visibility.rs:578, 608` binds them.
  `sf_water_bevy` does not depend on `sf_atmos_bevy`: the CSM tap is its own `csm_at` in `water_common.wesl`, the
  20-line cascade loop of `sf_atmos_bevy`'s `csm_visibility` (`sun_visibility.wesl:31`, one compare tap, no PCF).
- **Not lit:** translucents, particles, receivers above the surface (reflected caustics on hulls: Later), interiors.
- **Switch** `water.caustics` (FeatureSwitch "Caustics", `Effect::Skips`, `Cost::Gpu("water_caustics")`, `Scope::Player`,
  default on), part `caustics` (`--off caustics`), live in the Features panel; off = no raster, `k = 0`. Quality:
  `WaterQuality::caustics() -> Option<(planes, grid)>` (Low `None`). GPU counter `water/caustics/gpu_ms` (raster + resolve;
  the applies are inside the water draw and underwater counters).
- **Test** (`sf_water::caustics`, Bevy-free, CPU twin `splat(surface, sun, planes) -> Vec<Vec<f32>>`: each landed
  triangle deposits A0 into the texels by exact polygon coverage, the integral of what the raster point-samples):
  flat surface → every texel of every plane 1 (±1e-5) at any sun; a non-folding wave field on the 4 m tile (two sines
  periodic on it, λ 2 m along x and 4/3 m along z, `a k` 0.06: foci 21 and 14 m, past `depth_max_m`) → each plane's mean 1
  (±1e-5); one sine `η = a sin(kx)` (λ 0.25 m: 16 per tile, a 3 mm, sun overhead) on 64 planes from 0.5 to 12 m → the
  first plane with a non-positive landed area lies within one plane step of `n_w/((n_w − 1) a k²)` ≈ 2.11 m (paraxial
  error < 2 %); `sun_share` (no sun → 0, no ambient → 1); `fade` at 0, `fade_in_m`, `depth_max_m`; `lookup_uv` exact for
  a flat sea at 45° sun, and its slope term's sign (a sloped flat sea lands rays uphill by `d (1 − 1/n_w) s`). Shader
  tests: naga + `*_matches_its_rust_side` for `caustics_at` and the layouts.
- **Build rows** (one deliverable each): **U5a** `sf_water::caustics` (twin, `sun_share`, `key_light`, `fade`, `lookup_uv`, plane
  depths, `caustics::TUNABLES`) + tests above. **U5b** raster + resolve (`sf_water_bevy/src/caustics.rs`,
  `water_caustics.wesl`), `CausticsArray`, quality, switch, counter; host `mw_environment_bevy` `bind_caustics`, part
  `caustics` (`mw_game_core` `Part`, `mw_devtools_bevy` row); tests: naga, layout, `caustics_array_follows_quality` (Low
  none, Medium 2 × 128², High 4 × 256²), switch registered and live, the frame guard (two water views, one raster).
  **U5c** apply from above (material, `WaterLook::caustics` + `from_optics`, `WaterParams::caustics`, CSM tap; fix the
  stale `water_snapshot.wesl` header, which says "after the sky, clouds and fog"); test the twin match. **U5d** apply from
  below (post bindings above, `csm_at`, both paths); test layouts + uniform. **WA-19** owner check (Verification).

## U6: froxel shafts

Research and sources: `superfargoth/docs/research/underwater-shafts-2026-11-28.md` (rule 0: Bevy 0.20 `VolumetricFog` /
`FogVolume` no (box volume, scalar media, per-pixel march), #18151 a proposal only, no crate; Crest 4 has no shafts; HDRP's
sample is volumetric fog sampling the caustics buffer (U); Abyssal Garden a half-res march). Replaces the Design bullet
"Froxel water medium" and Plan (d). High and Ultra only; Low and Medium keep U3's analytic sun term (as Crest 4).

- **Volume.** An own camera froxel grid in `sf_water_bevy` (`shafts.rs`, `water_shafts.wesl` entries `inject`,
  `integrate`), not the atmosphere's: that one would bind cascades, body params and caustics in `sf_atmos_bevy`, and its
  composite is off on an under view (research §3, option A). Layout and maths reuse `sf_atmos::froxel` (`sf_water` gains
  a dependency on `sf_atmos`, both Bevy-free cores in hakari's excludes): `FroxelSettings` (size, near, far, history,
  clamp, `FroxelJitter::PerFroxel`; `max_lights` 0), exponential `slice_distance` / `slice_coord` / `slice_thickness`
  from the eye, `sample_offset`, `clip_history`, `inject_groups` / `inject_cell` (the 14² tile + one-froxel apron the
  3×3 clip reads, `froxel.rs:132-158`), `integrate_step` (scalar σ_t and T: the twin calls it once per channel with a
  one-channel scatter, the shader keeps a vec3 T). The WESL copies of those lines in
  `water_shafts.wesl` are pinned by `*_matches_its_rust_side` tests (`sf_water_bevy` does not depend on `sf_atmos_bevy`).
  Grid: High 160×90×48, Ultra 160×90×64, 0.25 to 64 m (`WaterQuality::shafts() -> Option<[u32; 3]>`, Low/Medium `None`;
  48 slices to 64 m are 12 % deep, the atmosphere's 64 slices to 384 m 11 %). Textures `Rgba16Float`: inject A/B
  (current + history) and integrated, 3 × 5.5 MB on High (7.4 MB on Ultra), per water view.
- **When.** Per view (a `ViewQuery` node) whose medium state is `Split` or `Under` (the post draws), in `PassStage::Medium`
  after the waterline grid (U4a) and before the post; the caustics raster (U5b) ran earlier in the frame. Skipped, with
  the post on its analytic term: switch off, Low/Medium, `ℓ.y ≤ 0`, state `Above`. History per view entity (last clip-from-world, camera, grid,
  as `sf_atmos_bevy` `History`, `render.rs:833`, plus the render frame it last ran and the origin cell). Valid only if
  it ran on the previous render frame (`FrameCount`) at the same grid: the atmosphere's rule (`froxel_history_valid`,
  `render.rs:653`) works there because its prepare runs every frame and records `None` when off (`:979`); ours does not
  run on an `Above` frame, so a kept `Some(grid)` would read a history many frames stale. Floating origin: reproject with
  the origin cell's shift, as the atmosphere's `origin_shift` (`render.rs:836`, `froxel_inject.wesl:112`). Current ray
  and previous clip-from-world both from the unjittered view (the atmosphere mixes an unjittered ray, `:670`, with a
  jittered previous matrix, `:825-832`; ≤ 0.5 px of a 16 px tile, noted, not ours to fix).
- **Inject** (per froxel, sample point `p` at its jittered place, distance `t_p` from the eye, `dir` the unit eye→p):
  - *Water or air.* `level` the camera body's rest level (U5d's uniform value), `band` U4d's drive band
    (`sf_water::waterline::band`, CPU). `p.y > level + band` → air, 0 (the composite's); `p.y < level − band` → water;
    inside the band the sign of `waterline_s(p)` (U4a: drawn cascades + shore, `water.waterline.iterations` steps;
    bindings as `water_waterline.wesl:14-21`). The surface bounds a fully `Under` view too: froxels above it are air.
    No level clipmap exists (water.md planned one); the camera's body is the one water body the volume knows.
  - *Source.* `σ_s · J`, `J = e_key · φ(cos θ) · exp(−σ_t · Kd · z) · V · M`, `z = max(level − p.y, 0)`:
    `e_key` = `sun_term` of the key light alone (U5's `key_light`), not `UnderwaterUniform::sun`, which sums every
    directional light (`medium.rs:372-379`: sun, moon, the lightning flash); the post keeps `sun − e_key` and `ambient`
    (with the sky fill) analytic. Before the atmosphere's transmittance under the raster atmosphere (the light's
    illuminance is unattenuated there, `sf_sky_bevy/src/lib.rs:740-744`, the PBR applies it per pixel): U3's gap,
    inherited, see Later;
    `Kd` = `water.underwater.kd_scale` (U3's falloff law, now at each froxel's depth instead of the camera's);
    `φ = (1 − g²) / (1 + g² − 2g cos θ)^{3/2}` = 4π × Henyey-Greenstein, mean 1 over the sphere (so g = 0 is today's
    isotropic term), `g` the body's `WaterOptics::phase_g` (`sf_water/src/records.rs:148`, 0.8; `WaterLook` has no
    such field (`sf_water_bevy/src/lib.rs:251-266`): U6c adds it and `from_optics` copies it; `mw_water` sets none, so
    0.8 on every body; into `Underwater.params.z`, free today, `medium.rs:312`), `cos θ = −dot(dir, t0)` with `t0` U5's
    flat refracted key light (forward peak: looking up at the sun through Snell's window);
    `V = csm_at(p) · cookie_at(p)`. `csm_at`: U5d's tap, the rule of `csm_visibility` (`sf_atmos_bevy/src/shaders/
    sun_visibility.wesl:31-48`, copied, not imported: 1 when the light's `SHADOWS_ENABLED` flag is off, cascade by forward distance vs
    `far_bound`, `textureSampleCompareLevel`, valid in compute; 1 past the cascades, no far map). It projects along ℓ,
    unrefracted, like the floor's own PBR shadow, so shafts and floor shadows agree (both lie `z (tan θ_ℓ − tan θ_t0)` off
    the refracted place: 1.9 m at 5 m deep under a 45° sun; Later). `cookie_at`: the cloud shadow, Bevy's
    `bevy_light::DirectionalLightTexture` on the key light (image, `tiled`), read with Bevy's rule
    (`clustered.rs:406-430`, `pbr_lighting.wesl:902-921`: `local = (affine⁻¹ of the light's GlobalTransform · p).xy`,
    `uv = local · (−0.5, 0.5) + 0.5`, `fract` if tiled, else 0 outside 0..1; `.r`); 1 without one. `sun` carries no
    cloud dimming (`SunLightOcclusion` feeds only the sun gate, `docs/wiki/engine/shadows.md:26`), so without the cookie the
    shafts would shine at full strength under overcast. `M = max(0, 1 + k_s (c − 1))`, `c` from U5's
    `caustics_at(p.xz, z, ...)` (the same planes, lerps and anchoring as the floor: shafts and floor caustics line up,
    mean 1), `k_s = water.shafts.strength · look.caustics · chop · fade(z) · fade_view(t_p)`: U5's `k` without `s_dir` (the
    volume carries only the direct sun) and without `V_csm` (in `V`). Caustics off, Low, or not rastered this frame:
    `M = 1` (shafts from the CSM and the phase only). × `view.exposure` (as the atmosphere's froxel uniform).
  - *History.* `mix(current, clip_history(prev at the reprojected froxel centre, 3×3 box), water.shafts.history)` as
    `froxel_inject.wesl:106-136`. Weight 0.8, not the atmosphere's 0.95: the finest cascade's pattern moves ~2.5 m/s (λ 4 m),
    0.95 (~20 frames at 120 fps) smears it 0.4 m, 0.8 (~5 frames) 0.1 m.
- **Integrate.** Per column, front to back from the eye (slice 0 also covers the first `near` m), Hillaire's step per
  channel with the body's spectral `σ_t` (floored at `MIN_EXTINCTION`): `L += T_v · σ_s J · (1 − e^{−σ_t Δ}) / σ_t`,
  `T_v *= e^{−σ_t Δ}`. Texel `s` holds `L` from 0 to slice `s`'s far edge. Spectral, so no pre-attenuation trick and the
  history holds a source that does not depend on the camera's distance (U6-R §3 planned a scalar σ = 0 integrate of pre-attenuated
  froxels for the atmosphere's integrate; the own pass makes that unnecessary). Air froxels carry σ_t too: harmless, the
  post never reads past the surface (U4b exit, or the back face's depth on a whole view).
- **Apply** (post, `water_underwater.wesl` `fog`, both paths). Today `inscatter = albedo (ambient + sun) falloff (1 − T)`
  (`:177`). With the volume: `albedo · (ambient + sun − e_key) · falloff · (1 − T(d)) · exposure + L_vol(d) + L_rest(d)`
  (`L_vol` is exposed at inject). `L_vol`: `d_1 = slice_distance(1/n)` (slice 0's far edge); `d < d_1` → texel 0 ×
  `d / d_1` (slice 0 spans 0..d_1 linearly; a ramp in slice coordinate would be 0 up to `near`), else `u =
  slice_coord(min(d, far)) · n` and a linear sample at slice coordinate `(u − 0.5) / n` (texel `s` sits at `(s + 1)/n`).
  `L_rest` (only `d > far`, and only while the ray's point at `far` is below `level`; above it the ray has left the
  water, which happens only on `d` = FAR where no surface is drawn: the water writes depth, both faces,
  `material.rs:255-261`): `albedo · e_key · φ(cos θ_pixel) · e^{−σ_t Kd z_far} · (T(far) − T(d)) · exposure`, `z_far` the
  depth of that point; `d` = FAR gives `T(d) = 0`. The integral is continuous in `d` (no seam at `far`), and for `g = 0`,
  `M = V = 1` on a level ray at the camera's depth it equals today's term at every slice end and past `far` (between
  slice ends within the interpolation error: linear in log-distance over a 12 % slice, ≤ 0.2 % of `L`).
  Look consequence (for WA-20): `φ` keeps the sun share's mean but moves it forward: at g 0.8 a view 90° off the
  refracted sun gets 0.17 × today's sun share, one toward it up to 45 ×, so down and side views darken; the knob is the
  body's `phase_g` (data), no new tunable. The film (U4c) and the ambient share are unchanged. New post bindings: the
  integrated volume + a linear clamp sampler, the `Shafts` uniform (grid, near, far, `t0`, `g`, `e_key`, on/off).
- **Not lit:** point lights and torches in the water, directional lights other than the key light (the moon by day,
  the lightning flash; they stay in the analytic `sun − e_key`), translucents
  and particles (they keep reading the atmosphere's `FroxelVolume`, U3's caveat).
- **Atmosphere skip** (U6d, optional; touches `sf_atmos_bevy`, the sky system's crate, outside this lane's crates): on a
  fully `Under` view (`SkyOccluded`) skip `trace_pass`'s froxel inject + integrate (`sf_atmos_bevy/src/render.rs:1165-1188`;
  the composite already skips the view, `:1213`), record no froxel grid for it (`History::froxels = None`, so the next
  frame above reads no stale history): the prepare's `ViewItem` query (`render.rs:772`, loop `:817`) gains `Has<bevy_pbr::SkyOccluded>`
  and the `settings` filter at `:971` drops the froxels for such a view, so `CloudView::froxels` is `None`, `trace_pass`
  skips by itself and `:979` records `None`. While the only water camera is `Under`, give translucents the 1×1×1
  stand-in (`transparent.rs:114`; `FroxelVolume` is one main-world resource). `SkyOccluded` lives only on the render
  entity (`medium.rs:543`), so `sf_water_bevy` also inserts it on the main-world camera from its medium (a Bevy type: no
  new dependency) and `update_volume`'s `written` asks for a cloud camera without it. Saves ~0.13 ms under (`docs/ledger/perf.md:63`): the
  shafts' net cost under is then ~0; also ends the air fog on underwater translucents.
- **Switch** `water.shafts` (FeatureSwitch "Underwater light shafts", `Effect::Skips`, `Cost::Gpu("water_shafts")`,
  `Scope::Player`, default on), part `watershafts` (`--off watershafts`), live on the Features panel; off = no dispatch, the
  post's analytic term. GPU counter `water/shafts/gpu_ms` (inject + integrate; the apply is inside `water/underwater/gpu_ms`).
- **Tests** (`sf_water::shafts`, Bevy-free; CPU twin `column(settings, optics, light, eye, dir, m, v) -> Vec<[f32; 3]>`
  over `sf_atmos::froxel`): `phase_n` mean 1 over the sphere (±1e-3, quadrature) at g 0, 0.5, 0.8 and `phase_n(g = 0) = 1`;
  a level ray at the camera's depth, g 0, `M = V = 1`: every slice end equals `albedo · sun · e^{−σ_t Kd z} (1 − T(t))`
  (±1e-5 relative: `J` is constant, the step exact); a ray straight down from depth `z0`, default ocean optics, the source held at each slice's
  centre: within 2 % of the closed form
  `σ_s sun e^{−σ_t Kd z0} (1 − e^{−σ_t (1 + Kd) d}) / (σ_t (1 + Kd))` at 64 m; `water_or_air`: 0 above `level + band`, the
  flat-sea sign inside the band; `post_inscatter` continuous across `far` (±1e-4) and equal to U3's `underwater_colour`
  in-scatter for the level ray (key light the only light) at slice ends, 64 m, 200 m and FAR (±1e-4) and at d = 10 m
  (±0.5 %, interpolation), and 0 remainder for an up ray whose point at `far` is above `level`; `cookie_uv` equals Bevy's
  rule (untiled outside → 0, tiled wraps); `key_light`: the brighter `sun_term` luminance wins (sun by day, moon at
  night), none → no shafts. Shader: naga, the `Shafts` layout, `phase_n` and the slice
  maps `*_matches_its_rust_side`; `shafts_volume_follows_quality` (Low/Medium none, High 160×90×48, Ultra 160×90×64);
  history invalid after an `Above` frame (`history_valid(last_run, frame, grid)`, Bevy-free).
- **Build rows** (after U5a-d; U5a carries `key_light`; one deliverable each): **U6a** `sf_water::shafts` (twin,
  `phase_n`, `water_or_air`, `post_inscatter`, `cookie_uv`, `history_valid`, `shafts::TUNABLES`, the `sf_atmos`
  dependency: deny + hakari) + its tests. **U6b** inject + integrate (`shafts.rs`, `water_shafts.wesl`), volume +
  history per view, the key light's cookie bound, quality, switch, counter; host `mw_environment_bevy`
  binding, part `watershafts` (`mw_game_core` `Part`, `mw_devtools_bevy` row); tests: naga, layout, quality, switch
  registered and live, no dispatch while `Above`. **U6c** post apply (bindings, both paths, `WaterLook::phase_g` into
  `params.z`, `sun − e_key`); tests: layout + `post_inscatter` twin match. **U6d** the atmosphere skip (optional, sky
  crate; with the main-world `SkyOccluded`). **WA-20** owner check.

## Tunables

Declared like `sf_water_bevy/src/medium.rs:51` (`def!` with unit, range, source); host-bound live; census must pass.
The three switches are also live feature-switch rows (ROADMAP 1.28 registry) and game `--off` parts
(`mw_game_core/src/perf.rs:312`, `mw_devtools_bevy/src/part_switches.rs:161` style): `waterline`, `waterbelow`, `lensdrops`.

| Name | Unit | Range | Default | Source | Slice |
|---|---|---|---|---|---|
| `water.waterline` | bool | - | on | Owner 2026-11-17 ("a midline") | U4a |
| `water.waterline.grid` | count | 16-256 | 64 | Guess (~3 mm on the near plane) | U4a |
| `water.waterline.iterations` | count | 1-4 | 3 | Industry (HDRP, Crest; CPU twin uses 3) | U4a |
| `water.waterline.meniscus_px` | px | 0-8 | 3 | Industry (Crest 3 px) | U4c |
| `water.waterline.film_strength` | ratio | 0-1 | 0.5 | Guess (owner: bright thin film) | U4c |
| `water.waterline.film_tint` | ratio | 0-1 | 0.3 | Guess | U4c |
| `water.waterline.refract_px` | px | 0-6 | 2 | Guess (owner: slight) | U4c |
| `water.waterline.refract_band_px` | px | 0-24 | 8 | Guess | U4c |
| `water.waterline.crest_hs` | ratio | 0.5-2 | 1.0 | Industry (Rayleigh: max crest ≈ 0.93 Hs per 1000 waves) | U4d |
| `water.waterline.margin_m` | m | 0-0.5 | 0.1 | Guess | U4d |
| `water.below` | bool | - | on | Owner 2026-11-17 (Plan U2) | U2 |
| `water.lens` | bool | - | on | Owner 2026-11-26 | W-LENS |
| `water.lens.duration_s` | s | 1-10 | 4 | Owner 2026-11-26 ("~4 s") | W-LENS |
| `water.lens.full_after_s` | s | 0.1-5 | 1.0 | Guess | W-LENS |
| `water.lens.min_wet` | ratio | 0-1 | 0.3 | Guess | W-LENS |
| `water.lens.density` | count | 4-40 | 14 | Guess (cells across the screen height) | W-LENS |
| `water.lens.refract` | ratio | 0-0.02 | 0.005 | Guess (screen heights) | W-LENS |
| `water.lens.blur` | ratio | 0-0.005 | 0.0015 | Guess (screen heights) | W-LENS |
| `water.lens.trail_speed` | ratio | 0-2 | 0.35 | Guess (screen heights per s) | W-LENS |
| `water.caustics` | bool | - | on | Owner 2026-11-17 (Plan U5) | U5b |
| `water.caustics.strength` | ratio | 0-3 | 1.0 | Industry (physics: direct irradiance × area ratio, Wallace) | U5c |
| `water.caustics.planes` | count | 2-8 | 4 | Guess (research physics check; `sg.water`: 2 on Medium, off on Low) | U5b |
| `water.caustics.depth_min_m` | m | 0.1-2 | 0.5 | Guess (research "Planes") | U5a |
| `water.caustics.depth_max_m` | m | 4-30 | 12 | Guess (2026-11-17 range 0.3-12 m; research physics check) | U5a |
| `water.caustics.max_ratio` | ratio | 4-64 | 32 | Guess (fold clamp, fits R16Float) | U5b |
| `water.caustics.margin_m` | m | 0.5-4 | 1.5 | Guess (research: landings < 1.5 m off at 12 m; clamped to the tile `L`) | U5b |
| `water.caustics.fade_in_m` | m | 0-1 | 0.3 | Industry (shallow-water fade, dualheights, U) | U5a |
| `water.caustics.fade_start_m` | m | 1-30 | 6 | Guess | U5a |
| `water.caustics.view_fade_start_m` | m | 10-200 | 35 | Industry (Abyssal Garden `shaders.js`) | U5a |
| `water.caustics.view_fade_end_m` | m | 20-400 | 100 | Industry (Abyssal Garden `shaders.js`) | U5a |
| `water.shafts` | bool | - | on | Owner 2026-11-17 (Plan U6) | U6b |
| `water.shafts.slices` | count | 16-128 | 48 | Guess (U6-R §1: ~12 % slices to 64 m; `sg.water`: 64 on Ultra, off below High) | U6b |
| `water.shafts.near_m` | m | 0.1-1 | 0.25 | Guess (below the atmosphere's 0.5 m: a swimmer's arm's length) | U6a |
| `water.shafts.far_m` | m | 16-128 | 64 | Guess (clear sea visibility; U5's view fade ends at 100 m) | U6a |
| `water.shafts.history` | ratio | 0-0.95 | 0.8 | Guess (U6-R §4: ~5 frames, 0.1 m of pattern motion at 120 fps) | U6b |
| `water.shafts.strength` | ratio | 0-2 | 1.0 | Industry (physics: the caustic ratio at the froxel's depth) | U6a |

Look values stay `Dev` (no own options row: tunables.md open question 1, groups only); `refract_px` is an `sg.water`
member (0 on Extremely Low to Medium); `water.lens` is `Player` and gets a graphics-page row "Lens droplets" once per-feature rows
are allowed; `water.caustics` likewise ("Caustics"), `water.caustics.planes` is an `sg.water` member; `water.shafts`
likewise ("Underwater light shafts"), `water.shafts.slices` an `sg.water` member (the 160×90 tiles are a layout, `const`). Constants (maths): n = 1.333, ε guards, the 1 px edge ramp.

## Performance

Estimates (research §6, RTX 4060 laptop, High, 1440p + DLSS Q, internal ~1706×960); each lands with an `sf_diag` GPU
counter (`water/underwater/gpu_ms`, `water/lens/gpu_ms`) and a `perf ab` arm on its switch. Against water.md
"Performance budgets": the "Underwater (when below)" row is 0.1 ms (Low/Medium) and 0.2 (High: analytic 0.1 + the
unbuilt U6's +0.1).

| Slice | When | Est. GPU ms | Budget |
|---|---|---|---|
| U4a grid + per-pixel test | Waterline mode only (seconds per crossing) | U3's ~0.1 now also runs here; grid < 0.01, test +0.01 | see total |
| U4b exit + snapshot source | Waterline mode, non-MSAA | +0.01 (two fetches; the replace pass reads what blending read) | see total |
| U4c film + refraction | Waterline mode | ~0 film; refraction +0.01 (High/Ultra) | see total |
| U4d drive | CPU | ~0 | - |
| U2 back face | surface seen from below | ≤ +0.03 net (replaces SSPR, probe and glitter work) | inside the water draw row |
| W-LENS | ≤ 4 s after an exit, output 3.7 MP | 0.15-0.25 | transient; 0 dry; no steady row |
| U5b raster + resolve | sun up, a body with cascades shown | 0.02-0.04 (4 × 130k triangles; resolution-independent) | water.md "Caustics": 0.03 / 0.05 |
| U5c apply from above | water pixels | +0.01-0.02 (2 fetches + 1 CSM tap) | inside the same row |
| U5d apply from below | under or split | +0.02-0.04 | inside the "Underwater" row |
| U6b inject + integrate | under or split, High/Ultra | ~0.13 (691k froxels: the atmosphere's 0.13 for 922k × ~1.3 for the caustic, CSM, cloud-cookie and band taps) | "Underwater" High +0.1 / Ultra +0.15 |
| U6c apply | under or split | +0.005 (one volume sample) | inside the same row |
| U6d atmosphere skip | fully under | −0.13 | net U6 ≈ 0 fully under; `Split` pays +0.13 |

U5 estimates are the research's (`underwater-caustics-2026-11-28.md` "Budget"); the first cut if the raster overruns is
2 planes on High. U6 estimates: `underwater-shafts-2026-11-28.md` §6 (Guess from our own froxel measurement); over budget
without U6d, the first cut is 32 slices on High.

Waterline-mode total: Low ≈ 0.11 (MSAA: blend path), Medium ≈ 0.12, High/Ultra ≈ 0.13 ms, against 0.1 / 0.1 / 0.2 /
0.25: Low and Medium run 0.01-0.02 ms over their row only for the seconds the lens straddles the surface (accepted:
under the 0.5 ms noise floor, nothing steady). Steady states are unchanged: Above (Off) pays nothing, deep Under pays U3.

## Tests

One Bevy-free exact test per slice (in its section) plus the naga shader tests per pass (layouts, the shared
`surface_at`). No picture is judged by a test.

## Verification (owner visual checks)

- **WA-11** waterline (after U4a-c, U4d, U2): `scene wa-waterline`, calm and `--weather thunderstorm`, first and third
  person, A/B `--off waterline`, `--off waterbelow`. As built (2026-11-28): live toggle on the Features panel (Ctrl+F3,
  Water); reachable per the app's ignored `scenes::waterline_reach_tests` (the scene camera on real `LAND`, drive
  Waterline on every frame of 120 s of CPU-twin waves, clear Hs 0.46 m and storm Hs 2.27 m). Awaiting owner.
- **WA-12** lens droplets (after W-LENS): same scene, surfacing after 2 s and after a short dip, A/B `--off lensdrops`.
  As built (2026-11-28): live toggle on the Features panel (Ctrl+F3, Water, "Lens droplets"); reachable per the app's
  ignored `scenes::waterline_reach_tests` `wa_waterline_camera_wets_the_lens_on_surfacing` (the scene camera flown 1.5 m
  under and back up over the real clear sea at 64 fps: one dive and one surfacing cue, wet 1.0 after 2 s, `min_wet`
  after 0.1 s, dry after wet x `duration_s`). Awaiting owner.
- **WA-19** caustics (after U5c, U5d): a shallow sandy bed 1-4 m deep in clear sea at noon, seen from the dock and from
  1 m under; clear and `--weather thunderstorm` (choppy: stronger, finer), a dusk hour (fading); live toggle Ctrl+F3
  Water "Caustics". Reachability first (loop rule 4): a headless test over the real content proves the scene camera's
  body is the ocean with cascades on High, its region's `WaterLook::caustics` > 0, the sun above the horizon at the hour,
  and a receiver (`LAND` heights) within `depth_max_m` below the surface in view. Questions: pattern follows the waves?
  strength right in calm vs storm? none under the dock's shadow? no shimmer on far beds?
- **WA-20** shafts (after U6c, with WA-19's caustics on): clear sea, sun high, fixed hour and weather, camera 3-5 m under
  near a hull or pier, looking toward the sun and then down; live toggle Ctrl+F3 Water "Underwater light shafts", one line
  on screen naming the live arm. Reachability first (loop rule 4): a headless test over the real content proves the scene
  camera is `Under` on High with the sun above the horizon at the hour, the body's `phase_g` > 0, and a shadow caster
  (a hull or pier mesh that casts shadows) within the CSM's first cascades in view. Questions: do the shafts follow the
  waves without smearing? do they line up with the floor caustics? do they stop in the hull's shadow? looking down and
  away from the sun, is the water no darker than with the switch off (U6 "Apply", look consequence; if it is, lower the
  body's `phase_g`)?
- Entries: `bevyrrowind/docs/visual-checks/terrain-water.md`. DLSS may smear a fast-moving line (research §7 note);
  if WA-11 shows it, a follow-up slice moves the meniscus after the upscale.

## Later

Interior pools in the CPU query (interiors leave `Above`), bubbles and particles, fog on translucents underwater (U6d
gives them the stand-in, no water fog yet), swim physics (3.6). Shafts follow-ups: point lights and torches in the
shaft volume, Medium screen-space rays toward the refracted sun (Mitchell, GPU Gems 3 ch. 13; `sf_atmos_bevy/src/shafts.rs`
does it in air), shafts from a second water body in view; refracted shadow lookup (CSM at the surface entry point
`p + t0 · z / t0.y` (t0.y < 0: back up the refracted ray), once the floor's own shadow moves too; U6-V); the beam's slant path `exp(−σ_t z / |t0.y|)` instead
of U3's `Kd` (1 to 1.5 × the path; with U3). **U3 gap (U6-V, pre-existing):** under the raster atmosphere a directional
light's illuminance is before the atmosphere's transmittance (`sf_sky_bevy/src/lib.rs:740-744`; the PBR applies it per
pixel), and `UnderwaterUniform::sun` sums it as is, so the underwater sun term (and the shafts' `e_key`) is too bright at
a low sun; fix in U3's uniform (a transmittance at the surface from the host), not here. Caustics follow-ups: reflected caustics on hulls and piers above the
water (Crest has none), a slight RGB split (dispersion, Abyssal Garden's three taps) if WA-19 asks for it, caustics on
translucents and particles.
