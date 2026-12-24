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

## Still to do from the order
Two or three games for this very screen, from sources opened in the run, one line each here; what is asked of `menu`; the state per item.
