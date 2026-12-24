# Local light shadows: one atlas, one rule (spec v2, 2026-11-29)

**Status: spec, building (owner go 2026-11-29).** Replaces the five overlapping lamp-shadow mechanisms with one. The sun
keeps its cascades ([shadows.md](shadows.md)). ROADMAP 1.4, hard problem H2. v1 of this spec (same day) and the two
reviews of it: [archive/local-shadows-v1-2026-11-29.md](archive/local-shadows-v1-2026-11-29.md). Evidence:
`docs/reviews/shadow-architecture-2026-11-29.html`; research
[shadows-literature-2026-11-29.md](../research/shadows-literature-2026-11-29.md),
[shadows-ecosystem-2026-11-29.md](../research/shadows-ecosystem-2026-11-29.md).

<!-- agent-summary -->
> **Agent summary.** Every shadowed point light draws through the 2D atlas. Each face keeps a record of what it last
> drew (a key: light pose, tile, hash of the casters drawn). **One rule:** a face is redrawn when what it would draw now
> differs from what it last drew; until the new draw lands, it shows the last one. **One queue:** stale faces are drawn
> in order of `importance × frames waited`, within one draw budget per frame; a dynamic layer never waits. Static casters (world geometry) go in a
> static layer; everything else is dynamic and drawn over a copy of it. No timers, votes, hand-overs or mover classes.
> Pure core `sf_sky::local_shadows`, host `sf_sky_bevy::local_shadows`, render side the existing vendored atlas.
<!-- /agent-summary -->

## 1. Why a rebuild

The 2026-11-29 audit found five lamp-shadow mechanisms (stock cube path with 78 patch markers in the vendored
`light.rs`, the CW-4 cube cache, the CW-13a batched pass, the CW-13b atlas with its lamp cache, a dead crate), ~12,000
lines, 15 `shadow.lamp.cache.*` tunables (mostly timers), and every recent bug sitting in the seams: SH-33 flashing,
SH-36 (a standing lantern casts nothing until picked up), F2's put-down hand-over, F8. Each fix added a rule; the rules
interact. The atlas render side is sound and stays; the main-world policy on top of it is replaced, not patched.

**Goal:** one path, one rule, one queue, one budget. Every lamp that has a shadow today keeps it. The whole policy fits
in the summary above. **Not goals:** fewer shadowed lamps, shorter reach (owner 2026-11-05), "nearest N lamps redrawn
every frame" (owner 2026-11-29), any sun change, spot lights (none cast shadows today; §7).

**Success test (L4):** one lamp-shadow path; ≤ 6 `shadow.lamp.*` policy tunables (bias and filter ones are look
tunables and stay); the policy (core + host) ≤ 2,000 lines; no timer in the policy.

## 2. Reuse check and industry comparison

**Bevy 0.20** gives each cube face a `RootNonCameraView` with the whole `Core3d` schedule (~0.35 ms a face); redrawing 8
lamps every frame measured 11.4 vs 6.9 ms against a cache (`docs/ledger/shadows.md` 2026-10-21). Upstream's only caching
PR (#26161) closed unmerged on 2026-10-30. Our vendored atlas (`vendor/bevy_pbr/src/render/point_shadow_atlas.rs`)
already draws every face in one encoder with no per-face views. **Crates:** none for Bevy 0.20 (ecosystem doc §3);
`DynamicLighting-Bevy` (MIT/Apache, `96b47fc`) is the reference for completeness feedback.

| Who | Local-light shadows | Here |
|---|---|---|
| HypeHype, SIGGRAPH 2025 (notes pp. 29-30) | Persistent atlas, power-of-two slots by distance; static maps update only on light move or resolution change; dynamic maps constantly; one priority queue spreads updates over frames | All of it (§3.2, §3.4) |
| Doom 2016 / Eternal (literature doc §1) | One atlas; cached static part, movers drawn over a copy; a moving light redraws its map | Static + dynamic layers (§3.1) |
| Makepad `local_shadows.rs` (MIT, `dfe8373`) | Re-render only when light, tile, static set or movers changed; movers keyed by geometry + transform; rank with owner bonus; smaller tile, then no shadow, never dark | The key rule (§3.2), allocation (§3.5) |
| Unity HDRP / UE cached shadows | Static depth cached, dynamic casters on top | §3.1 |
| UE5 VSM | Per-page cache; Epic: poor fit without Nanite | Rejected (literature doc §1) |

## 3. Design

### 3.1 Casters and layers

A caster is **static** if it is world geometry: a GPU instance batch, `NoCpuCulling`, or marked
`LampShadowMobility::Static`. Everything else is **dynamic**: characters, props, doors, anything with a transform that
can change. No timer classifies by motion, so the host marks its world geometry (2026-11-30, BG-112):
v1 found unmarked statics by waiting (`settle_time_s`, 1 s still, then baked); v2 doesn't wait, and an unmarked wall
is dynamic forever (every face with a walker redraws it). Bevyrrowind marks at spawn every placement that never moves
by itself `Static` (statics, containers, activators, lamp fixtures: the NIF spawner; interiors are not batched),
NIF-animated nodes `Movable`, level geometry `Static` (UE4 Mobility Static/Stationary, HDRP per-Renderer "Static Shadow
Caster": content says what is fixed). Doors and actors stay dynamic. A physics item's pivot is `Static` while its body sleeps and `Movable` while it
is awake or carried, from the physics' own Woke/Slept events (UE5 VSM classifies at runtime: "a Movable mesh that isn't
updating" goes to the static cache; our signal is the physics sleep, UE's is not documented); a mark changed after spawn re-classes the meshes under it. A parked dynamic caster draws once, but it
holds a Live Atlas tile on every face it is in: SH-46 (2026-11-30) failed when the Census office's 124 placed items
were dynamic (live atlas full, 18 faces with no tile, lamps dark). `NotLampShadowCaster` (grass) and hidden or other-layer meshes are never casters.

A light is **moving** if the game marks it (`CarriedLight`) or its position changed since last frame (1 mm, floating
origin removed). Nothing guesses at rest: the frame a light holds still, it is still.

Per face (6 for a point light; a face with no caster has no tile and shades lit):
- **still light:** a *static layer* (static casters only) in the Static Atlas when the face has static casters, and a
  *dynamic layer* (copy of the static layer, then the dynamic casters) in the Live Atlas when it has dynamic ones;
- **moving light:** one *dynamic layer* with every caster, no copy.

### 3.2 The one rule

Each layer of each face carries a **key** of what it would draw now: the light position (still light) or pose (moving
light), its tile rect, and a hash of its casters (entity, mesh, exact transform; a skinned or morphed caster adds the
frame number, so it always differs; a batch adds its change generation, bumped by every `StaticCastersChanged` that
meets the face). The dynamic layer's key also folds in its static layer's key.

**A layer is stale when its key differs from the key of its last draw.** That is the whole invalidation rule. It
covers a moved light, a resized tile, a streamed-in cell, a door opening, a prop knocked over, an NPC walking, and a
moving light, with no special case.

**What is shown:** each face samples the newest layer drawn for its current state; while a stale layer waits in the
queue, the face keeps sampling its last draw (one or more frames stale, never an undrawn rect). A layer drawn this
frame is shown this frame (the atlas draws before the main pass). A tile that changed size keeps its old rect, sampled,
until the new one is drawn, then frees it.

### 3.3 Completeness

A draw counts only if the render world confirms it: every pipeline ready and every listed caster prepared
(`AtlasPointShadowReport::confirmed`, today for static draws; L2 adds dynamic draws). An unconfirmed draw leaves the
layer's last key unchanged, so it is stale again and redrawn. A face whose casters are still loading therefore never
keeps an empty depth. The budget's fade (`ShadowSlot`) rises only once every face of the light has a confirmed draw
(`ShadowMapCached::ready`, as today).

### 3.4 The one queue and the budget

Every frame, all stale layers are candidates. Priority = the light's `ShadowSlot::importance` as a share of the frame's
top importance, floored at `shadow.lamp.queue_floor` (a holder fading out ranks 0; unfloored it waited forever, 1148
frames in the census log), × (1 + frames the layer has waited), and 0 for a face no camera sees (`point_shadow_faces_seen`; it waits, keeping its last draw). Candidates
are drawn in priority order until `shadow.lamp.draws_per_frame` is spent. A layer's cost is the number of casters it
draws (a batch counts 1, a copy counts 1). Waiting raises priority, so nothing starves; importance puts close, large
lights first, so a carried torch and the faces around the player are drawn first.

**Faces are budgeted too (BG-356, 2026-12-23).** A face costs its views, bind groups and passes whatever it holds, and
outdoors it holds a few batches, so 256 casters let 17-34 faces through in one frame when a new lamp resized all the
others. `shadow.lamp.static_faces_per_frame` caps the static layers a frame (built, off: 384 = no limit, until
4 is measured); a waiting face keeps its last draw.

**A dynamic layer never waits (BG-116, 2026-11-30).** The budget limits static layers only: a dynamic layer whose
casters changed is drawn that frame whatever the budget, its cost does not count against it (BG-235, 2026-12-07:
movers alone cost ten budgets in a 14-lamp room, which left one static layer a frame), and the first stale static
layer of a frame always draws. Before, NPC faces and a carried item's faces shared the 256-caster budget
with the statics and waited up to 5 frames in the census, so a carried item's shadow moved in steps (owner, SH-46
re-run; v1 drew them every frame). Industry: HDRP mixed cached shadows "render dynamic shadow casters into their
respective shadow maps each frame" over the cached static map, static casters by the light's update mode
([HDRP shadows](https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.0/manual/Shadows-in-HDRP.html),
read 2026-11-30); S&box's moved lights bypass its update budget (sbox-public 8f20bf9, review 2026-11-30). One frame
of lag remains when a face redraws its static layer (one draw per face per frame: the static layer goes first, the
dynamic one the next frame; a dynamic layer that shows nothing yet goes before it), e.g. at a pickup.

While the host's door fade is black (`LampCaptureWarmup`), the budget is unlimited, so an arrival's lamps are drawn
behind the fade (Bethesda, OpenMW, UE level load). Counters are logged every 120 frames: draws by reason (new, light
moved, tile, statics, dynamics, unconfirmed), queue length and oldest wait, atlas fill, downsized and unshadowed lights.

### 3.5 Allocation

The budget (`shadow_budget.rs`) stays the one ranker: it picks the lights that hold a shadow (`shadow.lamp.count`,
holder hysteresis, contrast and day gates) and fades them. The atlas follows its order:
- continuity (2026-11-30, owner: far shadows must not appear only up close): the presets give every lamp inside the
  fade band a slot (Medium 48 like High; the fit below packs them), and when more compete, the budget fades the picked
  lights near its cut by `budget_edge_fade` (the distance band moved to where the budget ends; Godot: distance fade
  "can reduce popping when the light limit is exceeded", `lights_and_shadows`; UE Max Distance Fade Range "so it
  doesn't pop"; HDRP per-light shadow Fade Distance), so no shadow pops in or out at a rank change;
- wanted side per light from screen size (`pick_tile_size`, F4 tiers, hysteresis `shadow.lamp.atlas.tier_hysteresis`);
- **fit (2026-11-30, SH-46: greedy allocation left 12 of 16 census lamps without tiles):** every frame the granted
  sides must fit each atlas times `shadow.lamp.atlas.fit_fill` (the rest is room for resizes and fragmentation).
  URP's rule (`AdditionalLightsShadowAtlasLayout.cs`: total texels vs atlas, all slices halved together until they
  fit, the tail of the priority order dropped only below the minimum resolution; HDRP's Dynamic Rescale also scales
  every request by one factor, `HDDynamicShadowAtlas.cs`): all wanted sides halve together; then the room left
  upgrades lights one octave at a time, most important first (own: URP never upgrades and leaves the rest unused;
  HDRP's `LayoutResize` fills the atlas with one continuous factor, which power-of-two tiles approach this way). Hysteresis (own; Godot keeps a slot's size for
  `shadow_atlas_realloc_tolerance_msec` 500 ms, a timer): a light holding a larger side ranks
  `shadow.lamp.atlas.fit_hysteresis` times its importance, and all sides grow back only once the larger ones fit that
  many times over. The Live Atlas is fitted the same way over the faces holding a dynamic layer (a still light's live
  side never exceeds its static side, the copy source);
- a face whose granted side changed takes a new tile when there is room and keeps sampling its old one until the new
  draw is confirmed (§3.2); without room it keeps its tile and tries again next frame. A face with no tile takes the
  largest smaller tile free, so a new holder is shadowed at once; only when even the smallest tiles cannot fit does a
  light hold none (the budget keeps it unshadowed, never dark);
- a light leaving the budget frees its tiles; a dynamic layer whose face no longer has a dynamic caster frees its tile.

### 3.6 Bevy side

`sf_sky_bevy::local_shadows` (replaces `lamp_cache.rs` and the host half of `shadow_atlas.rs`):
1. holders get `AtlasPointShadowMap` + `ShadowMapCached`, Bevy's own cube shadows off;
2. per light a caster table per face: one full scan when it becomes a holder or moves, then only casters that were
   added, removed, or changed transform, visibility or layers (the scan code of today's `lamp_cache.rs` `Casters`);
3. per face: keys (§3.2), call the core, write the component (rects, draw masks) and the face's caster lists
   (`CubemapVisibleEntities`: static casters for a static draw, dynamic ones for a dynamic draw, all for a moving light);
4. feedback from `PointShadowAtlasFeedback` into the core.

The render side (`point_shadow_atlas.rs`) is kept as is, plus dynamic-draw confirmation (§3.3).

### 3.7 Lamp emitters and enclosures (BG-119, 2026-11-30)

**What.** A lamp shines from where it visibly glows, and only the glowing part (flame, glass, shade, and what sits
inside it) stays out of its own shadow; the holder, bracket and chain cast it (owner 2026-11-30, DECISIONS; SH-48).
**Framework input (generic):** `sf_sky_bevy::LampEnclosure(Vec<Entity>)` on a light with a `LampFixture`: under the
fixture-out arm (`shadow.lamp.bias.texel` / `fixture_out`) only those subtrees are left out of its shadow, else the
whole fixture (as before). A change of the list rescans the light. The framework does not know how the parts were found.
**Game (Morrowind):** found once at the bake, never per frame or at load. `mw_bake::lamps` (`mw.lamp.emitters`, one
product over every `LIGH` model) writes per model the light position (model space) when it has no `AttachLight` node,
and its enclosure node indices. Detection: the visible meshes that glow as the asset layer draws them
(`mw_nif::glows`: emissive color or glow map, unlit emissive vertex colors) and the emitters of its particle flames
(Morrowind's candles, sconces, chandeliers and fires glow only through particles), the light at the middle of their bounds;
the enclosure is those meshes plus any mesh wholly inside their bounds (a frame flush with its glass). Overrides are data:
`mw_bake/data/lamp_emitters.ron` (shipped) under a mod's VFS `scrib/lamp_emitters.ron` (node name and/or offset). At
run time the exterior seeds the table (`mw_assets::lights::seed_lamp_emitters`); the NIF loader adds an `EmitterNode` at
the light position and marks `EnclosurePart`s; `light.attach.emitter` (on; off = the model root and the whole model,
the A/B arm) moves the light and sets `LampEnclosure` live. Census 2026-11-30 (`mw_bake` `lamp_emitters_real_install`):
138 lamp models, 96 authored, 41 detected, 1 with nothing glowing (an unlit paper lantern, root kept).
**Industry (read 2026-11-30):** engines attach the light to an authored node and fall back to the root (`OpenMW`
`components/sceneutil/lightutil.cpp` `addLight`: "AttachLight", else the node itself); no engine source found places a
light from emissive geometry, so the detection is ours (owner decision, with a data override as the escape hatch).
Keeping a fixture out of its own light: per-mesh cast-shadow off (Unity `Renderer.shadowCastingMode`, Godot
`GeometryInstance3D.cast_shadow`, Bevy `NotShadowCaster`) is per mesh for every light; a per-light exclusion is Godot's
`Light3D.shadow_caster_mask`; UE's point light "Ray End Bias" exists "to fix self-occlusion artifacts between the light
and nearby geometry, such as a lamp's enclosure mesh" (Epic, point-lights doc). `LampEnclosure` is the per-light
exclusion, limited to the enclosure, so the bracket still shadows this light and the glass still shadows other lights.

### 3.8 By day: only shadows an eye sees (BG-120, 2026-12-25)

A shadow takes away the lamp's own light and nothing else, so it shows by the lamp's share of all the light at the place it falls.
The day gate (`shadow.lamp.day_gate`, on since 2026-11-17) asks that 2 m from the lamp and drops the map below a share of 5 %. It took
every lamp for a white one and left the sky's light out, so strong warm lamps passed it at noon.
`shadow.lamp.day_gate.by_sight` (`sf_sky/src/lamp_sight.rs`, off until the owner's look):
- the lamp's lumens count times its colour's luminance, as the shader lights with them;
- around it count the sun and moon under the clouds, the sky they light (`SkyLight::sky_fill`) and the flat ambient with the cloud deck's light;
- a lamp ranks by how far its shadows are seen (`seen_to`: where the share falls to the gate's lower bound), not by its range. In the dark
  that is the range, so night and rooms without a sky pick as before.

**Where the lamp hangs** (`sf_lamp_place_bevy`, 2026-12-25): under a roof the open sun says nothing. While the switch is on, the gate lists its
candidates (`LampsAskingPlace`) and `LampPlacePlugin<G>` writes `ShadowPlace` on them, with rays of the host's ground probe: the nearest surface
(the gate looks no nearer than that), then sun and sky (1 and 5 rays) from the ground under the lamp and four spots around it that the lamp reaches. The
darkest spot counts, since the shadow shows best there. Looked at again every 2 s, at most two lamps a frame (`shadow.lamp.day_gate.place.*`), so the
sun's way, a carried lamp and a house that streams in need no events. A lamp not looked at yet counts as in the open. Off, no ray is cast.
Why not the shelter map of the weather: it lives on the graphics card and is drawn only while the weather wants it; the budget decides on the CPU.

Not in it: light that bounces into a porch; a lantern whose own collision shell surrounds the lamp counts as a surface next to it, so only the
distance rule falls back to 2 m there.
Smaller design, decided by the agents, owner to confirm.

## 4. Deleted (L4)

The stock cube path's shadow patches in the vendored `light.rs` (per-face hashing, 1-light LRU, moved vote,
out-of-view skip, cube face cull), the CW-4 cube cache (`point_shadow_cache.rs`, spec `lamp-shadow-cache.md` to
`archive/`), the CW-13a batched pass, `sf_sky::lamp_cache`, `sf_sky_bevy::lamp_cache`, `ShadowAtlasManager` (settle,
hand-over, retiring and spare logic; `BuddyAtlas` and `pick_tile_size` stay), `drop_stale_light_views` once nothing
shadowed uses cube views. Tunables removed with them. Each deletion tagged `dead/<name>`. The stock path stays
available, unpatched, for a game that runs with the atlas off.

## 5. Tunables

| Name | Unit | Range | Default | Source |
|---|---|---|---|---|
| `shadow.lamp.v2` (until L4) | bool | | on (2026-11-30, SH-46/49..51 PASS) | switch: v1 lamp cache vs this |
| `shadow.lamp.draws_per_frame` | casters drawn | 16-4096 | 256 | Guess; Hitman ~8 maps/frame, calibrated by L0 counters |
| `shadow.lamp.static_faces_per_frame` | faces | 1-384 (no limit) | 384 until 4 is measured | Guess; about 0.5 ms of render thread a face (ledger 2026-12-23, BG-356) |
| `shadow.lamp.atlas.fit_fill` | ratio | 0.5-1 | 0.875 | Guess: room for resizes + buddy fragmentation (URP fits at 100 %, repacking every frame) |
| `shadow.lamp.atlas.fit_hysteresis` | ratio | 1-4 | 1.5 | Guess (Godot's tolerance is time, 500 ms, `light_storage.h:368`; a timer is out here) |
| `shadow.lamp.day_gate.by_sight` | bool | | off | switch: §3.8 vs the old gate (BG-120) |
| `shadow.lamp.queue_floor` | ratio | 0.001-1 | 0.02 | Guess: bounds a wait to ~50 frames (§3.4) |
| `shadow.lamp.atlas.tier_hysteresis` (kept) | octaves | 0-1 | as built | Makepad `desired_tile` |
| `shadow.lamp.atlas.static_size`, `.live_size`, `.max_tile_px` (kept) | px | | as built | preset data |

## 6. Slices (one agent carries them in order; test + clippy + commit each)

- **L1 Core.** `sf_sky::local_shadows` (Bevy-free): keys, per-face records, the stale rule, the queue, allocation over
  `BuddyAtlas`, confirmations. Exact tests: each change in §3.2 makes exactly its layer stale; unconfirmed stays stale;
  shown rect is never undrawn; a resized tile keeps the old rect until drawn; queue order and no starvation (a
  low-importance face is drawn within a bounded number of frames under constant overload); allocation fallback.
- **L2 Host.** `sf_sky_bevy::local_shadows` behind `shadow.lamp.v2`, dynamic-draw confirmation in the render patch.
  Headless tests: a standing lantern in a loaded cell gets a confirmed static layer (SH-36); a lamp picked up, carried
  and put down ends with one static draw and no dynamic tile; a parked prop draws once; a walking NPC redraws its faces.
- **L3 Look first, then measure (owner 2026-11-30).** (a) The owner checks that it works: the shadow lab with
  `shadow.lamp.v2` on a live key (v1 is the other arm), questions on the old glitches (SH-36 standing lantern,
  put-down lantern, flashing, mover shadows, seams). A failure is fixed before anything else. (b) Only once it passes:
  one `perf ab` of `shadow.lamp.v2` (lab + one town walk; target: lamp shadows within the 8.3 ms frame; expect ≤ v1
  render ms, since parked props and still lamps no longer redraw), logged in `docs/ledger/perf.md`. v2 on by default
  after both. The runs cover what v1's timers did (Chesterton, owner 2026-11-30): (1) Live Atlas fill in a town at
  night (doors and props stay dynamic, v1 baked them after 1 s; it ran 100 % full at 48 lamps on 2026-11-22);
  (2) hitches crossing cell borders (no 2 s recapture throttle, only the budget); (3) p99 on a crowded street at night
  (no 16/30 m rate tiers or 12-face cap, only `draws_per_frame`); plus one interior (Census office). v1, now with both
  completeness fixes (b39bb465), is the fair arm: if v2 is not better, v1 stays.
- **L4 Delete.** §4, tags, `tools/tunables-census.mjs --check`, the success test in §1.

## 7. Open, not in this rebuild

- **Spot lights** have no shadow path today (atlas and lamp cache handle `PointLight` only); a spot is one face, added
  after L4 if a game needs it.
- **Unshadowed reach** (`ShadowReach::unshadowed`, shorter than the shadowed reach so a lamp without a map doesn't light
  through walls) is the budget's, unchanged here; with the atlas nearly every holder has a map.
- **F8** (texel bias, `LampFixture`) stays as built behind `shadow.lamp.bias.texel`, on by default since SH-48 PASS
  (2026-11-30, BG-79); the host honours the fixture exclusion only when that switch (or `fixture_out`) is on.
- **Octahedral tiles** (HypeHype) are a wishlist item: live atlas use peaked at 26 %, so storage is not a constraint.

## 8. Co-op

Presentation only: shadows never feed gameplay. Each client runs its own atlas; a remote player's torch is just another
moving light.
