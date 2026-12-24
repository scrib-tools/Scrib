# Builder notes for the map and the journal in the hands (2026-12-23, by reading only)


Checked by reading only; nothing was compiled or run. "Inferred" = not proven in code. Short paths as in the plan. `REG` = `~/.cargo/registry/src/*/`.

## S1 body-held prop motion

- **Confirmed:** `FollowHand` puts the prop on the right hand's animated bone (`sf_interaction_bevy/object_use.rs:689`); without a clip only the left hand reaches (`:778`).
- **Correction:** without a clip the weight is 1 from the first step (`sf_interaction/use_run.rs:250`, `now >= at` with both 0), and `end()` removes `UseHands` at once. The hands snap in and out: S1 must add its own ease both ways.
- **Shortcut for the first look:** the existing `prop_motion: none` keeps the prop still in the world and both hands reach it. Enough for a standing body, records only. The new motion is needed once the body turns.
- **Missing input:** `HolderBones` has only the hands and the `points` bones, no body frame. Add one, written in `sample` (`mw_walkers_bevy/held_host.rs:385`) from `drawn.frame`.
- **Edit:** `PropMotionData` (`sf_interaction/object_use.rs:150`), `PropMotion` (`:574`), its conversion (`:946`), `track_offset` (`use_run.rs:210`), `step_uses` and `PropPlacement` in the shell, `prop_pose` (`held_host.rs:171`).
- **Riskiest:** `track = !FollowHand` also decides grasp time and `fixed`. A body-relative target must have `fixed: false`. The player's `grip.rs` never reads `fixed`.

## S2 hold-to-read host, `map.read`

- **Start:** copy the inserts of `LeadIns::run` (`mw_walkers_bevy/lead_in.rs:203`): `UseSpace`, `HolderBones`, `UseClock`, `HeldHost`, `HeldAttach(None)`, `ObjectUser`. End with `StopUse`.
- **Correction:** `HeldAttach` is needed even for a sheet: `place` (`held_host.rs:529`) requires it, and it also closes the fingers.
- With no clip and no `StandIn`, a use runs until stopped; it logs a `NoClip` warning at each start.
- `mw_player_bevy/held.rs` `drawn` already feeds the player's body. Edit: a new module there, its registration, `object_use.ron`, the level and scene.
- **Riskiest:** `fp_arms.rs` takes `Has<HeldHost>` as "carrying" (type at `:83`), and I found no code that removes `HeldHost`. Remove it on close, or the first-person arms may lose their own clips after the first map (inferred).
- Also: the arms use their own field of view (`sf_camera/view_model.rs:10`), so hands and a plain sheet will not line up in first person unless both use one projection (inferred). Look at third person first.

## S3 any pointer: may be unnecessary

- **Confirmed:** `map_screen_input` reads only `PointerId::Mouse` (`sf_ui_screens/map_screen.rs:420`). The wheel is a `MouseWheel` message, not tied to a pointer. Drag and right press are picking events and take any pointer.
- **New:** Bevy's `Hovered` follows only the mouse (`REG bevy_picking-0.20.1/src/hover.rs:470`, `:500`), and our CSS `:hover` uses it (`sf_ui_css/plugin.rs:104`). A custom pointer clicks but lights nothing.
- **Recommendation:** while the ray hits the page, set `PointerInputSettings.is_mouse_enabled = false` (`REG bevy_picking-0.20.1/src/input.rs:62`, gate at `:102`) and send `PointerInput` for `PointerId::Mouse` with the image as target. Hover, map and journal then work unchanged. Give the mouse back when the ray misses.
- **Riskiest:** a button held across the switch stays pressed: send its `Release` first.

## S4 page surface

- **Confirmed:** `ui_picking` matches a pointer to a camera by equal render target, images included (`REG bevy_ui-0.20.1/src/picking_backend.rs`); `Move` sets the location (`pointer.rs`, `receive`).
- `RenderTarget` is a component; pattern at `mw_exterior_bevy/exterior.rs:1341`. `UiTargetCamera` goes on the UI root only (`bevy_ui/src/update.rs`).
- **Scale:** Bevy multiplies the image's `scale_factor` by `UiScale` (same file). For a fixed logical page: `scale_factor = image px / logical px / UiScale`. Pointer position = UV × image px / `scale_factor`.
- **Redraw on change:** `Camera.is_active = false` skips it (`bevy_ui_render/src/lib.rs:1281`, vendored `bevy_render/src/camera.rs:546`). That the image keeps its content is inferred. Draw at least once after fonts and tiles load.
- **UV:** `MeshRayCast`, pattern at `sf_console_bevy/overlay/select.rs:155`. The mesh needs UVs and must stay in the main world.
- **Mips:** `new_target_texture` fixes one mip (`REG bevy_image-0.20.1/src/image.rs:1284`). Keep the target single-mip and fill a second, mipped image for the material.
- Edit: new module in `sf_ui_bevy`. Camera order below the main camera, no `IsDefaultUiCamera`.
- **Riskiest:** scale. Test UV → pin at `UiScale` 1 and 1.5.

## S5 reading camera and interruptions

- **Confirmed:** no seam for a page pose. The Wear view uses its own stage and camera, not reusable. Edit `PlayerCamera` (new optional framed pose) and `update_rig` (`sf_camera_bevy/lib.rs:586`), applied last. Distance = page height / (2 × `page_fill` × tan(fov/2)).
- `update_rig` runs on `Time<Virtual>`: a paused world freezes the ease.
- **Correction, and riskiest:** an open Menu screen pauses the player (`pause_player`, `mw_rpg_bevy/dialogue.rs`), which turns off the `PlayerControls` context (`mw_player_bevy/lib.rs:1128`). `held.rs` reads move and jump from `command`, so **they should never fire while the page is open** (inferred). Hits still work: `forced` (`ladder.rs:370`, `pub(crate)`) reads the move state. Read step and jump from UI-side actions or an exempt context. Whether WASD also drives UI navigation was not checked.
- Edit: share `reason` (`held.rs`) as a function of the character and `until`; add falling and water.

## S6 map key

- **Edit:** `toggle` (`mw_rpg_bevy/map_ui.rs:266`): switch on → start the host, spawn `MapScreen` with `UiTargetCamera`; off → as now. `show` needs no change. Add the switch to `CATALOG` (`mw_devtools_bevy/perf/tunables.rs:33`).
- Closing has three routes (key, Back, interruption): let the end of the screen stop the use, and the end of the use close the screen.
- **Riskiest:** Back pops the stack without `toggle`, leaving the sheet in the hands. Test all three.

## Ahead for S7

- `layout_journal` refreshes whenever `source.is_changed()`. The wiki (`rpg-and-scripting.md`) says scripts mark `Rpg` changed every fixed tick. Unpaused, the journal would re-paginate and redraw every tick: compare `Journal::revision` and `QuestLog::revision` instead.
- One or two pages follows the `controller` preset there; the book layout must decide by text size.
- J is a raw key (`dialogue.rs:158`, `toggle_journal`).
