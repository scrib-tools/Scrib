# Typing with a pad

A text field takes a keyboard only; a pad gets the app's suggested name and no other. `ui.md` "Input" asks for an on-screen keyboard and default
names. The names exist (`suggest` of the screens); this is the keyboard. On (`ui.typing.enabled`), the owner's answer.

## Design

- **When it opens:** Confirm on a focused `EditableText` while the pad is the device in use. The router then sends `UiTypeText { field }` instead of
  `Activate`, so no screen knows of it. By keyboard and mouse nothing changes.
- **What opens:** the screen `sf.typing` on the Modal layer, over the screen that has the field. It holds its own copy of the text. Done writes it
  into the field, which the screen reads like typing (`Changed<EditableText>`); Back writes nothing. The field's `max_characters` holds.
- **Keys:** the cross moves and wraps round, Confirm types. The rest are the UI actions every menu has, so nothing new is bound: context 1 deletes, context 2 is a
  space, previous tab changes to capitals, next tab to symbols, open menu is Done. The line of keys names them. Each is a button on the
  screen as well, for the mouse. The first letter of a word is a capital unless the player changes it.
- **A real keyboard** used meanwhile: its first letter goes into the text and closes the screen; the field has the focus again.
- **Letters are data:** `ui.type_keys` records (`base/framework/records/type_keys.ron`): rows for small letters, capitals and symbols, all of one shape.
  One more alphabet is one more record. `ui.typing.keys` names the one in use; unknown: the first by `order`. A game that places a setting of that
  name with `options_from: "typing.keys"` gets every record as a choice, by its `label` (`type_screen.rs` `offer`).
- **Without the screen's record or any letters** Confirm does what it did before.

Rules: `sf_ui/src/typing.rs` (no engine). Screen: `sf_ui_screens/src/type_screen.rs`.

## Industry comparison

Opened 2026-12-25.
- EmulationStation (batocera), pads only: a grid, shoulder buttons delete and space, Y shifts, Start accepts, Back leaves
  (https://github.com/batocera-linux/batocera-emulationstation/blob/1554c079/es-core/src/guis/GuiTextEditPopupKeyboard.cpp). Taken: a button for each of these.
- Kodi: layouts are files, rows per state (plain, shift, symbol), QWERTY, AZERTY and ABC
  (https://github.com/xbmc/xbmc/blob/62e93e67/system/keyboardlayouts/english.xml). Taken: the format's idea and the three orders.
- Steamworks: a full-screen dialog that takes the present text and a maximum and gives the text back, or a floating keyboard that sends keys
  (https://github.com/rlabrecque/Steamworks.NET/blob/ea51b029a5dbcb47a99d3c1fac930b811672ed32/com.rlabrecque.steamworks.net/Runtime/autogen/isteamutils.cs, `ShowGamepadTextInput`,
  `ShowFloatingGamepadTextInput`). Taken: the first contract. A Steam build may answer `UiTypeText` with Steam's own later.
- Daggerfall Unity: a field and a "Random" button
  (https://github.com/Interkarma/daggerfall-unity/blob/509126a07fef1810df23238afc29442627b01064/Assets/Scripts/Game/UserInterfaceWindows/CreateCharNameSelect.cs). We have that.
- OpenMW: only OK by pad (https://github.com/OpenMW/openmw/blob/6b464b5f/apps/openmw/mwgui/textinput.cpp).
- Not reached from the cloud: Valve's Deck rules, any shipped role-playing game, the papers on typing speed by stick.

## Reuse check

- Bevy 0.20: `EditableText` is the field; no on-screen keyboard.
- `bevy_archie` 0.7.0 (MIT or Apache-2.0, Bevy 0.20) has a text buffer, shift and pages for one (`src/virtual_keyboard.rs`), but fixed rows in Rust, drawing without
  our themes, and a whole second pad input layer beside `bevy_enhanced_input`. Not taken; our rules are about 150 lines.

## Owner

Page: `docs/reviews/sheet-pad-typing-2026-12-25.html` (which way; whether the order of letters is a choice in Options).
Answered 2026-12-25: "A (keyboard on the screen, ON now); letter order is a choice in Options: QWERTY, AZERTY, ABC."
