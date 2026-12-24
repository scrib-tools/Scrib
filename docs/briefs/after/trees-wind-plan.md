# Row 4, wind in the trees: the design, read against the code on 2026-12-24 (nothing built yet)
Delete this file when the row is built; what stays goes into `big-world-rendering.md` "Wind". All paths under `superfargoth/crates/`.
**One rule for near and far:** `sf_bigworld_bevy/src/shaders/tree_wind.wesl`, a library used by the near trees' vertex stages and by `card_vertex`.
- Wind `v` = `wind_sample(foot, tree height)` of `sf_wind_bevy::wind` (`wind_sample_prev` for motion vectors): one point per tree, so nothing tears. Speed felt = `full * tanh(speed / full)`.
- Trunk: the top moves `lean * felt * height * (1 + sway * sin(2 pi hz t + phase))` along the wind, a little across at 0.63 of the hz. A mesh vertex takes it times (h / height)^2,
  lowered on the arc; a card's corner times h / height, NOT clamped (linear, the foot stays). Mid-crown they differ by up to a quarter of the lean: under a pixel at 80 px in usual wind.
- Phase = `atan2` of the tree's turned x axis: near from the instance matrix's first column, card from `turned(turn, X)`. The slot's tag is taken by the fade.
- Branch: up and half along the wind, weight = distance from the trunk line / height * h / height; phase = angle around the trunk + height. A function of place, so leaves stay on their branches.
- Leaf: weight = distance from its card's pivot (the vertex nearest the trunk line) / height, phase = hash of the pivot; direction from the phase, not the normal (depth-only passes have none).
- At rest past the distance where a tree is `min_px` tall, easing over `bigworld.fade_band`; distance from `view.lod_view_world_position` (the camera's in shadow views too).
**Per vertex data:** painted in `TreeParts::from_cooked` (worker thread, no bake step), pure function in `sf_bigworld`, components after welding by position, `Unorm16x4` attribute of its own:
branch weight, branch phase, leaf weight, leaf phase. Stand-ins: painted too, or only the trunk rule where the attribute is missing (a def set in `specialize`).
**Near material:** `ExtendedMaterial<StandardMaterial, TreeWind>` like `sf_groundcover_bevy/src/material.rs` (vertex stages for main and prepass, re-synced from `mesh.wesl` / `prepass.wesl`; keep the
`VISIBILITY_RANGE_DITHER` output, the soft change needs it). Only while the wind is on: off, the batches keep their plain `StandardMaterial` and nothing runs. The live slider of row 1 edits the
`StandardMaterial`s: copy a changed one into its extended twin. A switch respawns the batches, not the tiles. `specialize` appends the attribute to `descriptor.vertex.buffers[0]` at a free location (8 or more).
Local height over the foot = `position.y + lift_m`; the tree's own height = `dims.height_m / stand.scale`.
**Cards:** key bit and def `TREE_WIND`, wind buffer at binding 8 (a dummy while off), `prev` offset as a varying under `MOTION_VECTOR_PREPASS`; time comes in as an argument
(main pass: `mesh_view_bindings::globals`; prepass: `@group(0) @binding(1)`, as groundcover's prepass).
**Traps**
- `scan_wesl_imports` (`vendor/bevy_shader/src/shader.rs`) seems to list imports whatever their `@if`: without `WindPlugin` a shader could wait for ever for `sf_wind_bevy::wind`. Check first; if so, load the wind library with the tree plugins.
- An opaque depth-only prepass (trunks, their shadows) gets NO material bind group unless `prepass_reads_material()` (`vendor/bevy_pbr/src/material.rs`:1988, `prepass/mod.rs`:459): find what sets it.
- `globals.time` wraps after an hour: frequencies in whole cycles an hour (`quantise_hz` in groundcover).
- No `WindBuffer` or `Assets<ShaderBuffer>` (headless tests): the wind counts as off.
- The batches' culling box is the mesh's: a swayed top can vanish at the picture's edge. Look, or write it down.
- `claude/lane-gaps` makes `WindData` larger: size a dummy by `sf_wind_bevy::DATA_VEC4S`.
**Tunables** (`bigworld.wind.*`, live): enabled false; lean 0.004 and sway 0.35, sway_hz 0.25; branch 0.003, branch_hz 0.6; leaf 0.01, leaf_hz 2.5; full_mps 20; min_px 40 (spec "Tunables"). Panel of `level-forest`, on there, off in the game.
**Proof:** naga for all def sets with and without wind; paint on a made-up tree (foot 0, welded vertices alike, a card moves about its pivot); every setting reaches both materials; off: no extended material;
GPU test (llvmpipe): meshes and cards of one block lean the same way by the same pixels in a strong steady wind, pipelines with motion vectors and shadows compile.
