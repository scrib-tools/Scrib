# Character creation

Status: designed 2026-12-22 (decided by the agents overnight, owner to confirm); slices 1 (rules, identity, quick start) and 2 (the screen, New Game) the head and hair steps and the figure built. Research, sources and the
comparison with shipped games: [`../research/character-creation-2026-12-22.md`](../research/character-creation-2026-12-22.md).

## Decision

One full screen, one question at a time, the steps in any order, the character in the middle, a final confirm ("The full screen" below). "Quick start" takes the defaults. Steps and
their options are records, so a game or a mod adds a step ("keepsake", "lifepath") by saving a file. Later, a script opens a single
step by its id: that is Morrowind's census office, with no second system.

Why tabs and not a locked wizard: the choices do not depend on each other, and in Baldur's Gate 3, Cyberpunk and Morrowind the player can go back to earlier choices.

**The name is asked last** (owner 2026-12-23), after the review: the order of the steps is the record file's. Enter in the field goes on to
Confirm. **It is always asked** (2026-12-23): while a required `text` step was never opened, Confirm leads to its tab, the field in focus, instead of finishing; once it was open,
Confirm finishes from any tab. A default there is a proposal, not an answer. Other steps open on their default without this, and the quick start (`skip: true`) asks nothing. The look of the screen is being asked again (sheet in `docs/reviews/`).

## Data (framework records)

- `sf.chargen.flow`: `{ steps: [{ id, title, kind, source, default, required }] }`.
- Step kinds are the Rust verbs: `text`, `pick_one`, `review`. A form (`build`) and a `questionnaire` are ways to a window's pick (`Way`, `sf_rpg/src/chargen.rs`).
- `source`: `Options("<group>")` reads `sf.chargen.option` `{ group, name, text, icon, requires, grants }`; `Host("<name>")` asks the
  game's provider for the same option view, so race, class and birthsign records are projected, never copied.
- `grants` (generic): set or add a stat, raise or tag a skill, learn a source (spell, power, ability), add an item.
- Titles are Fluent ids; names and texts of a content pack's own records are shown as they are.

## Parts

| Part | Where | Knows |
|---|---|---|
| Flow, options, choices (`ChargenChoices`: step id to pick), "what is missing", merge of grants | `sf_rpg` (Bevy-free), beside `level_up.rs` | no game, no UI |
| The screen: line of steps, list, figure, the chosen one with its picture, "go on", Confirm | `sf_ui_screens`, pattern `level_up_screen.rs` (model in, events out, no words) | no rules |
| The host: provider for `race`, `sex`, `head`, `hair`, `class`, `birthsign`; preview; apply | `mw_rpg_bevy`, pattern `level_up.rs` | Morrowind |

**The preview is the result.** Host builds the sheet with the code that starts the game (`new_player`: `chargen_ops`, start spells,
`fresh_sheet`) on a scratch owner and shows its numbers; the confirm uses the same call. No second formula.

## What exists (checked 2026-12-22)

- `mw_stats::chargen_ops(table, gmst, player, Chargen { race, female, class })` (`mw_stats/src/init.rs:321`): attributes, skills, health.
- `MwStats::player_spells(birthsign)` with `skill_spells`: start spells by skill, race powers, birthsign spells.
- `sf_rpg::chargen`: `ChargenFlow` / `ChargenChoices`; the flow `new_game` in `bevyrrowind/base/records/chargen.ron`, whose
  defaults are the quick start (a Dark Elf spellsword under The Lady). Its `grants` (`item`, `best_of` a stat) are what every new
  character starts with (`mw_rpg_bevy/src/chargen.rs` `give_start`, New Game only); Morrowind's flow gives nothing since 2026-12-25 (owner).
  `sf.chargen.option` and its grants: slice 4.
- `new_player` (`mw_rpg_bevy/src/stats.rs`) takes the `PlayerIdentity` (`chargen.rs`), saved with the character;
  `apply_identity` replaces the living player. Without one (older save, no flow): the `player` record.
- The screen: `sf_ui_screens/src/chargen_screen.rs`; its host `mw_rpg_bevy/src/chargen_screen.rs` (providers, option texts, preview
  through `stats::preview`, names suggested from the people of that race and sex). `skip: true` on the flow: no screen.
- New Game: `mw_exterior_bevy/src/main_menu.rs`. Dev runs (`view`, `scene`) skip creation (owner, DECISIONS 2026-10-26).

## Slices

1. **Rules, headless (built).** `ChargenChoices` + a `PlayerIdentity` (name, race, sex, class, birthsign) saved with the character;
   `new_player` takes it; applying it to the living player replaces sheet and book. Tests: a high elf mage under the Apprentice has
   the numbers and spells of OpenMW's rules; an old save without identity loads as today.
2. **The flow and the screen (built).** New Game opens it; dev runs open it by console (`chargen screen`). Option records
   (`sf.chargen.option`) and their grants moved to slice 4: an option that gives nothing is not worth a tab.
3. **Everything that reads who the player is (body, arms, height and dialogue built 2026-12-22; head and hair since the
   steps below)**: dialogue filters (race, class, sex), the avatar's body and head, first-person
   voice and height. Check each against the identity, not the `player` record.
4. Item grants (on the flow, built 2026-12-22) and a synthetic option group (proves another game can use it). Then custom class, single steps by script, the
   questionnaire, appearance: order in the research.

Slice 3 comes before the feature is called done: a creator whose choice nobody notices is broken.

## Windows instead of tabs (built 2026-12-23, headless only, off)

`show: windows` on the flow asks the same steps in one window after another, in the order of its `windows` (`ChargenWindow`: id, title, steps,
what it says when a pick is missing). `ChargenWalk` (`sf_rpg/src/chargen/walk.rs`) is the stage machine: Done, Back, reopened from the review; `chained` for a
new game, `scripted` where a script opens each window. The screen is `sf_ui_screens/src/chargen_windows.rs`. Windows that cannot make a character
(`windows_problem`) are not shown: the tabs are, with a warning. Morrowind's use and what is still to come: `bevyrrowind/docs/specs/chargen-classic.md`.

## Head and hair (built 2026-12-22, headless only)

Two steps of the flow, `Host("head")` and `Host("hair")`: no new step kind, no tab in code.

- **What is offered:** the body parts of the race and sex picked, by OpenMW's rule (`apps/openmw/mwgui/race.cpp` `getBodyParts`
  @ 5ce1fd4: playable skin of that part, race and sex, no first-person part), less vampires' heads. Order: record id, so the same
  mods give the same list. A mod's head is one more by its record alone (`mw_actors::looks`).
- **Names:** the records have none. The player reads "Face 3", "Hair 2" (Fluent); OpenMW's dialogue shows no name either, only
  arrows. A new mod can shift the numbers; the save holds the record. (decided by the agents, owner to confirm)
- **Race or sex changed:** a head or hair that no longer fits becomes the first that does (OpenMW resets both to the first, same
  file, `recountParts`; ours keeps one that still fits). A race without a head for that sex takes another head of its own; one without
  hair is bald and can start (the steps are not `required`).
- **Saved** in `PlayerIdentity` (`PlayerExt` v4). A v3 save has neither: the first of its race, as before. A pick whose mod is gone
  shows the first, warned in the log; the save keeps the pick, so the mod's return brings the head back. (decided by the agents,
  owner to confirm)
- Dialogue has no head or hair filter, so it gets neither.

## The full screen (built 2026-12-24; `show: tabs`)

- **Head:** the open step's question (`question`, a Fluent id; without one the title), under it every step's name with what was answered.
- **Left:** the list, the field or the review's rows; under it, never scrolled away, what is missing, "Go on" (not on the last step) and Confirm (every step).
- **Middle:** the figure, turned by the wheel, a drag (the picture's whole width is once round) and the scroll stick; it goes round without an end.
- **Right:** the chosen one's name, picture, description and facts (words and a value, under small headings). The numbers stand only in the review.
- **Coming onto an option picks it.** Enter or a pad's confirm on it goes on, so does the second click. Up from the buttons leads to the pick. In a review
  the focus opens on "Go on"; a row opens its step.
- **Pictures** are the step's `pictures`: files tried in order, `{id}` the option's record id, `{picture}` the file its record names. Never wider than
  twice the picture's own pixels, in its own shape; none, or one still loading, takes no room.
- **Other ways to a pick** (2026-12-24): a step that is the first of a window with `ways` in the file gets a button for each but `pick`, under its list, in
  the file's words. Keys and pad reach them by going down through the list. Walking there chooses nothing:
  the pick is again the one the walk set off from, which is where the step opened, where the player turned round, came into the list, or stood for `ui.chargen.stay_s`.
  The way opens on the screen below in place of the question; Done comes back with its result (focus on "Go on"), Back always with the old pick (focus on
  the way's button), also from a finished result or form, where `show: windows` takes it as the original does. A form keeps what is in it. What the form
  made stands first in the list: moving through the list picks, so a class that is no line of it would be lost.

## The windows as full screens (built 2026-12-24)

`ChargenWindowsScreen` serves `show: windows` and the ways. A window is a page on the grid of `ui-style.md`: the title is the question of its first step (in a chooser what
the field asks), its lists, answers, form fields and review are `kit::row`s in columns no wider than a reading line, texts stand free, Back and Done at the bottom left. A
window has no size of its own any more: `size` is gone from `chargen.ron`, and a file that still has it is refused as every unknown field is.

A question of a questionnaire says which of how many it is, small under the title (`ChargenWindowsModel::progress`; the count is the data's). Back in it opens the one
before, its answers in the order they had and the focus on the one that was given, which no longer counts (`Asking::back`); in the first one Back leaves the questions,
to the class step or the menu. The result is not a question: Back there leaves too.

## The figure (built 2026-12-22, headless only; nobody has seen it)

A column of the screen shows the body of the picks, in New Game and over a running game (`mw_rpg_bevy/src/chargen_figure.rs`).

- **It needs no world.** Checked in the code: the character content is there from the app's build; building a body, posing it and
  placing it wait for no phase and no fixed tick; `big_space` places what stands outside a world; `sf_stage_bevy` brings its own
  camera and lights. The screen pauses the game clock, so the body animates as an `AnimPreview`, on real time.
- **It is nobody in the game:** a ready recipe (`Character::Recipe`), not a record character, so nothing gives it stats, a voice or
  talk; on no render layer; no physics. It goes with the screen's `ChargenHost`, by an observer; no screen, no cost.
- **When:** the first body at once; another once the picks have stood for `ui.chargen.body_rest_s` (0.15 s, a guess, over the 0.08 s between two steps of a held key).
  Until then the one before stays, so a held key passes a list of peoples, faces or hair without a body for each.
- **Framing** is data: `inv.framing` rows with the slot `chargen_<step id>`, else `chargen` (whole body). Shipped: `head` and `hair`
  frame the head. Their numbers are guesses until seen.
- **Clothes:** the `player` record's own in New Game (what a new game wears), the worn ones over a running game; empty hands.
  Never what fills or hides the head or hair slot (a helmet, a hood): those are being picked. The living body keeps it on.
- **Over a running game** the living body no longer follows the picks, only the figure does: nothing to put back on leaving.
  (decided by the agents, owner to confirm: one picture in both cases, and the living body was mostly behind the window)
- **Not built:** the graph's idle gestures, blinking.

## Tunables

`ui.chargen.stay_s`, `ui.chargen.body_rest_s` (above). Else none: slice 2, screen width and preview layout are layout constants; the flow and defaults are records.
