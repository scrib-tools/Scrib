# Shadows

**Local light shadows are being rebuilt as one atlas + one cache rule: [local-shadows.md](local-shadows.md) (spec 2026-11-29); this file stays the sun and history.** **Current design (shadow reset, 2026-10-21).** Stock Bevy shadows plus vendored Bevy PRs (rule "patch Bevy, don't
inject", DECISIONS 2026-10-21); the far static sun map and the other injected layers are deleted (Reset A2).
Built and awaiting owner checks (SH-14..SH-19): A1 (contact shadows sun/moon only 0.3 m, GTAO, sun/moon off interior
views), A2 (lamp maps captured during the door fade; far map and caster cull deleted), B1 (PRs #26149/#26161 in
`vendor/`; the lamp cache `sf_shadow_cache_bevy` stays, "Caching" below), B2 (shadow early-out, 2x2 PCF for lamps).
Open: ROADMAP 1.4 (lamp-shadow count for High, LM-1, RO-1, SH-11, SH-13) and 1.12 (SH-20); quality is hard problem H2
(`bevyrrowind/docs/hard-problems.md`). Sun details: [weather/distant-shadows.md](weather/distant-shadows.md);
diagnosis: [../research/shadows/README.md](../research/shadows/README.md). The v2 design, F6 slices and slice
write-ups (superseded or built) live in [archive/shadows-history.md](archive/shadows-history.md).

<!-- agent-summary -->
> **Agent summary (2026-10-26).** Status: shadow reset (2026-10-21) built, awaiting owner checks SH-14..SH-19; ROADMAP 1.4 and 1.12 (SH-20) open; quality is hard problem H2. Built: A1 (contact shadows sun/moon, GTAO), A2 (lamp maps captured during door fade; far map and caster cull deleted), B1 (vendored Bevy PRs #26149/#26161), B2 (shadow early-out, 2x2 PCF for lamps), light selection, lamp cache.
> Crates / key types: `sf_sky_bevy` (`shadow_importance`), `sf_shadow_cache_bevy`; `ShadowMobility::Movable` marks non-static casters.
> Decisions: stock Bevy plus vendored PRs, no render-world injection (DECISIONS 2026-10-21); static caster depth cached per lamp ("Caching"); lamp slot choice by `shadow_importance` ("Light selection").
> Read next: the "Current design" header for state; "Reset B2 as built" for the lamp filter; "What Bevy 0.20 gives" for engine limits.
<!-- /agent-summary -->

## Shadows v2: one design (2026-10-20)

Superseded by the shadow reset (2026-10-21); moved verbatim to [archive/shadows-history.md](archive/shadows-history.md#shadows-v2-one-design-2026-10-20).

## Shadow fixes as built (shadow-fixes, 2026-11-01)

From the audit [../research/shadows/2026-11-01-audit.md](../research/shadows/2026-11-01-audit.md) (three sub-agents,
independent Opus review). Awaiting owner: SH-21, RO-11.

- **Characters follow their worldspace's render layer** (`sf_character_bevy::world::follow_worldspace_layers`, feature
  `world`): a `Character` root's `RenderLayers` become `layer(N)` of its nearest `WorldspaceRoot`, pushed to existing
  meshes, lights, held slots; parts built later still copy at build time. Held-torch lights copy the slot's layers at
  spawn (bevyrrowind `mw_actors_bevy::held`). Before: the player and every torch light sat on layer 0, lamps on `N`, so
  lamps never saw the player as a caster and a torch's cube saw only layer-0 meshes.
- **Budget ranks the viewer's worldspace only** ("Light selection"): lights of resident neighbouring worldspaces (own
  `BigSpace` frame) no longer take slots they can't render. One `warn!` when a light gains a slot with layers no
  caster shares. The 2026-11-01 rule also dropped lights outside every frustum (`ViewVisibility`); that made shadows
  fade in after every camera turn (SH-21 b) and was replaced 2026-11-15 by the 360° pick below.
- **Shadow filter follows the jitter** (`sf_sky_bevy::upscale`): `Temporal` is parked to `Gaussian` on a camera without
  `TemporalJitter` (native/`--dlss off`, F4) and restored with it; the host picks it once from the setting.
- **Vendored shaders** (`vendor/README.md` RO-11 row): contact shadows and SSR march depth in `main_pass_viewport`
  pixel space under DLSS (the march read full-size depth, false hits on open ground); the sun's far-cascade 4-tap path
  and the PCSS filter use the full receiver-plane slope plus a half-texel margin (half slope self-shadowed flat ground at
  low sun, 39f6508); bevy#26234 (GTAO at the main-pass resolution) and #26170 (occlusion-culling edge clamp) applied.
- **Lamp faces refresh per light (SH-20b)**, after the owner's first check (torches cast, but flicker, shadows cut at a
  cube-face seam, choppy walkers): the vendored rule decided per face with caps of 4 mover faces and 2 LRU faces per
  frame across all lights, and a torch's 1 mm rigid-caster hash dirtied its six faces every frame, so cubes were split
  across frames and static lamps starved. Now (`light.rs` "SH-20b"): one decision per light, all its dirty faces in the
  same frame; a light that moved (transform changed and its rigid casters shifted) redraws whole, uncapped; mover
  refresh 2 lights/frame, LRU 1 light/frame deducted by first captures only; `RUST_LOG=bevy_pbr::shadow_refresh=debug`
  prints the per-second counts. Perf watch: each torch-bearer in view is ~6 faces/frame.
- Dev console: `on|off|flip contactshadows` (`render.contactshadows`), like `ssao` (SH-16's missing toggle).
- Not built: RO-12's bank-fog rim (cause plausible only), spot-light sconces, 1024² lamp maps, lamp housings as
  `NotShadowCaster`, the ranking term (audit §5 items 4-7).

## Reset B2 as built (shadowB2, 2026-10-21)

- **Own `bevy_pbr` patch** (`vendor/README.md`, `patches/superfargoth-shadow-early-out-lamp-filter.diff`, 44+/9-):
  - *Shadow early-out:* stock Bevy fetched a point/spot shadow (and lamp contact) for every shadow-receiving fragment
    in the light's clusters, before evaluating the light (no range, N·L or cone test). The loop now evaluates the light
    first and fetches only where the contribution is non-zero. Exact (skips only products with zero).
  - *Lamp filter:* camera marker `PointSpotShadowsHardware2x2` → shader def: point cubes and spot maps use 1-tap 2x2
    hardware PCF, directional keeps the camera's `ShadowFilteringMethod` (Temporal on High). Game: on by default,
    `--off lampfilter` = stock. Forward/prepass only (not deferred lighting or meshlets); PCSS lights unchanged.
- **Cost** (perf.md "Shadow reset B2"): filter -0.09-0.10 ms main-pass GPU per shadowed lamp at 1440p (lab 16 lamps
  4.83 → 2.72, census opaque 2.94 → 2.08); early-out helps only where lamps light little (census -0.36). Frames are
  render-thread bound, so medians barely move. Look: SH-19 (owner).
- **Sun early-out (2026-11-09, sun-shadow-early-out):** the directional loop now does the same: contribution first, then
  the cascade fetch and contact march only if it is non-zero (back faces to the sun, sun below the horizon via the
  atmosphere transmittance). The leaf transmission lobe has its own gate; the cascade debug overlay is never 0, so that
  view is unchanged. Same diff, +59 lines. Naga-validated, not run; look and perf A/B: SH-23 (owner).

## Reset B1 as built (shadowB1, 2026-10-21)

- **Vendored Bevy patch**: `bevy_core_pipeline`, `bevy_pbr`, `bevy_render` 0.20.0 + PRs #26149 (`Core3dShadows`, a
  slim schedule per point/spot shadow view) and #26161 (`SkipRootViewRendering`: skip a light's views while its
  visible casters, view and queued count are unchanged) in `vendor/` (README: rebase/drop). ~300 lines, clean apply.
- **The lamp cache stays** (`sf_shadow_cache_bevy`; DECISIONS 2026-10-21 rule failed): #26161 redraws a whole cube
  whenever any caster in it moves or is skinned, so walkers/NPCs defeat it (lab 8 lamps 11.4 vs 6.9 ms; census 15.0
  vs 9.0); skipped views still cost ~0.13 ms render thread per lamp. Patch + cache ships: census 9.0 → 6.5 ms.
- Door-fade gate unchanged (still the cache's `settled()`); `--off shadowcache` is now the patched Bevy path.
- Open (B1b): attribute (d)'s census gain; a static-casters-only skip upstream (movers drawn over a cached copy,
  i.e. the cache's design) is what would let the cache go. Directional maps are not covered by either PR.

## Reset A2 as built (shadowA2, 2026-10-21)

- **Lamp maps are captured during the door fade.** `FadeTransition::hold()` (sf_world_bevy) is a gate: once the
  arrival's cells and textures are ready the hold lasts 3 more frames, then while a gate asks, at most `gate_max_secs`
  (1.5 s). The game's gate (`render.rs::shadow_captures_at_black`) sets `ShadowCacheSettings::warmup` while black
  (unlimited captures, immediate recaptures, new casters settle in 0.2 s, not 1 s) and holds until the budget has
  shadowed `min(max, lamps within fade_end)` lamps and `ShadowCacheStats::settled()` (no shadowed lamp in view waiting
  for or in a capture, due a recapture or touched by a settling caster; moving lamps don't count). Census: 0.35 s of
  gate. First exterior visit (dev build): capture pipelines still compiling at 1.5 s, the cap fades in. No initial-load
  fade exists, so no gate there. Not done (to B): a lamp's shadow fade-in waiting for its capture.
- **Deleted:** the far static sun map (`sf_sky::far_shadow`, `sf_sky_bevy::far_shadow`, the terrain/proxy sampling),
  `sf_sky_bevy::caster_cull`, `--off shadowtune`/`--off shadowsplits`. `--off farshadows` stays (terrain far shadow).

## Reset A1 as built (shadowA1, 2026-10-21)

- **Contact shadows: the sun, plus the budgeted lamps on High and Ultra** (2026-11-01; A1 had made them sun-only:
  0.80 ms GPU per shadowed lamp at 1440p native and SH-14's bands at the then 0.5 m ray). The moon spawns without
  the flag (Bevy's default). Lamps on Medium get none (`PointShadowBudget::contact_shadows`; game A/B
  `BEVYRROWIND_LAMP_CONTACT=1|0`). Ray length 0.3 m (Bevy's default), Medium 8 / High 16 steps; dev console
  `render.contactlength` / `render.contactthickness` retune it live. Engines apply contact shadows per light with
  lamps as the main use (UE: screen-space-proportional ray length), so unshadowed lamps are the next candidate.
- **Sun and moon leave interior views.** Bevy filters directional lights per *view* by `RenderLayers`, never per mesh;
  on `[0, exterior]` they stayed in every interior view (camera `[0, interior]`) through layer 0. They did not light
  interiors (illuminance 0 without a `SkyCamera`) but were shaded per pixel with the contact march (0.8 ms). The game
  now gives them `[0, active layer]` under the sky and `RenderLayers::none()` indoors (one writer, `light_layers`).
- **GTAO**: Bevy `ScreenSpaceAmbientOcclusion` (depth + normal + motion-vector prepass, `Msaa::Off`), Low preset off,
  levels Low/Medium/High on Medium/High/Ultra; ~0.9 ms at 1440p native on High. Torch-bearers: verified in the budget
  (BRP, Balmora 22:00: a `HeldLightSlot` light holds one of High's 8 maps). Numbers: bevyrrowind perf.md "Shadow reset A1".

## V1 as built (shadows2, 2026-10-20)

The cache built in lights1 cached **nothing**: diagnostic counters (now a 5 s `debug` log in the crate) showed
48 of 48 census faces holding a "mover". Causes and fixes, in the order found:

1. **Casters that cast nothing were tracked**: NIF particles (unculled, in every face), billboard subtrees and
   translucents swapped to `FroxelFogMaterial` (material shadows off, entity not marked). Hosts now put
   `NotShadowCaster` on them (`mw_assets` particles + billboards, `sf_atmos_bevy::FogTranslucentsPlugin`).
2. **Change detection fires on writes**: animation and propagation rewrite unchanged transforms; ~650 still casters
   (candles) never settled. The cache compares affine, bounds and visibility (1 mm).
3. **Per-face schedule**: every face ran the whole `Core3d` (dozens of host systems). Face views now run
   `LampShadowView` (GPU preprocessing + Bevy's shadow passes + ours), Bevy PR #26149's split, done from outside.
4. **Restores**: a detached face is re-copied only when Bevy's layer went stale (`CleanLayers`: Bevy's
   `TextureCache` returns the same cube texture while the shadowed count is unchanged; nothing clears a detached
   face). 731 restores in 50 k detached face-frames.
5. **Capture frames dropped movers** (actor shadows blinked, ~26 captures/s on the walk): captures now draw into
   the cache through their own views (subviews 6-11 of the light, injected like `sf_sky_bevy::sun_view`); Bevy
   draws the capturing light whole. ≤ 2 captures per frame; off-screen lights (not extracted) don't take a turn.
6. **Streaming dirtied lamps continuously** (40 k settles + 19 k despawns on the walk: LOD swaps, size culling):
   a light recaptures at most every 2 s; casters settled after its capture are drawn as its movers meanwhile.
7. **Captures never confirmed while streaming** (a global "pipelines compiling" check): now only the capture's
   own bins' pipelines count.
8. Floating-origin shifts re-express every transform: hosts report them (`ShadowOriginShift`); characters and
   their attachments are `ShadowMobility::Movable` (inherited from an ancestor), so NPCs that stop never bake.

Presets (bevyrrowind `render.rs`): High 8 lamps at 512², Ultra 8 at 1024², fade 30-40 m (was 1 lamp, 15-25 m);
carried torches rank like lamps (priority 4 → 1: with one slot the shadow hopped between torch-bearers).
Numbers: bevyrrowind `perf.md` "Shadows v2". **Gate**: census 8 lamps 16.8 → ~6.3 ms (960p; 0 lamps 4.0), met
in spirit; the Balmora walk is not: walkers next to lamps keep most cached faces holding a mover (each a Bevy
view, ~0.1 ms). Next levers (not built): movers at 30 Hz with layer reuse (Clockwork), movers only within a
distance of the light, a cheaper lamp PCF (the main pass pays ~0.5 ms GPU per shadowed lamp at 1440p).

## GPU-culled casters (H1, 2026-11-15)

Problem: a `NoCpuCulling` mesh gets no per-view processing in the main world; Bevy's render world adds it to every
camera and every shadow view and culls it on the GPU. Point-light faces come and go with the shadow budget, and a
subview that appears has the whole GPU-culled table queued into it (`collect_gpu_culled_meshes`), so each newly
shadowed lamp cost ~58 k specialise + bin operations (6 faces x ~9.6 k static entities) and each face held all of them.

- **Reuse check.** Bevy 0.20: no per-light filter for GPU-culled meshes (only `RenderLayers`); upstream issues around
  `NoCpuCulling` + shadows (#23991, #24252, #25764) fix range culling and layers, none limits point faces. Crates: none.
  Ours: the vendored switch `bevy_pbr::CpuListedPointShadowCasters` (point faces take no GPU-culled meshes) existed but
  was only inserted by the uninstalled `sf_shadow_cache_bevy`.
- **Industry comparison.** UE keeps light-primitive interactions: per local light, the list of primitives in its
  bounds, built from the scene octree when a primitive or a light is added or moved, never per frame; cached shadow
  maps redraw only when that list or a caster changes. Same shape here.
- **As built.** `sf_sky_bevy/src/gpu_culled_casters.rs` (added by `PointShadowPlugin`): `list_gpu_culled_casters`
  runs after `SimulationLightSystems::CheckLightVisibility` and adds each shadowed point light's GPU-culled casters to
  its `CubemapVisibleEntities` from a per-light list, built with Bevy's own tests (light sphere, six face frusta,
  `RenderLayers`, `InheritedVisibility`, `NotShadowCaster`). A list is rebuilt only when its light's transform, range
  or layers change or when any GPU-culled caster is added, removed, moved, hidden or shown (one scan of the GPU-culled
  casters per shadowed light). It inserts `CpuListedPointShadowCasters`, so the faces take casters from these lists
  only, and the per-face cache (which hashes the same lists) works as with CPU-culled statics. All LOD levels in range
  are listed; the GPU preprocess picks by `VisibilityRange` per view. Spot lights keep the stock path.
- Tests: `gpu_culled_casters::tests` (which faces list which casters; rebuilt only on change; no list without a map).
- Measured: [ledger/statics.md](../../../docs/ledger/statics.md) 2026-11-15.

## Sun direction step (BG-2, ROADMAP 1.38 F1, built 2026-11-29)

**Problem.** Sun shadows crawled as the sun moved (owner, Seyda Neen 12:00). `apply_lights` wrote the light's `Transform`
from the sky's direction every frame; Bevy's stabilisation (bounding-sphere fit + texel snap of the cascade centre in light
space, `bevy_light-0.20.0/src/cascade.rs:224-334`) cancels translation only, so a basis that turns a little each frame
re-samples every texel every frame. The basis is a pure rotation about the render origin (`world_from_light =
Mat4::from_quat(rotation)`, `cascade.rs:229`), i.e. the floating origin's 256 m cell centre: a receiver `r` m from it slides
`r * omega` through the grid, at time scale 30 (0.125 deg/s) ~0.22 m/s at 100 m, ~15 cascade-0 texels/s (texel ~1.4 cm:
High, 3 cascades to 205 m, 2048²). Far cascades (held, `cascade_hold`) jumped stepwise, cascade 0 crawled.

**Reuse check.** Bevy 0.20: no option to step or decouple the shadow basis (`DirectionalLight` has none; the cascade build
reads the light's `GlobalTransform` rotation only). Crates: none (the problem is the light's input). Industry: Unity's Time
of Day asset moves the light on a timer, separately from the sky, to stop shadow flicker ("Increasing
Light.UpdateInterval moves the light source less frequently and therefore reduces flickering",
andererandre.github.io/TOD/docs); Epic's Fortnite VSM keeps cached sun pages while "the sun is not moving too quickly"
(unrealengine.com/tech-blog/virtual-shadow-maps-in-fortnite-battle-royale-chapter-4); our research pass found no shipped
engine documenting angle steps or cross-fades (`docs/research/shadows-sota-2026-11-29.md` 2.1, unsourced there).

**Design.** `sf_sky::sun_step::DirectionStep`: hold the direction written to the light until the sky's direction has
turned more than `shadow.sun.step_deg` (0.1 deg) away, then jump to it (hold-and-jump, not a lattice: any path, the moon
too, never more than one step behind, a wobble under a step never re-triggers, a clock or weather jump follows at once).
Between jumps the basis is bit-identical, so the snapped cascades are exactly stable; a jump re-samples once. An angle,
not a timer (TOD): the jump size stays independent of the time scale. The shading and the drawn sun disk step with the
light (Bevy's atmosphere draws the disk from it): 0.1 deg is 5 % of the 2 deg disk and an N.L change under 0.2 %.
Splitting shadow and shading directions would need a patched `bevy_light` (not vendored) for no visible gain: rejected.
A jump turns the basis by more than the step, so with the step at the far-cascade hold's 0.1 deg sun threshold each jump
releases held cascades once and nothing releases them between jumps (the hold reads the stepped light).

**Pivot.** A jump moves light-space positions by `r * step`: 0.17 m (~12 cascade-0 texels) at 100 m, 1.7 cm (~1 texel)
10 m from the pivot. Past one texel the grid phase is effectively new anywhere, so each jump is one re-alias of the edges
at every distance, not a bigger artefact far out: no pivot fix. The true shadow motion of a jump is `h * step /
sin²(elevation)` for a caster of height `h` (10 m post: 2 mm at noon, ~6 cm at 30 deg, ~0.6 m at 10 deg elevation), which
continuous rotation spreads over ~0.8 s.

**As built.** `sf_sky/src/sun_step.rs` (rule, tunables `shadow.sun.step` = on, feature switch "Stepped sun direction",
`shadow.sun.step_deg` = 0.1, 0 = continuous; exact tests); `sf_sky_bevy/src/sun_step.rs` (`SunDirectionStepping`,
per-light holds); `apply_lights` writes `light_transform(stepped)` with `set_if_neq` (`sf_sky_bevy/src/lib.rs`); bound live
in `quality.rs`. Owner check SH-35, scene `level-shadow-lab` (Tab: stepped vs continuous).

## Stable shadow kernels under DLSS (BG-77, ROADMAP 1.38 F6, built 2026-11-29)

**Problem.** Under DLSS or TAA `shadow.filter auto` gave `ShadowFilteringMethod::Temporal`, and every kernel re-rolled its
taps each frame: `random_rotation_matrix` seeds IGN with `globals.frame_count` (vendored `shadow_sampling.wesl`), used by
the sun PCSS (blocker search and 8-tap filter), its 4-tap far path and the lamp atlas's 4-tap PCF (`shadows.wesl`). DLSS
is an upscaler, not a denoiser: 4-8 fresh taps per frame on 1-24 cm texels come out as fizzing penumbrae (audit
2026-11-29, verify item 20). The 4-tap blocker early-out added its own noise: neighbouring pixels near a penumbra went
different ways (blocker found: filtered; none: lit 1-tap). Without TAA the rotation was static but screen-space, so it slid
over the world with the camera.

**Reuse check.** Bevy 0.20 offers Hardware2x2, Gaussian (Castaño 13, deterministic) and Temporal (Jimenez 14, per-frame
IGN); its directional PCSS path is ours (H2), so no stock option fixes it. Crates: none (shader-side). Shadow views carry
no jitter: `TemporalJitter` is applied only to views that have it (`bevy_render/src/view/mod.rs:1320`), and the light
views `bevy_pbr/src/render/light.rs` spawns never get it; no change needed.

**Industry comparison.** Sourced (research `shadows-sota-2026-11-29.md` 2.3, 2.5): Bend's screen-space shadows are
deterministic and "temporally stable" with no dithering; Guild Wars 2 (2025) moved to Poisson-disc sampling weighted by a
Gaussian. The research found **no primary source tying shadow filter patterns to DLSS**; "prefer a deterministic kernel
under DLSS" is its recommendation, partly unsourced, and so is ours. IGN itself (Jimenez 2014, demofox's write-up cited in
Bevy's `utils.wesl`) is a low-discrepancy pattern for integer coordinates; using it on shadow texels is our choice.

**Design.** Keep rotated kernels (an unrotated 8-tap spiral over a penumbra several texels wide stacks visible copies of
the edge) but make the rotation a function of the world only: `anchored_rotation_matrix(texel)` = IGN of the receiver's
shadow-map texel index (wrapped to 0..1023, no frame term). Sun: the index is `(ndc.xy - clip_from_world[3].xy) * size / 2`,
the receiver projected on the light's axes with the cascade translation removed, so a texel-snapped cascade move keeps
it (it changes only on a sun step, F1, or a floating-origin rebase, once each). Lamps: the face tile's texel, fixed while
the lamp stands still. The sun's blocker search is unrotated outside Temporal, so the early-out is one coherent contour.
Cost: a few ALU per pixel, no extra taps.

**As built.** `shadow.filter.stable` (bool, on; `sf_sky_bevy/src/quality.rs`): `auto` resolves to Gaussian under every
upscaling; off = the old rule (Temporal under TAA/DLSS), the A/B arm. `shadow.filter temporal` still forces the old kernel.
Shader (vendored `bevy_pbr`, `own, shadow fix F6`): `anchored_rotation_matrix`, `directional_kernel_rotation`
(`shadow_sampling.wesl`), the PCSS far path and filter through it, unrotated search; the atlas PCF through it
(`shadows.wesl`). Not changed: stock spot PCSS and the cube-map paths (static screen IGN outside Temporal; the cube path
goes in F9), contact shadows (Bevy's march still seeds with `frame_count`, `pbr_functions.wesl` ~361-365). Tests: the
tunable flips the view filter live (`quality_tests.rs`), both filter variants link and validate under naga
(`shader_tests.rs`), the scenes are reachable (`shadow_lab.rs`). Known limit: the grain is one shadow texel, so just past
a cascade split (cascade 1: ~4 px per texel at 11 m) it reads as a coarse grain in soft edges. Owner checks SH-40
(`level-shadow-lab-kernel`, sun, clock held) and SH-41 (`level-shadow-lab-cage-kernel`, lamp); Tab switches the filter.

**Verdict and revert (2026-11-29).** Owner SH-40 (High, TAA): the temporal kernel looks "so much better", A's fixed grain
is very noticeable; SH-41: temporal "definitely looks better"; no fizzing or crawl in either arm. `shadow.filter.stable`
now defaults off (`auto` = Temporal under TAA/DLSS again, `quality_presets.rs` golden back to Temporal); the stable kernels
stay behind the switch. Left: the boiling BG-77 described was not seen in either arm on these scenes; if it shows in
play, a finer grain (a sub-texel anchor) or a temporal kernel with a stable seed is the next try.

## Movers redraw held sun cascades (BG-78, ROADMAP 1.38 F7, built 2026-11-29)

**Problem.** The far-cascade hold (ROADMAP 1.22 F3, `sf_sky/src/cascade_hold.rs`) keeps cascades from index 1 (after F5:
from 10.9 m on High) and redraws a held one when the camera moved 4 m, turned 3°, the sun stepped, or every 4th frame. A
moving or animated caster in a held cascade (an NPC 15 m away, a swinging door) was shown where it stood at the last
draw: its shadow juddered at a quarter of the frame rate. The owner kept the hold (SH-26) for its saving (no hold: walk
+0.18 ms, standing +0.34 ms, GPU standing +0.51 ms; ledger perf 2026-11-16, then on 2 cascades).

**Options.** (1) `hold_from` 2: cascade 1 drawn every frame, movers or not; cascade 2 (23.6 cm texels on High) still
steps. (2) Follow the camera's speed: the camera is already covered (move/turn thresholds), and a still camera is
exactly when the judder shows, so it does not address movers. (3) Motion-aware: redraw a held cascade on the frames a
moving caster can shadow its slice. Industry standard, sourced: Unreal's Virtual Shadow Maps cache shadow pages and
"Geometry that casts shadows moving, or being added or removed from the scene will invalidate any pages that overlap its
bounding box from the light's perspective", while skeletal-animated geometry "always invalidates cached pages every frame"
(dev.epicgames.com/documentation/en-us/unreal-engine/virtual-shadow-maps-in-unreal-engine, read 2026-11-29). The same
page keeps a separate static cache so movers do not redraw static geometry; Insomniac's CSM scrolling also draws
non-static geometry every frame over a cached static map (research `shadows-sota-2026-11-29.md` 2.1). **Chosen: (3)** at
our granularity (one map per cascade, no pages): the static/dynamic split per cascade is the full standard. It needs a
cached static depth plus a mover pass for each cascade in the vendored renderer, and is logged as the next step, not built.

**Design.** `HoldView::movers`: some mover's bounding sphere, seen from the light, overlaps the light-space box of the
cascade's view slice and is not wholly farther from the light than the slice (`movers_shadow_slice`; the player beside
the camera does not count for cascade 1 unless a low sun throws its shadow there). Movers (`MovingCasters`, main world)
are `Mesh3d` casters without `NotShadowCaster` that are skinned, morphed, or whose `GlobalTransform` changed (a spawn
counts). `decide` returns `Redraw::Mover` after the sun check, only for a cascade whose texel is at most
`shadow.sun.hold.mover_texel_m` (0.10 m, Guess): High's cascade 1 (~5 cm) yes, cascade 2 (23.6 cm) no, since a 3 m/s limb
at 60 fps moves 20 cm over a 4-frame hold (~4 cascade-1 texels, under one cascade-2 texel).

**Expected cost (no bench yet).** Open country with no mover in 10.9-25.7 m: 0 (the hold as before). A town street with
NPCs in that band: cascade 1 drawn every frame, the `hold_from` 2 cost, estimated +0.1-0.3 ms GPU standing and under
+0.1 ms walking (the camera already releases the hold every 4 m) from the ledger numbers above. Main thread: one pass
over moved, skinned or morphed casters per frame, and a box test per held cascade. To measure: `perf ab` on
`shadow.sun.hold.movers` in Balmora.

**As built.** `sf_sky/src/cascade_hold.rs` (`MOVERS`, `MOVER_TEXEL`, `MoverSphere`, `movers_shadow_slice`,
`Redraw::Mover`; exact tests), `sf_sky_bevy/src/cascade_hold.rs` (`MovingCasters`, `bind_tunables`, bound by
`ShadowQualityPlugin`; headless test with a moving mesh at 30 m). Owner check SH-42, scene `level-shadow-lab-movers`
(Tab: movers redraw vs old hold).

**Verdict and revert (2026-11-29).** Owner SH-42 (all `sg.*` High): no visible difference between the arms. With no seen
win for a per-frame redraw cost, `shadow.sun.hold.movers` defaults off (the old hold); the rule stays behind the switch.
Left: one `perf ab` on the switch in Balmora; if the redraw is free there, it may go back on.

## What Bevy 0.20 gives (read in `bevy_light-0.20.0` / `bevy_pbr-0.20.0`, 2026-10-19)

- **Per light:** `PointLight::shadow_maps_enabled`, `shadow_depth_bias`, `shadow_normal_bias`,
  `shadow_map_near_z`, `soft_shadows_enabled` (PCSS, `experimental_pbr_pcss`, uses `radius`),
  `contact_shadows_enabled`. Casters opt out with `NotShadowCaster`; `RenderLayers` on a light limit which meshes
  it sees. Spot lights: one 2D layer each in the directional array (`DirectionalLightShadowMap::size`).
- **Storage:** one `PointLightShadowMap { size }` for **all** lights (no per-light resolution); a cube-array depth
  texture of `count × 6` layers taken from the render world's `TextureCache` **every frame** (a new count means a
  new texture). Max cubes = `max_texture_array_layers / 6` (42 at wgpu's default 256). Shadowed lights sort first,
  then by `Entity`, so a light's layer index changes when the set changes.
- **Drawing:** every shadowed light is six views, each frustum-culled against the light's range, **cleared and
  redrawn every frame**. Retained render phases cache binning on the CPU, but there is no "skip this view", no
  static/dynamic split, no atlas, no caching anywhere. GPU occlusion culling (`OcclusionCulling` on a light) is
  wired for shadow cascades.
- Measured cost (2026-10-13, `hi-balmora-night`, 1440p, RTX 4060 laptop): +0.8 ms frame for 1 light, +3.9 ms
  for 2, +4.4 ms for 4, mostly render-thread CPU (six views of every caster in range). Census office numbers:
  "Measurements" below.

So Bevy gives the sampling (cube lookup, filtering, PCSS, clustering) and a correct but uncached renderer. The
budget on top of it is ours (`PointShadowBudget`, since 2026-10-13).

### Why a face view costs ~0.35 ms, and the stale cube-face views (lights1, 2026-10-20)

- **Each cube face is a root view running the whole `Core3d` schedule.** `prepare_lights` gives every face a
  `RootNonCameraView(Core3d)`; `bevy_core_pipeline::camera_driver` runs the full camera schedule once per root
  view (prepass, opaque, transparent, post-process systems, each checking and mostly skipping its work). Sun
  cascades are not root views (they render inside the camera's `shared_shadow_pass`). This is the fixed per-face
  cost slice 2 measured; slice 2b (skip the views) stays the right fix.
- **Bevy 0.20 leak, worked around in `sf_sky_bevy::shadow_budget` (`drop_stale_light_views`):** `prepare_lights`
  frees a point light's six views only while the light sorts among the first `min(point lights, max cubes)` (42),
  shadowed first, then by entity. A lamp that loses its shadow sorts back among hundreds of unshadowed lights and
  a hidden light isn't visited at all, so their views live on and keep running `Core3d`. Walking Balmora with a
  budget of 1, the trace showed 15.7 `Core3d` runs per frame (1 camera + ~2.4 lamps' views). Our render-world
  system after `prepare_lights` despawns the views of any light without a shadow map this frame: walk 14.7 →
  12.7 ms (1440p). Report upstream; remove when Bevy frees them itself.
- **What one lamp costs now:** ~1.5 ms frame, 1.4 ms render thread on the walk (1024², bevyrrowind perf.md
  "Lights"). High's lamp count is the owner's call (ROADMAP 1.4): 0, or 1 at this cost, or slice 2b.
- **GPU-driven paths:** shadow views use Bevy's GPU preprocessing (instance culling, indirect draws); two-phase
  occlusion culling exists only for directional cascades and only when the light entity has `OcclusionCulling`
  (we put it on the camera only). Point/spot shadow views have no GPU occlusion culling ("TODO" in
  `prepare_lights`). Neither touches the render-thread cost per view.

## Industry design

- **Shadow atlas + caching.** Doom 2016 (one 8k² atlas; a light's tile is redrawn only when something in its
  volume moved, tile size by distance/importance), Unity HDRP (punctual-light atlas, update modes EveryFrame /
  OnEnable / OnDemand, "mixed cached shadow maps": static casters cached, dynamic ones drawn each frame over a
  copy; a cached light keeps its atlas slot when it is re-enabled), UE (cached whole-scene shadows for movable
  point/spot lights: static primitives cached, movables composited each frame; VSM page caching with a separate
  static cache), Flax ("shadows caching for static geometry", invalidated on light move/splits change).
  Clockwork (OpenMW fork, behaviour only, research note §2): 8-61 lights (2 per GiB VRAM), 512² faces, static
  casters cached, moving objects at 30 Hz over the cached copy, 0.06-0.24 ms for 8 lights.
- **Selection:** a light's contribution at the viewer, **including lights out of view** (turning the camera must
  not change the set), its screen coverage, and a game priority; hysteresis so two similar lights don't swap;
  crossfade when a light gains or loses its shadow (HDRP max-shadows-on-screen + shadow fade distance, UE
  per-light shadow fade, Clockwork).
- **Resolution by importance:** atlas tiles sized by screen coverage (HDRP "dynamic rescale", Doom), with a
  per-preset and VRAM budget.
- **Flicker:** a torch's flicker animates intensity only; its cached map is untouched (position, range and casters
  unchanged). Light jitter, if any, is applied as a sub-texel offset or not at all.
- **Many-light fallback:** lights without a map keep contact shadows (UE per-light contact shadows) and AO.

## Light selection (built, slice 1)

`sf_sky_bevy::shadow_importance(range, d, priority) = priority · (range / max(d, 1))² · min(1, range / d)²`:

- *Strength at the viewer*: `range²/d²`. Strength enters through `range`, not `intensity`: games set the range
  where the light fades out (Bevy's cutoff), so `range²` tracks power, and it doesn't flicker (an animated
  intensity would reshuffle the set every frame). Clamped under 1 m.
- *Screen coverage*: 1 inside the light's range, `(range/d)²` outside (the lit volume's share of the view).
  Continuous at `d = range`.
- *Priority*: game-set multiplier (Bevyrrowind: a carried torch 4, i.e. "twice nearer").
- Candidates (lamp-select, 2026-11-15): every shown light (`InheritedVisibility`) within `fade_end` of the viewer
  that shares `RenderLayers` with the viewer's camera, **in every direction, on screen or not**. Lights of other
  resident worldspaces (another `BigSpace` frame, whose distance means nothing) never compete. The pick depends on
  where the viewer stands, never on where it looks: no frustum test and no forward weighting, so a camera turn
  changes neither the holders nor any fade. (Before: `ViewVisibility` candidates and a `0.625 + 0.375 cos` forward
  weight outside a light's range; a turn swapped the shadowed set and every newcomer faded in, SH-21 b.) A light
  that first gets a slot while its layers meet no caster's logs one warning (empty cube map).
- The pick: `sf_sky_bevy::pick_shadowed(candidates, max, hysteresis)` (Bevy-free): the `max` best by importance, a
  holder's counting `1/hysteresis` (1.25×), ties to the holder. A newcomer waits for a free slot (one new slot per
  frame); a timed fade (`fade_time` 0.3 s) happens only when a light really gains or loses its slot, the distance
  band `fade_start..fade_end` does the rest.
- **Holders keep their map off screen.** Bevy drops a point light that loses `ViewVisibility` (`extract_lights`
  removes it and its subview tables; `check_point_light_mesh_visibility` stops listing its casters; its face views
  go), and with it the cached cube. So a holder carries stock `NoFrustumCulling` (+ our marker `ShadowHeldOffscreen`,
  both removed with the slot; a light the game un-culled itself is left alone): `check_visibility_cpu_culling` then
  keeps it view-visible and everything above stays. No vendored change for that.
- **Off-screen holders draw nothing** (vendored, marker `own, SH-21b`): `extract_shadow_caster_changes` lists the
  shadowed lights whose range sphere is in no active 3D camera frustum (`ShadowCasterChanges::out_of_view_lights`);
  `skip_unchanged_shadow_views` redraws none of their faces except a first capture. Their dirty faces keep their old
  keys and refresh through the normal mover/LRU budgets once back in view (a mover's shadow may be a few frames old
  at the screen edge after a fast turn). Without this, walkers behind the camera would take the two mover refreshes
  per frame from the lamps in view. Debug line `RUST_LOG=bevy_pbr::shadow_refresh=debug` counts them ("out of view").
- Industry: slots by contribution at the camera including off-screen lights, hysteresis, crossfade on takeover
  (OpenMW Clockwork, `research/clockwork-code-2026-10-25.md` item 6); a cached map lives as long as its light holds
  the slot and is not re-rendered while nothing changes (Unity HDRP cached punctual shadows, UE cached shadow maps).
- Known limits: the viewer is the camera, so a third-person orbit moves it a few metres and can still hand a slot
  over when more lights than slots are near (hysteresis covers ~12 % of distance inside a light's range, ~6 %
  outside). With more candidates than slots the nearest all around win, so a far lamp ahead can go without a shadow
  where the old forward weight gave it one (`--point-shadows 12` to compare).
- Cost (A/B 2026-11-15, 1440p DLSS Q, Balmora walk): +0.34 ms at night, +0.5-0.7 ms by day, because 7-8 lamps hold
  a map instead of the ~3 in view: main thread +0.46 ms (Bevy scans casters for every view-visible shadowed light,
  pinned holders included), render thread +0.1-0.2 ms (30 more skipped face views); no more faces drawn. Next step
  (not built): keep off-screen holders in vendored `extract_lights` (light + subview tables retained while a marker
  component says so) instead of pinning them, so Bevy neither scans nor hashes them off screen; pin only for the
  frames of the first capture, so a lamp that gains its slot off screen still has a real map when it turns in.

## Caching (slice 2+, ours)

**What to cache:** per shadowed light, the depth of **static casters** (placed world geometry: everything without a
`ShadowMobility::Movable` marker; games mark actors, physics bodies, animated doors and carried items movable).
A light's static faces are redrawn only when (a) it gains a slot, (b) it moves or its range changes beyond a
threshold, or (c) a static caster whose bounds touch its range spawns, despawns or moves (a dirty set fed from
`Changed<GlobalTransform>`/spawn events, tested against the light spheres on the CPU). Redraws are spread over
frames (a budget of faces per frame; a new light first appears unshadowed and fades in once all six faces exist).
**Movable casters** are drawn every frame (Low/Medium: 30 Hz) over a copy of the static faces, only on faces whose
frustum holds one; faces with none sample the static copy directly.

Note 2026-10-26: since reset B1 the cache runs on vendored Bevy PRs #26149/#26161 (see "Reset B1 as built"); the 'no fork' wording below predates that.

**How it plugs into Bevy (no fork):** Bevy keeps sampling (filters, PCSS, clusters). For cached lights the budget
sets `shadow_maps_enabled` and a system after Bevy's `check_point_light_mesh_visibility` empties the light's
`CubemapVisibleEntities`, so Bevy's six views draw nothing (a clear only; a `RenderLayers` mask would also hide
casters but lights' layers gate which views they light, so it's not used). A
render-graph node after Bevy's shadow pass copies each light's composed cube from our persistent texture into
Bevy's cube-array layer for that light (index from Bevy's sorted light order: shadowed lights first, then by
`Entity`). Cost: 512² × 6 × 4 B = 6 MiB per light per frame, ≈ 0.1-0.2 ms for 8 lights on a laptop 4060
(bandwidth estimate, to be measured).

**Storage:** a persistent depth cube array owned by `sf_shadow_cache_bevy`: static cubes + one dynamic composite
per light; slots keep their layer while the light holds them (HDRP's rule), so re-entering a room costs nothing
until evicted (LRU). Count by preset with a VRAM cap (12 MiB per light at 512²: 16 lights = 192 MiB).

**Why each earlier step doesn't fit:** Bevy redraws and clears every shadow view every frame, has one global cube
size and per-frame textures (no persistence); a Bevy PR adding cached/persistent shadow views is the long-term
home (raise it upstream with this design, adopt if it lands). Crates: none found for Bevy 0.20 (web search
2026-10-19: Bevy tracker has no shadow-caching issue/PR; other engines' code is not reusable here). Clockwork is
GPL and a different renderer: behaviour only.

**As built 2026-11-12 (GPU-culled statics, `research/statics-cpu-cost-2026-11-12.md` slice 1):** cooked `Static`
parts carry `NoCpuCulling` (`sf_world_bevy` `StaticGpuCulling`, `--off cpuculltag`), so Bevy's point scan skips them
and the vendored `CpuListedPointShadowCasters` keeps them out of point faces. The cache lists them per lamp
(`GpuCulledLists`: range + 25 % margin, updated from changed casters) and adds the ones in each face frustum and
LOD range to `CubemapVisibleEntities` before `classify_lights`; they bake at once (no settle).

## Lamp slices (F6, before v2)

Superseded by the shadow reset (2026-10-21); moved verbatim to [archive/shadows-history.md](archive/shadows-history.md#lamp-slices-f6-before-v2).


## Industry comparison

| Technique | Industry | Us | Verdict |
|---|---|---|---|
| Shadowed-light budget + fade | HDRP max shadows + fade distance; UE per-light fade; Clockwork | `PointShadowBudget`, importance, hysteresis, crossfade | **match** |
| Selection by contribution incl. off-screen lights | Clockwork; HDRP (screen-size based) | `shadow_importance` on shown lights, in view or not | **match** |
| Static caster caching | Doom 2016, HDRP mixed cached, UE cached shadows, Flax | `sf_shadow_cache_bevy` (auto mobility); Bevy still runs its per-face views | **GAP** (audit 2026-11-16): cache off in the game since 2026-10-21 (`POINT_SHADOW_CACHE = false`); vendored PRs #26149/#26161 only skip unchanged views (see "Reset B1 as built") |
| Dynamic casters over cached copy | HDRP, UE, Clockwork (30 Hz) | `sf_shadow_cache_bevy` composites movers over the static copy; #26161 alone redraws whole cubes (see "Reset B1 as built") | **GAP**: no mover compositing in the game; 2 + 1 lights redraw per frame |
| Atlas, per-light resolution | Doom, HDRP | one global cube size | **GAP (P2)**: slice 3 |
| Moving sun without shimmer | Unity Time of Day `Light.UpdateInterval` (light moved less often than the sky); Fortnite VSM tolerates slow sun motion | light direction held until the sky turns > 0.1 deg (`sun_step`, "Sun direction step") | **match** (angle instead of a timer), awaiting owner SH-35 |
| Contact shadows for unshadowed lights | UE | sun and moon, 0.3 m; lamps on High and Ultra (`PointShadowBudget::contact_shadows`) | **differ**: engines use one key light, short ray |

## Co-op

Presentation only: each client picks its own lights from its own viewer; no simulation state, nothing replicated.
