# `creation` (lane `gaps`): character creation

Branch `claude/ui-creation`. Order: `docs/briefs/lanes/UI-PASS.md` on `claude/orders`. The look is look A of `docs/reviews/sheet-character-creation-2026-12-23.html`
(the owner on it: Morrowind's own windows first, look A after; BG-524: "it's not pretty and doesn't follow the scheme from the og game").

## What is wrong today (from the code; to be checked against the pictures)
- Two screens for one flow: tabs (`chargen_screen.rs`, on) and windows (`chargen_windows.rs`, off). Both are a box in the middle, sizes of their own.
- No picture of a class or a birthsign, though the player's data has them (`textures/levelup/<class id>.dds`, else `warrior.dds`: OpenMW `class.cpp` `setClassImage`; a sign's own
  `texture` field, shown 259 x 133 there: `openmw_chargen_birth.layout`).
- The body has a strip of 260 px. The heading is the same for every step. The tabs do not say what was picked.
- What a pick gives is one run of text ("Skills: a, b, c"). The numbers stand beside every step, a wall of 30 lines.
- Enter picks and stays: nothing leads on to the next step.

## The design (one full screen, one question at a time)
| Place | What |
|---|---|
| Head | the step's question as the title ("What people do you come from?"), a line of steps under it: the step's name and, small, what was picked |
| Left | the step's list (`kit::row`), or the name's field with its button; under it, never scrolled away, what is missing and "Go on" ("Begin" on the last step) |
| Middle | the body, as large as the room gives; it turns by wheel, drag and the right stick |
| Right | the name of the chosen one, its picture (class, sign), its description, then groups of short lines with a small heading (skills, powers, ...) |

- Moving through the list picks, so the body and the right side follow. Enter, or a second click on the pick, goes on. "Go on" does the same.
- Review: left the answers as rows, each opens its step; right the numbers (only here).
- The question is a field of the step in `chargen.ron`, a Fluent id. The picture and the groups come from the app; the screen knows no class.
- A picture is never drawn wider than twice its own pixels, and keeps its shape. Missing: no room taken.

## Slices
1. The screen (`sf_ui_screens`), the demo rows, `quiet/creation.css`, its tests.
2. The host (`mw_rpg_bevy`): questions, pictures, groups, review rows. Turning the body.
3. The windows (`show: windows`) on the same full screen; the two other ways to a class (ten questions, one's own) reachable from the class step of the default screen.

## Asked of `menu`
Nothing yet.

## State
Slice 1 not begun; the design is written.
