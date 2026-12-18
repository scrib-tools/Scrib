# Seamless doors: rendering through a doorway

How to see through an open door into another space (interior/exterior) and walk through it with no fade, what
the OpenMW seamless-doors fork does, and what fits Scrib (Bevy 0.20, DLSS/TAA, separate worldspaces). Status:
the feature is parked (ROADMAP "Seamless portals", M9a/M9b); design spec `superfargoth/docs/specs/portals.md`.

## Who said what

| Who, when | Position |
|---|---|
| Our spike + owner, 2026-10-12 | Render to texture: a second camera draws the far side into an image shown on a box at the door. Worked, then parked (opt-in, fades stay default) with open faults: DLSS/TAA smear the opening (no motion vectors), ~1.3 EV step looking in, sky light map rebuilt on walking out, a dark band just past the plane, unmeasured cost. Spike deleted 2026-10-19. |
| Research doc, 2026-11-08 (`superfargoth/docs/research/seamless-interiors-2026-11-08.md` 4.4) | Keep render to texture over "OpenMW's stencil pass", judged flat-lit from an older fork (duron27/openmw-seamless); fix temporal faults with a material whose prepass samples the portal camera's prepass. |
| Fork author, 2026-12-17 ([Geckostya/openmw-seamlessdoors](https://github.com/Geckostya/openmw-seamlessdoors), head `f99b35a16`) | Stencil portal in the main camera pass: the far cell is a subgraph moved by the door link and drawn where a stencil marks the doorway, with its own lights, sun, fog and sky (uniform override per subgraph). |
| Opus session, 2026-12-18 | The fork's same-pass drawing sidesteps every parked fault; it is not flat-lit, so the research doc's reason for render to texture is weakened. Bevy would need a stencil patch or a shader clip. Leaned to same-pass. |
| Fable 5.2 agent, 2026-12-18 (code reading, nothing run) | Keep render to texture, but composite it into the main view **before** DLSS/TAA, depth and motion vectors included. Same-pass loses in Bevy. Verdict on the fork below. |

## Conclusion (recommended, not built)

The Fable agent's design. The Opus session checked its three key Bevy claims against the source and withdrew
its same-pass lean.

- **Far view:** one Bevy camera (pool of 1) at the linked pose in the far worldspace, with the main camera's
  projection, jitter and resolution, an oblique near plane on the far door plane
  (`bevy_camera-0.20.1/src/projection.rs:334,437`) and a viewport clamped to the doorway (`SubCameraView`,
  `camera.rs:177`). It renders its own prepass with motion vectors, opaque, sky, fog and transparents; no temporal
  pass, post or tonemapping. Sun, fog, ambient and shadows are the far space's own by construction.
- **Composite:** a framework pass in the main view's `Core3d` schedule. After the main opaque pass, before
  transparents, the doorway mask (depth-tested, unclipped depth) copies far colour into the main HDR target and
  writes a depth cap so near water and particles stay behind it. Before DLSS/TAA, the far view's motion vectors
  and depth go into the main view's `ViewPrepassTextures`, which are public
  (`superfargoth/vendor/bevy_core_pipeline/src/prepass/mod.rs:126-143`) and are what DLSS reads
  (`vendor/bevy_anti_alias/src/dlss/node.rs:50-51,79-80`). The far camera is the main camera times a rigid link,
  so its screen motion vectors are valid main-view vectors. **No Bevy patch.**
- **Exposure, bloom, tonemapping** run once on the merged frame: exposure is the viewer's.
- **Crossing is not a camera cut:** on the crossing frame rewrite the main camera's `PreviousViewData`
  (`prepass/mod.rs:103-110`) through the link, no DLSS reset. Inference, unsourced; prove headless first.
- **The view switches by the eye's side of the plane, the body by the gate** (fork `doorportal.cpp:1043-1074`):
  with the unclipped mask, no thick portal box is needed.
- **Geometry (bake, Morrowind adapter):** one shared plane (far door's back face on the near leaf's back face,
  `doorportal.cpp:1631-1650`), mask from the door's flattened silhouette, a lining baked as ordinary meshes (near
  half in the near space, far half in the far). The framework stores outline and lining generically.
- **Kept from our spec:** passage filter (floors only), simulated set, door swing as the loading time.
- **Measure before building:** the second camera's steady cost (walk bench already 12.54 ms median,
  `docs/ledger/perf.md:43`) and the crossing hitch (both views re-specialise their visible set,
  [render and visibility](../bevy/render-and-visibility.md) §5).

## Why the alternatives lose

- **Stencil same-pass (the fork):** no stencil in Bevy's main pass (`CORE_3D_DEPTH_FORMAT = Depth32Float`,
  `vendor/bevy_core_pipeline/src/core_3d/mod.rs:5`), and lights, fog and ambient bind per view, not per subgraph
  (`bevy_light-0.20.1/src/cluster/assign.rs:144-223`). A sub-view patch would be several hundred lines across
  prepass, opaque and transparent nodes, and still draws and lights the far scene once.
- **Textured quad (our spike):** motion vectors and depth are the plane's, not the content's; Unreal's scene
  capture shows the same ghosting under TSR ([UE forum](https://forums.unrealengine.com/t/smudging-ghosting-with-tsr-aa-with-scene-capture-component-texture-material/2303690)).
- **Material sampling the portal prepass (research doc):** a material cannot bind prepass textures (texture
  cache, not `Image` assets, `core_3d/mod.rs:836-872`), and far depth written there loses to near geometry
  behind the plane (`GreaterEqual`, `bevy_pbr/src/render/mesh.rs:4144`).

## The fork as a learning source

Good for doorway geometry on real Morrowind data, poor for architecture (one 2,140-line file, a week old).

- **Take:** shared plane, flattened-door mask (a box "poked out through the walls"), depth cap
  (`doorportal.cpp:872-889`), the lining (`:409-560`), doorway alignment by leaf planes plus sideways and floor
  rays (`:1497-1580`; door models alone left rooms a quarter turn off and floors 17 units apart), and its
  README's "Tried and dropped" list.
- **Avoid:** per-subgraph uniform overrides (no Bevy equivalent); all player collision off near the door
  (`mwphysics/mtphysics.cpp`); far side built synchronously, actors frozen; door swap table and colours in code.
  GPL-3: the bake heuristics may be ported into `bevyrrowind/` with file and commit cited.

## Open for the owner

1. Unpark seamless doors, starting with the two measurements?
2. Two open doors in view, one far view: may the farther door swing shut by itself, or show a dark doorway?
3. Ray-traced Ultra: may doors stay classic fades at first? (Solari ignores render layers.)
