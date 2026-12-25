# Frame sets: the pictures around windows as records (row `golden-frames`, lane screens; branch `claude/after-golden-frames`)

**For the owner:** Options, Interface, "Frames": the list of frame sets, changed at once. Today it holds Standard and Original, which look the same; each set the laptop
adds stands there too. Look for: does the change show without a restart, do the words on the chosen line read well?

**For the laptop: how to add a set.** A folder with the pieces under the original's names (`menu_thick_border_top.png` ... , `menu_thin_border_*`, `menu_button_frame_*`,
`menu_head_block_*` with `menu_head_block_middle`), `.png`, `.dds`, `.tga` or `.bmp`, up to any multiple of the original's thickness (4, 2, 4, 2 pixels), and a record:

    define(kind: "ui.frames", id: "closest", value: (name: "Closest", folder: "ui/frames/closest", prefer: 1, strip: true)),

in `bevyrrowind/base/records/ui_themes.ron` with the folder in `bevyrrowind/base/ui/frames/closest/`, or both in a mod, which keeps it out of the public repository until the owner
has said whether it may go in. `prefer: 1` makes it the default (Original has 0). `strip: true` draws the chosen line with the set's block, the words dark or pale by themselves.
Read at the next start; the log line `ui.frames: set closest: ...` names what the folder lacks.

State 2026-12-25, 16:25: built, on (with only Original there the look is as before). On the merge with `claude/after`: `sf_ui`, `sf_ui_css`, `sf_ui_screens`, `mw_boot_bevy`,
`mw_rpg_bevy` whole green, clippy of these, `mw_bake` and the game clean. CI, hakari and deny never ran. Before that merge `sf_ui_bevy` was green and `mw_bake` too but for one test that needs
the animation pack, which is only a Git LFS pointer here. `tunables-catalog` is still red for `sf_human::settings` (not this lane's).
Repaired on the way: `golden_windows_on_the_smallest` was red in `claude/after` (crafting, largest text, 1280x720): framed buttons are 4 px narrower on each side.

- Engine: `ui.frames` (`sf_ui/src/records.rs`), `ui.frames.active` and its list (`sf_ui/src/theme.rs`, `sf_ui_screens/src/theme.rs`), `{frames}` in a theme's sheet path (`sf_ui_css/src/plugin.rs`).
- Game: `mw_boot_bevy/src/ui_frames.rs` makes `ui/themes/golden/frames/<set>.css` for each set. Specs: `ui-golden.md` "Frame sets", `ui.md` "Frame sets".
- Nobody has seen it: no window and no Morrowind here.

Checked again 2026-12-25, 18:06, on `claude/after` as merged in 55b17af30: `sf_ui` (176), `sf_ui_screens` (491), `mw_rpg_bevy` (856 and 8) whole green.
Clippy of the whole workspace was clean at c87972838, one merge earlier. `mw_boot_bevy` changed by five lines since c2afe69f3 and was not run again. Nothing to repair.

Left: a set added while the game runs is in the list, but has frames only after a restart. The block is 30 px high; a lower row draws its edge a little thinner (Bevy).
**Owner, 25th about 19:00:** "Closest" and its black and white form may go into the public project, our own drawing only. The laptop has put the set into `ci/after21`; `claude/after` gets it from there.

CHANGELOG: "Window frames are sets one can choose in Options and add with a folder and a record". ROADMAP, DECISIONS: nothing.
