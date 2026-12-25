# `creation` (lane `gaps`): character creation

Branch `claude/ui-creation`. Order: `docs/briefs/lanes/UI-PASS.md` on `claude/orders`. The look is look A of `docs/reviews/sheet-character-creation-2026-12-23.html`
(the owner on it: Morrowind's own windows first, look A after; BG-524: "it's not pretty and doesn't follow the scheme from the og game").

## What was wrong (from the code; no picture of the old screen was made). Nothing of it is still so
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
| Left | the step's list (`kit::row`), or the name's field with its button; under it, never scrolled away, what is missing, "Go on" (not on the last step) and "Begin" (every step) |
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

## The build plan (read from the code on 2026-12-24; nothing of it is built or compiled)
Read for slices 1 and 2 only: `chargen_screen.rs`, `chargen_figure.rs`, `kit.rs` in `sf_ui_screens`, `chargen_screen.rs` and the `gives` part of `chargen_windows.rs` in `mw_rpg_bevy`.
The test files, `widgets.rs` and `ui-style.md` by grep. Reading all of it whole costs an agent its room before the first edit.

**Model** (`sf_ui_screens`). Out: `heading`, `preview`, `ChargenBody::Review(String)`. In:
- `ChargenOptionView { name, text, picture: Option<Handle<Image>>, facts: Vec<ChargenFacts> }`, `ChargenFacts { title, lines: Vec<(String, String)> }` (words, value: "Long Blade", "+5").
- `ChargenTab` + `question`, `answer`. `ChargenBody::Review { rows: Vec<{ label, value, tab }>, facts }`. `ChargenScreenModel` + `next_label` ("Go on").
- `sf_ui_screens::chargen_screen` is a public module: new types need no line in `lib.rs`.

**Behaviour**
- `navigate` returns the intent: coming onto an option that is not the pick picks it. Up from "Go on" goes to the pick, else it would pick the last one. Left and right change the step.
- `activate(part, click)`, `click` from `InputFocusVisible` as in `on_chargen_windows_part`: Enter on the pick, or the second click on it, goes on; a first click on a pick only focuses it.
- Enter in the field goes on; on the last step it moves to "Begin" and does not confirm: a letter of the same frame is in the field only at the frame's end.
- "Go on" is a part of its own (`ChargenPart::Next`, class `sf-chargen-next`), absent on the last step. "Begin" stays `ChargenPart::Confirm` / `sf-chargen-confirm` on every step, last in the order, `must_see` before it, disabled while not `ready`.
- A click into the field after "Suggest a name" is taken back by the sync (it follows `screen.focus`): an observer for `PointerPress` on the field sets the focus.

**Drawing**
- Steps: a container of width 100 % in `head`, per step `kit::tab` as a column with a second child `small_text`. Columns 3 : 4 : 4 (list and foot, body, chosen one). The columns stay on every step, so the body does not jump.
- Right on the name step: the typed name as title. Facts: a wrapping line of columns; `ScrollPosition` back to the top with another choice.
- `kit::row` gives its value no room to shrink: in the review the value's node needs `flex_shrink: 1`, `min_width: 0` and `breaks_words`.
- BG-386: always `colors.text`; the state is a class (`selected`, by `role::ROW` and `role::TAB`), written only when it differs. Do not use the names `sf-chargen-option.picked` and `sf-chargen-tab.selected`: `theme.css` draws them its own way.
- Picture: `width: 100 %`, `max_width` = 2 x its pixels, `aspect_ratio`, hidden until its size is known. `open.rs` wakes the drawing only on a change, so while `AssetServer` says it loads, the sync marks
  the screen changed, and stops when it is there or failed (`tests_idle.rs`). Keep the size once read: an image for the graphics card alone gives up its data after it is drawn.

**Turning.** `turn_by_stick` and `on_chargen_wheel` are registered already and `Open::ChargenWindows` has no condition of its own: widen their queries to both screens (one `SystemParam`). Dragging: an entity
observer for `PointerDrag` where the figure's node is spawned, so again no line in `lib.rs`. The slider stops at its ends; this screen has none and goes round. The host's `turn` reads either screen.
The scroll stick moves a long text without anything to press before the list (`sf_ui_bevy/src/scroll.rs` `scroll_areas`), so a pad can read the right column.

**Host** (`mw_rpg_bevy`)
- `ChargenStep` + `question: Option<String>` (Fluent id, else the title) and `pictures: Vec<String>`, the files to try in order, the first that is there: class `["textures/levelup/{id}.dds", "textures/levelup/warrior.dds"]`,
  sign `["textures/{picture}.dds"]` (`{picture}`: what the record names, without its ending). So neither path nor fallback is in Rust. Whether a file is there: `mw_assets::SharedVfs`, `reading.rs:141`.
- Facts of an option: `gives` in `chargen_windows.rs`, asked for a pick instead of the host's; then `race_text`, `class_text`, `line` and `paragraphs` go. Load pictures only for the tabs.
- Numbers as facts for the review; `numbers_text` of the windows is made from them (its tests want "Sneak  45").
- Fluent: questions, "Go on", headings for the numbers; `chargen-heading` and `chargen-note-ready` go.
- Questions: What people do you come from? Are you a man or a woman? Which face is yours? How do you wear your hair? What is your trade? Under which sign were you born? Is all of this right? What is your name?

## The test players stay as they are
Decided: "Begin" stands on every step, as today. Whoever is in a hurry presses it and is asked for the name; the scripts that press `chargen-confirm` twice from the first step
(`playtests/m1.ron`, `m3.ron`, `quests/m2.ron`, `made_up_install.rs`) keep working, and no other lane's file is touched.

## How other games do it
No page was read: `eip.gg` and `gamerant.com` are outside this cloud session's allowed network. Whoever has the network adds the lines, or the owner allows the two hosts in the session's settings.

## State
**2026-12-24: slices 1 and 2 are built, and turning the body with them.** How it works: `character-creation.md` "The full screen".
Works, by tests over made-up records and by the pictures: moving picks, the answer stands in the line of steps, Enter goes on and ends on "Begin", a pad alone gets through, "Begin" from the first
step asks for the name first, a review row opens its step, a picture or its stand-in or no room at all, at most twice its own pixels wide.

Try it: `cargo run -p mw_boot_bevy --example ui_pictures -- /tmp/ui --theme quiet --screen creation` (rows `creation options`, `creation text`, `creation review`); in the game New Game, or `chargen screen` in the console.
Pictures looked at: rest, hover, long, 1280x720, 2560x1440, text 75 and 150. The first ones had every row's words letter under letter; repaired; no finding in `findings.tsv` after it.

Nobody has seen, for want of the game's data and a graphics card:
- The screen with a real body, real class and sign pictures (their paths come from OpenMW, not from a look into the files), real texts. The demo has a checkerboard and an empty middle.
- Turning by drag and wheel on this screen: the way from the mouse to the turn has no test, only the turn itself. The first place is the front (the windows open a little turned).
- A key held down in the list of peoples: a body is built only once the choice has stood for `ui.chargen.body_rest_s` (0.15 s, 2026-12-24). Whether that feels right, and what one body costs.
- After the window changes its size, the limit of a picture's width follows with the next move, not at once.
- The other theme (`morrowind`): not looked at. A picked row has no mark of its own there; the open step has.

Decided here: Enter on an option nobody picked yet picks it and goes on. A review opens with the focus on "Go on". A step still to be answered is not red: the note names it.

**2026-12-24: slice 3 is built.** How it works: `character-creation.md` "Other ways to a pick" and "The windows as full screens".
- The class step has two buttons under its list, in the words of `ways` in `chargen.ron`: the ten questions, and the form. Each opens in place of the question and leads back
  to it. Done takes the result; Back always keeps the old pick, also on the result and on a finished form (`show: windows` still takes there, as the original does).
- A made class is the first line of the list, with its facts, and stands in the line of steps and the review. "Begin" starts the game with it. In a running game the class of one's own
  that this character already has is a line of the list too; for everybody else it is in no list, as before.
- The windows are full screens: title = the question of the first step, rows, no box. `size` is gone from the file and the code. The look is one for both callers.
- Tests over made-up records: `mw_rpg_bevy/src/chargen_aside_tests.rs`. Pictures looked at: every `creation *` row at rest, some of them long, 1280x720, text 150, pad. One finding: a text 1 px wider than its column at 2560x1440 (`creation window lists`).

Nobody has seen slice 3 in the game (no data here): the real questions, their length, the real words of the buttons (`sClassChoiceMenu1` and `3`).
- While a way is open the body is not shown; coming back builds it again.
- The questions say "3 of 10", and Back goes back a single one, the focus on the answer it had (2026-12-24). Left as it was: leaving from the eighth takes eight times Back, and from
  the result one cannot go back into the tenth question.

For `menu`: a focus mark drawn as a gradient needs a resting value that draws nothing (`background-image: linear-gradient(transparent, transparent)`): without one, or with `initial`, bevy_flair
does not take the mark away and the bar can stay on rows the focus has left. `creation.css` has it for its rows; the shared `.sf-row` and `.sf-framed` could have it for all. A picked row in focus has the bar but not
the accent on its words.
For `menu`: `kit::row` gives its label `min_width: 0`, and with words that may break anywhere it then stands letter under letter (this screen; `compose` in `pictures.md` looks the same). Here the label takes
`flex_grow: 1` and `flex_basis: 0`; the kit could do that for all.
For CHANGELOG: "Character creation is a full screen: one question at a time, the character large in the middle and turning, pictures of classes and birthsigns, your answers in the line of steps. The ten questions and a class of your own are reached from the class step."
For `docs/bugs.md`: nothing.

**In `claude/ui` since 2026-12-25 05:25 (Bangkok), all three slices.** Green on the merged tree: `sf_ui_screens -- chargen sizes idle legend list` 111, `sf_rpg chargen` 15, `mw_rpg_bevy chargen` 54, clippy
of the three crates; no finding in the pictures. No CI run (lane `menu` starts it). The playtests over the game's own data were not run.

**2026-12-24, later: keys and pad reach the two class buttons without losing the pick.** They stand where they stood, under the list. Arriving on one puts back the pick the walk set
off from (spec: "Other ways to a pick"); "Go on" and "Begin" below them keep it, too.
Tried and not taken: the two as the first rows. The way up passes classes as the way down does, so the rule is needed either way; kept in sight over the list they leave less than one row of it at
1280x720 with text and interface at 150 %, and inside the list they are out of sight when it opens on a pick far down. Left and right change the step everywhere; a key is the owner's call.
Known limit: who comes down to a class and goes on down within `ui.chargen.stay_s` (1 s, a guess) gets the class from before; standing still or turning round counts as choosing.

**2026-12-25: the last three points.** The questions say which of how many and go back one (spec: "The windows as full screens"); a held key builds no body for each entry passed
(spec: "The figure"); `cargo test -p bevyrrowind --test made_up_install` is green over both: the game itself, over made-up data, from New Game through "Begin" twice to a save and Continue,
and a quest. Nothing in creation had to be repaired for it.
For CHANGELOG, too: "The questions say which of ten they are, and Back returns to the one before."

**The chosen class cut in half at the lower edge of its list (trial build 3): repaired.** The list was scrolled to the pick once; when the note, the buttons or the text under it then took more room, it
got shorter over the row. The picked row now comes into sight whole each time the list has another height, also after a look at another way (the list is made anew there). Test: `the_pick_stays_whole_when_the_list_gets_shorter`.
Not seen in the game. The lists of `show: windows` have no such repair.

**All of it is in `claude/ui` since 2026-12-25 08:00 (Bangkok), ae91bbeca.** Green on that merge: `sf_ui_screens` whole (428), `mw_rpg_bevy chargen` (60). One merge earlier also `mw_boot_bevy ui_theme` (36),
clippy of `sf_ui_screens` and `mw_rpg_bevy`, content and tunables censuses. Next: only faults the trial builds name.

Open, for others:
- Not this lane's file: `bevyrrowind/docs/specs/chargen-classic.md` (row 3 "Ten questions", "a question has a Back ... to the class menu, which forgets the answers") is out of date:
  Back opens the question before, and only in the first leaves.

**2026-12-25, 09:10: a list with long names no longer ends in half a line** (`creation options`, from the pictures). The groups of facts beside each other counted as one tall line, which may be cut; now their
lines count (`scroll_mark.rs` `gives_its_lines`, `whole`), for every list of the kit. Found on the way, older: a list sent far past its end showed nothing for up to 20 frames and came back a screen a
frame; now in one step. `a_list_at_rest_shows_whole_lines_only` runs with long names too. `creation window lists` is off `KNOWN` already.
Ran: all of `sf_ui_screens` (432) before the last merge of `claude/ui`, its `sizes chargen scroll_mark idle` (68) and clippy after it, both censuses. `mw_boot_bevy ui_theme`: 32 pass, 4 fail
(`morrowind_windows`, `quiet_windows`, both `_on_the_smallest`), all four name `compose` (lane `climb`, known), nothing of creation. Pictures of all `creation` rows: one finding left, `creation window question`,
long text, which is meant. In `claude/ui` with this. Next: only faults the trial builds name.

**No figure at Race about a second after opening (trial 5dba9ef0a): late, not missing, by the code; not seen running.** Race is the first step, and nothing in its way is its own: the same `dress` and `stage`
(`mw_rpg_bevy/src/chargen_figure.rs`), and the same shot as Class and Review (`inv.framing` `chargen_body`; only head and hair have another). The first body is asked for at once (`body_rest_s` waits only for later ones), but
it must be loaded and its first picture drawn whole; the steps opened after it use that body. Nothing changed. Should it still be empty after five seconds, that is a fault: then the log's "chargen: no figure".
