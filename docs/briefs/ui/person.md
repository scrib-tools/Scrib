# `person` (lane `people`): character sheet, level up, rest and wait

Paths: `S` = `superfargoth/crates/sf_ui_screens/src`, `R` = `bevyrrowind/crates/mw_rpg_bevy/src`, `B` = `bevyrrowind/base`.

| Screen | Drawn by | Filled by | Demo row (`S/demo/sizes.rs`), tests |
|---|---|---|---|
| Character | `S/sheet_screen.rs` (still shared with repair and recharging of `magic`, and `sf_sample/src/list.rs`) | `R/character_sheet.rs`, sections `B/records/character_sheet.ron` | "sheet"; `S/tests_sheet.rs`, `R/character_sheet_tests.rs` |
| Level up | `S/level_up_screen.rs` | `R/level_up.rs` | "level up"; in the file, `R/level_up_tests.rs`, `R/dialogue/closed_windows_tests.rs` |
| Rest and wait | `S/rest_screen.rs` | `R/rest.rs` | "rest"; in the file, `R/rest_tests.rs`, `closed_windows_tests.rs` |

## What is wrong (read in the code, not yet seen in a picture)
**All three:** none is on the shared grid (`S/kit.rs`); gaps, sizes and rows are their own.

**Character**
- Nothing says what an attribute or a skill does, though the game has the words (attributes: game settings; skills: `Skill::description`).
- What is chosen is one run of text at the bottom, far from the row, cut in long words (`KNOWN`, `sf-sheet-detail`).
- When a level is ready, the sheet does not say so and offers no way to it. What the next level would give is not shown.

**Level up**
- A window of 380 px floating over the game. A row is one string ("Strength   40 → 45   ×5"), so no column lines up.
- What is picked is told by colour alone. Nothing says what an attribute does while one has to choose it. No picture of the class.
- Long words at 150 % leave the list less than a line (`KNOWN_SMALLEST`, `RESIZED`).

**Rest and wait**
- **With the mouse the hours cannot be changed at all:** only left and right on keys or pad step them, and nothing says so.
- It does not say when one would wake. "It is 14:00" also stands there at 14:50 (`R/rest.rs` `model` cuts the minutes off).
- A window of 340 px floating over the game.

## Other games
The sites tried (en.uesp.net, allthings.how, beebom.com, dotesports.com) are blocked in this session. Search summaries are no source, so nothing here rests on another game.

## The design (all on `kit::full_screen`, rules in `superfargoth/docs/specs/ui-style.md`)
**Character.** Title: the name; beside it, small: race, class, birth sign. Columns of `kit::row` at the left, what is chosen at the right (`list_screen.rs` `write_detail`).
- `SheetRow` gains `over: String` and `blocks: Vec<DetailBlock>`; `detail` stays a `String` (its lines become the notes), so the other users of the screen need no change.
- Two columns in the records, not three: condition and attributes; all skills (major, minor, others). With a third the names break at 1280x720.
- At the right: what it does; a line with a bar towards the next point; "Without effects" when effects change it; for a skill the attribute that governs it.
- Level row: skill increases towards the next level with a bar, then what each attribute would gain (`LevelingModel::offer`). While `LevelUpState::menu_entry` holds, the
  row has a key, and choosing it writes `LevelUpAsk(OfferTrigger::Menu)`.

**Level up.** Title "Level 5"; beside it, small: how many are left to choose. Left: a `kit::row` per attribute, name and "40 → 45"; a picked one has the class `selected`
and a mark at its start. Under the list, never scrolled away: Confirm (`spawn_framed_button`). Right, for the focused row (the mouse focuses too): what the attribute
does; the class's picture (`textures/levelup/<class id>.dds`) at most twice its own size; a class without one shows none.
- `LevelUpRow { name, value, detail: ListDetail, pickable }` in place of `text`; `LevelUpScreenModel::picture: Option<String>`.

**Rest and wait.** Title "Rest or wait"; beside it "It is 14:50". One column of reading width: the note; the hours ("8 hours, until 22:50") over a slider with a button
for less and one for more; then the rows Rest and Wait. Left and right still step the hours from any entry.
- No Cancel row: going back is a key. Refused: the reason and OK.
- The slider is `bevy_ui_widgets::Slider`, as in `S/options.rs` (`on_options_slider`); its value is written back by the observer at once.

## Definition of done
Mouse, keys and pad do the same. `sheet` and `level up` leave every `KNOWN` list (`S/tests_sizes.rs`, `mw_boot_bevy/src/ui_theme_sizes_tests.rs`), with nothing new in
them; `tests_idle.rs` holds. Words in `B/l10n/en/bevyrrowind.ftl`, which skill or attribute has which words from the content, no list of names in Rust.
The wiki page `docs/wiki/engine/ui-and-menus.md` and `rest.md` say what is there now. Pictures drawn (`docs/briefs/ui/pictures.md`) and `findings.tsv` clean.

## State
**All three screens are built.** Rest and wait: `S/rest_screen.rs`, `R/rest.rs` (tests `S/tests_rest.rs`, `R/rest_tests.rs`). Level up: `S/level_up_screen.rs`, `R/level_up.rs`
(`S/tests_level_up.rs`, `R/level_up_tests.rs`). Character: `S/sheet_screen.rs`, `R/character_sheet.rs`, `B/records/character_sheet.ron` (`S/tests_sheet.rs`, `R/character_sheet_tests.rs`).
Their style is `B/ui/themes/quiet/person.css`; `sheet` and `level up` are in no known-fault list any more.

**Character, as built:** condition and attributes in the first column, all skills in the second. A value effects have changed says by how much ("45 (+5)") and has the class
`better` or `worse`. At the right: what it does, the way to the next point, the value without effects, a skill's governing attribute. The Level row lists what each attribute
would gain now; when a level is ready and the menu may offer it, choosing the row opens the level-up over the sheet, and after it the sheet is there again.
A pool (health, magicka, fatigue) says in the right side only that effects changed its most, not in its row.

**How to try it:** pause menu, Character; pause menu, Rest or wait. A ready level: the panel action `level_fill` of the sparring level (`mw_exterior_bevy/src/level/sparring_lab.rs`), then Character, the
Level row. Pictures: `docs/briefs/ui/pictures.md`, `--screen sheet`, `rest`, `"level up"`.

**Nobody has seen:** any of the three in the running game, with Morrowind's own words and names; the pictures show the demo's words. The class picture of the level-up is tested with made-up files only.

**Faults the owner's build named, closed:** rest and wait: the hours stand over a slider with a button for less and one for more. "You are ready to advance. Level up from the menu."
goes when the level-up is offered (`R/level_up.rs` `cue`; test `the_word_that_a_level_is_ready_goes_when_the_level_up_is_offered`).
The level-up's picture was the warrior's for a player who made no character (a scene opened without character creation): now none. The class picture is drawn up to
twice its own pixels, as in the character creation (`S/level_up_screen.rs` `PICTURE_MOST`); it was small on 2560x1440.

**In `claude/ui` since 6146ad072 (25 December, 07:24 Bangkok).** Run on the merge before it: this lane's tests, the scroll, legend, idle and clip tests of `sf_ui_screens`, `mw_rpg_bevy`
and `mw_boot_bevy` (192 green, 2 measurements skipped), clippy of `sf_ui_screens` and `mw_rpg_bevy`. After the last two merges (combat, loot) only `cargo check -p mw_rpg_bevy`. The three
screens drawn again: one line in `findings.tsv`, the line of keys moves on hover (`sf-carry-hint`, a shared part). No CI run. The notice and the pictures are not yet seen in the game.

**Looked at again, 25 December, 08:15 Bangkok, on dd72f0db9** (`claude/ui` at 9aa901089 merged in): the three drawn in all ten states, no crash; one line in `findings.tsv`, the same
as before. No test was run on this merge: it holds nothing of this lane that `claude/ui` lacks. Seen: at 1280x720 the last skill in sight is cut in half. Not repaired here: lane `life` has the part for every
list of the kit on `claude/ui-options` (85c847e59).

**Next:**
- The owner looks at the three.
- The skills are longer than a screen of 1080 lines: the mark that says so comes with `claude/ui-kit` (5114e00c1), for every scrolling list; nothing to do here.
- At 150 % text on a small screen the right side of the Level row can be longer than the screen: the wheel and the right stick scroll it, the keyboard does not (as in every screen with `write_detail`).

**Tests run on 24 December, before the last merge:** `mw_exterior_bevy` `pause_menu`, `long_life_tests`, `touch_lab_tests`: 50 green, one red that is not this lane's:
`pause_menu::tests::save_new_load_and_delete_from_the_pause_menu` (`pause_menu.rs:1418`) expects the save's line to start "Day 3 - 18 Last Seed 6 p.m. · ", and the new save screen (27195f26d,
lane `pause`) no longer puts a "·" after it. `sf_sample` `items`, `meters`, `menu`, `death`: 21 green.

Also not this lane's: `mw_boot_bevy` `ui_theme::sizes_tests` `*_small*` (4 tests) are red because "creation window lists", `sf-chargen-option`, is whole now and still stands in `KNOWN` and
`KNOWN_SMALLEST` of `ui_theme_sizes_tests.rs`: its lane (creation) takes it off.

For whoever changes them: texts are empty at spawn and written by `set_label` in the sync; `Node` changes on kit parts by `entry::<Node>().and_modify`. Attributes and the condition have our
own words (`stat-<key>-about`): the content's settings for them are not verified.
