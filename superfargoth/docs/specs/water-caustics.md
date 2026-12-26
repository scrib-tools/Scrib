# Underwater caustics (U5)

Split out of [water-underwater.md](water-underwater.md) on 2026-11-28 (DOC-U56, spec size): that file keeps Goal, Design,
Plan, Canonical technique, the U1-U4/U2/W-LENS sections and the shared tables; shafts are [water-shafts.md](water-shafts.md).
Grandparent: [water.md](water.md) (optics, water pass, budgets). Ledger: `docs/ledger/water.md`. Wiki: `docs/wiki/engine/terrain-and-water.md`.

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
- **As built U5a** (2026-11-28): `sf_water/src/caustics.rs` + `caustics_tests.rs` (10 exact tests). Convention the raster
  must keep: grid point `(i, j)` at `x0 = (i, j)·h`, target texel `(i, j)` covers `[i, i+1)·h`, vertex at uv `u / L`;
  triangles `(i,j)(i+1,j)(i+1,j+1)` and `(i,j)(i+1,j+1)(i,j+1)`. Also `PlaneMix` (the receiver's plane blend), `refract`,
  `normal_from_slopes`, `flat_refracted`, `view_fade`. The fold test shifts the sine half a cell (cell midpoint on the
  crest) so the finite difference folds at 1.0065 × the focus; `caustics::TUNABLES` holds the six U5a rows.
- **As built U5b1** (2026-11-28): `sf_water_bevy/src/caustics.rs` + `shaders/water_caustics.wesl` (raster, and the resolve
  under the `RESOLVE` def: its own two-entry layout, as the margin target is the raster's attachment). Per plane: clear the
  margin target, draw `6N²` vertices with the plane as `instance_index`, resolve into array layer `k` (a fullscreen
  draw: `R16Float` is not a storage format). Tier: `WaterQuality::caustics(planes)` (spec's `caustics()` takes the tunable:
  Medium caps at 2, High/Ultra at 8). Frame guard: `CausticsGuard` keeps an extract tick (`CausticsFrame::tick`), not
  `FrameCount` (no `bevy_diagnostic` dependency; same once-per-frame effect). Key light found in `extract` from the
  `(DirectionalLight, GlobalTransform)` query. Not host-bound yet (U5b2): defaults on. Tests: `caustics_tests.rs` (5) +
  `shader_tests.rs` `caustics_pass_matches_its_rust_side`.
- **As built U5b2** (2026-11-28): `mw_environment_bevy/src/water.rs` `bind_caustics` (from `bind_medium`) binds `water.caustics` (+ the
  `CAUSTICS` switch) and the 9 other rows live into `WaterCausticsSettings` (incl. `look`); the tier is the existing
  `bind_quality` `WaterQuality`. Part `caustics` (`mw_game_core` `Part::Caustics`) maps to the switch as `Kind::Live(&[])`
  (`--off caustics` writes it off at `CommandLine`, the panel brings it back). Both tunables lists are in the devtools
  catalog. Tests: `caustics_switch_and_tunables_live`, `off_caustics_writes_its_live_switch_off`, the `perf.rs` flag test.
- **As built U5c** (2026-11-28): the array is a main-world image now, `WaterImages::caustics` (`caustics_image`: every texel 1
  until the raster runs, array view, repeat + linear; `size_caustics` follows the tier, the stand-in 1x1x1 on Low), which the
  raster draws into by layer and the material binds at 114/115. `water_common.wesl` `caustics_at` / `caustics_uv` / `caustics_mix`
  / `caustics_fade` / `caustics_view_fade` (twins of `lookup_uv`, `PlaneMix`, `fade`, `view_fade`); `water_material.wesl`
  `caustics_from_above` on the front face. Changes vs above: `∇η_long` is the pixel's own surface point's long-cascade slopes
  (no extra taps; the swell varies over tens of metres), `V_csm` × the light's cookie under `LIGHT_TEXTURES` (Bevy's rule
  copied); slots in `WaterCausticsSlots` (`caustics_light`: `s_dir` from `surface_sun` and `view_ambient` + sky fill), new
  tunable `water.caustics.strength`. Fixed a U5b1 bug: the raster took `fft.count - 1`, cascade 2 (16 m) on High, where the
  FFT skips a swell cascade each frame; now the last layer. Tests: `caustics_slots_carry_the_frame`,
  `look_carries_the_optics_caustics`, `caustics_image_follows_its_dims`, `caustics_apply_from_above_matches_its_rust_side`.
- **As built U5d** (2026-11-29): `sf_water_bevy/src/caustics_below.rs` + `shaders/water_light.wesl` (`csm_at`, `cookie_at`: shared with
  U6). Changes vs above: the post's group 1 binds the passes' `WaterParams` (slots, phases, sizes) instead of a separate `Caustics`
  uniform; its own small `UnderwaterCaustics` uniform carries the camera body's look × chop, rest level (ocean `WaterFrame::level`, a
  surface's `level`), swell and the key light's cookie (`local_from_world` = inverse affine). A bed pixel = the opaque snapshot drew and
  the scene depth is not nearer than it. Pipelines `CAUSTICS` on/off per variant, both warmed; a view takes the caustics variant only
  when compiled and every input is ready, else the plain post. Tests: `caustics_from_below_matches_its_rust_side`,
  `caustics_below_uniform_follows_its_body`, 4 new naga variants. No GPU timing yet (WA-19).
- **As built WA-19** (2026-11-29): scene `wa-caustics` (Seyda Neen docks, eye 3.2 m over `ex_de_docks_center`'s west edge, 27 deg
  down onto the 1-2 m shelf). App `scenes::caustics_reach_tests` (ignored, install): ocean at the eye and 1 m under, High 4 × 256²,
  view ray on `LAND` 1.8 m deep at 11 m (fades 1), shore-baked optics coastal (caustics 1.0), sun 68 deg at noon / 11 deg at 18:30 on
  `view`'s day 172. Not proven: the storm's direct share, the docks' CSM shadow. Awaiting owner.
- **As built U5-P (2026-12-06, GPU cost; perf-regression audit 2026-11-30 measured `water_caustics` 0.68 ms on the Balmora
  walk).** The raster landed each triangle's three corners in every vertex (the "Ratio" bullet: no derivatives), so a grid
  point was refracted 18 times per plane, 72 times a frame on High (4.7 M refractions, two `textureLoad` each). **Land once**
  (`water.caustics.land_once`, live, default on): a landing pass (`water_caustics.wesl` `landing` under `LANDING`, a
  fullscreen draw into an `N²` `Rgba32Float` target, `caustics.rs` `Targets::landing`) refracts each grid point once per
  frame and stores the plane-free parts of `landing`, `(D.xz + s·η, s − f)` with `s = t.xz/max(−t.y, MIN_DESCENT)` and `f` the
  flat sea's (twin `sf_water::caustics::landing_parts`, test `landing_parts_rebuild_the_landing_on_every_plane`: equal to
  `landing` within 1e-5 m on 8 planes, flat water exactly 0); the raster under `LAND_ONCE` (binding 4) reads its corners
  there and lands them at `x0 + offset + z·per_metre`. Same maths in another order: look-neutral; off = the per-corner raster.
  **Plane rotation** (`water.caustics.every_plane`, live FeatureSwitch "Caustics: every plane every frame", default on =
  every plane every frame): off redraws `ceil(P/2)` planes a frame round robin (`CausticsFrame::planes_drawn`, test
  `half_the_planes_round_robin_when_not_every_plane`: each plane within 2 frames; all on fresh targets), the others keep
  their last pattern (the FFT already alternates its swell cascades on High). Not look-neutral (a receiver between two planes
  of different ages blends two moments of the pattern): off is opt-in until owner check WA-25. Both arms of both switches are
  compiled at startup. Expected (not measured; no GPU-free counter): land once -0.3 to -0.45 ms of the 0.68 (the vertex
  work; triangle setup and the resolves stay); `every_plane` off halves the rest.

## Tunables

Same rules as the parent's [Tunables](water-underwater.md#tunables): declared with `def!` (unit, range, source), host-bound live, census must pass; graphics-page and `sg.water` membership there.

| Name | Unit | Range | Default | Source | Slice |
|---|---|---|---|---|---|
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
| `water.caustics.land_once` | bool | - | on | Guess (perf switch; off = the per-corner raster) | U5-P |
| `water.caustics.every_plane` | bool | - | on | Guess (perf switch; off = half the planes a frame, opt-in until WA-25) | U5-P |
| `water.caustics.depth_mode` | choice | planes, mip | mip | Owner 2026-12-14 (HDRP's form beside the planes); 2026-12-15 default mip (measured -0.49 ms GPU) | U5-P2 |
| `water.caustics.mip.plane_m` | m | 0.5-30 | 5 | Industry (Unity HDRP 17.7.0 `WaterSurface.cs` `virtualPlaneDistance`) | U5-P2 |
| `water.caustics.mip.blend_m` | m | 0.05-10 | 1 | Industry (Unity HDRP 17.7.0 `WaterSurface.cs` `causticsPlaneBlendDistance`) | U5-P2 |
| `water.caustics.sun_disc_deg` | deg | 0-2 | 0.53 | Industry (GPU Gems 1 ch. 2: 0.53); look WA-52 passed 2026-12-26, +0.014 ms | U5-S1 |
| `water.caustics.mip.downsample` | bool | - | on | Industry (HDRP `GenerateMips` every frame); off = a debug arm, the lower mips keep what they hold (BG-289) | U5-P2 |

### The sun's size (U5-S1, 2026-12-26; BG-297, perhaps BG-92)

`water.caustics.sun_disc_deg` (default 0.53 = the real sun, since 2026-12-26; 0 = a point sun, the picture before). The resolve makes each texel the
mean of the texels the sun's disc covers on its plane: radius `θ/2 / n_w · z / (−t0.y)` (Snell for small angles, over the slant way
down; 1.2 texels at 5 m on High), a one-texel ramp at the rim, wrapped at the tile. No extra pass; the twin is `soften`.

**Why.** Offline (Python twin of the raster with our spectrum, wind 8 m/s, the 5 m plane, against a surface sampled 16 times finer under a
real sun): correlation with the truth 0.78 today, 0.91 with the disc; power in the finest half of the frequencies 24 % -> 2 % (truth 1 %);
correlation with the next frame at 60 Hz 0.63 -> 0.86 (truth 0.90). So the white noise is what a point sun and one sample per texel
leave; not yet confirmed in the game. Drawing the raster at twice the resolution gives 0.93 (10 % fine power) for 4x the triangles
and fill: not built.

#### Industry comparison (opened 2026-12-26)

- [GPU Gems 1, ch. 2](https://developer.nvidia.com/gpugems/gpugems/part-i-natural-effects/chapter-2-rendering-water-caustics) (Guardado,
  Sanchez-Crespo 2004): the sun as a disc of 0.53 degrees. Taken: the angle.
- [Ray Tracing Gems II, ch. 30](https://developer.download.nvidia.com/ray-tracing-gems/rtg2-chapter30-preprint.pdf) (Yang, Ouyang 2021) 30.3: its
  Procedural Caustic Mesh is our raster (a triangle grid landed on the bed, brightness by area), advised for lakes and oceans; soft
  water caustics from lights with a size, by random rays gathered over frames. Ours sums the disc in one frame: no history, no lag.
- [Yuksel and Keyser 2009](https://www.cemyuksel.com/research/heightfield_caustics/): each water sample leaves a square of one texel, gathered in
  two passes over 7 x 7. Not taken: at 5 m only 6 % of our light lands inside that window, and without the window its grain is 41 %.

#### Reuse check

Nothing in Bevy or on crates.io (see "U5: caustics"); a few lines in our own resolve. The `sun_disc_deg` of 2026-12-14 was
another thing: a coarser raster to save time (removed, ledger `perf.md`).

#### Owner

2026-12-26: "let's try the sun blur on caustics, I'll check the difference in a test scene". Check WA-52, same day: "yeah it fixes it. 0.53 works, but high values also work, they just produce softer results. hopefully it's not costly." Its GPU cost is +0.014 ms (`docs/ledger/perf.md`), so 0.53 is the default.

### Depth modes (U5-P2, 2026-12-14)

**Default (owner 2026-12-15): `mip`**, the one-plane mode, measured -0.49 ms GPU; `planes` stays a choice (the kit's A/B, `--set water.caustics.depth_mode=planes`). No graphics preset sets it.

The raster's cost is its fill: each landed triangle blends `|A|/h²` fragments, and the deep planes spread the 4 m
cascade's light wide. Counted on the twin (`sf_water` `measure_raster_fill_per_plane`, default sea, High 256², sun 49 deg):
0.10 / 0.45 / 3.36 / 27.4 M fragments on the 0.5 / 1.44 / 4.16 / 12 m planes (31.3 M; Medium's 2 planes 0.04 M).

`water.caustics.depth_mode = mip` is the form of Unity HDRP's Water System (the one production system found that derives
caustics from the live waves; research `caustics-industry-2026-12-14.md`; read as a technique reference only, Unity
Companion License, no code or tables copied: HDRP 17.7.0, Unity-Technologies/Graphics `09e812d2`,
`Runtime/Water/Shaders/WaterCaustics.shader`, `HDRenderPipeline.WaterSystem.Simulation.cs` `EvaluateWaterCaustics`,
`Shaders/UnderWaterUtilities.hlsl` `EvaluateSimulationCaustics`, `HDRenderPipeline.WaterSystem.Utilities.cs`). The same
raster and resolve draw ONE plane at `mip.plane_m` (array of 1 layer); a downsample chain builds mips `0..=log2(N) − 6`
(HDRP's MaxLOD: 2 on 256², 1 on 128²) every frame after the resolve: one fullscreen render pass per level, each texel the
2×2 box of the level above (`water_caustics.wesl` `downsample`; the classic render-pass chain, as Bevy's bloom builds its
mips; HDRP's `GenerateMips` is the same box). Render attachments only, so every adapter gets the mips (no storage usage).
Bevy's compute generator (`bevy_core_pipeline::mip_generation`, single-pass downsampling, storage writes) was used first and
lost the GPU device in live runs (BG-289); `water.caustics.mip.downsample` off skips the chain (the lower mips keep a flat 1)
to tell a chain fault from a receiver fault. Cost: 128² + 64² fragments of 4 loads, two passes (< 0.01 ms expected). Each receiver (from above, from below, the shafts: all through
`caustics_at`) at depth `d` takes `w = saturate(d / mip.blend_m)`, reads the plane at mip `(1 − w)·max_lod`
(trilinear) and applies `1 + w (c − 1)` (twin `sf_water::caustics::MipBlend`): shallow receivers get a blurred, faint
pattern, deep ones the sharp plane. The slots carry the mode as `caustics5.zw` = (blend, max LOD), 0 with planes. The
depth fades, the sun offset and the swell term are unchanged. Twin fill at the default 5 m: 4.82 M fragments, 131 k
triangles (one plane). Differs from the planes: one focus depth for every bed (HDRP's choice); the look is the owner's (WA-26).
A sun-disc coarse raster tried first the same day was removed (own invention; ledger `perf.md`).

## Performance

Same basis as the parent's [Performance](water-underwater.md#performance) (RTX 4060 laptop, High, 1440p + DLSS Q); the first cuts if over budget are listed there.

| Slice | When | Est. GPU ms | Budget |
|---|---|---|---|
| U5b raster + resolve | sun up, a body with cascades shown | 0.02-0.04 (4 × 130k triangles; resolution-independent) | water.md "Caustics": 0.03 / 0.05 |
| U5c apply from above | water pixels | +0.01-0.02 (2 fetches + 1 CSM tap) | inside the same row |
| U5d apply from below | under or split | +0.02-0.04 | inside the "Underwater" row |

## Verification (owner visual checks)

Entries: `bevyrrowind/docs/visual-checks/terrain-water.md` (parent: [Verification](water-underwater.md#verification-owner-visual-checks)).

- **WA-19** caustics (after U5c, U5d): a shallow sandy bed 1-4 m deep in clear sea at noon, seen from the dock and from
  1 m under; clear and `--weather thunderstorm` (choppy: stronger, finer), a dusk hour (fading); live toggle Ctrl+F3
  Water "Caustics". Reachability first (loop rule 4): a headless test over the real content proves the scene camera's
  body is the ocean with cascades on High, its region's `WaterLook::caustics` > 0, the sun above the horizon at the hour,
  and a receiver (`LAND` heights) within `depth_max_m` below the surface in view. Questions: pattern follows the waves?
  strength right in calm vs storm? none under the dock's shadow? no shimmer on far beds?
