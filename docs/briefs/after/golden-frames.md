# Frame sets: the pictures around windows as records (row `golden-frames`, lane screens; branch `claude/after-golden-frames`)

**For the owner:** Options, Interface, "Frames": the list of frame sets, changed at once. Today it holds Standard and Original, which look the same; each set the laptop
adds stands there too. Look for: does the change show without a restart, do the words on the chosen line read well?

**For the laptop: how to add a set.** A folder with the pieces under the original's names (`menu_thick_border_top.png` ... , `menu_thin_border_*`, `menu_button_frame_*`,
`menu_head_block_*` with `menu_head_block_middle`), `.png`, `.dds`, `.tga` or `.bmp`, up to any multiple of the original's thickness (4, 2, 4, 2 pixels), and a record:

    define(kind: "ui.frames", id: "closest", value: (name: "Closest", folder: "ui/frames/closest", prefer: 1, strip: true)),

in `bevyrrowind/base/records/ui_themes.ron` with the folder in `bevyrrowind/base/ui/frames/closest/`, or both in a mod, which keeps it out of the public repository until the owner
has said whether it may go in. `prefer: 1` makes it the default (Original has 0). `strip: true` draws the chosen line with the set's block, the words dark or pale by themselves.
Read at the next start; the log line `ui.frames: set closest: ...` names what the folder lacks.

State 25th, 15:42: written, still compiling; no test has run yet.

- Engine: `ui.frames` (`sf_ui/src/records.rs`), `ui.frames.active` and its list (`sf_ui/src/theme.rs`, `sf_ui_screens/src/theme.rs`), `{frames}` in a theme's sheet path (`sf_ui_css/src/plugin.rs`).
- Game: `mw_boot_bevy/src/ui_frames.rs` makes `ui/themes/golden/frames/<set>.css` for each set. Specs: `ui-golden.md` "Frame sets", `ui.md` "Frame sets".
- Nobody has seen it: no window and no Morrowind here.

Left: a set added while the game runs is in the list, but has frames only after a restart. The block is 30 px high; a lower row draws its edge a little thinner (Bevy).
Night camp's page (`docs/reviews/sheet-night-visitors-2026-12-25.html`) still waits for its answer.

CHANGELOG: "Window frames are sets one can choose in Options and add with a folder and a record". ROADMAP, DECISIONS: nothing.
