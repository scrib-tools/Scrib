# Local light shadows: one atlas, one rule (spec, 2026-11-29)

**Status: spec, not built (owner go for the spec 2026-11-29).** This replaces the five overlapping lamp-shadow mechanisms
with one. The sun is out of scope: it keeps its cascades ([shadows.md](shadows.md)). ROADMAP 1.4, hard problem H2.
Verdict and evidence: [`docs/reviews/shadow-architecture-2026-11-29.html`](../../../docs/reviews/shadow-architecture-2026-11-29.html).
Research: [shadows-literature-2026-11-29.md](../research/shadows-literature-2026-11-29.md),
[shadows-ecosystem-2026-11-29.md](../research/shadows-ecosystem-2026-11-29.md).

<!-- agent-summary -->
> **Agent summary.** Every shadowed point or spot light goes through the 2D atlas (CW-13b). Each face has a static layer
> (static casters, rendered once) and, only while a mover is inside it, a live layer (static plus movers). One cache rule per face
> (§3.3) replaces the lamp cache's settle timers, votes and hand-overs. A render that missed a caster that wasn't ready
> stays dirty (§3.4, the SH-36 class). Allocation keeps the buddy atlas and adds owner hysteresis plus a fallback chain
> that never goes dark (§3.5). Deleted: the stock cube path patches, the CW-4 cube cache and the CW-13a batched pass (§4).
> Octahedral tiles are a later opt-in storage arm (§3.7). Slices L0-L5 (§6).
<!-- /agent-summary -->

## 1. Problem

The audit (`docs/reviews/shadow-audit-2026-11-29.html` §1) found five mechanisms for lamp shadows, each with its own
invalidation rules:

1. stock Bevy cube shadows with our patches in `vendor/bevy_pbr/src/render/light.rs` (78 patch markers): per-face
   caster hashing, an LRU of 1 light per frame, a moved-light vote, out-of-view skip, face cull;
2. the CW-4 cube cache `point_shadow_cache.rs` (818 lines, off by default);
3. the CW-13a batched pass (off by default);
4. the CW-13b 2D static and live atlas `vendor/bevy_pbr/src/render/point_shadow_atlas.rs` (on by default), with its policy in
   `sf_sky/src/shadow_atlas/` and the lamp cache `sf_sky_bevy/src/lamp_cache.rs` + `sf_sky/src/lamp_cache*` (~4,200
   lines);
5. `sf_shadow_cache_bevy` (dead; deleted on `wt/shadows`, c2c4ee9b).

The symptoms sit in the seams between them. The owner's failed check SH-36 (2026-11-29) is one: a standing lantern
casts no shadow until it is picked up. The lamp cache carries 15 `shadow.lamp.cache.*` tunables, mostly timers
(`settle_time_s`, `recapture_interval_s`, `mover_linger_s`, `settle_handover`). Each timer guesses at a state that a rule
could know exactly.

**Goal:** one path, one cache rule, one allocator and one budget. Every lamp that has a shadow today keeps it.

**Not goals.** No fewer shadowed lamps and no shorter reach (owner 2026-11-05: lit towns beat correct darkening). No
"nearest 4 lamps, redrawn every frame" design (owner 2026-11-29). No change to the sun.

## 2. Reuse check and industry comparison

**Bevy 0.20.** Each point-light cube face is a `RootNonCameraView` running the whole `Core3d` schedule, at about 0.35 ms
per face ([shadows.md](shadows.md) "Why a face view costs ~0.35 ms"). Redrawing 8 lamps every frame without a cache
measured 11.4 vs 6.9 ms (lab) and 15.0 vs 9.0 ms (census) on 2026-10-21 (`docs/ledger/shadows.md:44`). So in Bevy, the
cache is what keeps lamp shadows affordable. Upstream has no fix coming: the only caching PR, #26161 (with its prerequisite
#26149), was closed unmerged on 2026-10-30, and no atlas or virtual-shadow-map work is open (ecosystem doc §2). Our atlas
already avoids per-face views: it records every draw in one command encoder with zero `RootNonCameraView`s
(`point_shadow_atlas.rs:1-20`). It is our own vendored patch, so we keep and simplify it.

**Crates.** None provide this for Bevy 0.20 (ecosystem doc §3). `nippongun/DynamicLighting-Bevy` (MIT/Apache-2.0, commit
`96b47fc`, `src/realtime_shadows/`) is a reference, not a dependency: it brings its own light and material system and uses
VSM filtering. We take three things from it: one driver for every shadow view, a dirty test per face against old and new
caster bounds, and completeness feedback (ecosystem doc §4.2).

**Policy source: Makepad** `libs/render/src/local_shadows.rs` (MIT, commit `dfe8373`, read 2026-11-29):
- Tile size comes from importance: brightness times radius over distance, rounded to the nearest power of two (`:380-407`).
- A light keeps its tile until its ideal size is ¾ octave away (`:385-388`).
- The light that held a slot last frame gets a ranking bonus of `OWNER_BONUS = 1.5` (`:141-143`).
- Allocation runs in rank order, and a light that doesn't fit gets the next smaller tile, then no shadow at all, never a dark
  one (`:3-13`).
- A face re-renders only when its light moved, its tile moved, the static set changed, or a mover is (or was) inside it
  (`:14-16`, `plan_cache` `:676-735`).
- Movers are identified by a hash of their geometry plus their exact transform, so a parked mover keeps the face cached.
  Skinned and morphed movers are always "live", and their bounds are padded by half their size plus 1 m (`:193-220`).
- Makepad has no static/dynamic layer split: a face with a mover inside re-renders everything.

**Industry comparison.**

| Who | Local-light shadows | Matches this spec |
|---|---|---|
| HypeHype, SIGGRAPH 2025 (notes pp. 29-30) | Persistent 16-bit atlas, square power-of-two slots, sized by distance. Spots projected, omni octahedral: a cube is rendered to a temp depth buffer, then on copy it is linearised, biased, given a 2 px border and mapped to octahedral space. Static maps (static geometry) update only on a light transform or resolution change. Dynamic maps update constantly. A priority queue spreads updates across frames. | All of it; octahedral is §3.7 |
| Doom 2016 / Eternal (literature doc §1) | One atlas. The static part is cached and movers are drawn over a copy. A light that moves redraws its whole map. Slot size by importance and screen area. | Static + live layers, §3.3 |
| Hitman WoA (2026 frame analysis) | One atlas for the sun and lights. Many lights render once at load. About 8 maps per frame. | §3.6 budget |
| Bo Li, WB Montreal, SIGGRAPH 2019 | Static cache plus a per-texel dynamic mask. 2,507 lights in 0.84 ms on a base PS4. | Static layer reuse |
| RDR2 (third-party capture) | Tiered arrays. Static lights use baked cubemaps. Runtime maps only near the player. | Static once, live near |
| Unity HDRP / UE cached shadows | Mixed cached shadows: static depth cached, dynamic casters on top | Static + live layers |
| UE5 Virtual Shadow Maps | Pages cached per light. Epic: likely a poor fit without Nanite. MegaLights keeps VSMs to the sun. | Rejected (literature doc §1) |

## 3. Design

### 3.1 One path

Every shadow-casting point or spot light is drawn by the atlas. For those lights, Bevy's own `PointLight` /
`SpotLight` shadows stay off, so Bevy creates no cube views for them and the stock cube array keeps its 1×1×6 dummy. The
stock path stays available, unpatched, for a game that runs with the atlas off. `drop_stale_light_views`
(`sf_sky_bevy::shadow_budget`) goes once no shadowed lamp uses Bevy's views (§4).

### 3.2 Mobility, from the light's state, not from timers

- **Static light** (the default): its faces have a static layer, and a live layer only while a mover is inside the face.
- **Moving light** (`CarriedLight`, or any light the game marks as moving, such as a scripted swinging lamp): it has no static
  layer. Its faces are one live tile drawn with every caster in range, redrawn each frame within the budget (§3.6). Its tiles
  come from the live atlas.
- **Transitions are events.** Picking a light up marks it Moving. Dropping it makes it Static again once the game reports it
  at rest (physics asleep, or, for a light without a body, no move for `shadow.lamp.rest_s`). Then its static layer is
  captured once. A static light found moved (F2's detection by its own position) has its static layer re-captured. There is
  no vote and no settle timer.

### 3.3 The one cache rule (per face)

A face is the unit: one tile per face (a spot has 1, a point has up to 6; faces culled by `shadow.lamp.face_cull` have none).

| Layer | Re-rendered when (any of) | Otherwise |
|---|---|---|
| Static (static casters only) | never rendered; light moved; light's tile changed (size or position); a `StaticCastersChanged` bound (old **or** new) intersects the face frustum; last render was incomplete (§3.4) | reused, at no cost |
| Live (static depth + movers) | the hash of the movers inside the frustum changed since the last render; a skinned or morphed mover is inside now or was at the last render; the static layer was re-rendered | reused |

- The face has no live layer when no mover is inside it. Shading then reads the static tile, and the live tile is released.
- A mover is any caster that isn't static: today's `LampShadowMobility::Movable` casters (`lamp_cache.rs:601`) plus skinned
  meshes. Its identity is its mesh asset plus its exact transform, so a parked mover keeps the face cached. Skinned movers use
  padded bounds (Makepad's half size plus `shadow.lamp.mover_pad_m`).
- Only casters that cast lamp shadows count: no `NotLampShadowCaster` (grass, F3), and not a light's own `LampFixture`
  (F8).
- `StaticCastersChanged` (`sf_world_bevy/src/casters.rs`, F3) has to carry the bounds of what changed, so only faces that
  can see the change go dirty. Makepad dirties every face on any static change; ours is narrower.

This rule replaces `settle_time_s`, `recapture_interval_s`, `mover_linger_s`, `settle_handover`, `handover_spares`,
`animated_casters_move`, `mover_full_rate_m`, `mover_half_rate_m` and `mover_far_interval_frames`. The distance-based
mover rate becomes a budget question (§3.6), not a cache question.

### 3.4 Completeness

A face whose render skipped a caster that wasn't ready (pipeline still compiling, mesh or material not yet on the GPU)
reports itself incomplete from the render world, and it stays dirty until a complete render. That is DynamicLighting-Bevy's
`ShadowFeedback`, the same failure that sank PR #26161. Without it, a lamp captured in the same frame as its cell streams in
keeps an empty static layer forever. That's the suspected cause of SH-36; L1's test proves or rules it out.

### 3.5 Allocation

- Keep the buddy allocator (`sf_sky::shadow_atlas`) and the screen-size tiers (F4). Importance is brightness × screen
  coverage, rounded to the nearest power of two.
- Tile hysteresis: keep the current tile until the ideal is `shadow.lamp.atlas.tier_hysteresis` octaves away (Makepad: 0.75).
  This replaces `resize_cooldown_s`.
- Rank hysteresis: the light that held a slot last frame gets the `shadow.lamp.owner_bonus` multiplier (Makepad 1.5), so the
  budget boundary doesn't flicker.
- Allocation runs in rank order. A light that doesn't fit gets the next smaller tile; when the smallest doesn't fit either, it
  is lit **without** a shadow, never dark. A light dimmed to nothing (a street lamp by day, `shadow.lamp.day_gate`) takes no
  tiles.

### 3.6 Budget

Each frame:

1. live faces of Moving lights and faces with movers inside, in rank order, up to `shadow.lamp.cache.max_mover_faces_per_frame`.
   A face past the cap keeps its previous live content (one frame stale);
2. static captures from a priority queue (never captured first, then rank), up to
   `shadow.lamp.cache.capture_faces_per_frame`.

Hitman renders about 8 maps a frame, and HypeHype spreads its updates the same way. Counters are logged every 120 frames
(Makepad does the same): faces rendered by reason, atlas fill per tier, downsized lights, unshadowed fallbacks, incomplete
renders, queue length.

### 3.7 Storage: six face tiles now, octahedral later (opt-in arm)

L1-L4 keep six square tiles per point light, as built. L5 adds an octahedral arm, following HypeHype (notes p. 30):
- Render the cube faces into a temporary depth target. Then one conversion pass writes **one** square tile per light: linear
  16-bit depth, bias applied, and a 2 px border for PCF. Render cost is unchanged (still 6 face renders).
- The gains are storage and shading: one tile per light (simpler allocation, half the bytes at 16 bits), one lookup when
  shading with no cube-face pick, and filtering that is continuous across the fold edges.
- The live layer becomes `min(static depth, mover depth)` at conversion, so movers render into a cleared temp target, with no
  static-to-live depth copy first.
- It goes behind `shadow.lamp.atlas.octahedral`, shown to the owner as one test scene with a live toggle.

## 4. Deleted (L4)

- The stock cube path's shadow patches in `vendor/bevy_pbr/src/render/light.rs`: per-face caster hashing, the 1-light LRU,
  the moved-light vote, the out-of-view skip, face cull on cube views. Revert to stock Bevy, plus only the hooks the atlas
  needs.
- The CW-4 cube cache (`point_shadow_cache.rs`) and its spec's build half
  ([lamp-shadow-cache.md](lamp-shadow-cache.md) moves to `archive/`).
- The CW-13a batched pass (`shadow.lamp.batched_pass`).
- The lamp cache's timers and votes (§3.3); what remains of `lamp_cache.rs` is admission and the per-face plan.
- `drop_stale_light_views`, once nothing shadowed uses Bevy's cube views (keep it if a test shows leaks remain).
- Superseded tunables are removed, not left as dead switches. Each deletion is tagged `dead/<name>`.

**Kept from the `wt/shadows` pass (F1-F8):** F2 move detection by position, F3 `StaticCastersChanged` and grass
`NotLampShadowCaster`, F4 screen-size tiers and the 1024 tier, F8 texel-scaled bias and `LampFixture`. F1, F5, F6 and F7 are
sun-side and untouched here. The F3 door-fade hold is rechecked in L3: with completeness (§3.4) it may be redundant.

## 5. Tunables (new or changed)

| Name | Unit | Range | Default | Source |
|---|---|---|---|---|
| `shadow.lamp.owner_bonus` | factor | 1.0-3.0 | 1.5 | Makepad `OWNER_BONUS` |
| `shadow.lamp.atlas.tier_hysteresis` (kept, re-meant) | octaves | 0.0-1.0 | 0.75 | Makepad `desired_tile` |
| `shadow.lamp.mover_pad_m` | m | 0-3 | 1.0 | Makepad `mover_box` |
| `shadow.lamp.rest_s` | s | 0.1-5 | 1.0 | Guess |
| `shadow.lamp.atlas.octahedral` (L5) | bool | | false | HypeHype |
| `shadow.lamp.cache.max_mover_faces_per_frame`, `capture_faces_per_frame` (kept) | faces | | as built | as built |

## 6. Slices (one agent carries them in order; test + clippy + commit each)

- **L0 Instrument.** Counters (§3.6) and a GPU timer around the atlas pass, as a log line. Headless test: counters over the
  lab level. Gives the "before" numbers.
- **L1 Cache rule + completeness.** A pure `sf_sky` face planner (Bevy-free): inputs are the face, light pose, tile, static
  change bounds, mover set and last render's record; output is reuse or re-render (and why). Exact unit tests for every row of
  §3.3. Completeness feedback from the atlas render. **SH-36 test first:** a headless test over the real lantern cell proves
  the standing lantern gets a complete static layer within N frames of its cell loading. Today's timers stay compiled but
  unused, behind `shadow.lamp.cache.v2` (default on once the test passes).
- **L2 Mobility events.** Pick up / drop / rest transitions (§3.2); `CarriedLight` sets Moving. Tests: a lantern picked up,
  carried, dropped and at rest ends with one static capture and no live tile.
- **L3 Allocation.** Owner hysteresis, the fallback chain, the day gate taking no tiles. Tests: rank order under a full atlas,
  no flicker at the boundary over a 60-frame walk fixture, a light that doesn't fit gets unshadowed and never dark.
- **L4 Delete.** Everything in §4, with tags. Gate: the workspace test and clippy for the touched crates, plus
  `tools/tunables-census.mjs --check` (the count only goes down).
- **L5 Octahedral arm (opt-in).** §3.7, with one test scene and a live toggle, registered awaiting the owner.

The ms per preset are measured once after L4, as one `perf ab` of `shadow.lamp.cache.v2` (before vs after) in the lab and
in one town walk, logged in `docs/ledger/perf.md`. The measurement doesn't choose the design. Visual checks: the existing
lamp lab scenes (SH-35..SH-43) are re-run once after L3, batched.

## 7. Co-op

Presentation only: shadows never feed gameplay. Each client runs its own atlas, and a remote player's carried lantern is
just another Moving light.
