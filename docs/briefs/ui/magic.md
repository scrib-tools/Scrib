# `magic` (lane `climb`): magic, map, alchemy, repair by hand, lockpicking

## Where it stands (25 December)

**Built: the shared screen, Magic, repair by hand, recharging, alchemy.** The owner has seen none of them.
- `S/list_screen.rs` (`ListScreen`): groups of rows at the left; at the right the focused row's picture, name, notes, numbers (with a bar) and parts.
  Up and down: rows; left and right: groups; the mouse over a row shows it, a click or confirm chooses it. Demo pages `list`, `list one`, `list fifty`, `list empty`.
- **Magic** (`R/magic_window.rs`) stands on it. Try: Escape menu, Magic. Closed: what a spell does is beside its row; one list instead of three columns; magicka, chance
  and charge have their words; a line per effect with the game's large effect picture (`b_` files, as OpenMW reads them; a mod that lacks one shows none there); "Ready to cast.".
- An item's large picture is drawn from its model and its small icon is never enlarged; until it is drawn, the plate is empty.

Ran green: `sf_ui_screens` (craft, list, legend, pad, ways out, all sizes, idle), `mw_rpg_bevy` (magic, recharging, repair, alchemy, closed windows), the Magic test of
`mw_exterior_bevy` (`pause_menu.rs`), clippy of the first two. **Not run:** any scene in the game, `mw_boot_bevy` since the first merge.
**Comparison with other games: no source could be opened.** Tried on the 24th: beebom.com, www.gamepressure.com, strategywiki.org, en.uesp.net, all outside the network this session may reach.

- **Repair by hand** (`R/self_repair_screen.rs`) and **recharging** (`R/recharge.rs`) stand on it too: condition or charge with a bar, what came of the last try under the
  piece's name, the tool or gem in use as a block. No Close row: Back leaves. Switches as before (off): `self_repair.enabled`, `magic.souls.enabled`. Try: scene `level-self-repair`.
- **Alchemy** (`S/craft_screen.rs`, `R/alchemy_screen.rs`), full screen on the grid: at the left the ingredients with pictures, those that share a known effect with the choice first and
  under a heading of their own; in the middle the one in question, a line per known effect, "Also in your choice", how many one cannot tell; at the right the places, the potion, its name,
  the amount, Brew. After adding one the focus goes to the first that fits. No Close button. The six `KNOWN` entries are gone. Try: scene `level-alchemy`; demo pages `craft`, `craft one`,
  `craft fifty`, `craft empty`. Off as before: `alchemy.enabled`.

- **Pictures** drawn for `craft` and `list` (quiet). They showed a real fault, repaired: in every row of the shared list, Magic included, a short name stood letter under letter. `kit::row`
  has it still where a screen writes the words after the row was made (`menu`: the label needs `flex_grow: 1`, `flex_basis: 0`, as `list_screen.rs` `picture_row` now sets it);
  `compose` shows the same. The clip test cannot see it, `tests_craft` now asks for one line.

**Seen in the game on the 25th, closed:**
- Repair by hand with nothing damaged says "Nothing you carry needs repair."; "nothing left" only after a try.
- A power or spell without effect says "This does nothing yet." once, small, under its effects (`ListDetail::aside`), and no longer "Ready to cast." as well. Recharging does the same.
  The tooltip of an item with such magic still says it in its first line (`Page::item`).

**Lockpicking** (`S/sweet_spot_screen.rs`, `C/lock_view.rs`): built. The lock in the middle of the running world, at most 45 % of the window's height; along the bottom a band with the lock, the
tool by its name, its uses, how the hands work (another sentence for the pad), and at the right the notches (filled or hollow) and the strain as a bar with its word.
"Try your luck" is offered only while `SweetSpotModel::auto` is on; the host leaves it off until something answers it. Off in the game as before: `lock.by_hand`. Try: demo page `sweet spot`,
or `lock.by_hand` on and a lockpick on a locked chest.

**Pictures** of `list`, `craft` (all states, quiet): no text cut, overlapping or off the screen. The one finding, "moves on hover" of `sf-list-head`, is the right side showing the row under the mouse.

**Ran green on the merge with `claude/ui`, 24 December 23:15 UTC:** clippy `-D warnings` of `sf_ui_screens`, `mw_rpg_bevy`, `mw_crime_bevy`, `mw_exterior_bevy`; tests by name of `sf_ui_screens`
(list, craft, sweet spot, legend, sizes, idle, map), `mw_crime_bevy` (locks, idle), the Magic test of `mw_exterior_bevy`. On the merge before (22:00): `mw_rpg_bevy` (magic, repair, recharging,
alchemy, item magic) and `mw_boot_bevy` `ui_theme`. **Not run:** any scene in the game; the lock picked by hand over the real data (`with_the_ui_a_lock_is_picked_by_hand` ends at once without the install,
as in the cloud); pictures since the last two merges and since the hint of the lock moved to its own line.

**Map** (`S/map_screen.rs`, `R/map_ui.rs`), the two faults seen in the game closed:
- One line of keys: zoom, "Find me", Back, and last what pins ("Mouse Right" for the mouse, Confirm for pad and keys once they moved the map). The map's own hint at the lower right is gone.
  The map ends where that line begins, so the land's south edge can be read. On a page in the hands the map keeps the whole page.
- Each name stands on a strip of the paper's colour (`--map-plate` in `B/ui/morrowind/theme.css`), readable over dark land.
- "Find me" (first context action) puts the player back in the middle at the same zoom; offered only where the player is on the map.
- The target is filled, with a dark edge, as the pins are (BG-441). Without a bake the player reads what to choose in Options, not a command (the command is in the log).
- A click on "Zoom in" no longer brings the pad's ring for a player with a mouse.
Try: M in the game; demo page `map`.
Ran green on the 25th, 07:45 Bangkok: clippy `-D warnings` of `sf_ui_screens` and `mw_rpg_bevy` and the `map_ui` tests of `mw_rpg_bevy` (before the last merge of `claude/ui`);
`sf_ui_screens` map, legend, sizes, idle, pad, list, craft, dialogue (on the merge). Pictures of `map`: no fault found. **Not seen:** the names over real, dark land (the demo has blank
paper only) and the target's mark; look at both in the next game build.

**Spellmaking** (`S/compose_screen.rs`), full screen on the grid: at the left the effects, those in the spell already on a plate; in the middle the spell, the open effect's values
under it; at the right the name, what it costs, Buy. Left and right walk between the three columns, up and down inside one. No Close button. The fault of `pictures.md`
(names letter under letter, ">" and "+" over the edge) is gone, so are its two `KNOWN` entries. Off in the game as before: `spellmaking.enabled`. Try: scene
`level-spellmaking`; demo pages `compose`, `compose question`.
**Alchemy**: with fewer than two ingredients chosen the line "Brew 1 of 0" is not there; the note says "Choose at least two ingredients.".

**Ran green on the merge with `claude/ui`, 25 December, 08:30 Bangkok:** tests by name of `sf_ui_screens` (compose, craft, legend, idle, pad, sizes) and `mw_rpg_bevy` (alchemy, spellmaking, Magic),
clippy `-D warnings` of both, both censuses. Pictures of `compose` and `craft`, quiet: no text cut or overlapping. **Not run:** any scene in the game; the old look's pictures.

**Alchemy and spellmaking at large text** (fault of `pictures.md`): the amount and Make / Buy stand still below the right column, what is above them scrolls
(`craft_screen.rs` `column_with_end`). With it, in `menu`'s `scroll_mark.rs`: `Section`, a marker for a part of a list that always gives its own lines; without it a section lower than half the
list was hidden whole, a hole under "What comes of it". The rows of a detail (`sf-list-block`) have it too. Pictures of `craft`, `compose`, `list` at every size: nothing cut or overlapping.

**Next.** All screens of this part are built. Only what the next look in the game names; then `claude/after-weather` (its handoff: `docs/briefs/after/weather.md`).

Changed in files of other lanes, only what the new screen needs to run: `lib.rs`, `open.rs`, `legend.rs` (its keys), `demo/sizes.rs` (four rows, as `pictures.md` allows),
`tests_idle.rs` (two rows), and two lines of a test in `mw_exterior_bevy/src/pause_menu.rs` that reads the Magic window.
Also: `kit.rs` `EDGE` and `KEYS_ROOM` are `pub(crate)`, the same change as on `claude/ui-kit`.
The line of keys shows for mouse and keys too since `menu`'s merge.

Steps 1 and 2 of `UI-PASS.md`, **read in the code** of `origin/ci/batch18` (250c1871c) and `origin/claude/ui-kit` (cd658bd9f).
No picture was drawn and nothing was compiled: what is said about looks is what the code lays out, to be checked in the pictures.

Paths: `S` = `superfargoth/crates/sf_ui_screens/src`, `R` = `bevyrrowind/crates/mw_rpg_bevy/src`,
`C` = `bevyrrowind/crates/mw_crime_bevy/src`, `B` = `bevyrrowind/base`.

## What there is

| Screen | Drawn by | Filled by | Reached in the game | Demo row, tests |
|---|---|---|---|---|
| Magic (`magic`) | `S/sheet_screen.rs`, shared with the character window (lane `people`), repair, recharging | `R/magic_window.rs`; groups `B/records/magic_window.ron` | Yes: Escape menu, Magic. No key | only the shared "sheet"; `R/magic_window_tests.rs` |
| Map (`map`) | `S/map_screen.rs` | `R/map_ui.rs` | Yes: M, pad Select. Needs a bake. In the hands: `map.hand.enabled`, off | "map"; `S/tests_map.rs`, `R/map_ui_tests.rs` |
| Alchemy (`alchemy`) | `S/craft_screen.rs` | `R/alchemy_screen.rs` over `alchemy.rs` | **No**: `alchemy.enabled` is off (`R/alchemy.rs:69`); scene `level-alchemy` | "craft"; `S/tests_craft.rs`, `R/alchemy_screen_tests.rs` |
| Repair by hand (`self_repair`) | `S/sheet_screen.rs` | `R/self_repair_screen.rs` over `self_repair.rs` | **No**: `self_repair.enabled` is off (`R/self_repair.rs:62`); scene `level-self-repair` | only "sheet"; `R/self_repair_screen_tests.rs` |
| Lockpicking (`lockpick`) | `S/sweet_spot_screen.rs` | `C/lock_view.rs` | **No**: `lock.by_hand` is off (`superfargoth/crates/sf_crime_bevy/src/challenge.rs:94`), so a lock is a roll and a toast | "sweet spot"; `C/tests_locks.rs` |

Also with my files: spellmaking (`S/compose_screen.rs`, `R/dialogue/spellmaking_screen.rs`), off (`spellmaking.enabled`).
Recharging (`R/recharge.rs`) draws on `sheet_screen.rs` too, off with `magic.items.enabled`.
All five exist; three cannot be reached in the game. All screen records: `B/records/screens.ron:25-47`. All demo pages: `S/demo/sizes.rs:423-499`.
All are in `tests_idle.rs` `ROWS` (112-120), magic and repair only as "sheet". Quiet rules of their own: one, for the muted sheet row.

## What is wrong

**Map** (closed)
- With the mouse nothing says how to zoom or close: the line of keys names both, but only for a pad: `S/legend.rs:201`.
- The hint for pins (`S/map_screen.rs:364`) is a second line of keys at the lower right, apart from the shared one.
- No title, and no way back to the player after dragging away (no such intent in `S/map_screen.rs`).
- The target mark has little contrast on the pale paper (BG-441): `S/map_screen.rs:340`.
- A player without a bake reads a command line: `map-not-baked` in `B/l10n/en` (`R/map_ui.rs:280`).

**Alchemy**
- A window of 1080x680 floating over the game: `S/craft_screen.rs:30`.
- No item pictures: ingredients and places are words only: `S/craft_screen.rs:392`, `:400`.
- An ingredient's effects are one run of words with "?" for the unknown ones: `R/alchemy_screen.rs:128`.
- What goes with the chosen ones is only another colour and stays in the alphabet, so in fifty one has to search: `R/alchemy_screen.rs:129`, `:132`.
- A Close button (`S/craft_screen.rs:324`); the rules say going back is a key.
- The right column is cut at large text: six `KNOWN` entries in `S/tests_sizes.rs:48-50`, `:71-73`, `:89-90`.

**Repair by hand**
- Condition is "30 / 100" and a line 2 px high: `R/self_repair_screen.rs:159`, `S/sheet_screen.rs`.
- What came of a try stands at the bottom, away from the piece: `R/self_repair_screen.rs:153`.
- "Close" is a row of the list: `R/self_repair_screen.rs:172`.
- No picture of the piece or of the tool.

**Lockpicking**
- (Closed, all five.) **The pad's line of keys offers "Try your luck", and nothing happens**: `S/sweet_spot_screen.rs:241` offers it, `C/lock_view.rs:184` drops it.
- Keys are written in words for the mouse ("Hold the left button"), also with a pad, beside the shared line: `lock-keys` in `B/l10n/en`, `C/lock_view.rs:145`.
- The lock is 220 px, plain discs at the lower edge: `S/sweet_spot_screen.rs:105`, `:137`. It is fixed px and does not follow the text size.
- Strain is shown by colour alone: `S/sweet_spot_screen.rs`, `pick_bar` in `sync_sweet_spot`.
- "Uses left: 12" does not name the pick: `C/lock_view.rs:144`.

**The demo table** shows none of: empty, one, fifty; magic and repair have no page of their own.

## How others do it

**Nothing here yet.** Every page tried was refused by this session's network (en.uesp.net, strategywiki.org, www.powerpyx.com,
www.accelerated-ideas.com); search summaries are not sources (`COMMON.md` point 3), so no claim is made from them.
Our own specs compare the same games (`crafting.md` 327, `crime-locks.md` 369, `map.md` 63), but `map.md` says itself that its table is
from memory. To fill this in, those hosts have to be allowed.

## The plan

1. **One new shared screen, list and detail** (`S/`, a file of mine): groups and rows at the left, the chosen one at the right with its picture, title and lines.
   Magic, repair by hand and recharging move onto it. `sheet_screen.rs` stays with `people` for the character window.
2. **Magic**: schools as groups in one list; at the right the effects, one line each, cost and chance with their words, why it cannot be cast.
3. **Alchemy** as a full screen: ingredients with pictures, those that go with the chosen ones first; places, potion, chance, Brew at the right.
4. **Repair by hand**: the damaged pieces; at the right the piece, its condition as a bar, the tool, the result of the last try.
5. **Lockpicking**: larger and following the text size, keys from the shared line; "Try your luck" is left out until it does something.
   It stays over the running world: the lock is an object there.
6. **Map**: all keys in the shared line, a way back to the player, a stronger target mark, a sentence for players instead of the command.
7. Spellmaking last, onto the same grid.

No new spells, effects or ways to cast (`COMMON.md` point 4). No new key: whether Magic gets one is the owner's.

## Asked of `menu`
- The line of keys for mouse and keys too (its handoff, point 2); map, lockpicking and every missing Close button wait for it.
- A place for a large picture beside a title, for the right side of a list, in `kit.rs`.
- A row with a small picture at its start (`kit::row` has words and a value only).

## Asked of others
- `people`: `sheet_screen.rs` stays theirs; magic, repair and recharging leave it.
- `playtest`: pages for magic and repair, and empty / one / fifty for magic, alchemy and repair.
- Coordination: alchemy, repair by hand and lockpicking are off in the game. On or off for version 1 is not mine to decide.
