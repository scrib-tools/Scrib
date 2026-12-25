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

## Typing a name with a pad (25 December, second run)

**For the owner:** scene `level-spellmaking`, switch "Type with the controller" on its panel (on there and in the game: `ui.typing.enabled`). Talk to the mage,
Spellmaking, go to the name with the controller, press A: a keyboard comes up. The page with the three ways: `docs/reviews/sheet-pad-typing-2026-12-25.html`,
two questions, **answered on 25 December**: this way, on now, the order of letters a choice in Options (Controls, "On-screen keyboard"). Spec: `superfargoth/docs/specs/pad-typing.md`. Works in every screen with a text field: creation, spell making, crafting.

## Left
1. The sample has no `sf.typing` record yet, so there Confirm on a field does what it did before. No theme styles `sf-type-*` by itself.
2. Nothing checks that a new `ui.screen` record has a row in `STOCK` (`tests_legend.rs`): a new screen adds its own.
3. BG-46's live check with a real pad: the owner's.

**What ran (second run):** all of `sf_ui_screens` (482, five of them new: `tests_type.rs`), `sf_ui` `typing` (5), named tests of `mw_mods` and `mw_rpg_bevy` (16),
clippy with all targets of `sf_ui`, `sf_ui_bevy`, `sf_ui_screens`, `mw_mods`, `mw_player_bevy`, `mw_rpg_bevy`, `mw_devtools_bevy`; the four censuses. Not run: the other tests of
those game crates, `mw_exterior_bevy` `spellmaking_lab_tests` (its scene has one more flag), CI, hakari, deny. Nobody has seen the keyboard on a screen.

**Third run (25 December, evening), repairs:** the keyboard is in the table of text sizes (`demo/sizes.rs` "typing"); it found the tenth letter of a row on a
line of its own at some sizes, which pushed Done out of the window: letters stay in one row now. In the game every letter was 136 px wide by the theme's
rule for buttons and the rows ran out of the window: `.sf-type-key.letter` in `ui/morrowind/theme.css`. The creation's windows showed no line of buttons: they do
("Select", and Back in the window's own word). Four of them and the list screen are in `STOCK`, so opening, moving, leaving and reaching every control by pad are
tested. All 491 tests of `sf_ui_screens` and its clippy; the game's tests: see the commit that merges this. Nobody has seen it on a screen: look at character
creation with a controller, the hints at the bottom.

**For whoever has the creation's shaping step** (`chargen_rows.rs`): its value line was cut in the game's themes. One cause is repaired (`breaks_as_measured`);
the other stands as known in `ui_theme_sizes_tests.rs` `RESIZED_SMALLEST`: 1280x720, text and interface 150 %, the arrows' words leave the value no room.

**Fourth run (25 December, 20:20), the owner's answer:** "A (keyboard on the screen, ON now); letter order is a choice in Options". `ui.typing.enabled` is true by
default, and Options, Controls has the row "On-screen keyboard" (QWERTY, AZERTY, ABC; each `ui.type_keys` record is a choice by its `label`).
How to try: Options, Controls, pick an order; then character creation with a controller, A on the name.

**NOT MERGED: this fourth run is only on `claude/after-pad-all`.** It was ready after the last cut (20:12), so tonight's `main` has the keyboard switched off
and no row in Options; there `ui.typing.enabled` switches it on. The first three runs are in `claude/after`.
**Next step:** merge `claude/after-pad-all` into `claude/after`; then the owner's look at the keyboard; then Left, 1.

**What ran (fourth run), on the merge with `claude/after` of 20:03:** `sf_ui` `typing` (5); `sf_ui_screens` `tests_type` (6) and the size, creation, pad, legend, spell and crafting tests (119);
`mw_rpg_bevy` options (6), creation and making (83); clippy of these three with all targets: nothing in them (two lints in `sf_sky_bevy`, repaired in `claude/after` since);
the four censuses. Not run: `mw_mods` (its option page test), `mw_exterior_bevy`, CI. Nobody has seen it on a screen.
