# Shadows

## What it does

Sun shadows are stock Bevy 0.20 cascades with our split layout, world-unit PCSS and contact shadows (vendored
`bevy_pbr`). Past the cascades the terrain shadows itself (far shadow map). Lamps get a few budgeted cube maps; a face is
redrawn whole when anything in it changed and skipped otherwise. There is no static caster cache in the game (below).
Everything else is unshadowed.

## How it works

- **Sun cascades.** `SunLight` is a `DirectionalLight` with `shadow_maps_enabled`, spawned in
  `superfargoth/crates/sf_sky_bevy/src/lib.rs:458`. Its `CascadeShadowConfig` comes from `CascadeSplits` (PSSM
  practical split, `cascades.rs:17`), built by the game per preset (`bevyrrowind/crates/mw_exterior_bevy/src/exterior.rs:1298`,
  table at `:1693`: Low 3 cascades/160 m, Medium 3/190, High 3/205, Ultra 4/280; 2 cascades (F2) measured no win with the
  hold, opt-in `--sun-cascades 2:205`; values now in `sg.shadows`, `graphics_presets.ron`). High and Ultra split at
  λ 0.80 / 0.85: the first cascade ends at 18.5 / 14.1 m, texels 2.15 / 1.66 cm at 2048², 60° (F5's 0.92 was reverted
  after SH-39, worse from afar; spec `distant-shadows.md` "Near-camera resolution"). Bevy still fits and texel-snaps each cascade.
- **Far-cascade hold (F3, 2026-11-15).** Cascades from index 1 keep last frame's padded fit and map until the camera
  moves 4 m, turns 3°, the sun moves 0.1° or 4 frames pass, or (F7, opt-in since SH-42: off by default) a skinned, morphed or moved caster can shadow its slice
  (`movers_shadow_slice`, cascades with texels up to `shadow.sun.hold.mover_texel_m` 0.10 m; `shadow.sun.hold.movers`): `hold_far_cascades` after Bevy's cascade build
  (`superfargoth/crates/sf_sky_bevy/src/cascade_hold.rs:90`), render-side skip `skip_held_cascades` (`:162`), decision
  logic Bevy-free in `sf_sky/src/cascade_hold.rs`. `shadow.sun.hold.spread`: two held cascades at their age limit take turns (`postponed`), so
  no frame redraws both. Walk -1.0 ms on 3 cascades (ledger perf 2026-11-16). Opt-in: one encoder
  per cascade (F1, `BEVYRROWIND_CASCADE_ENCODERS=1`, `per_view_shadow_encoder_slot`, vendored `bevy_pbr/src/render/light.rs:3752`).
  The moon has its own 2 shorter cascades, shadows off until the sky says so (`lib.rs:473`, `write_light` `:654`).
  The sky turns sun shadows off in interiors and at night (`write_light`); sun and moon use `RenderLayers::none()` indoors.
- **Stepped sun direction (BG-2, 2026-11-29, on).** `apply_lights` (`superfargoth/crates/sf_sky_bevy/src/lib.rs:782`) writes
  each sky light's `Transform` from a held direction (`:813`, `:822`, `set_if_neq`), not the sky's: `sf_sky/src/sun_step.rs`
  `DirectionStep::update` keeps it until the sky has turned more than `shadow.sun.step_deg` (0.1°), then jumps. Between
  jumps the light basis is bit-identical, so Bevy's texel-snapped cascades hold still; before, the basis turned every frame
  and edges crawled `r x omega` (r from the floating origin's cell centre, the basis pivot: ~15 cascade-0 texels/s at
  100 m at time scale 30). Shading and the sun disk step too (0.1° = 5 % of the 2° disk). A jump turns more than the
  hold's 0.1° sun threshold, so it releases held cascades once. Off (`shadow.sun.step off`) = continuous.
  `shadow.sun.anchor` (BG-522, off, owner's look open): each turn moves every cascade's texel grid so that it stays put at the camera
  (`turned_grid`, `sf_sky/src/cascade_hold.rs`; the nearest cascade is refitted for it by `hold_far_cascades`), so small steps or none no longer crawl.
- **Sun/moon gate (on by default (owner 2026-11-17); ROADMAP 1.25 CW-8).** The light the elevation rule lets cast keeps its
  cascades only while its shadow shows: contrast `c = E_direct / (E_direct + E_fill)` (`sf_sky/src/sun_gate.rs:176`),
  `E_direct` = ground illuminance on a receiver facing the light x the cloud shadow map's mean
  (`SunLightOcclusion`, filled by the game, `mw_environment_bevy/src/render.rs:333`, from `sf_atmos_bevy::mean_cloud_shadow`);
  `E_fill` = both lights' single-scattering sky fill (`SkySettings::sky_fill`, `sky.rs:282`; cloud cover dims it with
  the light, as Bevy's env map is lit by the light) + the other light on level ground + π x ambient floor. Weight 0 at
  c <= 0.05, 1 at >= 0.15 (`shadow.sun.gate.contrast`, `Guess`, the lamp gate's), holders x 1/0.8; the strength moves
  toward it at most 1/3 s (`shadow.sun.gate.fade_s`), a fresh caster starts at its weight; strength 0 = maps off (far
  shadows follow: they key on the flag). The strength goes to the vendored `DirectionalLightShadowFade` (own patch
  "CW-8", `vendor/README.md`): cascades, the material's far-shadow factor and contact shadows fade together. Glue
  `apply_lights` (`sf_sky_bevy/src/lib.rs:723`) + `gate_light` (`sun_gate.rs:64`); stats `SunShadowGateStats` (in the
  screenshot lighting log). By day every weather stays at full strength except the last ~30 min of low sun in fog,
  rain, snow, thunder, ash, blight and blizzard; at night a dim moon (< ~1.5 lux against the 4-nit floor) drops its 2
  cascades (ledger 2026-11-16). Switch: `BEVYRROWIND_SUN_SHADOW_GATE=1` (`render.rs:34`). Not faded in the band:
  froxel fog shadows (own CSM sampling).
- **PCSS and filter.** `DirectionalLight::soft_shadow_size` = 10 cascade texels on High/Ultra (`exterior.rs:1588`,
  `SOFT_SHADOW_SIZE` `:1305`); the penumbra is world-metre scaled by our shader patch (vendor row "H2",
  `superfargoth/vendor/README.md:20`). Filter: Hardware2x2 on Low, else `auto` = Temporal with a jittered camera (TAA/DLSS), Gaussian without; `shadow.filter.stable` on (opt-in; default off since the owner preferred temporal, SH-40/41) = Gaussian with the stable kernels everywhere (F6: taps turned by the world-anchored shadow texel, IGN with no frame term; unrotated sun blocker search)
  (`sf_sky_bevy/src/quality.rs` `shadow_filter`; vendored `shadow_sampling.wesl` `anchored_rotation_matrix`; `upscale.rs` parks Temporal to Gaussian without `TemporalJitter`). Shadow views are never jittered (`bevy_render/src/view/mod.rs:1320`).
- **Contact shadows.** Bevy `ContactShadows` on the camera (Medium 8 steps, High/Ultra 16, length 0.3 m; Low off,
  `exterior.rs:1532`) plus `contact_shadows_enabled` on the sun (`SunShadow`, `lib.rs:201`). Lamps get them only
  on High/Ultra, capped at `shadow.lamp.contact_max = 8` top-ranked lamps (`PointShadowBudget::contact_shadows`,
  `exterior.rs:1544`). Vendored `pbr_functions.wesl` (`SH-14` / Bend SSS upgrade, 2026-11-20) runs a single-fetch
  (`depth_sample_nearest` in DLSS `main_pass_viewport` pixel space, vendor row "RO-11") screen-space-clamped march
  (`min(length, max(0.03, view_dist * 0.05))`) with distance-aware thickness, normal start bias, sub-pixel & far
  distance early-outs (`28 m` local / `60 m` sun), and smooth ray-end / thickness / screen-edge feathering.
- **Far shadows.** `sf_terrain_bevy` computes a texel-snapped far shadow map from the height clipmap
  (`superfargoth/crates/sf_terrain_bevy/src/far_map.rs:1`); proxies, impostors and the fog's froxels read it
  (`exterior.rs:1240`, `:1254`). Terrain itself marches 18 camera-independent geometric heightfield steps (`FAR_FIRST_M = 4.0`,
  `far_shadow.wesl`, RO-20 swimming fix 2026-11-20) and blends smoothly into the far shadow map over `560–700 m`.
- **Extra depth views** (precipitation occlusion, surface-weather shelter) ride Bevy's shadow pass as subviews
  (`sf_sky_bevy/src/sun_view.rs:108`, `add_sun_view`); they invent no private state.
- **Lamp shadow budget.** Lamps carry `BudgetedShadow`; `budget_shadows` (`sf_sky_bevy/src/shadow_budget.rs:432`)
  ranks the shown lights of the viewer's `RenderLayers` all around the viewer, on screen or not, by `importance`
  with hysteresis (`:242`, `pick_shadowed` `:268`), and gives at most `PointShadowBudget::max` a cube map. Turning the camera
  changes nothing; a timed fade (0.3 s) happens only when a shining light gains or loses its slot, else the fade follows
  distance (`PointLightShadowFade`). A light just lit (hidden the frame before: relit, streamed in; `JustLit`) skips it: full
  shadow once its map is drawn (BG-228). Budget edge (2026-11-30, owner: far census shadows appeared only up close): when more
  lights compete than `max`, the picked ones near the cut fade by `PointShadowBudget::budget_edge_fade`, the distance band
  moved to where the budget ends (`cut` = best score left out; strength `(1 - sqrt(cut/score)) / (1 - fade_start/fade_end)`,
  Godot/UE/HDRP distance fade), so a slot changing hands never pops; `PointShadowBudgetStats` (candidates, picked,
  edge_faded) feeds the v2 log line and gauges `local_shadows/candidates|edge_faded`. Holders carry stock `NoFrustumCulling` (+ `ShadowHeldOffscreen`), so Bevy
  keeps their caster lists, face views and cached cube while they are off screen; the vendored refresh rule draws
  nothing for a holder whose range sphere is in no camera frustum (`vendor/README.md` "SH-21b"). Game numbers (`sg.shadows` in `bevyrrowind/base/records/graphics_presets.ron`):
  `shadow.lamp.count` Medium 48 (16 before 2026-11-30), High 48, Ultra 48, Low 0; under the atlas it is the cap, below `shadow.lamp.atlas.max_lamps`
  (48; `shadow_budget.rs` `effective_max`, F4; before F4 the atlas ignored it); fade 35-45 m (`render.rs:37`).
  `drop_stale_light_views` (`:364`) frees face views of lights that lost a map (a Bevy 0.20 leak).
- **Contrast gate (on by default (owner 2026-11-17); ROADMAP 1.23b).** `ShadowContrastGate` (`shadow_budget.rs:141`, tunables
  `shadow.lamp.day_gate*` `:96`): outdoors (viewer has a `SkyCamera`; interiors unchanged) each candidate's importance
  and shadow strength are multiplied by a weight of its shadow contrast `c = E_lamp / (E_lamp + E_sky)`: `E_lamp` =
  steady lumens (`SteadyIntensity`, not the flicker) / 4πd² at a 2 m receiver (at most half the range) times Bevy's
  range window; `E_sky` = direct sun + moon on level ground + π x ambient floor (`sky_reference_lux` `:204`; the env
  map's sky diffuse is not counted, erring toward keeping shadows; the direct sun is counted even on sun-shadowed receivers, erring the other way under awnings). Weight 0 at c <= 0.05, 1 at c >= 0.15
  (`Guess`, Weber ~2 % raised for textured frames), holders' c counts 1/hysteresis times; weight 0 = no map. Noon: none;
  night: identical pick. Never touches a lamp's intensity (`ShadowReach` still blends range by shadow strength; the
  game's two reaches are equal). Switch: `BEVYRROWIND_LAMP_DAY_GATE=1` (`render.rs:24`).
  `shadow.lamp.day_gate.by_sight` (off, look SH-54, BG-120; `sf_sky/src/lamp_sight.rs`): counts the lamp's colour and the sky's fill, and
  ranks by how far a lamp's shadows are seen instead of by its range (the same at night). Gauge `local_shadows/gated` = lamps the gate left out.
  With it on, `LampPlacePlugin<G>` (`superfargoth/crates/sf_lamp_place_bevy/src/lib.rs`; game: `mw_environment_bevy/src/render.rs`) writes `ShadowPlace`
  on the gate's candidates by rays of the ground probe: how near the next surface is, and how much sun and sky reach what the lamp lights. A lamp under
  a roof keeps its shadow by day (look SH-55). Off, no ray is cast.
- **Face culling (on by default (owner 2026-11-17), night walk -0.46 ms; ROADMAP 1.25 CW-3b).** Vendored own patch "point shadow face culling":
  `point_shadow_faces_seen` (`superfargoth/vendor/bevy_pbr/src/render/point_face_cull.rs:83`) keeps a cube face only if
  its 90° pyramid (out to the range, widened by `shadow.lamp.face_cull.margin_deg` = 2°, `sf_sky_bevy/src/shadow_budget.rs:124`,
  for filter taps across seams) meets an active `Camera3d` frustum clipped to the light's sphere (face-plane separating
  test, conservative). Mask per light in `extract_shadow_caster_changes` (`light.rs:1327`): culled faces are not hashed
  and the mask joins the light's entity hash (re-extraction on change). `skip_unchanged_shadow_views` (`light.rs:1582`)
  never draws a culled face, keeps its map and keys; a dirty face back in view draws its light that frame, outside the
  budgets (`:1693`). A culled face still exists as a view: stock `check_point_light_mesh_visibility` (bevy_light, not
  vendored) still lists its casters, `prepare_lights` still makes its view; no hash, uniforms, batching, preprocessing,
  schedule, encoder or draw. Faces without casters already draw once (a clear) and stay clean. Switch:
  `BEVYRROWIND_POINT_FACE_CULL=1` (`mw_environment_bevy/src/render.rs:29`). Gauges `views/lamp_face/culled|revealed|drawn`
  (`sf_diag_bevy/src/views.rs`), debug line `bevy_pbr::shadow_refresh`.
- **Lamp shadow cache (opt-in, off; ROADMAP 1.25 CW-4, confirmed on GPU SH-31) + Single-encoder batched pass (CW-13a, SH-32).**
  `shadow.lamp.cache.enabled` (live; alias `BEVYRROWIND_LAMP_CACHE=1`) + `shadow.lamp.batched_pass` (live; alias
  `BEVYRROWIND_LAMP_BATCHED_PASS=1`). `sf_sky_bevy/src/lamp_cache.rs` gives each still slot holder
  `bevy_pbr::CachedPointShadowMap` + `ShadowMapCached` and turns its stock flag off (no stock scan, no hash); the budget
  holds its fade at 0 until every face is captured. One caster scan at admission, then only changed casters (spatial
  pre-reject, light-relative 1 mm, origin shifts invisible); skinned, morphed and `LampShadowMobility::Movable` always
  move, rigid ones settle after 1 s. Clean faces keep no view; mover faces restore static depth and draw movers only.
  With `shadow.lamp.v2` on, `local_shadows.rs` drives instead: each lamp's `CasterTable` (`sf_sky_bevy/src/caster_table.rs`) keeps
  per-face hash sums with every insert and remove, so a frame adds only the animated casters.
  CW-13a (`record_batched_point_shadows`, vendored `bevy_pbr`) collapses all active point/spot shadow views into one
  command encoder instead of 5 encoders/face in `Core3dShadows` (reversing CW-4's render-thread regression: −0.70 ms on
  `balmora_walk_night`, −0.37 ms `faster` on `census`; SH-32 confirmed).
- **Moved lamps (F2, 2026-11-29).** A cached lamp moved once its own position is 1 mm from where it was captured, with
  this frame's floating-origin shift of its `big_space` grid removed (`sf_sky_bevy/src/lamp_cache.rs:353` `moved_from`, `:362` `OriginShifts`
  per grid, so a left worldspace rebasing is no move; test at `:848`): it takes the moving path the same frame (Live Atlas; stock
  cube map without the atlas). It settles once it stayed within 1 mm of one place for `settle_time_s` (`:813`), never
  while `CarriedLight`. Settling, it keeps the live tiles its moving path drew there (`sf_sky/src/shadow_atlas/policy.rs:311`
  `settle_moving`, `lamp_cache.rs:989`) and samples them, fade held, until its static capture is confirmed (`:1603`);
  `shadow.lamp.cache.settle_handover` off = the old fade from 0 (A/B arm, SH-36).
- **Streamed statics and door fades (F3, 2026-11-29).** Scene batches are rewritten in place, so their producer reports
  each cell commit, stream-out and promotion as a box (`sf_scene_bevy/src/shadows.rs:102` `report_shadow_casters`, which reads a table only for a cell not reported yet ->
  `sf_world_bevy::StaticCastersChanged`, set `StaticCastersReport`); each cached lamp recaptures the faces the box meets
  (`lamp_cache.rs:1315`, rate limits kept). Grass batches carry `sf_world_bevy::NotLampShadowCaster`
  (`sf_groundcover_bevy/src/lib.rs:467`): out of lamp shadows, the sun keeps them. At a door fade's black the game sets
  `LampCaptureWarmup` (`lamp_cache.rs:139`, no capture cap, `:765`) and holds the fade while `LampCapturesPending`
  (`:145`) counts slot holders without a confirmed capture (`mw_environment_bevy/src/render.rs:267`), capped by the
  reveal gate (1.5 s).
- **2D Point Shadow Atlas (on by default since 2026-11-20; ROADMAP 1.25 CW-13b, SH-33).** `shadow.lamp.atlas.enabled`
  (live; alias `BEVYRROWIND_LAMP_ATLAS=1|0`; Low/Extremely Low keep point shadows off via `budget.max == 0`). Replaces the
  fixed 8-lamp cube array (and Bevy's 42-cube `max_texture_array_layers / 6` cap) with two persistent 2D `Depth32Float`
  atlases managed by a buddy quadtree (`sf_sky::shadow_atlas::{BuddyAtlas, ShadowAtlasManager}`): Static Atlas (default
  4096², preset data since F4: 1024² Low and Extremely Low, 4096² Medium, 8192² High and Ultra; persistent cached static depth) + Live Atlas (default 4096² since 2026-11-22, was 2048²: a face with a mover
  needs a live tile of its static tile's size and about half the faces have one on a town street, so 2048² ran full and
  dropped mover shadows; dynamic mover overlays and carried torches), with
  1024 / 512 / 256 / 128 px tiers by projected screen size (F4, UE / HDRP / Godot: the shadowed reach's screen radius
  x `shadow.lamp.atlas.texels_per_pixel` 1.27, nearest tier in log2, up to `.max_tile_px` 1024; drops wait for 1.5x
  hysteresis and a 2 s cooldown; `sf_sky/src/shadow_atlas/policy.rs` `pick_tile_size`; `.screen_tiers` off = the old
  512/256/128 eye-distance tiers), moving lamps one 512 tier, empty-face omission (a scene batch counts only on the faces
  its listed instance spheres meet, `sf_world_bevy::BatchedStaticCasters`, F4), 2-texel guard
  band (`guard_band_fov_y` + `inv_guard_tan` + inner half-texel clamp), 4-tap RGSS PCF (rotated by the tile texel, F6; per-frame IGN under Temporal) (`shadow.lamp.atlas.soft_pcf_radius`,
  `1.0` texel at `.pcf_ref_tile_px` 512, scaled by tile size so the penumbra keeps its world size (F4: 1024 gets 2,
  256 gets 0.5; `atlas_tile_pcf_radius`, 4-bit field up to 3.75), live with 0 pipeline recompiles, `0` = crisp 1-tap
  2×2 HW PCF; volumetric fog stays 1-tap); by default (owner SH-48 PASS 2026-11-30, BG-79 fixed; off arm = Bevy's 0.08 m
  depth bias and the spawn 0.25 m near plane) bias in texels of the face's tile at the receiver (F8, `shadow.lamp.bias.texel`:
  0.5 texel + a slope term `tan(angle to light) x (0.5 + PCF radius)` capped at 4 texels, Bevy's 0.6-texel normal offset,
  no meter bias; `shadows.wesl` `fetch_point_shadow`, terms in `GpuShadowAtlasTile`), a 5 cm near plane (`shadow.lamp.near_m`,
  written by `lamp_cache.rs` `apply_lamp_bias`; spawn value 0.25 m is the off arm) with the lamp's own model out of its own
  views (`sf_sky_bevy::LampFixture`, set by `mw_assets::lights::spawn_light` and held torches; a switch change re-admits
  every cached lamp), and
  handover spares for simultaneous crossfades. On tier resize, static casters stay baked while `retiring_static` keeps
  serving the shader (`static_rects`) and `Invalidation::RecaptureNow` captures immediately into `draw_static_rects`,
  releasing the retiring tile only on GPU confirmation (`AtlasPointShadowReport::confirmed`). Contact shadows stay capped
  at `shadow.lamp.contact_max = 8` top-ranked lamps so scaling to 48+ shadowed lamps never multiplies raymarch cost.
  Render side (`bevy_pbr/src/render/point_shadow_atlas.rs` + `point_shadow_atlas_blit.wesl`, `@group(0)` bindings `54..=56`,
  `MeshPipelineKey::POINT_SHADOW_ATLAS`): `record_point_shadow_atlas` runs in ONE command encoder with a single `RenderPass`
  over the Live Atlas for all `NoIndirectDrawing` mover-only faces (using `fs_blit` with exact `guard_ratio` remapping when
  Static/Live tile sizes differ, or 1:1 `textureLoad` when equal, before drawing movers; faces with `GpuBatchedMesh3d`
  movers stay on the indirect path). Phase wipes also invalidate `LightKeyCache` so `queue_shadows` re-queues all casters,
  and non-draw frames preserve their view's previous direct/indirect mode. Faces drawn from clear (static captures, and
  moving lamps with batches) share one compute and one render pass per atlas (`shadow.lamp.atlas.merge_passes`, 2026-12-23;
  off = a pair per face, about 0.23 ms of encoding each). Interleaved A/B `shadow_a3_atlas`
  (2560x1440 DLSS Quality): `atlas8` −0.84 ms walk / −0.53 ms census; `atlas48` (19–24 shadowed lamps simultaneously)
  −0.76 ms walk / −0.32 ms census (all 4 comparisons `faster`, U=0.0; p99 −1.9 to −3.5 ms).
  **Mover draws** (`sf_sky::lamp_cache::draw_movers`, `lamp_cache.rs`): a lamp with a mover within
  `shadow.lamp.cache.mover_full_rate_m` (16 m) of a camera draws its mover faces every frame; only half-rate (to 30 m,
  every 2nd frame) and far-rate (every 4th) lamps share `max_mover_faces_per_frame` (12), longest wait first
  (2026-11-22; before, every lamp shared the cap and near character shadows lagged). Re-check `shadow_review`
  (2026-11-22): walk 9.79 ms, live occupancy 26 % max, 0 allocation failures, filter radius 0 vs 1 and 16 vs 48
  lamps no measurable difference, stock cubes +0.59 ms.
- **Legacy lamp cache: deleted** (`sf_shadow_cache_bevy`, off since 2026-10-21; removed 2026-11-29 in F3, tag
  `dead/sf_shadow_cache_bevy`; `--off shadowcache` gone). Its caster-change message lives on as
  `sf_world_bevy::StaticCastersChanged` (lamp cache, F3).
- **Mover shadows.** Vendored `ShadowMoverRefresh` redraws faces of close movers per frame within 16 m
  (`vendor/README.md:19`; resource inserted at `mw_environment_bevy/src/render.rs:179`).
- **Lamp filter.** Point and spot maps use 1-tap 2x2 PCF (vendor "lamp shadow filter", `vendor/README.md:13`); the
  shader skips the shadow fetch where a light contributes nothing (same row, sun too).

## Bevy features used

`CascadeShadowConfig`, `DirectionalLight` shadows, `PointLightShadowMap`, `PointLightShadowFade` (vendored),
`ContactShadows`, `ShadowFilteringMethod`, PCSS (`experimental_pbr_pcss`, feature `pcss` in `sf_sky_bevy/Cargo.toml:11`), `DirectionalLightShadowFade` (vendored, CW-8).
Vendored: #26149/#26161 slim per-face schedule (`vendor/README.md:11`), plus the own patches named above.

## Switches and counters

Live tunables (`set <name> <value>` in the console, BRP `sf.tunables/set`, `--set name=value`; bound by
`sf_sky_bevy/src/quality.rs` `ShadowQualityPlugin`, quality levels at the `Preset` layer from
`mw_exterior_bevy/src/quality_presets.rs`): lamps `shadow.lamp.count`, `.map_size_px`, `.fade_m` (Bevyrrowind 35,45 at
`Mod`), `.fade_time_s`, `.hysteresis`, `.contact`, `.contact_max` (8), `.day_gate` (+ `.receiver_m`, `.contrast`),
`.face_cull` (+ `.margin_deg`), `.batched_pass`, `.cache.enabled` (+ 11 `shadow.lamp.cache.*` policy values),
`.atlas.enabled` (+ 14 `shadow.lamp.atlas.*` sizes/tiers/screen tiers/guard/kernel/max_lamps/handover values); sun `shadow.sun.cascades`,
`.distance_m`, `.split_lambda`, `.overlap`, `.soft`, `.soft_size_texels`,
`.gate` (+ `.contrast`, `.hysteresis`, `.fade_s`), `.step` (feature switch) + `.step_deg`; views `shadow.contact` (+ `.steps`, `.thickness_m`, `.length_m`),
`shadow.filter` (auto|hardware|gaussian|temporal) + `.stable`, `render.ssao.quality`. Deprecated env aliases: `BEVYRROWIND_POINT_SHADOWS`,
`_LAMP_CONTACT`, `_SHADOW_FILTER`, `_SSAO`, `_LAMP_DAY_GATE`, `_POINT_FACE_CULL`, `_LAMP_CACHE`, `_LAMP_BATCHED_PASS`,
`_LAMP_ATLAS`, `_SUN_SHADOW_GATE`; `--point-shadows N`,
`--sun-cascades N:M` (and `BEVYRROWIND_SUN_CASCADES`) set the `CommandLine` layer. `--off` parts (`mw_game_core/src/perf.rs:135`):
`shadows`, `lampfilter`, `movershadows`, `farshadows`, `softshadows`, `contactshadows`, `ssao`, `cpuculltag`,
`cascadehold`, `cascadeencoders` (`softshadows`, `contactshadows`, `ssao` force their tunables at `CommandLine`).
`BEVYRROWIND_GPU_CULL_STATICS=1` stays env (startup). Console `flip contactshadows` (devtools, older duplicate).
Gauges: `RUST_LOG=bevy_pbr::shadow_refresh=debug`; lamp
cache `lamp_cache/*` + `lamp_cache/render/*` (`PointShadowCacheStats`); 2D shadow atlas `shadow_atlas/lamps|moving_lamps|
views|captures|mover_draws|movers|static_tiles|live_tiles|empty_faces|static_occ_pct|live_occ_pct|alloc_failures|resizes|
upgrade_failures|step_downs|lamps_128|lamps_256|lamps_512|lamps_1024` (main world, `sf_sky_bevy/src/shadow_atlas.rs`; a
`debug` line at most once a second when upgrades failed or admissions stepped down, F4) and `shadow_atlas/render/lamps|views|static_draws|live_indirect|live_direct|
blits|clears|reallocated` (render world, `PointShadowAtlasStats`).

**Off** (`shadow.lamp.enabled`, or `shadow.lamp.count` 0; `sf_sky_bevy/src/lamp_shadow_switch.rs`, 2026-12-25): the slots fade out, then none of the lamp
shadow systems runs (condition `awake`); a lamp that streams in keeps its reach without a shadow. On again, the chain starts from nothing.
**Movers held** (`shadow.lamp.mover_redraw.enabled` off; `LocalShadows::set_hold_movers`, `sf_sky/src/local_shadows/mod.rs`): a still lamp's dynamic layer keeps
its last draw while its casters move, and is redrawn only when the static layer under it changes. A moving lamp draws on. The host still scans casters.

Local shadows v2 (`shadow.lamp.v2`, on by default since 2026-11-30 after SH-46/48..51; off = v1 until L4; spec `local-shadows.md`, L2 built 2026-11-30): with the atlas on, `sf_sky_bevy/src/local_shadows.rs` drives every holder through the one-rule core (`sf_sky::local_shadows`) within `shadow.lamp.draws_per_frame` (256) casters and `shadow.lamp.static_faces_per_frame` (384 = no limit; 4 to be measured, BG-356) faces a frame for static layers (a dynamic layer never waits for that budget nor uses it up; a face draws one layer a frame, a stale static layer first and its dynamic layer the next), and the v1 lamp cache stands down (`v2_active`). Log lines `local shadows v2: on|off` (info) and every 120 frames `local shadows: lights=...` (debug); gauges `local_shadows/lights|ready|static_draws|dynamic_draws|cost|queued|oldest_wait|unconfirmed|downsized|no_tile|casters|scans|static_fill_pct|live_fill_pct`. The render world reports every drawn face (`confirmed` static, `confirmed_live` live) under one lock. A face is complete only with every pipeline ready and nothing in `PendingShadowQueues`; since SH-44 (2026-11-30) a listed caster whose mesh is not uploaded or allocated yet is pending there too (`specialize_shadows`, `queue_shadows` in the vendored `render/light.rs`, marker `SH-44: truthful shadow completeness`), where it used to be dropped silently, so a face drawn at load before its casters' meshes were in stayed confirmed without them (v1 and v2 alike: SH-36, SH-44). A face also needs GPU preprocessing ready for its view (compute pipelines loaded, `PreprocessBindGroups` present), else Bevy's `DrawMesh` skips every mesh and the draw is empty (second SH-44 cause, both lamp paths). Static casters for v2 come from marks (2026-11-30): STAT placements get `LampShadowMobility::Static` in `NifSpawner::spawn` (`mw_exterior_bevy/src/exterior.rs`), level geometry in `level.rs`, NIF-animated nodes `Movable` (`animated_nodes_move`). Cooked placements (the framework `StaticSpawner` parts, spawned straight under the load step's shared batch) get theirs from `LampMarkSpawner`, which wraps every class's spawner and marks the new children by `lamp_shadow_mobility` (2026-11-30: containers, activators and fixtures were dynamic before). The completeness report runs in the render graph (`report_point_shadow_atlas_draws`, before `record_point_shadow_atlas`), after this frame's preprocess bind groups exist, and the feedback keeps one report per plan. Tile sides fit both atlases every frame (spec §3.5): all wanted sides halve together until their texels fit `shadow.lamp.atlas.fit_fill` (0.875) of the atlas, then the room left upgrades the most important lamps one octave at a time (incumbents count `shadow.lamp.atlas.fit_hysteresis` x); a face takes its resized tile when there is room and shows its old one until the new draw is confirmed; one largest tile is kept free for shrinking faces only (without it a full atlas deadlocked). Queue rank = importance / frame top, floored at `shadow.lamp.queue_floor` (0.02). Casters are found through a uniform grid of their bounds (`caster_grid.rs`, 8 m cells, filed from the frame's changed and removed casters): a rescan (a light that became a holder or moved) visits only the cells of its reach. `shadow.lamp.fixture_out` (off, BG-79) leaves a lamp's own model (`LampFixture`) out of its shadow and sets its near plane to `shadow.lamp.near_m` (0.05 m) while keeping its meter bias; off, Bevyrrowind lamps keep the spawn near plane 0.25 m (`mw_assets/src/lights.rs` `SHADOW_NEAR_Z`), which erases any caster that close. `shadow.lamp.bias.texel` (on by default) implies both.

## Known limits

- Lamp-shadow quality: SH-13 and SH-21 predate the atlas and need an owner re-check (SH-34); hard problem H2.
- Atlas off (stock cubes): shadows on a moving character flicker among many lamps, only 2 (+1) lamps redraw per
  frame. The atlas draws near movers every frame over cached static depth (UE, HDRP mixed cached shadows).
- A full Static Atlas admits new holders by budget score (`ShadowSlot::importance`) and a holder without tiles stays
  unshadowed at its short reach (2026-11-22); but nothing is evicted or shrunk for a more important lamp (a failed
  upgrade keeps its smaller tiles, counted since F4), and a faded-in holder that loses its tiles keeps its long reach (open).
- Scene batches count on the faces their instances' bounding spheres meet (F4); other batch producers (big world,
  examples) still count on all six faces.
- Held lights carry `sf_sky_bevy::CarriedLight` (set at `mw_actors_bevy/src/held.rs`, the `HeldTorch` spawn): always
  the moving path. Other lamps are still once within 1 mm of one place for 1 s, whatever the frame rate (F2). A
  settle hand-over does not redraw its kept depth: movers freeze for the 1-3 frames of the static capture.
- A face being recaptured (tier resize, a static changed) draws no movers until the capture is confirmed, 2-3
  frames (one view per face serves both atlases; open).
- Four structures track one fact per face (policy `Tile`, `ShadowAtlasManager` rects, `AtlasWritten`, render
  `AtlasShadowFaceState`), and the CW-4 cube cache still exists beside the atlas:
  cleanup slices proposed in the ledger (2026-11-22).
- The lamp pick uses the camera position: a third-person orbit can still hand a slot over when more lamps than slots
  are near; with all slots held, a far lamp ahead may have no shadow (SH-25).
- Lamp emitters (BG-119, built 2026-11-30, SH-52 awaiting owner): the bake (`mw_bake::lamps`, `mw.lamp.emitters`) puts
  a lamp model without `AttachLight` at the middle of its glowing meshes and particle-flame emitters (41 of 42 such
  models; `light_paper_lantern_off` keeps its root) and names every lamp's enclosure (those parts and what lies inside
  them). `mw_assets` seeds it at start (`assets: N lamp emitters from the bake`), the NIF loader adds an `EmitterNode`
  and `EnclosurePart`s, and `sf_sky_bevy::LampEnclosure` leaves only the enclosure out of the light's own shadow under the
  fixture-out arm (`local_shadows.rs` `Scene::left_out`), so holders, frames and brackets cast. `light.attach.emitter`
  off = the model root and the whole model out (as before). Without a bake, lamps keep the root (warn at start).
- Objects past the last cascade get no object shadows; terrain does (ledger 2026-10-19).
- A moving lamp is drawn whole by Bevy until it stops; torch-bearers cost about six faces per frame.
- Low has no lamp maps; Medium and High hold 48 (the atlas cap; 16 vs 48 measured no ms difference, ledger 2026-11-22),
  the fit shrinks tiles to hold them. Past 48 candidates inside the fade band the budget's edge fade takes over.

## Specs

[shadows](../../../superfargoth/docs/specs/shadows.md), [distant-shadows](../../../superfargoth/docs/specs/weather/distant-shadows.md),
[lights](../../../superfargoth/docs/specs/lights.md), [lamp-shadow-cache](../../../superfargoth/docs/specs/lamp-shadow-cache.md) (static lamp cache design, CW-4, not built); research `superfargoth/docs/research/shadows/`.
