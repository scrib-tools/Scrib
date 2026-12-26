# Pipeline warm-up (shader precompilation, reveal gate)

## What it does

Keeps pipeline compiles off the visible frames. While the screen is covered (the `Loading` phase, a door fade at
black) a reveal gate holds until the near meshes, their textures and their pipelines are ready, compiles run on
a wide pool, and a baked catalog of every (vertex layout, material, entity flags) class is precompiled ahead of
need at low priority. In play, compiles stay on Bevy's 4 async-compute threads.

## How it works

- **Reveal gate** `sf_world_bevy::RevealGate` (`superfargoth/crates/sf_world_bevy/src/reveal.rs:60`): terms cells,
  textures, assets, pipelines (draws skipped, shadow/prepass queues, `waiting_pipelines()`, the catalog), gates;
  named readiness sources in `RevealHolds` (`reveal.rs:124`, e.g. GI: `sf_gi_bevy::GiReadiness`,
  `superfargoth/crates/sf_gi_bevy/src/lib.rs:68`, bridged by `bevyrrowind/crates/mw_exterior_bevy/src/gi_volume.rs:37`).
  Cap 10 s after the cells (`reveal.rs:30`), with a `warn!` naming what was pending.
- **Without a renderer** (tests, playtests) `PrecachePlugin::finish` finds no `RenderApp`: a reveal's shown set is not requested,
  so nothing of it is pending (`superfargoth/crates/sf_world_bevy/src/precache.rs`, `is_rendered`); the catalog still counts. Before, every reveal ran to its 10 s cap (BG-539).
- **First-load precompile** (W7, BG-230): the `Loading` hold asks `RevealAsk::precompile`, so it also waits for the
  catalog (both view looks) behind the loading screen, on its own cap (`stream.warmup.precompile_max_s`, 120 s); the
  release loading screen shows the count left (`RevealGate::precompiling`, Fluent `loading-shaders`). Doors don't. A hold between
  places longer than `stream.fade.words_after_s` (`FadeTransition::long_wait`) gets the same screen with the place's name
  (`sf_menu_bevy/src/loading.rs` `tell_journey`; the game names the place, `mw_exterior_bevy/src/loading_screen.rs`).
  A cold driver cache costs ~0.5 s of driver CPU per distinct main-pass program, 9-14 compiles/s on the pool.
- **Shown set** `sf_world_bevy::ResidentWarmup` (`superfargoth/crates/sf_world_bevy/src/resident_warm.rs`): while a hold
  runs, every shown mesh within the radius is requested under tag `resident`; the hold counts a specimen only while the
  last scan found an entity drawing it whose mesh, material and textures can still arrive (`catalog_warm::arrival`:
  failed, `NotLoaded` with nothing loading it, or absent with no load state = never), so a despawned entity, a swapped
  material or a failed asset no longer holds to the cap (BG-223). The render world reports each foreground tag's
  unsettled specimens (`Precache::pending_specimens`, `precache.rs` `tag_report`).
- **Compile pool** `superfargoth/crates/sf_world_bevy/src/compile_pool.rs:31`: all cores but 2 while the gate holds
  (`boost_while_holding`, `compile_pool.rs:93`; vendored `bevy_render` W2b hunk,
  `superfargoth/vendor/bevy_render/src/render_resource/pipeline_cache.rs:1187`). Shader composition runs outside
  the shader-cache lock (vendored `bevy_shader`, `superfargoth/vendor/bevy_shader/src/shader_cache.rs:210`;
  `pipeline_cache.rs:1112` `stage_modules`).
- **Precache** (vendored `bevy_pbr` patch PW, `superfargoth/vendor/bevy_pbr/src/precache.rs`): the draw path and
  the precache build keys with the same functions (`main_pass_mesh_key`, `precache.rs:149`, and siblings), so a
  precached pipeline is a hash hit for the later draw. `plan_specimen` (`precache.rs:377`) gives every key of a
  specimen per known view kind (camera main and prepass keys, both shadow templates, every subset of the
  previous-frame skin/morph bits). `PipelinePrecache` (`precache.rs:523`) queues specimens by tag;
  `precache_specimens_with` (`precache.rs:826`) admits them one pipeline at a time within `PrecacheLimit`
  (`precache.rs:482`), ordered after the draw specialisers (`precache_specimens_systems`, `precache.rs:802`).
  Main-world surface: `sf_world_bevy::Precache` (`superfargoth/crates/sf_world_bevy/src/precache.rs:182`,
  `request` / `status` by tag).
- **View looks** (BG-224): a door flips the camera between the interior look (no `ATMOSPHERE`, `ENVIRONMENT_MAP`,
  `SURFACE_WEATHER`) and the exterior look. The game registers both at startup (`Precache::set_view_looks`,
  `bevyrrowind/crates/mw_exterior_bevy/src/catalog_warm.rs` `register_view_looks`); the precache plans every camera
  key in each (`ViewLooks::expand`, `PrecacheViewKeys::with_looks` in the vendored `precache.rs`; prepass keys only
  in `PREPASS_VIEW_BITS`), so a door finds the other look built. The shown set plans only the live look; its
  other look follows as background work (`OTHER_LOOKS_TAG`), so a hold never waits for what it does not show. `sf_sky_bevy` `SkyEnvironmentStash` keeps the sky's
  environment map while indoors (made off camera, `SkyEnvironmentHolder`, when the camera left before it had one, e.g.
  a run that starts indoors) and gives it back in the frame the camera returns, so the exterior key arrives whole.
- **View pipelines** (BG-233): the passes a look adds that are not mesh materials (Bevy's `render_sky`, the night sky,
  clouds and froxel fog, sun visibility, light shafts) are planned with the catalog. Starting the catalog warm-up calls
  `Precache::plan_view_pipelines`; the vendored `bevy_pbr::precache::ViewPipelinePlan` then holds every 3D camera's
  target (`PlannedView`: MSAA samples, main texture format; `plan_view_targets`), and each source's own
  `queue_pipelines` also queues for those targets and notes the ids (`ViewPipelinePlan::note`: `atmosphere` in the
  vendored `atmosphere/resources.rs`, `night_sky` in `sf_sky_bevy` `night.rs`, `clouds`, `sun_visibility`,
  `light_shafts` in `sf_atmos_bevy`). Their status (`Precache::view_pipelines`) counts in `CatalogWarmup::pending`, so
  the first `Loading` hold precompiles the exterior's sky even when the session starts indoors. The catalog's `sky`
  builtin is `BuiltinOutcome::Covered` by them. A new source (e.g. GPU particles) adds the same two lines.
- **Look flip at black:** the active worldspace and the camera's layers change only at the fade's cut (alpha 1;
  test `a_door_changes_the_look_only_once_the_fade_is_black`); the hold that follows writes `RevealCover`, which ends
  the last reveal's `+10 s` window, so compiles and skipped draws under the cover are not charged to it (BG-233).
- **Low priority:** `precache_limit` (`compile_pool.rs`): while a reveal holds, all compile threads, half of
  them while a draw-path pipeline waits; `stream.warmup.play_in_flight` (1) in play. Never unlimited: a later draw
  waits at most one task.
- **Solari** compiles its lighting pipelines only for a view with `SolariLighting` (vendored `bevy_solari`, BG-230), so
  a raster start no longer pays 11 ray-tracing pipelines.
- **Catalog:** bake step `pipeline.catalog` (`superfargoth/crates/sf_model/src/catalog.rs:296` `load_catalog`;
  Morrowind enumeration `bevyrrowind/crates/mw_bake/src/catalog.rs`). `sf_world_bevy::CatalogWarmup`
  (`superfargoth/crates/sf_world_bevy/src/catalog_warm.rs:109`) loads one representative per entry through
  streaming's own material cache, flags from `entry_flags`, and requests tag `catalog`.
- **Ahead of any play** (MS-1): a start with a main menu begins it with the first frame (`CatalogWarmup::start_ahead`, game side
  `bevyrrowind/crates/mw_exterior_bevy/src/catalog_warm.rs` `add_start`) on `stream.warmup.ahead_share` of the compile pool
  (`compile_pool.rs` `ahead_limit`). A pipeline is planned for a camera view and a menu has none, so a small off-screen camera
  dressed like the game's stands in (`exterior.rs` `AheadView`, `dress_view`) until the catalog is through. `Loading` takes over
  what is left and requests nothing again, unless the views' keys changed (`Precache::view_base`, the looks' bits left out): then a
  precompiling hold requests the catalog once more, and compiled pipelines are hash hits. Terrain and water still wait for a world.

## Bevy features used

`PipelineCache`, `SpecializedMeshPipelines`, `AsyncComputeTaskPool`; Bevy 0.20 has no precache API
(bevy#10871), hence the vendored patches (`superfargoth/vendor/README.md` rows W2a, W2b, W3).

## Switches and counters

`--env BEVYRROWIND_COMPILE_THREADS=<n>` (0 = stock threads). Tunables `stream.warmup.precompile`,
`stream.warmup.precompile_max_s`, `stream.warmup.ahead_share`, `stream.warmup.play_in_flight`. Counters `pipelines/{compile,front,driver,wait,lock}_ms`,
`pipelines/after_reveal`, `draws/skipped_late`, `precache/{requested,hit,missed,pending_assets,throttled,outstanding,draw_waiting,limit}`.
Log lines: `start: window ... menu usable ... to play ...` (`mw_exterior_bevy/src/start_times.rs`), `reveal: <kind> held ...`, `reveal: <kind> +10.0 s: after_reveal ...`, `warmup: catalog N specimens (B builtins),
M resolved, P pipelines planned (L view looks), V view pipelines (<source> <n>, ...), T s ...`,
`reveal: <kind> +<s> s: ... (cut short by the <kind> hold, "<place>")`, `warmup: view looks interior and exterior (<bits>): ...`,
`warmup: reveal <kind> "<place>": resident N specimens (P pending [textures, not reported, assets, queued, compiling (not
drawn, never arrive); waiting: <term> mesh <path|id> material <path|id> ...]), ...` (the bracket only when P > 0; the cap
warning carries the same bracket),
`pipelines: compiled ...` (`superfargoth/crates/sf_diag_bevy/src/pipeline_watch.rs`), `precache missed: ...` (a
`waiting 0` line is a true miss).

## Known limits

- **Shaders must compose to the same WGSL on every launch**, or the driver's shader cache (NVIDIA: one file per exe name under
  `%LOCALAPPDATA%/NVIDIA/GLCache`) never hits and every launch is a cold one. wesl 0.6.0 ordered imported modules by
  `HashMap` iteration; the vendored copy carries the upstream fix (`superfargoth/vendor/README.md` row `wesl`;
  test `sf_atmos_bevy` `a_shader_links_to_the_same_wgsl_every_time`). Measured 2026-12-06 (`census`, dev build): first
  load 14.7 s cold, 6.8 s by the fourth launch; before the fix every launch was the cold one.
- The first `Loading` waits on the whole catalog again (W7): cold, that is the point; warm, it adds the catalog's
  front end where it outlasts the cells and textures (2026-11-16, before W2a: census 6.3 s against 2.9 s). Not yet
  measured; W7b would skip it when the driver cache hits. Impostor prepass pipelines are not in the catalog (BG-230).
- Measured cost (BG-230, [perf ledger](../../ledger/perf.md) 2026-12-06): no single shader feature dominates a
  main-pass compile; depth-write state recompiles the program, cull mode doesn't.
- The shader front end (composition + naga) is now the bulk of a warm hold; there is no module cache.
- A view key first seen after a specimen resolved (settings change, GI flip) does not re-plan it (W6); a gameplay look
  not registered (a worldspace with sky but no terrain) compiles at its first visit. An exit within the few frames after
  entering, before the off-camera map is made, still gets a fresh map (a few frames without `ENVIRONMENT_MAP`).
- Measuring: use a private NVIDIA GLCache per exe (cold, then warm x4); the shared ~1 GB cache evicts.

## Specs

[pipeline-warmup](../../../superfargoth/docs/specs/pipeline-warmup.md) (§5 design, §8 slices and "as built").
