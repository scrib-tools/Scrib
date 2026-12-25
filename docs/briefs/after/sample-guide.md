# Handoff: `sample-guide` (lane `sample`), 25 December

**For the owner:** open `superfargoth/docs/change-guide.md` and make two of its seven changes, say 1 (jump higher) and 6 (one more person), in a folder of your own. Look for: is it clear where each file goes? Do you see what "See" says?

**Built.** A second page beside the starter guide: change this file, see that. A jump, a creature's strength, a list of loot, words, a new item, one more person, one more lamp. Each change is a file in a mod's folder, so the
sample stays as it is and a deleted file is a change undone. No Rust changed outside the tests.

**One more person needs:** one record file, the words, and a line in the level. For that line the mod must copy the whole level, since a level is a file and not records (`sample.md` "What the engine lacks" 21): two mods that
each add somebody to the same level do not go together. Not solved here.

**Tests:** `sf_sample/tests/it/changes.rs` takes the files out of the page, makes each change and looks for what the page promises; also all seven together, and the page's three mistakes with the messages it shows. Linux, no graphics card, 19:55, on a merge with `claude/after`: all of
`sf_sample`, 203 passed, 2 ignored; after one more merge the page's tests, the starter guide's, clippy with `--all-targets`, the censuses and the wiki references. Not run: hakari, deny, CI, the game's own tests (nothing of the game changed).

**Not known:** nobody has read the page and done it in a window. The colours and places it names ("the tall dark box to the right") are from the level's file.

## For the laptop
Nothing.

## Next
`engine-look` (`NEXT.md`), not begun, on purpose: too late for a move that only pictures of the game can prove. What a look at the files gave:
- `quiet` is 14 sheets, `based_on: "morrowind"`. It only takes that sheet's pictures off; layout, sizes and fonts come from the 844 lines of `bevyrrowind/base/ui/morrowind/theme.css`. Without it the sample would get colours and no
  layout. So first split that sheet: layout and sizes to the engine, pictures and Morrowind's colours stay. Then rename the tokens (`--mw-normal` and its like are in all 14 sheets).
- The order of the layers must stay (base, quiet, golden): `quiet`'s rules win by coming later with the same weight. `mw_boot_bevy/src/ui_theme_quiet_tests.rs` and `ui_theme_sizes_tests.rs` name the paths and hold the sizes.
- The sample has its own theme `modern` (`sf_sample/base/assets/ui/theme.css`); it would be `based_on: "quiet"`.
- Pictures without a graphics card: `docs/briefs/ui/pictures.md`.
Then `level-hosts-home` (`direction.md`, 25th 17:50).

Lines to add. CHANGELOG: "A page of seven small changes to the sample, each a file, each checked by a test (`change-guide.md`, SAMPLE-1)."

MERGED: `claude/after-sample-guide` into `claude/after`.
