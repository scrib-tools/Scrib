# water-below: what floats and rises under water (lane water, branch `claude/after-water-below`)

**For the owner:** the page `docs/reviews/sheet-under-water-2026-12-25.html` (three amounts, three questions), not answered yet. Nothing new to see in the game: the engine can now draw particles
inside water, but nothing asks for one yet.

## State, 25 December
- **Slice 1 of `superfargoth/docs/specs/water-below-life.md` is built:** the word `in_water: true` in an effect file. Such a particle dims with its own depth, the water hides it by its distance, over the
  surface it is not drawn, and it plays only while the eye is under water. No switch: no file says the word.
- Where: `sf_fx/src/def.rs`; `sf_fx_bevy/src/{effects,pool,standing}.rs`, `shaders/water_update.wgsl`; `EyeMedium` in `sf_render_order_bevy/src/medium.rs`, written by `tell_eye` in `sf_water_bevy/src/medium.rs`.
- MERGED: `claude/after-water-below`, slice 1.
- Tested: `sf_fx` whole (23), `sf_fx_bevy` whole (16) and all 32 of its ignored picture tests on llvmpipe, three of them new in `water_tests.rs` (colour against the reference, a bubble stops under the
  surface, nothing plays with the eye over the water), `sf_water_bevy` by `medium` (8), `mw_assets` whole. Clippy of the whole workspace on a later merge: clean; on the last one `cargo check` of the
  crates it brought. CI never ran. Nobody has seen it, no cost is measured.

- 25 December, 18:00 run: no new slice (`direction.md` 17:50); the spec's sources got their `path:line`, `design-census --spec` is ok. Slice 2 is NOT begun, whatever the commit "At work" says.
  Tests again at 202fd632f, Linux: `sf_water_bevy` 157, `sf_fx_bevy` 16, `sf_fx` 25, all green (the ignored picture tests were not run again).
- Red in `ci/after15` and `ci/b20c`, not water's: `sf_sample` `dev::the_list_has_every_tunable_of_a_run` (lanes bodies, sample: `sf_physics_bevy::knockdown::TUNABLES` and
  `physics.shapes.unused_triangles` are missing in `sf_sample/src/dev.rs` `TUNABLES`, still so at d7470e02b); `a_frame_set_may_draw_the_strip` (a Windows path; repair waits on `claude/after-mod-install`).

## Next
1. Slice 2, `drift`: `below` in the record `sf.fx.water` (`sf_fx/src/water.rs`, beside `wade`), `sf_water_fx_bevy/src/below.rs` (new), an effect file `water_specks.ron` in `bevyrrowind/base/records/fx/`, the
   switch `fx.below.enabled` (off in the game; on in `level-source-sea` with a row on `source-sea.kit.ron`). Ask only while `EyeMedium` is there: a request over water is dropped, not kept for later.
   A particle that rises stops at the surface when `PlayFx::ground` is the surface with its up pointing down.
2. Slice 3, breath and plunge; the pattern for the host is `mw_environment_bevy/src/wading.rs`. Slice 4, plumes under falls.
3. Then `water-seam` (J7, J8); `water-rivers` is not begun.
- Read the spec, not the sources again. First: `apt-get install mesa-vulkan-drivers libwayland-dev libxkbcommon-dev libasound2-dev libudev-dev pkg-config`. A cold test build takes about 15 minutes.

## For the laptop
Nothing yet.
