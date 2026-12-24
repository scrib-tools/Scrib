# `services` (lane `answers`, branch `claude/ui-services`): barter, training, repair, spells, travel

Paths: `S` = `superfargoth/crates/sf_ui_screens/src`, `H` = `bevyrrowind/crates/mw_rpg_bevy/src/dialogue`. Barter: `S/trade.rs`, host `H/trade_screen.rs`.
The other four: `S/service_list.rs`, host `H/service_list_screen.rs`. Wiki: `docs/wiki/engine/ui-and-menus.md`. Rules: `superfargoth/docs/specs/ui-style.md`.

## What is wrong (read in the code; no picture drawn yet)
- Both are windows of a chance size over the talk (barter 1100x600, lists 640 wide), in another style than the bag.
- Barter: no item pictures; three narrow columns per row, so names wrap early; headings twice; "Buy 0   Sell 0" and both purses run together in one text;
  the tooltip lies over the deal or the next rows; a Cancel button beside Accept.
- Lists: every row carries name, second line, reason and price; a spell's effects stand in one run in the row; nothing shows the piece to be repaired,
  its condition is "30 / 100"; "20 -> 21"; nothing says that training takes two hours, or what gold is left; a Close button.

## From other games
- SkyUI for Skyrim, `src/ItemMenus/BarterMenu.as` (read on GitHub in this run): the player's and the trader's gold stand together; the price changes with the
  amount chosen; a sale over the trader's gold is said before it happens. Taken: both purses always in sight, each at its own side; the refusal named at the deal before Accept.
- bg3.wiki, uesp.net and videogamer.com are blocked in this session, so nothing is claimed about Baldur's Gate 3, Kingdom Come 2 or Skyrim's trainers.

## The design
**Lists**: `kit::full_screen`; title = the service, gold at the right of the head. Left (2 of 5): rows, name and price, picture where the host gives one; what
cannot be had is dead text but can be focused. Right (3 of 5): the chosen one: name, why not, what one gets (a line each; condition as a bar), price, gold left.
One line under the body says what came of the last purchase; its room is always kept. No Close button: back is a key.

**Barter**: `kit::full_screen`, title "Barter". Three equal columns. Left theirs, right yours: name of the side and its gold, then rows: picture, name with
its count, price. Middle: at the top the focused item (picture, name, line, weight, value, numbers) in a fixed share of the height, so that nothing under it moves;
then the deal: what you buy with its total, what you sell with its total, the balance with - and + and Reset, gold left, what stops it, Accept.

## Asked of `menu`
- The line of keys for the mouse too (your point 2): these screens have no Close button and wait for it. Until then a mouse player leaves with Esc.

## State
**Lists: built** (`S/service_list.rs`, host `H/service_list_screen.rs`, words `service-*`, demo pages "service list", "empty", "fifty"). As designed, and: a row that scrolls under a
mouse at rest does not take the focus; the words for Confirm are Learn, Travel, Repair, Buy; the condition is a bar with its percent.
**Barter: built** (`S/trade.rs`, host unchanged). As designed, and: Reset stands beside Accept (beside the balance there was no room at 1280x720); `+` and right always make the sum shown
larger, also when the player pays (before, `-` raised it); an empty side does not take the focus, and with both empty one Back leaves; hover focuses a line of the deal too.
In a small window with large text the whole middle column scrolls. Left: a stack partly in the deal still shows the price of the whole stack (the host quotes no other);
the host's catalogue for barter has no numbers (`stat_labels` is never set), so damage and armour do not show in the game yet; `CentredWindow` no longer names `TradeScreen`.
Nobody has seen either screen in the running game.
Tested: `sf_ui_screens` services, legend, ways_out, sizes, idle, roles, pad; `mw_rpg_bevy` service_list_screen, trade_screen, closed_windows, stock_words; `mw_boot_bevy` ui_theme.
Pictures of barter read, scaled down: rest, hover, long, 1280x720, 2560x1440, text-150, rest in the old look. Pictures of the lists read, scaled down: every state, the empty and the fifty; no fault found. `findings.tsv` says "moves on hover" of the name at the right: nothing moves,
the column shows the row now under the mouse, and the words of the one before are gone. The demo's item picture shows an empty place (no such file there).
For `menu`: the label of `kit::row` with `set_label` stood letter under letter in the pictures; here the label gets `flex_grow: 1, flex_basis: 0`. It belongs in `kit::row`; other lists may have it too.
