# Underwater: camera medium, waterline, surface from below, lens droplets, caustics, shafts (M6 U-slices)

Status: U1 camera medium and U3 post (fully submerged) built (commit `86f4d9fb`); U4a-d, U2, W-LENS specced
2026-11-26, built 2026-11-28; U5 caustics specced 2026-11-28 (research `superfargoth/docs/research/underwater-caustics-2026-11-28.md`);
U6 shafts specced 2026-11-28 (research `superfargoth/docs/research/underwater-shafts-2026-11-28.md`). Parent spec: [water.md](water.md) (optics, water pass, budgets). As-built history:
[water-underwater-as-built-archive.md](water-underwater-as-built-archive.md).
Caustics (U5) and shafts (U6) live in [water-caustics.md](water-caustics.md) and [water-shafts.md](water-shafts.md)
(split 2026-11-28, DOC-U56), each with its tunables, performance rows and owner check.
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

## U4e: soft waterline (BG-87; built 2026-12-16, passed by the owner the same day: WA-11)

Owner 2026-11-29: the line is "a hard white line [...] not a soft blurry waterline". **Cause:** U4c's film colour is the
whole light at the surface (`water_underwater.wesl` `out.film`), near white, over 3 px each side, and nothing blurs across
the line; drawn before the upscaler it is also a render-resolution line. Port of Sierra Water's `glassLine`
(`src/waterline.js:126-174`, MIT, repo and commit in [water-river-flow.md](water-river-flow.md)):

- **Where.** The lens pass (`lens.rs`, `water_lens.wesl`): after TAA / DLSS, before bloom, at output resolution; it already
  binds the medium, the waterline grid and the finished frame. It runs when the lens is wet **or** the view is in Waterline
  mode with the switch on. Film first, drops over it.
- **Band.** A share of the screen height (theirs 1.5 %, at least 4.5 px), not a pixel count. `wet` = a smooth 0-1 ramp across
  it from our `d_px` (they estimate it from a coverage mask with 13 reads; ours is analytic).
- **Colour.** Reads of the finished frame on both sides along the line's normal, each with a short blur along the line, plus
  one read displaced by `0.60 - 1.46 wet` bands (the film bends the picture). Then a darker stripe on the water side and a
  faint rim of the sky's own colour on the air side: no white of its own. Mixed in by `1 - |2 wet - 1|`.
- **U4c.** With U4e on, the post's film and refraction are zeroed on the CPU side; off = today's line (the A/B arm).
- **Not covered:** the other half of BG-87, the gap between the underwater fog and the line. Diagnose it apart, after.
- **Test.** `sf_water::waterline` twins of `wet` and the mix weight, exact at the line, at the band's edges (0: the frame is
  untouched) and beyond; naga compile; the pass runs for a dry split view and not for a dry view above the water.
- **Check.** Scene `wa-waterline`, one live switch, WA-11.
- **As built.** `lens.rs` `LensUniform::with_line` (runs on `soft_line_on`: switch, post, waterline on, Waterline drive), `water_lens.wesl`
  `soft_line`, twins `sf_water::waterline` `soft_*`. `wet` is a straight ramp over ±0.707 bands (the span of Sierra's coverage reads). 27 reads
  per pixel inside the band, one comparison outside it; GPU cost not measured (span `water_lens`, now also on a dry split view).
  A camera with a sub-viewport gets neither line (the lens pass skips it).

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

Moved to [water-caustics.md](water-caustics.md) (2026-11-28, DOC-U56): lookup, apply, tests, build rows U5a-d, its
tunables and performance rows, owner check WA-19.

## U6: froxel shafts

Moved to [water-shafts.md](water-shafts.md) (2026-11-28, DOC-U56): inject, integrate, post apply, tests, build rows
U6a-d, its tunables and performance rows, owner check WA-20.

## U3-T: the key light through the atmosphere

**Research (U3-TR, 2026-11-29; no code yet).** The gap: the underwater terms take the directional lights' illuminance
before the atmosphere's transmittance, so at a low sun they are too bright and too white.

- **What Bevy 0.20 does (vendored `bevy_pbr`).** The raster PBR applies the transmittance per pixel in
  `directional_light` (`src/render/pbr_lighting.wesl:927-945`, `@if(ATMOSPHERE)`): `P` into atmosphere space, clamped to
  the planet surface, `mu = dot(L, up)`, `color *= sample_transmittance_lut(r, mu) * calculate_visible_sun_ratio(...)`
  (the LUT holds optical depth, `exp(-...)`, our patch of bevy #26208, `:1130-1137`). Volumetric fog does the same
  (`src/volumetric_fog/volumetric_fog.wesl:531`). Nothing exposes it to the CPU: the LUT is GPU-only.
- **What our host writes.** `sf_sky_bevy` `write_light` (`src/lib.rs:730-760`): on `RenderPath::Raster` the light gets
  `sky.illuminance` (above the atmosphere) and colour `sky.tint`, because the shader applies the transmittance and the
  sky needs the unattenuated light; on Solari (`apply_lights`, `:791-793`: "Solari's directional lights ignore the
  atmosphere") it gets `SkyLight::ground_light()` = `(transmittance / max, illuminance x max(transmittance))`
  (`sf_sky/src/sky.rs:187`), i.e. the transmitted light already. `SkyLight::transmittance` (`sf_sky/src/sky.rs:141`) is
  the CPU twin: `Atmosphere::transmittance(observer_altitude, elevation, weather.medium(), ...)` x the visible disk
  fraction (`sky.rs:232-246`, `atmosphere.rs:237`), the same medium as the GPU LUT; the moon has its own. It lives in
  `CurrentSky` (`sf_sky_bevy`).
- **Who reads the raw light.** `UnderwaterUniform::sun` (`sf_water_bevy/src/medium.rs:371-379` `surface_sun`), the
  shafts' `e_key` (`shafts.rs:150-167`, `ShaftsFrame::of` over `caustics.rs:293` `light_pairs`), and the caustics'
  direct share `s_dir = sun_share(sun, ambient)` (`caustics.rs:290`) all take `colour x illuminance` from
  `DirectionalLight`. On raster they are too bright by `1 / T` and too white (at 5 deg in clear air `T`'s
  luminance is under half the zenith's and red-dominant: `sf_sky` test `transmittance_reddens_toward_the_horizon`); on Solari they are already right. The water surface itself is right: `water_material.wesl`
  shades through `apply_pbr_lighting` (`:599`), which carries the per-pixel transmittance. The caustics' key-light pick
  (`key_light`, brightest) and the `to_light.y > 0` gates do not need the transmittance.
- **Industry.** Unreal's SkyAtmosphere by default computes the directional light's transmittance-attenuated illuminance
  once on the CPU (at the planet's ground, for the world), with an opt-in "Per Pixel Atmosphere Transmittance" on the
  light (Epic staff on the forums; `GetAtmosphereTransmitanceOnGroundAtPlanetTop` in the 4.27 API). HDRP's physically
  based sky sets the sun's colour and intensity from its angle for every consumer (Unity issue tracker: the path tracer
  once ignored it and kept a white sun); the exact shader path is U (not read). Crest takes its underwater and
  subsurface light from the "Primary Light" as the pipeline gives it, so on HDRP it inherits the attenuated sun; it has
  no transmittance of its own (U for the underwater post's code).
- **Conclusion for the spec.** Do what Unreal does by default for consumers that are not per-pixel PBR: one CPU
  transmittance per directional light at the water surface, the `SkyLight::transmittance` the sky already evaluates
  (the surface is at the observer's altitude to a few metres; the LUT's own clamp does the same). The host passes it
  only on the raster path (Solari's light already holds it: passing it there would apply it twice), as a factor the
  water multiplies into `surface_sun`, `light_pairs` (hence `e_key` and `s_dir`); 1 when absent, so a game without a sky
  is unchanged. `sf_sky_bevy` stays untouched (another session owns its sun write). Sources: Epic forums
  ([Sky Atmosphere Transmittance Issue](https://forums.unrealengine.com/t/sky-atmosphere-transmittance-issue/1225951)),
  [UE 4.27 GetAtmosphereTransmitanceOnGroundAtPlanetTop](https://docs.unrealengine.com/4.27/BlueprintAPI/Utilities/GetAtmosphereTransmitanceOnGroun-/index.html),
  [HDRP path tracer vs PBS](https://issuetracker.unity3d.com/issues/hdrp-path-tracer-does-not-support-physically-based-sky),
  [Crest water appearance](https://crest.readthedocs.io/en/stable/user/water-appearance.html).

**Spec (U3-TS, 2026-11-29; reviewed U3-TV the same day: key-light pick, lightning gap, extract query order, accuracy refs).** Reuse check: Bevy 0.20 has no CPU transmittance and no per-light hook (the LUT is
GPU-only, above); no crate does it; the industry answer is Unreal's default (CPU transmittance at the ground per
directional light, above). So:

- **`WaterLightTransmittance(pub Vec3)`** (`sf_water_bevy`, a `Component` on a `DirectionalLight` entity, `Default` =
  `Vec3::ONE`, exported from `lib.rs`): the share of the light's `colour × illuminance` that reaches the water through
  the atmosphere, per linear channel, for a light whose illuminance is above it. Absent = 1: a game without a sky, or a
  light the sky does not drive, is unchanged. A component, not a resource keyed by entity: each light carries its
  own, the render-world extracts read it in the same query. Known gap: `sf_weather_bevy`'s `LightningLight`
  (`fx.rs:289-299`) gets the PBR's per-pixel transmittance but no factor, so the water reads a flash up to `1 / T`
  brighter than the scene (a sub-second flash, mostly from high up where `T` is near 1); logged in "Later", not in
  U3-T.
- **One helper applies it, all five readers go through it.** `light_pairs` takes `(&DirectionalLight,
  &GlobalTransform, Option<&WaterLightTransmittance>)` and returns `(colour × illuminance × T, toward)`; `surface_sun`
  becomes `Σ sun_term` over those pairs (same maths, one source). Its readers: `caustics_light` (`caustics.rs:286-288`:
  `CausticsFrame`, `surface_sun`, hence `s_dir = sun_share`), the caustics `extract` (`:391-396`), `below_light`
  (`medium.rs:422-427`, U2's in-scatter light), the medium `extract` (`:527-546`: `UnderwaterUniform::sun` and the key
  light's cookie pick) and the shafts `extract` (`shafts.rs:339-345`: `e_key`). Each query gains the `Option`; the
  medium `extract` keeps one query for the pairs and the cookie (`lights.iter().nth(k)` must index the same order as
  `light_pairs`), so the `Option` goes into that query, not a second one.
- **The key-light pick is unchanged in practice** (U3-TR holds; U3-TS had it wrong, U3-TV): the pick runs on the
  pairs, now transmitted, but `key_light` already drops a light under the horizon (`sf_water/src/caustics.rs:393-401`:
  `sun_term` clamps `to_light.y` to 0, then `y > 0`), although the sky keeps a set sun's illuminance (`sky.rs` `light`,
  no elevation gate). Above the horizon a sun beats the moon by orders of magnitude even at `T` ≈ 0.01, so the key
  stays the same light. `s_dir`'s ambient keeps the view's own ambient (not scaled: the `AmbientLight` is already the
  ground's), its `sun × sky_fill` part scales with the transmitted sun.
- **The host** (`mw_environment_bevy/src/water.rs`): `app.try_register_required_components::<SunLight,
  WaterLightTransmittance>()` and the same for `MoonLight` (Bevy 0.20 `App::register_required_components`,
  `bevy_app/src/app.rs:1080`, the non-panicking twin of `:952`: it must run before the first `SunLight` exists, i.e. at build, before `spawn_sky`'s Startup), and one system in `PostUpdate`
  `.before(WaterSystems::Medium)` (`CurrentSky` is written in `Update`, `SkySystems::Apply`) that writes each light's
  value only when it changes: `sky_light_transmittance(&sky.0.sun / moon, raster)` with `raster =
  ActiveRenderPath.0 == RenderPath::Raster`. The pure function: not raster → `Vec3::ONE` (Solari's light is the
  ground light already: twice would darken it); raster → `transmittance / tint` per channel, `0` where `tint <= 1e-6`
  (that channel of the light is 0 anyway). The division is needed because the raster light's colour is `tint`
  (`sf_sky_bevy` `write_light`) and the moon's `transmittance` already holds its tint (`sky.rs` `moonlight`:
  `brightest.transmittance * tint`); the sun's tint is 1. `sf_sky_bevy` and `sf_sky` stay untouched.
- **Accuracy.** The CPU value is at `observer_altitude` (default 0, `sky.rs:68`: the atmosphere's ground, which
  `place_atmosphere` puts at `sea_level`), the shader's at the pixel (clamped up to the ground, so every underwater
  pixel reads the ground value): exact for the sea; for inland water some 100 m up the CPU value is a little darker
  (Guess: a few % at a grazing sun, negligible above ~10°; not measured). The CPU quadrature errs < 0.5% at the horizon
  (`sky.rs` `TRANSMITTANCE_SAMPLES`). Same medium as the LUT (`weather.medium()`); the disk fraction
  (`sf_sky/src/atmosphere.rs:305`, a circular-segment area) matches the shader's `calculate_visible_sun_ratio`
  (`bevy_pbr/src/atmosphere/functions.wesl:315`, called at `pbr_lighting.wesl:940`).
- **No tunables, no perf row:** a physical factor, two `Vec3` per frame on the CPU, nothing on the GPU. No saved type.
- **Tests.** `sf_water_bevy` (beside `caustics_tests.rs` / `shafts_tests.rs`, pure): a white 1000 lx sun 60° up with
  `WaterLightTransmittance((0.3, 0.2, 0.1))` gives the pair `(300, 200, 100)` and `surface_sun` = `sun_term` of it;
  `ShaftsFrame::of` over it has `e_key` = today's × `(0.3, 0.2, 0.1)`; absent or `ONE` = today's exactly; a sun 2° up
  at 100 klx with `T = (0.05, 0.02, 0.01)` beside a moon 40° up at 0.3 lx with `T = 0.8` stays the key (`key_light`
  index 0). `mw_environment_bevy` (water.rs tests): `sky_light_transmittance` returns `ONE` off
  raster, the sun's `transmittance` on raster, the moon's `transmittance / tint` for a tint `(1.2, 0.9, 0.8)`; an app
  with `CurrentSky`, `ActiveRenderPath` and one `SunLight` + `DirectionalLight` gets the component (required) and, after
  one update, its value from the sky (raster) or `ONE` (Solari).
- **Owner check:** none of its own. WA-20 (shafts) and WA-19 (caustics) at a low sun show it; their entries gain one
  line once built ("at 18:30 the shafts are orange and dim, not white").
- **As built (U3-T, 2026-11-29).** `WaterLightTransmittance` in `sf_water_bevy/src/lib.rs`; `caustics.rs` `LightItem` +
  `light_pairs` apply it, `medium.rs` `surface_sun(&pairs)`; the five readers query `LightItem` (the medium extract one
  query with the cookie). Host: `mw_environment_bevy/src/water.rs` `add_light_transmittance` (`try_register` on
  `SunLight`/`MoonLight`, `light_transmittance` before `WaterSystems::Medium`, no sky = nothing, no path resource =
  raster) and `sky_light_transmittance`. Tests: `caustics_tests` `pairs_carry_the_atmosphere_share`,
  `a_dimmed_low_sun_stays_the_key`; `shafts_tests` `e_key_takes_the_atmosphere_share`; `medium_tests`
  `below_light_takes_the_atmosphere_share`; host `light_transmittance_tests` (pure + app, raster and ray-traced).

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
| `water.waterline.soft` | bool | - | on | Owner 2026-11-29 (soft line) | U4e |
| `water.waterline.soft_band` | ratio | 0.002-0.05 | 0.019 | Owner 2026-12-16 (Sierra Water 0.015; screen heights) | U4e |
| `water.waterline.soft_dark` | ratio | 0-1 | 0.35 | Owner 2026-12-16 (Sierra Water 0.64) | U4e |
| `water.waterline.soft_sky` | ratio | 0-1 | 0.22 | Owner 2026-12-16 (Sierra Water 0.105) | U4e |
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

Caustics (`water.caustics*`, U5) and shafts (`water.shafts*`, U6) rows: [water-caustics.md](water-caustics.md#tunables),
[water-shafts.md](water-shafts.md#tunables).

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

U5 and U6 rows: [water-caustics.md](water-caustics.md#performance), [water-shafts.md](water-shafts.md#performance).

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
- **WA-19** caustics and **WA-20** shafts: [water-caustics.md](water-caustics.md#verification-owner-visual-checks),
  [water-shafts.md](water-shafts.md#verification-owner-visual-checks).
- Entries: `bevyrrowind/docs/visual-checks/terrain-water.md`. DLSS may smear a fast-moving line (research §7 note);
  if WA-11 shows it, a follow-up slice moves the meniscus after the upscale.

## Later

Bubbles and particles (interior pools are in the CPU query since IP-1), fog on translucents underwater (U6d
gives them the stand-in, no water fog yet; now `water-translucents.md`, WT), swim physics (3.6). Shafts follow-ups: point lights and torches in the
shaft volume, Medium screen-space rays toward the refracted sun (Mitchell, GPU Gems 3 ch. 13; `sf_atmos_bevy/src/shafts.rs`
does it in air), shafts from a second water body in view; refracted shadow lookup (CSM at the surface entry point
`p + t0 · z / t0.y` (t0.y < 0: back up the refracted ray), once the floor's own shadow moves too; U6-V); the beam's slant path `exp(−σ_t z / |t0.y|)` instead
of U3's `Kd` (1 to 1.5 × the path; with U3). The U3 gap (U6-V: the water's terms read a raster light above the
atmosphere, too bright and white at a low sun) is closed by U3-T (2026-11-29, above). The lightning flash
(`sf_weather_bevy` `LightningLight`) carries no `WaterLightTransmittance` (U3-TV): the weather plugin could insert it
from the flash's direction (weather system, not water). Caustics follow-ups: reflected caustics on hulls and piers above the
water (Crest has none), a slight RGB split (dispersion, Abyssal Garden's three taps) if WA-19 asks for it, caustics on
translucents and particles.
