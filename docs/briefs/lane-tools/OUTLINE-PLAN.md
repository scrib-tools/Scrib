# Plan: the outline of the selected object (row 3, rest). Read only so far, nothing built (2026-12-24)

**State, 2026-12-24:** not begun, on purpose: a new crate could not be READY by the evening. It waits for whoever goes on after version 1; the box stays.

**Technique: the pattern of our own `sf_stage_bevy`, no vendored crate.** While something is selected, a second `Offscreen` camera at the
console camera's pose draws only the selected meshes into a transparent image; a full-screen `UiMaterial` node under the console draws a ring
round that image's alpha. To be proven by a GPU test: skins, morphs, `RENDER_WORLD` meshes, cut-outs, wind and the right LOD come for free.

Why not the others:
- `bevy_mod_outline` 0.14.0: `morph_targets()` panics on extracted meshes (`pipeline_key.rs:302`); with nothing outlined it still inserts view
  uniforms on every `Camera3d` and allocates two full-size `Rg16Float` textures per view; one flood per mesh; its vertex shader ignores wind.
- `sf_screen_edges`: its material has numbers and the finished picture, no object mask.
- A mask phase of our own: repeats every material's vertex and cut-out code.

## Files
New crate `sf_select_outline_bevy` (lib, tunables, WESL shader, tests, GPU test). `sf_console_bevy/src/overlay/select.rs`: `pick_camera` public, a
`SelectionOutlined` resource that suppresses the box. `sf_view_bevy`: `SELECTION_LAYER = 63` (reserved, unused), `BEFORE_GAME_ORDER`.
`sf_diag_bevy/src/views.rs:206`: takes the lowest order as "main", must ignore that one. `mw_devtools_bevy`: Cargo.toml, `ConsoleWiring`,
`CATALOG`. Root manifests and `workspace-hack` (needs `cargo-hakari`, not installed in the cloud). Docs: console.md, wiki, ledger line.

Tunables (live, Dev): `console.select.outline` (on), `.outline_px` (2), `.outline_color` (float3), `.outline_max_meshes` (256; above it the box).

## Build notes
- Templates: `sf_stage_bevy/src/stage.rs` (`build`, `canvas`), `look.rs`, `gpu_tests.rs`; `sf_texview_bevy/src/shader_tests.rs` (add a stub for
  `bevy_ui_render::ui_vertex_output`).
- Camera: `Offscreen`, `RenderLayers::layer(63)`, `Hdr`, `Msaa::Off`, `Tonemapping::None`, `DebandDither::Disabled`, clear `NONE`. Start with
  `RenderTarget::None`, never the window (else the UI moves to it, BG-312), then an image of the console camera's physical viewport. Order below
  the game's camera (mask of the same frame).
- System: `PostUpdate`, after `TransformSystems::Propagate`, before `VisibilitySystems::UpdateFrusta`; copies `GlobalTransform`, `Projection`,
  `sub_camera_view`. Not before `CameraUpdateSystems` (cycle); a zoom arrives a frame late.
- Marks: layer 63 on the selection and its descendants with `Mesh3d`; not `Offscreen` ones, not `NoCpuCulling` ones. Only where missing, each
  frame while selected. Unmark: only our layer; the component goes if there was none.
- The box gives way when `sf_picture_bevy::DrawProbe` says the mask camera's own `VisibleEntities` are drawable, then until the selection
  changes; no such resource counts as drawable; nothing visible: the box.
- Run condition: (console open, something selected, switch on) or a rig still exists, so that teardown runs.
- Node: absolute over the viewport, `GlobalZIndex(i32::MAX - 2)` (the console has `MAX - 1`), `Pickable::IGNORE`. Shader: mask alpha over 0.1
  gives nothing, else the nearest covered texel within the width, last pixel faded; width times the window's scale factor.

## Tests
Headless: marks on children, exclusions, exact restore; nothing left after deselect, close, switch off, despawn; box fallbacks; condition false
when idle; overrides change behaviour. `#[ignore]` GPU test (llvmpipe, `mesa-vulkan-drivers`): rigid, skinned, morphed, cut-out, two-LOD
`RENDER_WORLD` meshes beside an unselected one; count pixels: a ring, none inside or elsewhere, zero with nothing selected.

## Risks
While selected: a second full-size view, unmeasured. Idle: one run condition plus about four `UiMaterialPlugin` systems that find nothing. It
shows through walls. Additive glows should drop out of the mask; custom effect materials are unchecked.
