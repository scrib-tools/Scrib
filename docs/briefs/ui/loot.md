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

## Notes for whoever builds (from the code, 2026-12-25, untested). Read by small line ranges, never whole files
**Slice 1, the screen.** `carry.rs`: `Detail::sync`, `headline`, `facts_line` take a borrowed `Shown { view, data, focus, compare, refused, nothing }`
(other caller: `wear.rs:913`). `DetailKey` needs `view.holder()`: a stack id belongs to one loadout, so a crate's and the bag's can be equal.
`write_hints` packs to the left; the loot footer needs fixed places (`[Option<(glyph, word)>; HINTS]`), Take all and Back being clickable. `Footer` keeps its root, to wrap.
- `sf_ui_inventory/src/compare.rs`: `compare` takes candidate and worn from one loadout; add `compare_with(stack, from_loadout, wearer_view, worn_loadout, rules, catalog)`; `worn` only with the same holder.
- `container.rs`: `data`, `compare`, `ContainerIntent::Focused { side, stack }` sent when (side, focus) changes (`compare` cleared first); full-screen absolute root with the
  scrim; both heads one minimum height; `close` stays focusable (the focus when both sides are empty). New arm in `host_containers`, `demo::host_container`; test recorders
  `collect_container`, `tests_pad.rs`, `tests_ways_out.rs` see every event. `open.rs`: `key_pressed` among the row's `moved` causes. Legend: nothing for the panes, OK and Cancel for the amount box.
- Theme: `.sf-container-take-all.owned .sf-carry-verb`, or the verb's own colour wins. Words Take and Put: label field, `stock_words.rs` row, `.ftl` line (only `en`).
- Host `inventory_ui.rs`: `CarryCatalog` in `open_containers` and `sync_open`, inside `magic.over(..)` with `refresh` on a switch; `reload_data` and `compare_focus` skip containers today.
  `ItemRecords::describe` stays: the trade window relies on it.
- Tests that change: `tests.rs` 1321 and 1564 (tooltip; the panel goes on naming the focused item), `tests_legend.rs` (three), `tests_roles.rs` `roles_container`.

**Slice 2, amount box and tooltip.** `trade.rs` (lane answers) calls `SplitDialog::spawn`, `::sync`, `Tooltip::sync`: keep the signatures. `spawn_slider` fits; a drag comes as
`On<ValueChange<f32>>` (`chargen_figure.rs:129`), `QuantityPicker::set` takes it, one observer per screen; the trade window needs its own from its lane. `Tooltip::sync`: limit the top to `root_h - tip_h`.
Then the four `inventory count` rows of `ui_theme_sizes_tests.rs` go, if cured. **Slice 3:** pictures, wiki, spec.
