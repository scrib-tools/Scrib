# Underwater froxel shafts (U6)

Split out of [water-underwater.md](water-underwater.md) on 2026-11-28 (DOC-U56, spec size): that file keeps Goal, Design,
Plan, Canonical technique, the U1-U4/U2/W-LENS sections and the shared tables; caustics (U5, `caustics_at`, the depth
planes) are [water-caustics.md](water-caustics.md). Grandparent: [water.md](water.md). Ledger: `docs/ledger/water.md`.
Wiki: `docs/wiki/engine/terrain-and-water.md`.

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
- **As built U6a** (2026-11-29): `sf_water/src/shafts.rs` + `shafts_tests.rs` (11 exact tests, the list above, plus the
  default grid's ~12 % slices). `column` takes a `ShaftsRay { eye, dir, level }` and `ShaftsLight { e_key, t0, g }`;
  `volume_at` (slice 0 linear ramp, texel `s` at `(s + 1) / n`) and `rest` (`L_rest`) split `post_inscatter`;
  `ShaftsSettings::froxels(size, history)` builds the `sf_atmos::froxel` layout (clamped, per-froxel jitter, no lights).
  `shafts::TUNABLES` (near, far, strength) are registered by U6b2; `sf_water -> sf_atmos` added (deny ok, hakari no diff).
- **As built U6b1** (2026-11-29): `sf_water_bevy/src/shafts.rs` + `water_shafts.wesl` (`inject`; `integrate` under
  `INTEGRATE`). `ShaftsFrame` (extract: key light alone, `t0`, layout, a render-frame counter, origin cell) +
  `ShaftsBody` (band per camera); `prepare` runs only on a view carrying the post's `UnderwaterUniform` +
  `UnderwaterCaustics` (level, look × chop, swell, cookie reused), own per-view A/B + integrated textures (not
  `TextureCache`: a multi-view ping-pong could swap), `ShaftsHistory::step` (Bevy-free rule; a view not run is dropped).
  One compute pass, both dispatches, `water_shafts`. `g` is `WaterOptics::default().phase_g` until U6c. The integrated
  alpha is the mean T (unused). sf_water re-exports the froxel layout (no new dep). Tests: 4 unit + shader layout/twins.
- **As built U6b2** (2026-11-29): `mw_environment_bevy` `water.rs` `bind_shafts` registers `water.shafts` + its
  `FeatureSwitch` (Features panel, Water) and binds slices, history, near, far and strength live into
  `WaterShaftsSettings`; both lists are in `LANE_TUNABLES` and the app CATALOG. Part `watershafts` (`Kind::Live`:
  `--off watershafts` writes the switch off at CommandLine; `shafts` stays the sky's). Tests: `shafts_switch_and_tunables_live`,
  `off_watershafts_writes_its_live_switch_off`, perf `Off` flags.
- **As built U6c** (2026-11-29): `water_underwater.wesl` `SHAFTS` (group 1, group 2 beside `CAUSTICS`: the
  `Shafts` uniform, now shared in `water_common.wesl`, the integrated volume, the clamped trilinear sampler;
  `shafts::post_layout`, the group made in the volume's `prepare`). `fog` takes `shafts_inscatter` on both paths
  (analytic `max(ambient + sun − e_key, 0)`, `L_vol` with slice 0's ramp, `L_rest`; ray from the eye through the
  pixel's near point). Four post variants per (samples, format) and replace format, all queued; the pass takes the
  `SHAFTS` one only on a view with `ShaftsBindings` and that variant compiled (both prepares share a set, so the
  choice is made in the pass). `WaterLook::phase_g` (from `WaterOptics`) → `params.z` → `ShaftsUniform::g`
  (`ShaftsFrame::g` removed). Tests: `shafts_apply_matches_its_rust_side`, 5 compile jobs, the uniform test.
- **As built WA-20** (2026-11-29): scene `wa-shafts` (Seyda Neen, noon, clear; eye 4.5 m under, just north of the
  moored `ex_de_ship`, 10 deg up toward the sun; docks 11 m west). App `scenes::shafts_reach_tests` (ignored, install):
  Under on all 1200 wave frames, High 160×90×48, optics `coastal` (`phase_g` 0.8), sun 68 deg; sun rays vs the real
  meshes inside cascade 2: view ray half lit, half in the hull's shadow, the docks' too. Awaiting owner.

## Tunables

Same rules as the parent's [Tunables](water-underwater.md#tunables): declared with `def!` (unit, range, source), host-bound live, census must pass; graphics-page and `sg.water` membership there.

| Name | Unit | Range | Default | Source | Slice |
|---|---|---|---|---|---|
| `water.shafts` | bool | - | on | Owner 2026-11-17 (Plan U6) | U6b |
| `water.shafts.slices` | count | 16-128 | 48 | Guess (U6-R §1: ~12 % slices to 64 m; `sg.water`: 64 on Ultra, off below High) | U6b |
| `water.shafts.near_m` | m | 0.1-1 | 0.25 | Guess (below the atmosphere's 0.5 m: a swimmer's arm's length) | U6a |
| `water.shafts.far_m` | m | 16-128 | 64 | Guess (clear sea visibility; U5's view fade ends at 100 m) | U6a |
| `water.shafts.history` | ratio | 0-0.95 | 0.8 | Guess (U6-R §4: ~5 frames, 0.1 m of pattern motion at 120 fps) | U6b |
| `water.shafts.strength` | ratio | 0-2 | 1.0 | Industry (physics: the caustic ratio at the froxel's depth) | U6a |

## Performance

Same basis as the parent's [Performance](water-underwater.md#performance) (RTX 4060 laptop, High, 1440p + DLSS Q); the first cuts if over budget are listed there.

| Slice | When | Est. GPU ms | Budget |
|---|---|---|---|
| U6b inject + integrate | under or split, High/Ultra | ~0.13 (691k froxels: the atmosphere's 0.13 for 922k × ~1.3 for the caustic, CSM, cloud-cookie and band taps) | "Underwater" High +0.1 / Ultra +0.15 |
| U6c apply | under or split | +0.005 (one volume sample) | inside the same row |
| U6d atmosphere skip | fully under | −0.13 | net U6 ≈ 0 fully under; `Split` pays +0.13 |

## Verification (owner visual checks)

Entries: `bevyrrowind/docs/visual-checks/terrain-water.md` (parent: [Verification](water-underwater.md#verification-owner-visual-checks)).

- **WA-20** shafts (after U6c, with WA-19's caustics on): clear sea, sun high, fixed hour and weather, camera 3-5 m under
  near a hull or pier, looking toward the sun and then down; live toggle Ctrl+F3 Water "Underwater light shafts", one line
  on screen naming the live arm. Reachability first (loop rule 4): a headless test over the real content proves the scene
  camera is `Under` on High with the sun above the horizon at the hour, the body's `phase_g` > 0, and a shadow caster
  (a hull or pier mesh that casts shadows) within the CSM's first cascades in view. Questions: do the shafts follow the
  waves without smearing? do they line up with the floor caustics? do they stop in the hull's shadow? looking down and
  away from the sun, is the water no darker than with the switch off (U6 "Apply", look consequence; if it is, lower the
  body's `phase_g`)?
