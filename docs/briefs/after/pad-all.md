# The whole game by pad (row `pad-all`, lane `tools`, branch `claude/after-pad-all`)

**Found on 25 December: most of the row was built before** (CHAIN-6, 23 December; `bevyrrowind/docs/specs/ui-adapter.md` "Gamepad in play").
- Play: every action has a pad button or a pause menu entry (cast LT, next spell d-pad left, map Select, rest and magic by Start): `mw_controls_bevy`
  `every_play_action_has_a_pad_way`, `no_two_pad_defaults_clash_in_play`.
- Screens: 22 stock screens open, move, confirm and close by a real `Gamepad` and name their buttons (`sf_ui_screens` `tests_pad.rs`,
  `tests_legend.rs` `STOCK`). The HUD's edit mode and the folder screen have pad tests of their own.

**New here:** `every_control_in_view_is_reached_by_pad` (`tests_pad.rs`): walks each screen of `STOCK` with the cross and the shoulder
buttons and names each control in view that never gets the focus. Green: nothing is out of reach.
What the cross does not touch has another button, listed in `OTHER_WAY` (tabs by the shoulders, minus and plus by left and right, the trade's offer by a click
of the right stick; that list was read from the code, not pressed by this test). About 50 s, four threads. It never presses A, so what opens behind a control is not walked.

## Left
1. **A name cannot be typed with a pad.** The fields of character creation, spell making and crafting (`EditableText`) take a
   keyboard only; `superfargoth/docs/specs/ui.md` "Input" asks for an on-screen keyboard and default names, nothing is built. By `COMMON.md` 12: page and
   spec first. **The page is not made, the spec is not written, no code.** Research so far, sources opened on 25 December:
   - batocera's EmulationStation (`es-core/src/guis/GuiTextEditPopupKeyboard.cpp` at 1554c079): a grid of letters, layouts per language in code;
     left shoulder deletes, right shoulder is a space, Y shifts, X empties the field, Start accepts, Back leaves.
   - Kodi (`system/keyboardlayouts/english.xml` at 62e93e67): layouts are files, rows of letters per state (plain, shift, symbol, both), so one more
     language needs a file. The model to follow for "content is a file".
   - OpenMW (`apps/openmw/mwgui/textinput.cpp` at 6b464b5f): on a pad only A for OK; no letters.
   - Not opened, blocked from the cloud: Valve's Steam Deck rules, Microsoft's accessibility guidelines, any shipped RPG. Open them on the laptop.
   - Where it hooks in: `sf_ui_bevy/src/router.rs` `act`, Confirm on a focused `EditableText` while `InputMode` is a pad; a Modal screen over the field, whose
     value the screens already read back (`Changed<EditableText>`).
2. `STOCK` lacks the creation's windows (`chargen_windows.rs`) and the list screen (magic): add them. Nothing checks that a new `ui.screen` record has a
   row there.
3. BG-46's live check with a real pad: the owner's.

**What ran:** `sf_ui_screens` `tests_pad` (3) on the merge with `claude/after`, clippy of `sf_ui_screens` with all targets, content and tunables census. CI, hakari and deny never ran.

**Red in the policy job, not from here:** `node tools/design-census.mjs --check` names level `knockdown-lab` and switch `body.down.enabled`
(`sf_physics_bevy/src/knockdown.rs`) without a spec: the lane that built them.

MERGED: `claude/after-pad-all`. Next: the page and the spec for typing with a pad (Left, 1).
