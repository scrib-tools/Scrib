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

## Frame sets
**Owner** (2026-12-25, on the drawn sets): "closest. but we should allow people to use the others if they want to (or a black and white, or any of their liking really)". On the
chosen line: "maybe textured but the texture should be less opaque so it stays readable". So no page of options; "closest" and its black and white form
  may be in this repository (owner, 2026-12-25, 19:10), as our own drawings: `bevyrrowind/base/ui/frames/`, made by `draw_frames.py` there, which opens no picture.

- **A set is a record and a folder.** `ui.frames` (engine, `superfargoth/docs/specs/ui.md` "Frame sets"): `name`, `folder`, `prefer`, `strip`. The folder holds pieces under the
  original's names (`menu_thick_border_top.png`, ...), as `.dds`, `.png`, `.tga` or `.bmp`. One more set needs a folder and a record, in a mod too. New sets are read at the next start.
- **Options, Interface, "Frames"** lists every set and changes live. "Standard" is the set with the highest `prefer`: the game's own has 0, "closest" 1. A set that is gone shows Standard, and the choice is kept.
- **A piece a set lacks** is the game's own, brought to the set's thickness. Do the pieces still not fit, the whole frame is the game's own; lacks the data that too, the thin line of Quiet stays.
- **Finer art:** pieces up to any multiple of the original's thickness; the drawn size stays.
- **The chosen line:** with `strip: true` it is the set's `menu_head_block` with its `_middle` in place of plain gold. The words on it are dark or light, whichever has the higher
  contrast against the picture's mean colour over the ground. The game's own set keeps plain gold: its block is made for a window's title, nearly as dark as the ground.
- The theme Classic keeps the game's own frames.

### Industry comparison
- OpenMW, `files/data/mygui/openmw_windows.skin.xml:374-444` at `6b464b5` (gitlab.com/OpenMW/openmw): the block is 256 x 16 with edges of 2, tiled both ways, on both sides of a window's title.
  We take the proportions and the tiling. Its lists have no block behind a row (`openmw_list.skin.xml:111-123`); a mod changes frames only by replacing the files, one set at a time.
- Godot, `tutorials/ui/gui_skinning` (docs.godotengine.org): a custom theme is asked first, and only for an item it lacks the default theme. We take that, per piece.
- Bevy 0.20.1, `ui_texture_slice_pipeline.rs`: a frame is thinned on a part smaller than its picture; the block (20 pixels of art, 30 of the interface) is drawn a little thinner on lower rows.
- Not opened: a shipped game's own list of frames (the hosts are blocked here).

### Reuse check
`UiSettings`, the sheet composer and `offer_options` as the themes use them; `mw_bake::ui_frames::pack`. New: the record, the choice, `{frames}` in a theme's sheet path, and bringing pieces to one thickness.
