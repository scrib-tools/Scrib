# Character creation as in the original: build plan

Status: **piece 1 (the walk and the plain windows) built 2026-12-23**, headless only, off: `show: tabs` in `base/records/chargen.ron` is the default; nobody has
seen it. Its review's repairs are in (2026-12-24, "Repairs" under piece 1). **Piece 2 (make a class) is built (2026-12-24)**, headless only
and off like the rest. **Piece 3 (ten questions) is built (2026-12-24)**, headless only and off too: the class window is a menu of three ways. Order: `origin/claude/orders:docs/briefs/lanes/menu.md`, "New row (2026-12-23, 22:35)". Framework spec:
`superfargoth/docs/specs/character-creation.md`. READY and green by 2026-12-24 13:00 UTC, else version 1 ships today's tabs.

Source: OpenMW @ `00c983a732bc910914db6693f82f9d4a0664ba89` (master, 2026-12-23), GPL-3.0. `cc` = `apps/openmw/mwgui/charactercreation.cpp`;
`race`, `class`, `birth`, `review`, `textinput` = the `.cpp` beside it; layouts in `files/data/mygui/`; `mech` =
`apps/openmw/mwmechanics/mechanicsmanagerimp.cpp`. Ported code cites file and commit in its module docs and gets a line in
`superfargoth/THIRD_PARTY_NOTICES.md`. The pad branches of OpenMW were skipped; ours come from our router.

**Correction to the order:** the ten questions are not game settings. OpenMW reads `Question_<n>_*` from its fallback map (cc:68-79), filled
from the player's `Morrowind.ini`, sections `[Question 1]`.. with `Question`, `AnswerOne`, `AnswerTwo`, `AnswerThree` (`apps/mwiniimporter/importer.cpp:92-101`).

## 1. What the original does

### Order and going back (cc)

Name, Race, Class (a menu of ways), Birthsign, Review. One number, the stage reached, decides what follows
(`charactercreation.hpp` `CSE`: NotStarted < Name < Race < Class < BirthSign < ReviewBack < ReviewNext).

| Event | Then |
|---|---|
| A window opens | the stage rises to at least "the window before is done" (cc:191, 202, 215, 228, 244, 256, 299); never falls |
| Done in window X (cc:717-732) | stage is ReviewNext: Review. Stage >= X: the next window. Else: stage = X, and it just closes (a script opens the next) |
| Back: Race / Birth / a way to a class / the class menu | Name (cc:437) / class menu (cc:470) / class menu (cc:377, 519, 700) / Race (cc:402) |
| Review: Back | stage = ReviewBack, Birthsign opens (cc:321); from there Done goes on to Review |
| Review: Name, Race, Class or Sign button | stage = ReviewNext, that window opens (cc:330); Done in it returns to Review |
| Review: OK | closes, creation is over (cc:315) |

- **Back keeps the pick**: every Back applies it like OK (cc:377, 437, 470, 700; for the made class OpenMW adds this itself, cc:521).
- OK reads `sNext` when the stage is already past the window, else `sOK` (cc:177, 186, 210, 223, 242). Back is always shown.
- Name has no Back (`openmw_text_input.layout`). A list window's double click or Enter is OK (race:317, class:230, birth:134).
- Every pick rebuilds the player at once (mech:403-471 to `buildPlayer`, mech:111).

### Windows

All are centred modal windows; sizes are the layouts', in px. Texts in `code` are game settings of the player's data.

- **Name** (320 x 97): label `sName`, field, OK. Starts with the name so far, focus in the field. Empty: message `sNotifyMessage37`, stays
  (textinput:61). No suggestion button.
- **Race** (640 x 433; race): left `sRaceMenu1`, the picture, a slider that turns it; `sRaceMenu2` sex, `sRaceMenu3` face, `sRaceMenu4` hair,
  each with an arrow either side, wrapping. Middle `sRaceMenu5`, the playable races by name (:380-404), and `sRaceMenu7` the race's powers.
  Right `sBonusSkillTitle`, skill and bonus (:407). No description in this window.
  - Turning: slider 0..1000, page and wheel 50, angle = (pos / 999 - 0.5) x 2 pi; opens at 600 (:57-62, 189, 251).
  - Opens on the player's own race, sex, face, hair (:170-185). Race or sex changed: face and hair go to the first (:347). Parts: skin,
    playable, that race and sex, not first person (:325).
  - OK without a selected race does nothing (:228).
- **Class menu** (info box; class:508): four buttons, `sClassChoiceMenu1` (questions), `sClassChoiceMenu2` (list), `sClassChoiceMenu3`
  (make), `sBack`; order from cc:391-404.
- **Ten questions** (cc:528-686): the question and three buttons, in one of six random orders, new each time (cc:82). AnswerOne counts for
  Combat, Two for Magic, Three for Stealth. The voice `vo/misc/chargen qa<n>.wav` plays, cut off by the answer. No Back; entering again
  starts at the first with zero tallies (cc:248).
- **Result** by tallies c, m, s (cc:554-648), first row that fits:

  | | |
  |---|---|
  | c > 7 / m > 7 / s > 7 | Warrior / Mage / Thief |
  | c = 4 | Rogue |
  | c = 5 | s = 3 Scout, else Archer |
  | c = 6 | s = 1 Barbarian, s = 3 Crusader, else Knight |
  | c = 7 | Warrior |
  | m = 4 / m = 5 / m = 7 | Spellsword / Witchhunter / Mage |
  | m = 6 | c = 2 Sorcerer, c = 3 Healer, else Battlemage |
  | s = 3 | m = 3 Bard (cannot happen), else Warrior |
  | s = 5 | m = 3 Monk, else Pilgrim |
  | s = 6 | m = 1 Agent, m = 3 Assassin, else Acrobat |
  | s = 7 / else | Thief / Warrior |

  The result window (289 x 256): picture, `sMessageQuestionAnswer1`, class name, buttons `sMessageQuestionAnswer3` (Back) and
  `sMessageQuestionAnswer2` (OK) (class:41-56). Both take the class; Back returns to the class menu (cc:700).
- **Class list** (491 x 316; class:119-326): playable classes by name, **without player-made ones** (:265); picture
  `textures/levelup/<class id>.dds`, else `warrior.dds` (:1194); `sChooseClassMenu1` specialization, `sChooseClassMenu2` two attributes,
  `sChooseClassMenu3` five major, `sChooseClassMenu4` five minor. Opens on the player's class.
- **Make a class** (498 x 198; class:525-848): name field (`sCustomClassName` stands in it), the same four groups as buttons,
  `sCreateClassMenu1` (description), Back, OK. OK with an empty name does nothing (:840).
  - Starts as: Combat; Strength, Agility; major Block, Armorer, Medium Armor, Heavy Armor, Blunt Weapon; minor Long Blade, Axe, Spear,
    Athletics, Enchant (:596-611).
  - A button opens a small window: 3 specializations (`sSpecializationMenu1`), 8 attributes (`sAttributesMenu1`), 27 skills in three
    columns by specialization (`sSkillsMenu1`), each with Cancel. A value already used elsewhere **swaps**: the other field gets this
    one's old value (:775, :803). Major and minor count as one set of ten. So there are never duplicates.
  - The description is free text (244 x 248, button `sInputMenu1`). The window keeps its fields when one comes back (cc:507).
  - Result: a playable class record without services (cc:478-505).
- **Birthsign** (527 x 378; birth): all signs by name, picture; below, by kind and only when there are any: abilities (`sBirthsignmenu1`),
  powers (`sPowers`), spells (`sBirthsignmenu2`), each with its effects (:195-270; :270 on not read). Opens on the player's sign, else the first.
- **Review** (541 x 428; review): four buttons (`sName`, `sRace`, `sClass`, `sBirthSign`) with the pick beside each; health, magicka,
  fatigue; eight attributes; a scrolling column: major, minor, misc skills with values, then abilities, powers, spells
  (skill-given, race's, sign's, no doubles; :404-492). Back, OK.

### Numbers (`buildPlayer`, mech:111-236)

Race: its attributes by sex, each skill 5 + bonus. Class: 2 attributes +10, minor +10, major +25, all skills of the specialization +5.
Health = floor((Strength + Endurance) / 2) (`npcstats.cpp:248`). Spells: race, sign, then those the skills are enough for.
**Ours is already this**: `mw_stats::chargen_ops` (`mw_stats/src/init.rs:321`), `MwStats::player_spells` (`mw_rpg_bevy/src/stats.rs:103`).

## 2. Our design

Rule: the flow, picks, tallies and swapping are framework words with made-up tests; texts, tables and order are the record's; only
providers and the record of a made class are Morrowind's code.

### In the record file (`base/records/chargen.ron`)

`steps`, `skip`, `grants` stay as they are. New, both optional: `show` (`tabs` default, or `windows`) and `windows`, a list in order:

```ron
show: tabs,   // `windows`: one window after another, with Back
windows: [
  (id: "name", steps: ["name"]),
  (id: "race", steps: ["race", "sex", "head", "hair"], layout: portrait),
  (id: "class", steps: ["class"], ways: [
      (title: Host("sClassChoiceMenu1"), way: questionnaire("class_questions")),
      (title: Host("sClassChoiceMenu2"), way: pick),
      (title: Host("sClassChoiceMenu3"), way: build("class_form")),
  ]),
  (id: "birthsign", steps: ["birthsign"]),
  (id: "review", steps: ["review"]),
],
```

Changing the order is moving one line; going back to the tabs is `show: tabs`. The tabs keep their own order (name last) and never see
`windows`. The ways hang on the window, not on the step, so the `class` step stays `pick_one` for the tabs. Switching the shipped
default is the owner's, after the sitting on the 25th; until then a dev run opens it by console: `chargen screen windows`.

### Framework (`sf_rpg/src/chargen.rs`, new `chargen/{walk,questions,build}.rs`; no game, no words)

| Word | What |
|---|---|
| `ChargenWalk` | the stage machine as pure state: `open`, `done`, `back`, `reopen(window)`, `label` (Ok / Next), returning Open(window), Close or Finished. `chained: true` starts with every stage reached (New Game), `false` as a script does it. Ported from cc |
| `questionnaire` (record `sf.chargen.questionnaire`) | questions from a host provider or in the file, a word per answer, shuffled or not, `result`: rows of conditions on tallies, first fit. The table of section 1 is rows in our file |
| `build` (record `sf.chargen.form`) | fields: `text`, `one_of(source)`, `distinct(source, count)`; fields in the same `set` swap instead of repeating. A result is a map field to values, handed to the host |

Picks stay one `ChargenChoices`; Back keeps them. A made thing's pick is a reserved id and its form values lie beside it in the draft.

### Screen (`sf_ui_screens`, new `chargen_windows.rs`)

Centred windows in the theme, sizes from the layouts times the text scale, bodies by kind: text, list with side panels, portrait, buttons,
form with its sub-window, review with buttons. Model in, events out, as `chargen_screen.rs`; same widgets, figure column and `KeyedChildren`.
**How they are shown:** one window at a time, not full screen. From New Game over the plain dark menu backdrop, since no world is loaded; in
slice 2 over the ship, the game paused. "Full screen or in the world" is the owner's older rule; "exactly as in the original" is their newer word for this screen.

### Adapter (`mw_rpg_bevy`)

- **Texts** from game settings with `gmst_text` (`dialogue/persuasion.rs:69`, move it to a shared place), never Fluent copies of them.
- **Questions** from the ini (`MorrowindIni::get`, `mw_install/src/ini.rs:57`; passed in by the app as `main_menu.rs:299` does for movies).
  No ini or a missing question: that way is not offered, one warning. (decided by the agents: OpenMW would show empty boxes)
- **The made class is a `CLAS` record made in play**: `created::get_or_create(world, "CLAS", "class", &class)` (`mw_rpg_bevy/src/created.rs:108`), saved
  in `sf/records`, which loads before everything else. `PlayerIdentity.class` holds its id. So **no new save version**. Readers then work
  unchanged: dialogue name (`mw_rpg/src/filter.rs:81`), sheet (`character_sheet.rs:139`); skill gain reads the major/minor counters in the
  stat sheet (`class_ops`, `init.rs:189`).
  - **Gap 1:** `MwStats.db` (`stats.rs:65`) is its own `Arc` and `created::show` does not replace it, so `validate` and `player_ops` would not find
    the class: today the player would silently become the `player` record's. `show` must set it.
  - **Gap 2:** New Game applies the baseline first, which empties the made records (`main_menu.rs` `start_new_game`). So `ChargenConfirmed` carries the
    class value and the record is made after the baseline, before `apply_identity`.
  - **Gap 3:** the preview needs the class before it exists: a scratch `MwStats` over `RecordDb::over(db)`.
- **Not in the list:** made classes, by `CreatedRecords::overlay`.

## 3. Slice 1 in pieces

Each is one commit, green, with the tabs untouched and default. Sizes are the plan's guess.

1. **The walk and the plain windows (built).** As built: `sf_rpg/src/chargen/walk.rs`, `sf_ui_screens/src/chargen_windows.rs`, `mw_rpg_bevy/src/chargen_windows.rs`
   over the same `ChargenHost` as the tabs. Differs from the plan above: a window's step is `(id, title, blank)`, so the labels over a list are the file's too; a
   window has `size` and `missing`; the root is an opaque full screen; the review's numbers are the tabs' preview text (piece 5 has its columns); the race's
   lists stand side by side without the picture (piece 4). Seams: `ways` goes on `ChargenWindow`, a new body on `ChargenWindowPart`, Back out of a way
   before `walk.back()` in `chargen_windows.rs` `host`. The plan was: `sf_rpg` `ChargenWalk`, `show`, `windows` (`chargen.rs:16-28` + new file); `chargen_windows.rs` with text, list
   and review bodies; host: `chargen_screen.rs` `open` (:194), `host` (:221), `model` (:281) split into draft and view; `chargen.ron`.
   *Tests:* made-up flow of four windows: every row of the table in section 1, both starts; order changed by the file; `tabs` when `show` is
   missing; `chargen.ron` parses. Host: name, race, class, sign, going back, reopening from the review give the same `PlayerIdentity` as the tabs.
   *Player:* the original's order with Back, Next and review; race with sex, face and hair as plain lists; class from the list.
   *Repairs (2026-12-24):* every event names its window (`ChargenWindowsEvent::window`) and one for a window that is closed is dropped; typing goes out before what
   was pressed, which waits a frame for a letter of its own frame. A press on the field takes the focus. `suggest: true` on a window's step: a button under the
   field puts in a name of that people. **The original has none**; without it a pad alone cannot pass the first window (decided by the agents, the owner to
   confirm; off is the word taken out of the file). Before the race is asked it is a name of the quick start's race and sex. Done in the review with something
   missing opens the window that asks for it, which says what; its Done returns to the review. The buttons' words and the headings over what a pick gives are
   the file's `words`.
2. **Make a class.** `chargen/build.rs`, form body, gaps 1-3. *Tests:* made-up form: swap inside a set, across major and minor, first values,
   empty name refused; adapter: a made class gives the numbers of section 1 by hand calculation for one race and sign, and **survives save and
   load** (`mw_saves_bevy` tests); a second New Game has none left. Save data: tested and reviewed before the look. *Player:* two of three ways.
   *As built so far (2026-12-24):* `sf_rpg/src/chargen/build.rs` (form, values, swap); `ChargenWindow.ways` with `Way::{Pick, Build}` and `Way::problem`;
   `mw_rpg_bevy/src/chargen_made.rs`: the class is the pick `draft:class` until the character is taken, `with_class` is the stats with it for the preview (gap 3),
   `become_new` makes the record and then the character, for New Game (after the baseline) and the running game alike (gap 2; `ChargenConfirmed.made`, today always
   none); `created::show` hands the records to `MwStats` (gap 1). Save, load, New Game and an old save are tested. 
   *Windows as built (2026-12-24):* screen: `ChargenWindowPart::Buttons` makes a window "stacked" (text and fields over columns, one scrolling body), `Done` is optional, a
   `long` text has several lines. Host: `mw_rpg_bevy/src/chargen_ways.rs` (menu, form, chooser, description; a way that cannot be gone is left out with a warning).
   Files: the class window's `ways` in `chargen.ron`, the form in `chargen_class.ron`. Made classes are in no list; tabs and review read their name. *Tests:*
   `chargen_ways_tests.rs` (menu to character by directions and confirm, all 8 attributes, 27 skills and health by hand; Back, Cancel, no name; a field more by the
   file), `tests_chargen_windows.rs` (the same screen by keys, mouse and pad). *Other than the original:* OK without a name says what is missing, Back without one takes no class;
   the menu has a Done, under the class's name, while the pick is a class of their own (else who came with one could not keep it), and Back from a way keeps that class, only OK takes another (decided by the agents, the owner to
   confirm); skills in the chooser stand by name; Escape closes the description and keeps it; no tooltips (piece 5). *Not checked:* the texts of `sCancel`, `sCreateClassMenu1`,
   `sInputMenu1`, `sAttributesMenu1`, `sSkillsMenu1`, `sSpecializationMenu1` in real data (one that is missing shows its own name or our word), and any look.
3. **Ten questions.** `chargen/questions.rs`, table rows, ini provider, buttons body, result window. *Tests:* made-up two-question
   record; all 66 tallies against a test-only port of cc:554-648; a fixed seed's order; no ini: way missing. *Player:* all three ways.
   *As built (2026-12-24):* `Way::Questionnaire(<record>)`; the record and the original's results are `base/records/chargen_questions.ron`; the player's questions are
   `IniQuestions` (`mw_rpg_bevy/src/chargen_questions.rs`), read by the app and handed over in `ExteriorOptions::questions`; questions and result are views of
   `chargen_ways.rs`, the way's `size` is the result's. A new order of the answers each time it is entered (the clock's seed). No ini, or a question that is not
   whole: the way is not in the menu, one warning each time the windows open. *Tests:* `chargen_questions_tests.rs`. *Other than the original:* **a question has a
   Back** (button, Escape, a pad's B) to the class menu, which forgets the answers and takes nothing: there one must answer all ten, and nobody should be locked in
   (decided by the agents, the owner to confirm); a class that the player's data lacks is said in the menu and not taken (there it is taken unchecked); no picture and no
   voice yet (piece 5; the voice's name is already in `Question::voice`). *Not checked:* real questions and the texts of `sClassChoiceMenu1`,
   `sMessageQuestionAnswer1`-`3` in real data, and any look.
4. **Race window as it was (built).** *As built (2026-12-24):* a window's `layout: portrait(title, turned, under)` and a step's `stepper: true` (any window, any
   list) in `chargen.ron`; screen `sf_ui_screens/src/chargen_figure.rs` (picture, slider, stepper line), `ChargenWindowPart::{Stepper, Lines}`; numbers `sf_ui/src/turn.rs`,
   `ui.turn.page` and `ui.turn.stick`. The screen keeps the slider's place (`ChargenWindowsScreen::turned`), `mw_rpg_bevy/src/chargen_figure.rs` turns the body, not the
   root (camera and lights go with the root), and has a figure only while the open window shows one. Shot: `inv.framing` slot `chargen_window_race`. A pick of another race
   or sex: `ChargenHost::pick_anew`; the tabs keep a part that fits. *Focus:* it begins in the races; left leads to the slider, down through the lines, up from the slider back.
   *Other than the original:* the line says the pick too ("Male", a number); no tilt of 6 degrees; our own shot and light of the head; a pad has no buttons of its own for sex,
   face and hair; the skills are text without tooltips. *Not checked:* the figure's camera and light while it turns (only the body's yaw is tested), real data, any look.
5. **Pictures, sound, small texts.** Class and sign pictures, question voice, effect lines under a sign, tooltips, the review's columns in full.
   *Tests:* picture path and fallback, review groups for one character.

**Same numbers as OpenMW** (with 1): one race of each sex, one class, one sign, expected values written out by section 1's rules, over
the synthetic records of `mw_stats/src/tests.rs`; the real-data one goes beside `mw_stats/tests/real_install.rs`, run on the laptop.

**By the deadline (about 21 hours from this plan, one builder, CI and one review inside it):** 1 and 2 can be READY. 3 likely, since it is mostly pure
code. 4 is doubtful: the turning figure touches rendering and nobody has seen that figure yet. 5 not. So "exactly as in the original" is **not** complete
by then: version 1 ships the tabs, and 1-3 merge switched off, to be seen on the 25th.

## 4. Slice 2: the opening by the original's scripts

What exists: a native interpreter (`mw_script`), local and global scripts ticking in the game (`mw_rpg_bevy/src/dialogue/{local,global}_scripts.rs`), saved.
**The names parse; that is all.** `functions.txt:106-117` marks `Enable*Menu` and the control switches `live`, but that is the old Luau plan: the interpreter's
own list (`mw_script/src/interp.rs` `Builtin::ALL`, :104, with `StatFn` and `AiFn`) has none of them, so a call does nothing and reads 0.

| Missing | OpenMW | Needs |
|---|---|---|
| `EnableNameMenu`, `EnableRaceMenu`, `EnableClassMenu`, `EnableBirthMenu`, `EnableStatReviewMenu` | `guiextensions.cpp:215-219`, words `extensions0.cpp:187-191` | `OpenChargen { window }`, `ChargenWalk` with `chained: false`, each Done applied to the living player |
| `EnableInventoryMenu`, `EnableMagicMenu`, `EnableMapMenu`, `EnableStatsMenu`, `EnableRest` | `guiextensions.cpp:222-227` | windows and rest locked until allowed, saved |
| `EnableLevelUpMenu` | `guiextensions.cpp:220` | opens ours |
| `Disable` / `Enable` + `PlayerControls`, `PlayerLooking`, `PlayerJumping`, `PlayerFighting`, `PlayerMagic`, `PlayerViewSwitch`, `VanityMode`; `GetPlayer*Disabled` | `controlextensions.cpp:26, 44` | one saved set of switches read by the input layer |
| `GetButtonPressed` | `guiextensions.cpp:79` | message box answers handed back to the script |
| `FadeIn`, `FadeOut`, `ChangeWeather`, `PlayBink`, `GetRace` | `extensions0.cpp:245, 342, 263, 484` | fade screen; weather override exists in the save, the verb not |
| `PositionCell`, `Lock`, `Unlock`, `PlayGroup`, `LoopGroup`, `GetPCSneaking` and the like | not read | named in `functions.txt`, not in the interpreter either |

`chargenstate` is only ever written -1 (`skip_chargen`, `mw_rpg_bevy/src/dialogue.rs:897`). A real start sets 1 (`worldimp.cpp:324`); saving and resting wait for
-1 (`statemanagerimp.cpp:400`, `windowmanagerimp.cpp:1830`). A made-up half player (race yes, class not yet) fits `chargen_ops` (both optional) but not `PlayerIdentity`.

**Order:** (a) On the laptop, over the real scripts: list every unbound call of the chargen scripts with `first_unbound` / the coverage report. The scripts are
not in this checkout and were **not read**; the table above is what the order names plus the families around it, and (a) corrects it. (b) Control switches and
menu locks, saved. (c) The five menus, one window each. (d) Button answers, fade, moving the player, locks, animations that (a) shows. (e) New Game without `skip_chargen`:
`chargenstate` 1, start on the ship (start cell: not read), start grants off (`give_start` gives a weapon the original does not). (f) A headless run from the ship to the papers.

## 5. Risks and open points

1. **A made class that does not load** turns the player into the `player` record without a word on screen (`stats.rs` `player_ops`). Gap 1 is the
   cause to close first, with the save test.
2. **Two screens for one flow.** The host's draft must be shared; a copy would drift. Piece 1 splits it before adding anything.
3. **Slice 2's true size is unknown** until (a). Every missing verb on the ship can stop the player for good, so the way without scripts stays.
4. Another agent builds in this checkout: `main_menu.rs` and `sf_ui_screens/src/lib.rs` are the likely collisions.
5. Texts and pictures exist only with the player's data: CI sees made-up ones, the laptop the real ones.
6. Open for the owner: do the windows replace the tabs as default, once seen? Do New Game's start weapon and suggested names stay with them (the original has
   neither)? Until answered: weapon stays, and the windows offer a name too (`suggest`, one word in the file).
7. Not read: `widgets.cpp` in detail, `autocalcspell.cpp`, tooltips, what Escape does in these windows, `controlswitch.cpp`, our figure's camera, whether `Class`
   survives `get_or_create`'s store-and-read-back (piece 2's first test).
