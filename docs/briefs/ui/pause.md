# Interface pass, part `pause` (lane `solid`): Escape menu, leaving, death, save and load

## What was wrong (read from the code; no picture seen yet)
- Escape menu: eleven to thirteen entries in one small framed window; most were windows of the game, not things one does with a paused game. **Changed.**
- "I am stuck" and the HUD layout stood in it. **Now in Options** (Gameplay; Interface).
- Save and load: a framed window of 720 px; place, date, level, time played and the real date in one line under each save. **Changed:** a full screen.
- Save and load: a row without its picture kept an empty frame. **Changed:** the picture stands beside the list, only for a save that has one.
- Save and load, from the main menu: no row said whose save it is (the game never wrote the name into a save). **Changed**, for saves made from now on.
- Save mode: "New save (Day 24 - ...)", the date in brackets. **Changed:** a small line under it.
- Death: a framed window of 320 px; the newest save's place, date, level, time and stamp in one run. **Changed.**
- The question (leave, overwrite, delete) stood over readable entries. **Closed** by the shared question: what is behind it is dim and takes no click.

## Other games
No game page could be opened in this session (the sites are blocked), so nothing here rests on one.

## The Escape menu now
Resume, Save, Load, Options, Main menu, Quit. Under a gap, smaller: only the windows the device in hand has no key or button for.
- Keyboard: Character, Magic, Rest (the journal has J). Pad: also Journal. Level up while one is ready.
- An entry goes by itself once its window has a key (Character and Journal have an action to bind; Magic and Rest have none yet).
- Taking those out without a key would have shut the player out of magic and rest. **For the owner:** which keys for Character, Magic and Rest? With them the menu is the six entries alone.

- Its look is the main menu's: entries at the title size, "Paused" small above them, the windows aside at the size of a row, all on the grid's edge above the line of keys.

## Save and load, death
- At the left the saves, newest first: place, under it the in-game date, at the right the kind (Quicksave, Autosave). With saves of several characters the name stands before the date.
- At the right the chosen save: picture (at its own size, never enlarged), place, then character, level, date, time played, when it was saved; Load or Save, Delete, Back.
- Keys and pad: up and down choose, right goes to the buttons, left back to the same save. A click chooses, a second click loads.
- Death: title, "Load the most recent save" with that save's place and date small under it, then the other entries, in the Escape menu's column.
- No Back button: the line of keys has it, and a click there works too. With no save there is only "No saves yet." and Back.
- Found in the pictures and repaired: a row was one empty line too high, so 12 saves did not fit; "No saves yet." stood far from the list's place;
  the death screen's save line had a size and an edge of its own.
- The pictures are still off in the game (`save.thumbnail.on`) and 256 px wide (`save.thumbnail.width`): too small to show large. More width is a bigger save; not decided here.

## Next
- Nothing of the three screens is open here but the owner's answers: the keys for Character, Magic and Rest, and the look.
- The shared way in and out and the sounds come from `menu`; these screens take them when they are there.

## Handoff, 2026-12-25
**Done, in `claude/ui`: the Escape menu.** Named by the owner "too many items in the Escape menu": closed, but for the windows without a key (above).
- Try: Esc in play; with a pad, Start. Options > Gameplay > "I am stuck"; Options > Interface > "Arrange the HUD".
- Changed: "I am stuck" no longer asks first (it is two menus deep and says what it does); dead, in a fight, seated or climbing, a notice says why not.
- Tested on Linux, headless, on the merge with `claude/ui`: `sf_ui_screens` pause, roles, sizes, idle (41); `mw_boot_bevy` themes and the modding page (35);
  `mw_exterior_bevy` pause menu, HUD layout, prepare again (27); `sf_sample` menu (9); clippy on the four crates. Not run in the game, no picture seen.
- A mod's sheet that moved `.sf-pause` as a window now styles `.sf-pause-column` (`modding-the-interface.md`).

**Done: save and load, death, BG-563.** Try: Esc, Save or Load; main menu, Load; die once.
- BG-563, from the code: a script's question that waits for the black to end outlived the leaving and came up over the main menu. `mw_rpg_bevy/src/dialogue/questions.rs` `show` drops it there.
  Tested with the phase set by hand, a question in the leaving frame and one in the frame after; not with a whole game left, and not seen in the game.
- Pictures of the three screens in ten states each (`ui_pictures`): no cut and no overlapping text. After the last change of the save rows (the kind takes a share
  of the row) none was drawn; the clip tests of that change are green.

**Second slice, 05:00 to 05:50 (Bangkok):** Back button gone, empty list, row height, Escape menu and death on the grid and the text sizes.
- Closed from the list of the real game: rows readable behind the quit question; the save's place far from "Load the most recent save".
- Green on merges with `claude/ui`: `sf_ui_screens` whole (402); `sf_sample` menu and death; `mw_saves_bevy` menu; `mw_exterior_bevy` menu but one;
  clippy on `sf_ui_screens` and `mw_exterior_bevy`. Not run: CI, the game.
- Red there and not of this lane: `menu`: `the_shipped_sheet_sizes_the_entries_and_draws_the_scrim` (`mw_exterior_bevy` `main_menu.rs`) wants the old 3.7vh, the entry is 36 px now.
  Also `menu`, new with the merge of 05:50: `quiet_menus` and `quiet_menus_on_the_smallest` in `mw_boot_bevy`: a long main menu title spills at 150 % text.
  `gaps`: four `ui_theme::sizes_tests::*_small*` in `mw_boot_bevy`: "creation window lists: sf-chargen-option is whole at 100 %, take it off the list" (`KNOWN`).
- Nobody has judged the look: for the owner.
- Cloud build: `apt-get install libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev`, `CARGO_INCREMENTAL=0`, debug info off; the first build takes about 20 minutes.

**Third slice, 07:00 to 07:40 (Bangkok), after a merge with `claude/ui`:**
- Drawn again: Escape menu, save, load (none, one, fifty), death and the five setup screens, ten states of the main ones: no finding. The load list has the mark that it
  goes on; the setup screens stand on the grid. Both lines of the table in `pictures.md` that named `solid` or nobody are closed for these screens.
- Repaired, from the review of #17: quitting while a door into a place that is gone brings the player back lost what was played since the last save. The exit save
  waits now (`mw_saves_bevy` `gate_place`). Tested headless with made-up places; the test fails without the repair. Not run in the game.
- Green: `mw_saves_bevy` (103), `mw_exterior_bevy` `long_life_tests` (6), clippy on both. CI: not run.
- From the fifth round: the quit question's text touched the edge of its box: closed, also for the questions of save and load (`quiet/pause.css`: room, width and ground of the
  message box). Two new pictures, `pause question` and `load question`, also in the clip test: no finding. Green after it: `sf_ui_screens` pause, saves, sizes, roles, idle,
  legend (71), `mw_boot_bevy` `ui_theme` (36), clippy on both.
- **Asked of `menu`:** the same fault is in every `widgets::Question` (main menu, options, key bindings, services, HUD layout): the old sheet's `.sf-window { padding: 8px }` wins
  over the 24 px of the part, and nothing caps the width, so a long question runs over the whole screen. A class of its own on the question's box and one rule in `kit.css`
  mends all; the rule in `quiet/pause.css` can go then.
- Next: nothing open here. The lane goes on with `claude/after-switches`, FS-L4: a switch `shadow.lamp.enabled` and one for the redraw of what moves
  (`bevy_pbr::ShadowMoverRefresh`, set once in `mw_environment_bevy/src/render.rs` `insert`). `claude/after-lamps` changes `shadow_budget.rs` and `quality.rs`: look there first.
