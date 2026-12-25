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
In a small window with large text the whole middle column scrolls. A stack partly in the deal shows what is left of it and the price of that (`pane_prices` in `sf_rpg` asks the session; `trade_screen.rs` `a_stack_partly_in_the_deal_is_priced_by_what_is_left`).
`CentredWindow` no longer names `TradeScreen`.
**Numbers of the focused item: built.** The host describes both panes with the crate's `CarryCatalog` and compares with `compare_with`, as `compare_loot` does; the screen has `data` and
`compare` in place of `stat_labels` and takes words and rounding from `carry.rs` (`headline`, `facts`, `change_words`). Shown: the one number of its kind (damage, armour) with its name and, for what
can be worn, the signed difference in the `better` / `worse` colours; condition only below 100, as the crate does; then weight and value. The kind of weapon and the weight class stand under the name now.
Repaired from the pictures: "in the deal" and "not traded" made their row two or three lines high; at 75 % text the lower edge of Reset and Accept was cut; at 1280x720 "Value" was cut
(the item has 36 % of the column now, before 28 %; the item with its condition too is one line longer and scrolls there).
Other faults seen, not touched: `ItemCatalog for ItemRecords` (`inventory.rs`, `inventory_ui.rs`) is used by tests only now (lane `items`).
The coordination opened both in the running game (rounds 1 to 4 in `UI-PASS.md`), before the numbers and the last repairs came in. Named there and closed: "45 -> 46" and the skill said twice; "0 h" and the place said twice;
the hidden "Nothing on offer."; rows "not traded" too tall; a spell that cannot be cast yet is refused with its reason and takes no gold (`service_list_screen/tests/spells.rs`).
Tested for the numbers: `mw_rpg_bevy` trade_screen (`a_weapon_says_its_damage_and_the_difference_to_the_worn_one`: the drawn window), closed_windows, item_magic, inventory_ui; `sf_ui_screens`
services, sizes, idle, loot, roles, list. Pictures of `trade` in the quiet look read again: rest, 1280x720, text-75, text-150.
Tested: `sf_ui_screens` services, legend, ways_out, sizes, idle, roles, pad; `mw_rpg_bevy` service_list_screen, trade_screen, closed_windows, stock_words; `mw_boot_bevy` ui_theme.
Pictures of barter read, scaled down: rest, hover, long, 1280x720, 2560x1440, text-150, rest in the old look. Pictures of the lists read, scaled down: every state, the empty and the fifty; no fault found. `findings.tsv` says "moves on hover" of the name at the right: nothing moves,
the column shows the row now under the mouse, and the words of the one before are gone. The demo's item picture shows an empty place (no such file there).
For `menu`: the label of `kit::row` with `set_label` stood letter under letter in the pictures; here the label gets `flex_grow: 1, flex_basis: 0`. It belongs in `kit::row`; other lists may have it too.

## How to try it in the game (nobody has run this list yet)
Start the game with your own save, or at a trader: `bash bevyrrowind/tools/owner_launch.sh view "Seyda Neen, Arrille's Tradehouse"`. Look at the person, press the use key (E), and choose the
service in the talk; it stands there only for those who offer it.
- **Barter** (any trader of weapons or armour; have a weapon in the hand): "Barter". Go over the trader's weapons, then over your own: in the middle stand Damage, its number, and a green + or a red -
  against the one in your hand. Put two of a stack of five into the deal: the row says three and their price. A bottle shows weight and value only. A worn down piece says Condition. Confirm puts a thing into the deal, again on its line takes it out. The keys for the other
  side, Accept and the deal stand at the bottom. Then change the sum with - and +, Reset, Accept. Esc leaves.
- **Training** (any trainer): "Training". The skills at the left; at the right the level before and after, the time, the price, the gold left. Learn one.
- **Repair** (any smith; have something worn down): "Repair". The condition as a bar with its percent; Repair fills it.
- **Spells** (any spell seller): "Spells". The effects a line each; Buy one.
- **Travel** (any travel guide: silt strider, boat, guild guide): "Travel". Price and hours; Travel asks once more, then you are there.
Questions: is the number of the item you look at right, and the same as in a crate? Does the difference change after you put another weapon in your hand? Is anything cut off or on top of something else?
