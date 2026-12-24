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
does; the class's picture (`textures/levelup/<class id>.dds`) at its own size, never enlarged; a class without one shows none.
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
**Rest and wait: built** (`S/rest_screen.rs`, `R/rest.rs`; tests `S/tests_rest.rs`, `R/rest_tests.rs`). 
**Level up: built** (`S/level_up_screen.rs`, `R/level_up.rs`; tests `S/tests_level_up.rs`, `R/level_up_tests.rs`). `class_picture` takes the files of the creation's class step, without its stand-in.
The bars of all three screens have the text's colour (`person.css`; `.sf-sheet` is covered already). **Character: nothing built, next.** Not run since rest and level up changed: the tests of
`mw_exterior_bevy` (`pause_menu`, `long_life_tests`, `touch_lab_tests`) and `sf_sample`. The three screens have no line in the CHANGELOG yet.

Worked out for the character sheet, not built:
- Only `R/character_sheet.rs` and `sf_sample/src/list.rs` still open a `SheetScreen` (`magic_window_tests.rs` spawns one too).
- `S/sheet_screen.rs`: `full_screen`, `about` in the head; in the body a holder with `flex_grow` = `SHARES[0]` x columns, then `kit::list` with `SHARES[1]` for `write_detail`
  (notes = the lines of `detail`). Rows by `kit::row`; take the mark of `build_rows` in `level_up_screen.rs` (the old line at the left edge would lie under the focus bar). Keep the classes `sf-sheet-row`, `chosen`,
  `muted`, add `selected`. The theme colours `.sf-row-value`, so better and worse need classes on the value and rules in `person.css` (`--quiet-better`, `--quiet-worse`), and a sign in the words.
- `R/character_sheet.rs`: words by `level_up::about` (all `stat-<key>-about` exist, condition too), a skill's from its `Skill` record (`skill_id` = its place in `idx.skills`,
  `data.governing_attribute` = the place in `idx.attributes`); `StatRules` and `LevelUpState` into `refresh`; a system after `ScreenSystems::Input` turns `SheetRowChosen` of the Level row into `LevelUpAsk(OfferTrigger::Menu)`.
- `B/records/character_sheet.ron`: `misc` to column 1, order 20.

For whoever builds them:
- Copy the shape of `S/rest_screen.rs`: texts empty at spawn, all written by `set_label` / `relabel` in the sync, `Node` changes on kit parts by `entry::<Node>().and_modify`.
- Descriptions of attributes and of the condition: OpenMW `4e718b5` does not name their GMSTs in `components/esm3/loadgmst.cpp` or `openmw_stats_window.layout`. Not verified, so
  write our own words as Fluent keys `stat-<key>-about`. Skills have `Skill::description` in the content.
- `S/tests_legend.rs` `STOCK` opens "level up" and "sheet" with one thing to focus; `tests_pad.rs` names them as "moves nothing here".
- The clip lists to empty: `sheet` in `S/tests_sizes.rs` and `mw_boot_bevy/src/ui_theme_sizes_tests.rs`.
- `kit::row` gives its words the row's width by itself now; `findings.tsv` does not see letter under letter, so look at the picture.
- Pictures of rest and level up drawn after the change: words whole, nothing over another, `findings.tsv` empty. Not seen in the running game.
