# Exterior streaming and spawning

## What it does

Keeps cells around the camera resident at four levels (`Unloaded < Far < Near < Active`, `sf_world/src/rings.rs:11`), turns
each cell's placements into entities under a `big_space` grid, and removes them again. Fetch and model loading are async;
spawn, upload (reveal), activate and despawn run on the main thread under per-frame budgets. Framework: `sf_world_bevy`.
Game wiring: `mw_exterior_bevy`.

## How it works

**Frame loop.** `WorldStreamingPlugin` (`superfargoth/crates/sf_world_bevy/src/lib.rs:90`) adds `big_space` (`lib.rs:93`) and
runs `drive_streaming` in `Update` (`lib.rs:130`). `Streaming::drive` (`stream.rs:567`) per frame: builds `Anchor`s from
`StreamingAnchor` entities with smoothed velocity (`stream.rs:669`); ticks `sf_world::Scheduler` (`stream.rs:576`); starts
`Fetch` (index page, IO pool) and `Assets` (`stream.rs:1023`); polls models (`stream.rs:1108`, `max_loading_meshes` = 64);
marks assets done when models, far proxy and scene table are ready, with one settle frame before a spawn so mesh upload and
instance extraction do not coincide (`stream.rs:592-630`); then runs `Despawn, Deactivate, Spawn, Upload, Activate`
(`stream.rs:656`, `run_stage` `:956`) with ms budgets (bytes for `Upload`). Stages: `sf_world/src/scheduler.rs:67`. Level
changes publish `CellLoaded`/`CellUnloaded` (`stream.rs:980`). `Scheduler::level` drops only after a stage's last
item; `whole_level` (which `covers`, the processing range, asks) drops with its first, so nothing simulates on a floor half gone.

**Origin-shift guard.** While the floating origin is within 0.05 s of travel of a grid-cell change, plus 2 frames after one,
the five main-thread stages wait, at most 6 frames in a row, never in burst mode (`stream.rs:54-58, 637, 702-709`): a shift
rewrites every `GlobalTransform` and Bevy re-collects all mesh instances.

**Floating origin.** One `BigSpace` root per worldspace, `Grid(256 m, 32 m)` (`coords.rs:25`; `sf_coords/src/lib.rs:23`);
`WorldPos` maps 1:1 to `CellCoord + Transform` (`coords.rs:38,48`). The exterior camera has `FloatingOrigin` and
`StreamingAnchor::visual()` (`mw_exterior_bevy/src/exterior.rs:804-807`); the player has `StreamingAnchor::gameplay()`
(`exterior.rs:872`). `TransformPlugin` is disabled (`exterior.rs:291`). A streamed cell is a `Stationary` entity with
`CellCoord` (`stream.rs:1250`). Shaders get world phases from the `WorldOrigin` uniform (`origin.rs:1-40`).
On a shift frame `sync_origin` (`sf_world_host_bevy/src/origin.rs`; the game chains its clouds and sea scaffold after it, `exterior.rs` `follow_origin`; rules: `sf_world_bevy/src/origin_rebase.rs`) puts `O_new - O_old` on the camera's `OriginRebase` (vendored
`bevy_render`, WGSL `View::origin_rebase`); "previous = current" motion-vector writers (`mesh_preprocess.wesl` for GPU
batches, terrain and impostor prepasses) add it, so TAA/DLSS keep their history (FLICKER-1; before, every shift reset it:
the ~256 m pop of ST-2). A grid change still resets; `--off shiftrebase` restores the reset. Log line `origin shift`.

**Rings.** Defaults (`rings.rs:81`): active 192/256 m, near 768/896, far 3000/3250 (load/unload). With a far field,
`far_streaming_config` (`sf_lod_bevy/src/lib.rs:136`) derives near/far from the handoffs (`exterior.rs:269`);
`--near-ring/--far-ring` override (`exterior.rs:1276`).

**One placement into entities.** `spawn_item` (`stream.rs:1353`) spawns the far proxy, then the precombine buckets (see
`statics-and-lod.md`), then 16 placements per item into a hidden batch under a hidden group under the cell. A
`PlacementSpawner` is picked by class (`spawn.rs:123-186`): the game registers light, uncooked-NIF and actor spawners
(`exterior.rs` `setup_spawners`). `PlacementSpawners::set` gives a class its base spawner, `wrap` puts a hook around it (physics pivot,
door, scripts); every base hands uncooked models to the uncooked hook, so the hooks wrap those too, in any order (BG-384, BG-387); statics use `StaticSpawner` (`spawn.rs:303`). `lod_live::spawn_levels` (`lod_live.rs:210`) makes **one
entity per LOD level per mesh part**: `Mesh3d`, `MeshMaterial3d`, local `Transform`, `VisibilityRange`, worldspace
`RenderLayers`, `Aabb` + `NoAutoAabb`, `StaticPart`, `LodPart`, `ChildOf(batch)` (`lod_live.rs:222-234`); `NoCpuCulling` when GPU-culled
(`lod_live.rs:246`); ray-tracing variants are not used in exteriors (`exterior.rs:1207`).

**LOD ranges.** `chain_ranges` (`spawn.rs:412`) maps per-level projected error to switch distances plus an end band;
`visibility_range` (`spawn.rs:431`) makes dithered `VisibilityRange` fades; `shared_range` (`spawn.rs:468`) rounds bounds up
to a log grid (32 steps per octave) because Bevy 0.20 gives each distinct range a never-freed GPU slot (65535 max). A
placement ends at the far handoff if far-eligible, else its ring's unload radius, shortened by size culling
(`Ends::of` `stream.rs:1756`, `size_culled_end` `spawn.rs:396`).

**Reveal.** A cell group stays `Visibility::Hidden` until `reveal` in the `Upload` stage (`stream.rs:1575`); `RevealGate`
(`reveal.rs`) is what loading and door fades wait on.

**What a burst waits for.** Until R0 and R1 are in; then R2 (things of 4 m radius and more, out to 3 km) comes at 1 ms of spawning a frame. Fine
where a far field stands there; a generated world has none and most of its trees are R2. `stream.burst.far` (off; on in the `world-walk` scenes): the burst waits for R2 too
(`SchedulerConfig::burst_to`), so a start's loading screen stays longer and nothing drips in after it.

**Spread over frames (2026-12-25, off by default).** `stream.arrivals.paced`: the `.ktx2` and `.sfmesh` loaders await
`ArrivalGate::admit` (`superfargoth/crates/sf_arrivals_bevy/src/lib.rs`) before they return, under `stream.arrivals.mib_per_frame`; no
budget while a reveal holds or in a burst (`sf_world_bevy/src/arrivals.rs`). `stream.reveal.spread`: `reveal` hides a near group's batches again
and `show_batches` (`stream.rs`) shows `stream.reveal.batches_per_frame` a frame; `is_idle` waits for them.

**Re-homing a placement (AI10c3b1).** `Streaming::rehome` (`stream.rs:677`) moves one placement's entry from loaded
cell A's Active list to cell B's (only when B is Active: `Rehomed::listed`) and returns B's near group and origin
(`Rehomed`, `stream.rs:463`); the caller swaps `ChildOf`, the local transform and its own frame fields in the same
system, after which B's Deactivate runs the hook and B's near unload despawns the entity (`despawn_item` despawns
every direct child of the group, `stream.rs:1946`). It refuses, changing nothing, when `from == to`, either cell is
not resident, B has no revealed near group, a stage of either cell is in flight (`in_flight`, `stream.rs:775`) or a
static scene covers the id.

**Spawning one placement into a loaded cell (AI10c3c1).** `Streaming::spawn_into(world, spawners, ws, cell,
placement)` (`stream.rs:727`, result `SpawnedInto { entities, listed }`, `stream.rs:485`) is the only way a placement
joins a cell after its fetch: a batch under the cell's near group and the class spawner's `spawn` (`spawn_single`,
`stream.rs:1845`, shared with `spawn_promoted`), and when the cell is Active the spawner's `activate` plus a push to
its Active list (`listed`), so its Deactivate and near unload treat it like a loaded one. At Near only nothing is
listed: the cell's activation fetch rebuilds its list from index + overlay, so the caller keeps the overlay right.
It refuses (`None`, nothing changed, safe to retry next frame) when the cell is not resident or has no near group, a
stage of the cell is in flight, the id is already in its Active list or drawn by one of its static scenes, no
spawner takes the placement, or the spawner needs a model that is not loaded and ready (it starts no model load and
runs no `prepare`; a ready model gets one more user, released with the near group). A spawner that draws nothing (0
entities) is still a success. At Near only it cannot see a twin from the cell's own load: the caller spawns only ids
that load did not hold. Caller: an exclusive system outside `StreamingSystems::Drive`, `PlacementSpawners` cloned,
then `world.resource_scope(|world, mut streaming: Mut<Streaming>| streaming.spawn_into(..))`. First caller: AI10c3c2b.

**Queued spawn that waits for its model (IN38b3a).** `Streaming::spawn_when_ready(world, spawners, ws, cell, placement)`
(`stream.rs`, `Queued | Refused`) is `spawn_into` for a placement whose model is not loaded (a broken crate's
spilled items): it refuses like `spawn_into` except for the model (and an id already queued), takes one model user
at once so the load starts, and queues. After the main-thread stages, `drain_pending` spawns ready entries through
`spawn_into`'s path (`place`; one settle frame after the model is in, outside burst), at most
`stream.pending_spawns_per_frame` (8, Guess, live) a frame in call order; an entry waits while a stage of its cell
is in flight, and is dropped (user released, `StreamStats::pending_dropped`) when its cell's near group changed or
left, the id is there already (`spawn_into` takes over a queued one), or no spawner takes the resolved model (a failed
load without an uncooked hook, warns). An activation spawns nothing, so it leaves out what has no entity in the cell
(`Group::missing`: queued, hidden when the cell came near, or taken out since): it is listed and activated with its
entity, never active unseen. The queue is never saved: the caller writes the overlay, so the cell's next load spawns what was
dropped. `prepare` assets are not waited on. Tests: `tests_pending.rs`.

**Hiding a scene-drawn placement (IN38c1).** `Streaming::hide_covered(world, ws, cell, id) -> bool` (`stream.rs`) stops
drawing a placement the static scene draws in a resident Near cell, with no entity replacing it (a broken urn): the id
joins the near group's `promoted` set (a later `PromoteToEntity` is dropped as already promoted; dies with the group)
and `CellScene::hidden` runs (the scene hook writes the same `PromotePlacement` as a promotion: every instance
inactive at once). False and nothing changed for a cell not at Near, a precombine member, an uncovered or already
promoted/hidden id. The overlay removal is the caller's (the next load reads it). Tests: `tests.rs`
`hide_covered_*`, `sf_scene_bevy` `residency_tests.rs` `hidden_*`.

**Hidden placements (DQ-7).** `PlacementOverlay::set_disabled(id, true)` (`sf_world/src/overlay.rs`) takes a placement out
of the world until `false`: saved, not a removal. Its place, state blobs and stamp stay; moving it or a reset never shows
it; removed wins over hidden. A fetch leaves it out (`apply`), like precombines, the static scene and item bodies, and
notes it in `HiddenPlacements` (`stream.rs`; may be out of date, the overlay decides); `spawn_into`, `spawn_when_ready` and
its queue refuse it. A live entity is the caller's. Hide: wait while `in_flight` (true from the start of the fetch, which may
have read the overlay before), then `despawn_from`, which gives back the placement. Show: `set_disabled(false)`, then `spawn_when_ready` with that
one, the overlay's `placed` or `HiddenPlacements::get`. Caller: `mw_walkers_bevy/src/hidden.rs` (people and things), in Active cells
(one in a cell that is only Near stays visible until it is Active). `hide_covered` statics return only when their cell reloads. A
promotion already waiting for its model still spawns. The scene draws only what it answered to `covered`
(`SceneCellCx::covered`), so one shown between that and the upload is not drawn twice. Tests: `tests.rs`
`a_hidden_placement_*`, `an_activation_leaves_out_*`, `sf_scene_bevy` `a_placement_shown_between_*`.

**Worldspace left behind (CW-9, on by default (owner 2026-11-17)).** Indoors the exterior stays resident: the residency-cache ghost
(`scheduler.rs` `linger`) keeps its full rings while the player stands within 32 m of the way back (a small interior:
the whole visit), and far-field L2/L3 nodes never leave. Without parking it all keeps ticking (visibility, big_space,
character layers, walkers, far-field pass). With `stream.interior.disable_exterior` on, `park::park_worldspaces`
(`sf_world_bevy/src/park.rs`, `Update` after the fade) parks a worldspace the player left once it had no streaming
request for `stream.interior.park_settle_s`: root `Visibility::Hidden` (extraction drops its instances and lights;
Bevy 0.20's render sync ignores `Disabled`), next frame `Disabled` on root + subtree. Unparked (same ids and state) when
it becomes active (the door cut, before the hold), gets a request, the switch goes off, or an entity is parented under
it (`wake_on_parent` observer). Never-entered prefetch targets don't park. `Allow<Disabled>` in subtree layer/range
hooks, `lod_live`, `persist_actor_stats` (saves), teardown.

**The player's place** (`sf_world_bevy/src/place.rs`, 2026-12-20): `PlayerPlace` = `ActiveWorldspace` + the position of
the entity marked `PlayerPlaceSource` (the player body, `mw_player_bevy` spawn; else the gameplay `StreamingAnchor`) +
its streaming cell in the worldspace's `Partition`. `track_player_place` runs in `Update` after the fade and writes only
on change. The game maps it to its own cells: `mw_world::place::cell_here` (the `CELL` record: interior name or the
8192-unit grid square; flags, region, OpenMW `getCellName`), held in `mw_rpg_bevy::place::PlayerCell`, which feeds
`RestPlace` (no-sleep cells) and the dialogue's player cell name.

## Bevy features used

`big_space` + `FloatingOrigin`; `VisibilityRange`; `RenderLayers` (world plus shadow-only layer per worldspace,
`worldspace.rs:45`); top-level entities outside the roots (static-scene batches `sf_scene_bevy` `sync_batch_layers`, groundcover `mw_exterior_bevy/src/groundcover.rs` `batch_layers`, terrain patches `mw_doors_bevy` `terrain_layers`, on the layer of the worldspace the `TerrainWorld` provider serves: the exterior or a `land_draw: Terrain` level) re-take their worldspace's current layer on every `WorldspaceRegistry` change, none while it is unregistered); `NoCpuCulling`. Bevy's `RenderAssetBytesPerFrame` limiter is off (`lib.rs:157`: a deferred upload left
stale instance offsets in 0.20).

## Switches and counters

- `--off near` (`statics`, `r1`), `--off far` (`r2`): spawners wrap and skip that level (`mw_devtools_bevy/src/perf.rs:259`).
  `--off nif`, `sizecull` (`exterior.rs:266`), `farfield` (`exterior.rs:217`), `actors`, `walkers`, `terrain`. Others:
  `statics-and-lod.md`. Env `BEVYRROWIND_LOADING_MESHES` (`exterior.rs:1278`). `--off shiftrebase`: origin shifts reset
  temporal history instead of rebasing motion vectors (FLICKER-1 A/B).
- Selection gate (CW-2, on by default (owner 2026-11-17), walk -0.44 ms; `sf_world/src/select_gate.rs`): `Scheduler::update`
  skips gather + decide (`scheduler.rs:762`) while no effective anchor moved `stream.select.move_m` (4 m, UE5
  `LocationQuantization`) or turned `stream.select.turn_deg` (10 deg) and `Scheduler::revision` (cell moves finished,
  worldspaces, links, reload) is unchanged; linger, door prefetch, async starts and burst end stay per tick, a reload
  always runs. `set select.gate on` (live; alias `BEVYRROWIND_SELECT_GATE=1`) turns on all three gates (terrain, far field), `--off selectgate` forces off.
- Parking (CW-9, on by default (owner 2026-11-17), not measurable on the census bench): `set stream.interior.disable_exterior on` (live both ways,
  bound in `mw_exterior_bevy/src/quality_presets.rs` `add_gates`), `stream.interior.park_settle_s` (0.25 s). Counters
  `stream/parked/{worldspaces,entities}`, `stream/park/ms`; log `sf_world_bevy: parked|unparked <ws>: N entities`.
- Counters: `stream/drive/ms`, `stream/tick/ms`, `stream/<stage>/{items,ms,queue}` (+`bytes` for upload; `stream.rs:972-1010`),
  `stream/{requests,resident_cells,models,model_queue,page_cache/bytes,oldest_request/s,latency/s,shift_guard/frames}`,
  `bigspace/*/ms` (`lib.rs:188`), `world/meshes`, `world/point_lights` (`exterior.rs:1185`). `StreamStats` (`stream.rs:245`).
- Unbudgeted work gauges (2026-11-22, ms a frame): `stream/{poll_fetches,poll_models,promote,assets_ready}/ms` (`Streaming::drive` outside
  the five stages, `stream.rs` `drive`), `scene/load/{chains,plan,wanted}/ms` (`sf_scene_bevy` `poll_cell_loads`),
  `character/finish/{ms,uploads,count}` (`sf_character_bevy` `finish_builds`), `assets/cutout_decode/{count,ms}`
  (`mw_assets::texture_is_cutout`; seeded from the bake's `texture.alpha_class.index` at start, so it counts only
  references the bake never saw).
- Budgets of that work (2026-11-22, live tunables bound in `exterior.rs`, **off by default**: A/B inconclusive):
  `stream.scene.load_ms` (default 50 = no limit, candidate 1 ms; `poll_cell_loads` steps cells until it is spent, at
  least one a frame, x burst factor; `sf_scene_bevy::SceneLoadBudget`, gauge `scene/load/deferred`),
  `character.finish.per_frame` (default 256 = no limit, candidate 2; `finish_builds`, `CharacterFinishBudget`).
  Model textures load `RenderAssetUsages::RENDER_WORLD` (`mw_assets::image_settings_clamped`): extraction moves their
  pixels instead of cloning them, and the main world keeps no copy; anything that `get_mut`s one fails to re-extract.
- Live view distance (T5c, `sf_world_bevy/src/lod_live.rs`): a `LodScreen` change (`lod.bias`, `lod.size_cull.*`, `Live`)
  re-ranges resident LOD chains in place, `lod.live.chains_per_frame` a frame, after `drive`; no restream, no cell, actor or
  item touched. Details: `statics-and-lod.md` "Switches and counters".

## Known limits

- Spawn and origin-shift frames spike the render thread, range-slot pressure: [ledger/streaming.md](../../ledger/streaming.md).
- Walk stutters on the Balmora night walk (2026-11-22): no hitch > 25 ms left, still ~17-20 stutters/min (render image
  upload bursts, ~3 ms per cell reveal in `prepare_meshes`, main mesh bursts); the 2026-11-22 lines of the same ledger.
- Entity count of near statics without precombine: [ledger/statics.md](../../ledger/statics.md).
- Frame cost: [ledger/perf.md](../../ledger/perf.md).
- Parking (CW-9): a looping voice under a parked root keeps playing at its last gain (`bevy_audio` sinks are not paused
  yet); parked actors' AI, animation and timed effects pause (their stats still save: `persist_actor_stats`).
- A generated world's rocks and plants (`view world:<folder>`, `superfargoth/crates/sf_scatter_bevy/src/lib.rs:1`): a live
  change of `scatter.*` reloads the resident cells with no fade; stand-in plants have no LOD.
- **Roots without streaming:** `WorldspacePlugin` (`sf_world_bevy/src/worldspace.rs`) is `big_space`, the `WorldspaceRegistry` and the origins' upkeep; `WorldStreamingPlugin` adds it. A host alone with it (`sf_sample`) keeps its camera outside the root, so the origin stays on the root's `OriginProxy` at cell 0 and everything under the root has absolute world transforms.
- **Worldspace lifetime (fixed 2026-11-15, door-crash):** a worldspace that is fully streamed out (not active, nothing resident or pending, no cell) is released at the end of each streaming update (`Streaming::release_unloaded`, `stream.rs`): `WorldspaceRegistry::release_in` (`worldspace.rs`) despawns its root and returns its render-layer pair to a FIFO free list (refused while the root holds more than its proxy); its index directory stays. Runtime layers use the growing constructor (`dynamic_layer`), so > 31 worldspaces loaded at once only allocate (one-time warning "render layers past 63 spill"). Before: pairs were never freed and `RenderLayers::layer(64)` panicked after ~31 interiors passed (ROADMAP 1.1). The physics world of a released worldspace goes too, once it holds no body (`sf_physics_bevy/src/lib.rs` `sync_active`, `PhysicsWorlds::release_empty`; ids of its bodies stay dead). Open: never-entered prefetched roots still tick (left ones park with CW-9).

## Specs

`superfargoth/docs/specs/streaming.md`, `world-coordinates.md`.

**Bare ground:** a cell exists where a placement is, so terrain alone streams nothing and has no colliders (`sf_physics_bevy/src/stream.rs` `terrain_chunks` follows Active cells). A caller with terrain asks for the cells its ground passes through: `sf_world/src/index.rs` `ground_cells`, `build_pages_over`; for a world folder `sf_world_host_bevy/src/folder.rs` `ground_index`. The game does not ask yet.
