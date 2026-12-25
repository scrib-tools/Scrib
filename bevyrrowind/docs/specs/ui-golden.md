# The golden look (theme `golden`)

Every screen in Morrowind's own colours and frames, on the grid and parts of `quiet` (`superfargoth/docs/specs/ui-style.md`). It is the default;
Quiet and Classic stay choices in Options.

## Owner
2026-12-25, on the interface of that morning: too black and white. Of the looks offered they chose "Golden look on everything." No page of options was
needed: the colours below are the order itself. The font stays. No picture of Morrowind is in git: the frames are made at start from the player's data.

## The design
| What | Value |
|---|---|
| text; header; under the pointer | 202,165,96; 223,201,159; 243,237,221 |
| link; muted; dead; ground | 143,155,218; 168,142,94; 128,114,86; 10,7,4 |
| focus | a strip of the text's gold, ink of the ground's colour on it, in every row, tab, button and the chosen verb of the HUD. Cells keep an edge, for a strip would hide their picture |
| frames | thick: windows, questions. Thin: boxes, tooltips, the amount box, key caps. Button frame: framed parts |

- `base/ui/themes/golden/theme.css` holds the colours and the strip; `ui/themes/golden/frames.css` is made at start (`mw_boot_bevy/src/ui_frames.rs`). A frame the data lacks
  has no rule there, so the thin line of `quiet` stays.
- **Sharp:** one pixel of the original's art is 1.5 of the interface's: exactly 2 on a 1440p screen, 3 at 4K (`sf_ui/src/sizes.rs` `window_growth`). The art is packed at
  four texels a pixel, so the linear sampler does not smear it.
- **Never thinned:** Bevy scales a frame by `min(target / image, max_corner_scale)` (below), so a frame's picture must be smaller than the smallest part it stands on. Long edges are
  cut, and the cut piece is mirrored so that no seam shows when it repeats.
- **Texture packs:** the thickness of the pack's own top edge against the original's gives the scale, so a pack of four times the size draws the same frame, finer.
- A screen's sheet names no colour of its own, only tokens (tested).

## Industry comparison
- OpenMW, `files/data/mygui/openmw_windows.skin.xml:869-891` at `4e718b5` (gitlab.com/OpenMW/openmw): eight pieces, 4 px thick, edges tiled. We take the thickness and the tiling.
- OpenMW, `files/data/mygui/openmw_list.skin.xml:111-123`, same commit: a row's state is its text colour only (normal, over, pressed). We add the strip: the focus of a controller has no
  pointer beside it.
- OpenMW, `apps/openmw/mwgui/windowmanagerimp.cpp:218`, same commit: one scaling factor for the whole interface. Ours is `window_growth`, with the frames' 1.5 on top so that it lands on whole pixels.
- Bevy 0.20.1, `bevy_ui_render/src/ui_texture_slice_pipeline.rs`, `compute_texture_slices`, `compute_tiled_subaxis`: where the thinning comes from; an edge's tile length is
  `stretch_value`, apart from the corner's scale, so both are set to the same number.
- Not opened: Microsoft's guideline on focus (host blocked here) and a second shipped game.

## Reuse check
`quiet` (all sheets), `based_on`, `mw_bake::ui_frames::pack` and Bevy's `TextureSlicer` carry it. New: two small image steps in `mw_bake::ui_frames`, one more generated sheet.
