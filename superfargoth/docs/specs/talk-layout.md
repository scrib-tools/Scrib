# The layouts of the talk screen

A person is before the camera, and the words, the topics, how much they like the player and Goodbye stand in boxes round them.
Which boxes, where, framed or not, and where the person stands is a record. One more layout is a file, no Rust.

## Owner

2026-12-25, on the talk screen of that day ("atrociously ugly"), from a sketch of several: "Golden column could work, but it's best to
offer the ability to switch to future players", and of the bar: "the bar can be shown but it should be named differently [...]
'disposition' or something like that." The words fix the design, so there was no further page.

## Industry comparison

Opened 2026-12-25. Only sources with code could be opened: articles and wikis on shipped games are blocked from the cloud
sessions, so no commercial game's present screen is compared here. Open: that comparison.

| Source | What it does | Taken |
|---|---|---|
| [OpenMW, `openmw_dialogue_window.layout`](https://gitlab.com/OpenMW/openmw/-/raw/master/files/data/mygui/openmw_dialogue_window.layout) | one window: words at the left (364 of 588 wide), at the right disposition, topics, Goodbye, in that order; the layout is a data file. `apps/openmw/mwgui/dialogue.cpp` `updateDisposition` hides the bar for who has none and gives its height to the topics | data file; one frame; Goodbye last; no gap without a disposition |
| [Daggerfall Unity, `DaggerfallTalkWindow.cs`](https://raw.githubusercontent.com/Interkarma/daggerfall-unity/master/Assets/Scripts/Game/UserInterfaceWindows/DaggerfallTalkWindow.cs) | whole screen, a 64 px portrait, name over the conversation; every place is a constant in code | not the constants: they are what this replaces |
| [Veloren, `hud/quest.rs`](https://gitlab.com/veloren/veloren/-/raw/master/voxygen/src/hud/quest.rs) | a box at the bottom middle, words at the left, answers at the right of it, the world visible above | the case for the later `band` |

## Reuse check

The pattern is `ui.hud_layout` (`sf_ui/src/hud_layout.rs`): records, a text tunable, a choice filled by `options_from`. The parts of the
screen are those of `sf_ui_screens/src/dialogue.rs`, moved and not made anew. The shot is `sf_camera::talk`; it only gained the place in the picture.

## Design

- `ui.talk_layout` (`sf_ui/src/talk_layout.rs`): `label`, `order`, `person` (percent of the width), `boxes`: `left`, `top`, `width`, `height` in percent of the
  screen above the line of keys, `ground` (`Framed`, `Dark`, `Bare`), `parts` from the top down (`Name`, `Words`, `Answers`, `Goodbye`), `shares` of words against answers.
  Services, choices and topics are one part, `Answers`: they scroll together. A record that misses a part, has one twice or leaves the screen is refused and named in the log.
- The engine's own are in `base/framework/records/talk_layouts.ron`. `column` is the default: the person at 29 %, one framed column from 57 % to 95 %.
- The game hands its records to `TalkLayouts` (`sf_ui_screens/src/talk_layout.rs`). `ui.dialogue.layout` picks one, live: the parts of an open talk change their boxes and
  keep focus and scroll. A pick that is gone gives the first by `order`.
- Colours and frames are the theme's: `.sf-dialogue-box` with `framed`, `dark` or `bare`.
- `CameraTalk::at` turns the shot (and the look in first person) so that the person stands at that share of the width, whatever the field of view.

The numbers are guesses, nobody has seen them (decided by the agents, owner to confirm).

## Not built yet

`face_to_face` (words as a subtitle below, topics beside the person) and `band` (face above, one wide frame below); a light on the person in dark places;
the sample's row and scene with all layouts on its panel. The game's frame art on `.sf-dialogue-box.framed` comes with the golden theme.
