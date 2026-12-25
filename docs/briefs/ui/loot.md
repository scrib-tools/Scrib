# The interface pass, part `loot` (lane items, branch `claude/ui-loot`)

Files: `container.rs`, `inventory.rs`, `carry.rs`, `wear.rs` of `superfargoth/crates/sf_ui_screens/src`, their tests, and the
host `bevyrrowind/crates/mw_rpg_bevy/src/inventory_ui.rs`. Wiki: `docs/wiki/engine/ui-and-menus.md`. Design:
`superfargoth/docs/specs/inventory.md` "Two views", "Container and barter". Order: `docs/briefs/lanes/UI-PASS.md` on `claude/orders`.

## What is wrong (read in the code, 2026-12-25; no picture seen yet)
- A crate or a body opens a centred window of 920 x 540, not a full screen; the bag beside it is full screen in another style.
- What an item is stands in a tooltip that jumps from cell to cell on hover, over the neighbouring cells; it is one text in one size.
- The tooltip is kept inside the screen to the right only (`Tooltip::sync`): beside a low cell it runs off the bottom.
- The crate's items come without numbers and without their line (`ItemRecords::describe` clears both), so nothing says whether a
  sword is better than the one worn. The bag says it.
- The keys are not named with a mouse; the bag names them in its footer.
- The amount box: four buttons in one row, `-` and `+` beside OK and Cancel, a bar that cannot be dragged, sizes in px; its Cancel is cut at 75 %
  (`mw_boot_bevy/src/ui_theme_sizes_tests.rs` `KNOWN`, "inventory count").
- The window's root is placed three ways at once (its own `centred_window`, the host's `centre_inventory`, the theme).

## The design (spec "Container and barter": the bag's grid twice, one focused item between)
- Full screen over the scrim, the bag's margins. Head: at the left the container's name with contents / limit under it, at the right the
  bag's word. Body: their grid, the focused item in the middle (the bag's `Detail`: picture, name, one number with its difference to what
  is worn, line, facts), your grid. Each part has a fixed share of the width; nothing moves or grows on hover.
- Footer: the bag's `Footer` hints (key and word): Take or Put, How many (only for several), Take all or Steal all, the other side, Back;
  then the load with its bar. Take all and Back can be clicked. An empty side says so in words.
- Owned: the head in the owned colour and "Steal all", as now.
- The amount box: centred, the item's name, the number large, a slider that drags with - and + at its ends, OK and Cancel under it.
- Tooltip (the trade window still uses it): the name larger than the rest, a widest width, never off any edge.
- Then bag and worn view: only faults one can point at in a picture.
- No colour, size or font outside the theme's tokens and the shared parts of `widgets.rs`.

## State (2026-12-24)
- **Slice 1, the screen: done, seen in pictures by an agent, not by the owner.** It stands on `kit::full_screen` (`ui-style.md`): edges of 6 %, the ground of
  every full screen, gaps of `kit::GAP`, the three text tokens. Code: `container.rs`, `carry.rs` (`steady_detail`), rules in `themes/quiet/loot.css`,
  colours in the block `/* loot */` of `morrowind/theme.css`. Tests: `tests_loot.rs`, `item_magic_tests.rs`.
- Changed against the design above, because the rules say so: the load stands under your name in the head, not in the footer; the name of the side in
  use is light and the other quiet (the accent is only the focused cell's); hover on Take all and Back is a plate.

**What the pictures showed** (theme `quiet`: all ten states, and by a throwaway edit of the demo: an empty chest, both sides empty, one thing, 80 things, owned, with a limit, 1280x720 at 150 % with long names).
Repaired:
- The two grids began at different heights when the name took two lines or the text was at 150 %. One head over both now.
- At 150 % the weight and value jumped up and down from item to item: the room kept for the number did not grow with the text.
- The ground was lighter than that of the other full screens.
- A scroll bar stood at full height beside a list with nothing to scroll (also in the bag and the worn view: `GridPane::bind`).
- At 1280x720 with 150 % and very long names the item's words ran over the footer: the picture gives way first, then the panel scrolls.
- The same window: a long container name in five lines left the grids less than one row (found by the clip test at 150 % interface size). It reaches over the middle now.
Left, a fault: that panel scrolls by the mouse wheel only, so by keys or pad the end of such a name is not reached; whether the wheel there moves the grid too is not tried.
No fault: `moves on hover` for `sf-carry-name` in `findings.tsv` (same place and size, another name), counts "clipped" in rows that are scrolled away.

## Next
1. **Slice 2, amount box and tooltip: done, seen in pictures by an agent, not by the owner.** Code: `inventory/amount.rs` (`SplitDialog`), `Tooltip` in `inventory.rs`, rules in
   `themes/quiet/loot.css`, words `count-*`. Pictures: `--screen count` (bag and crate), `trade`. The box is over the whole screen, wherever its window stands.
   - Its number uses `--text-number`, as the item's headline number.
   - For lane `answers`: the trade window has the box with name and drag without a change of `trade.rs`; keep `SplitDialog::sync` and `TradeScreen::view`. It still asks "How many?":
     say buy or sell in `ServiceLabels::how_many` if wanted. `Tooltip::sync` no longer needs `geometry` and `screen`: drop both when you touch it.
   - For `menu`: `.sf-tip` lets a little of the words behind through (`--mw-panel` is 90 %).
2. **Bag and worn view: done, seen in pictures (`quiet`: rest, 1280x720, text-150 of `wear`) by an agent, not by the owner.** On the kit's measures only (`slide::page_edges`), not `kit::full_screen`:
   the head stands still over two sliding pages. The names stay in the middle, clear of the body; load and money at the right of the head. All verbs stand in `legend.rs`.
   - For `menu`, changed in `legend.rs`: the localizer for the bag's words, and `LineStart` on a root: where the line begins (the worn view: beside the body).
   - The line has no colour for "Steal all": the crate's heading says "(owned)" in its colour.
   - Seen since: hover, long, 2560x1440, 1280x720, pad, empty chest, and `morrowind`: nothing cut or overlapping. At 1280x720 the gold stands under the weight.
     The small window (`InventoryLayout::Window`) is untouched.
3. **Sources** (opened 2026-12-25). SkyUI's own code (github.com/schlangster/skyui 8354287): the amount slider stands in the item's own card, so one always sees of what
   (`src/ItemMenus/ItemCard.as`): taken, the box names its item. Page keys and shoulder buttons jump a quarter of the stack (`src/Common/QuantitySlider.as`): not built, worth it for
   arrows and gold. A plain take asks "how many" only from 6 pieces up, a setting (`build/skyui/config.txt`:32): ours asks on its own key. "Take all" stands in the line of keys: the same.
   Pages on The Witcher 3 and Kingdom Come 2 were found, but the network of the cloud blocks them: nothing is claimed about them.

## See it
- Picture, 10 s: `cargo run -p mw_boot_bevy --example ui_pictures -- /tmp/ui --theme quiet --screen container` (more: `pictures.md`).
- In the game: `bash bevyrrowind/tools/owner_launch.sh view "Seyda Neen, Census and Excise Office"`, go outside to the barrel near the office (cell -2,-9) and press E: one
  ring in it, titled "Barrel". The office's own chests and crates show the owned colour. Not tried in this run: no game data in the cloud.

## Handoff (2026-12-25, 07:20 Bangkok)
Crate, body, amount box, tooltip, bag and worn view are built on the rules of `ui-style.md` and stand in `claude/ui`. Nobody has seen them in the real game yet.
Closed, as the order names them:
- Items that change on hover and are hard to read in a crate or on a body: nothing moves or grows; one item is named, large, in the middle.
- Worn view, "Take off" twice: once now. Empty chest: "Nothing here", no "Steal all", no tooltip over other icons.
- Key caps: the shared line of keys (`legend.rs`) is the only one, Esc beside the others, every hint can be clicked.
Since 06:50:
- Repaired in `slide.rs`: with the time of "Change view" at 0 (its slider in the inventory's test scene goes there) or without its `ui.feel` row, the other view stayed one screen width
  away for good: an empty screen. Found by the picture `wear`, state `click`. Test: `without_a_slide_the_new_page_is_there_at_once`, red on the old code.
- `morrowind`: the open one of Character and Bag is light, the other quiet. Seen in a picture.
- Seen in pictures, both looks: crate and worn view with nothing, one thing and fifty, nothing cut or overlapping.
Open, smallest first:
1. A panel with very long words scrolls by the wheel only, not by keys or pad.
2. Jumps of a quarter of the stack in the amount box (see "Sources"): an idea, not asked for.
3. The old small window (`InventoryLayout::Window`): the game never opens it (`inventory_ui.rs`:413 opens Carry and Wear), so the pictures' fault on `inventory` and `inventory count`
   (a name runs into its count) reaches no player. Only an example, the demo and tests use the window: it can go, after version 1.
**The two faults the picture table (`pictures.md`, fd8925491) names for `items`: nothing to repair** (looked at 25th, 10:00 Bangkok).
- "The large number is in another typeface" (`carry`, `wear`, `container`): it is not. Enlarged from the page's picture of `carry` and laid beside a "6" drawn from `MysticCards.ttf`, it is the same
  sign: that font's digits are plain, its letters are not. `ui-style.md` "One font, the theme's" holds. `wear` and `container` use the same part (`carry.rs`), not compared one by one.
- `inventory`, `inventory count`: the old small window, point 3 above; no player reaches it.
No code changed, so nothing was built or tested in this run.
Tests passed on the merge (Linux): `sf_ui_screens` whole (422) and its clippy, `mw_boot_bevy` `ui_theme` (36), both censuses. Trial build 3 (real art) named nothing for bag, worn view and chest.

**Next for lane `items`: nothing is open here, so back to `claude/after-hosts`** (`docs/briefs/after/hosts.md` there), and first of all merge `origin/main` (238dcb31e, batch 18): 15 files conflict, looked
at but not begun. Most are two additions side by side (`lib.rs`, `list.rs`, `view.rs`, `Cargo.toml`, `tests/it/main.rs` of `sf_sample`, `sample.md`, the wiki, the ledger, imports of `dialogue.rs`). Three need thought:
- `mw_exterior_bevy/src/level.rs`: the branch moved the spawning of a level's objects into the engine, `main` changed that code meanwhile (moving door bodies and pivots, `Mover`, `BodyVisual`): port it into the moved code.
- `sf_sample/src/items.rs` put down: `main` keeps a piece's own state (`Laid`), the branch uses `sf_player_bevy::put_down`: both are needed, or a dulled blade is new again once laid down.
- `pause_menu.rs`: the branch's way to open the options, and `main`'s "I am stuck"; the pass has moved that row into Options since.
`tools/tunables-baseline.json`: made anew, not merged by hand.

Read by ranges: `container.rs`, `inventory.rs` and `tests.rs` fill a context.
