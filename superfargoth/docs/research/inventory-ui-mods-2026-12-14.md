# Inventory UI mods: what the Skyrim and Morrowind communities built (2026-12-14)

Research pass for [inventory.md](../specs/inventory.md). Code read from shallow clones (commit in each block); "unconfirmed" =
not read. Not reachable: Nexus pages (refused), SkyUI's original repo licence file (none in the clone), Edge UI, Nordic UI,
Dear Diary (no source found). Spec not edited.

## Per mod

### SkyUI (schlangster/skyui, 8354287; community fork doodlum/SkyUI-Community)
- **Problem solved:** vanilla Skyrim's list had no columns, no sort, no search. SkyUI made it a table.
- **Columns are a text file** (`dist/Data/Interface/skyui/config.txt`): 30 column records (`:89-660`), each with `states`;
  clicking a header cycles its states, each state is a *sort chain* of attributes with options (`:99-110` icon column: type,
  formType, subType, weightClass, material, damage, armor, ... text). Name column cycles Name / Equipped / Stolen / Enchanted
  (`:112-136`). Weight, value, value/weight are columns (`:314-370`).
- **Views per category** (`:670-713`): `weaponView` = equip, icon, name, subtype, material, damage, weight, value, value/weight;
  `armorView` adds class and armor rating; `magicItemView` magnitude, duration; `keysView` minimal. A view picks columns by the
  active category. Category icons are a swf set (`:36-40`).
- **Search:** `NameFilter.as:67-90`: case-insensitive, matches a contiguous run of the typed text inside the name; updates as
  you type (`autoupdate.enable`, `delay = 0`, `config.txt:15-19`). Gamepad: LB/RB previous/next column, left-stick click flips
  sort order, Back switches tab (`:2-12`).
- **Count dialog threshold** `quantityMenu.minCount = 6` (`:32`): stacks under 6 move at once, no dialog.
- **Player complaints** (doodlum/SkyUI-Community issues): #194 sort by recently acquired; #151 sort by armour body slot (outfit
  mods); #197 sort resets after enchanting (must persist); #185 item counter next to the Name header; #134 circular list
  navigation; #207 icon setters cost 2.1 s per 100 passes at ~750 items (perf budget of the list); #203 rebinding pad keys.
- **Licence:** the repo has no licence file (issue #162 "No license on repo"); README carries only an MIT-style disclaimer.
  ActionScript 2 anyway. **Not portable; take the design.**

### Wheeler (D7ry/wheeler, 5124a10), BSD-3-Clause
- **Problem solved:** Skyrim's favourites list is a pause menu; a wheel keeps play running.
- **Structure:** wheels -> wheel -> slot -> item; a slot may hold several items cycled with mouse scroll; Q/E switch wheels;
  any number of slots per wheel (README).
- **Open model:** tap = toggle open, hold = open until release; same key. `ToggleHoldThreshold = 0.25 s`
  (`src/bin/Config.h:85`, `Wheeler.cpp:207`): released after 0.25 s closes, shorter stays open until the next press.
  Default keys CapsLock / left trigger.
- **Time:** slows to `SlowTimeScale = 0.1` (`Config.h:151`, applied `Wheeler.cpp:294-296`), movement stays live.
- **Pick:** stick position sets the cursor, deadzone 0.1 (`Wheeler.cpp:373`); wheel radius 220 inner / 360 outer px
  (`Config.h:132-133`); highlight expand 0.2 s, fade 0.08 s (`:94,102`). Left/right click (or shoulder) equips to that hand.
- **Edit mode:** open the wheel *inside* the inventory; the screen greys; click a wheel entry to insert the hovered item
  (README "Item Insertion"). Persistence per save in the co-save; enchanted/poisoned items told apart by unique id.
- **Complaints:** #18 "release should use the hovered item" (the shipped long-press close did not activate it): the expected
  RDR2 behaviour; #12 powers and custom-activation items just equip/unequip instead of triggering; #19 a public add/remove API;
  fix pages mention infinite slow-time conflicts with other time-altering mods (search result, unconfirmed beyond that).
- **Licence BSD-3: portable.** C++/ImGui; the geometry (angle to sector, deadzone, hold timer) is small enough to rewrite.

### Soulsy HUD (ceejbot/soulsy, 2c176b6): the Elden Ring belt on Skyrim
- Four cycles (powers, left hand, right hand, consumables) plus equipment sets; each advances by tap, long press, or modifier
  + press (`docs/article-options.md:43-59`). Add/remove an item by hovering it in the inventory and pressing the cycle key (`:61-70`).
- **Equip delay** while tapping a cycle: item equips when you stop tapping; 500-750 ms recommended (`:117-121`). **Long press**
  length in ms (`:123-125`). **Slow-motion while cycling in combat**, default 25 % speed, off by default (`:127-131`).
- Written partly in Rust (`Cargo.toml`, `src/`). **Licence:** GPL-3 text; "or later" unconfirmed (check file headers before
  porting).

### QuickLootIE (AtomCrafty/QuickLootIE, f1c6d46)
- **Problem solved:** looting without a screen: a small list next to the crosshair; take one (E), take all (R), search = open
  the full container (Q) (`doc/settings.md` "Keybindings").
- **Sort is an ordered, user-reorderable rule list** (`src/LootMenu.Sorting.cpp:63-272`): category rules (gold, gems, soul
  gems, lockpicks, ingots, potions, food, books, scrolls, ammo, jewellery, weapons, armour, clothes) then attribute rules
  (weightless, by weight, by value, by value-per-weight, by name). Default order puts what a thief wants first.
- **Window:** 0-25 min, 1-25 max lines (default 7), anchor on nine points, opacity 1.0 and 0.3 when empty (`doc/settings.md`).
  Info columns are configurable (`UserSettings.h:61`). Icons: item, read, stolen, enchanted, enchantment known, special
  enchantment (`:53-59`); compatibility icons for museum "needed/displayed" (`:67-75`).
- Gates: show in combat, when sneaking, third person, mounted, per container kind (`UserSettings.h:31-40`).
- **Licence:** GPL-3.0-or-later with a modding/linking exception; API header MIT (README). **Portable** (C++, SKSE-bound).
  Issues are disabled on the repo.

### moreHUD Inventory Edition (ahzaab/moreHUDInventory, 9ba685b)
- Adds to the item card: **known enchantment** (`AHZScaleform.cpp:36-37,207-260`: flag read from the enchantment form's
  "known" record flag, falling back to the base enchantment), positive/negative effect counts; works in inventory, crafting,
  container, barter and magic menus. Config `bShowKnownEnchantment` (`:131`). GPL-3.0 (GitHub metadata); C++ SKSE.
- Takeaway: a marker is a *query on item data plus a known-set*, not stored on the stack.

### OpenMW (OpenMW/openmw, 4fd7f01), GPL-3.0
- **Inventory:** tabs All / Weapon / Apparel / Magic / Misc + a name filter edit (`mwgui/inventorywindow.cpp:107-131,185`);
  sort fixed: type order, name, enchantment, condition, value, weight (`sortfilteritemmodel.cpp:32-171`). No player sort.
- **Counts:** Ctrl = one item (`inventorywindow.cpp:299-300`); Alt = transfer between holders.
- **Pad mode (new):** A = use / transfer / sell by context, X = drop, X in a container = take all, B = close
  (`inventorywindow.cpp:1015-1040`). Quick keys: 10 slots (`quickkeysmenu.cpp:41`).

### Morrowind UI Expansion (MWSE; source via MWSE/morrowind-nexus-lua-dump 87784d96, v1.7.3)
- **Filters:** icon buttons weapon / apparel / consumable / ingredient / tools / other, **multi-select toggle**
  (`common.lua:396-470,837-916`); a *tradable* filter appears only while a barter is open (`MenuInventory.lua:22-33`).
- **Search:** typed text matches item name *and the enchantment's effect names* (`MenuInventory.lua:36-40`); keeps passes from
  the previous text when you extend it (`common.lua:408-415`).
- **Container:** capacity fill bar (`MenuContents.lua:73-83,117-127`); transfer-on-click mode with Alt/Shift to invert and Ctrl
  for one (`:185-205`); take-all and close on keys (`:95`); keyboard on the quantity slider (`MenuQuantity.lua`).
- **Tooltips:** condition and charge bars, light-duration bar, armour weight class, value/weight ratio (`tooltip.lua`).
- **Licence:** unconfirmed (the dump repo is Unlicense for the dump only; the mod's own terms are on Nexus). Design only.

## What our spec should take

1. **Sort is a chain of keys, and the player edits it (INV2).** SkyUI states and QuickLootIE rules are the same idea: an
   ordered list of (attribute, direction). Make `inv.tab.sort` and the header click build a chain; header click cycles
   ascending, descending, next state; the choice **persists per tab** (SkyUI #197). Add value-per-weight as a column and sort key
   (SkyUI `valueWeightColumn`, QuickLootIE `ByV/W`). Sources: `config.txt:99-136,352`, `LootMenu.Sorting.cpp:203-217`.
2. **Columns by category view (INV2).** A view record per category selects its columns (weapon: damage; armour: rating, class;
   potions: magnitude, duration), `All` uses the default. Our `ui.column` plus `inv.category` already allow it; state it. Source
   `config.txt:670-687`.
3. **Search matches name and effects (INV12, cheap, do in INV2).** Case-insensitive, live, no delay, extended text re-checks only
   survivors (UIEX `common.lua:408-415`, SkyUI `config.txt:15-19`). Include enchantment/effect names (UIEX `MenuInventory.lua:36-40`).
4. **Filters are multi-select toggles, and a context filter appears only when it applies** (e.g. *tradable* in barter, *fits this
   slot* when a slot is focused). Source UIEX `MenuInventory.lua:22-33`, `common.lua:396-470`. Matches our slot-picker; add toggles.
5. **Wheel timing (INV8), concrete numbers:** hold the key to open, **release uses the hovered entry** (Wheeler #18 shows players
   expect it); a tap under 0.25 s may latch it open for mouse use (`Config.h:85`); time scale default 0.1 (`Config.h:151`), a
   tunable per our owner decision; stick deadzone 0.1 (`Wheeler.cpp:373`); sector chosen by stick angle, not by distance;
   movement stays live while open. New tunables: `ui.wheel.latch_s` (0.25), `ui.wheel.time_scale` (0.1), `ui.wheel.deadzone`
   (0.1). Slot-scoped sets: an entry may hold several items scrolled with the wheel (Wheeler "Slot -> Item").
6. **Edit the wheel from the inventory (INV8).** Wheeler's edit mode and Soulsy's "hover an item, press the cycle key"
   (`article-options.md:61-70`) match our Y-assign; add: Y on an item opens the wheel greyed, pick the sector. Using a power or
   a custom-activation item must trigger, not equip (Wheeler #12): `Use` goes through the item's own use rule.
7. **Equip delay for cycle belts (INV8, keep belts as the keyboard/pad cycle too):** the equip fires after the player stops
   tapping, 0.5-0.75 s; optional slow-time while cycling in combat, 0.25 (Soulsy `:117-131`). Tunables `inventory.belt.equip_delay_s`
   (0.6), `inventory.belt.slow_time` (0.25, default off per Soulsy).
8. **Looting without a screen (new slice, after INV10).** QuickLootIE: a small crosshair list, take / take-all / open full,
   configured window lines (7), opacity when empty, stolen / known-enchantment / read icons, gates (combat, sneaking). The sort
   rule chain is a data file (point 1). Our INV10 container screen stays as the "open full" fallback. Ask the owner (new
   lane, spec rule 6).
9. **Markers computed from queries, not stored (INV12).** moreHUD's "known enchantment" is a lookup in a known-set; SkyUI shows
   stolen, enchanted, read. Add to `seen.rs`-style per-player sets: `known_effect`, `read`; marker list in `inv.category`.
10. **Small list conveniences:** item counter beside the header, updated with filter (SkyUI #185); circular focus wrap (#134); a
    "recently acquired" sort key from a per-stack acquire tick (#194); armour sort by slot (#151); a count dialog only above
    `inventory.count_dialog_min` (SkyUI 6, `config.txt:32`); gamepad column prev/next on shoulders and sort-direction on stick click
    (`config.txt:8-12`) is how SkyUI laid it out and ours differs (LB/RB are tabs): keep tabs, put column cycling on a
    modifier, state it in the legend.
11. **Perf budget (INV12):** SkyUI #207 measured 21 ms per list pass at ~750 items from icon setup; our 1,000-stack re-sort
    is 0.30 ms (spec), so the cost to guard is row/icon creation: virtual rows only.

## What we already match
- Pad map: A use, X drop, B close, take-all in a container (OpenMW `inventorywindow.cpp:1015-1040`); Ctrl one / Shift stack
  (`:299`); sort chains and virtual list (`sf_ui_inventory`); stolen, new, equipped markers; tabs + name search (OpenMW).
- Release-to-use wheel, slow time, stick selection: the owner decision (2026-12-14) is Wheeler's model.
- Capacity bar on the container screen (UIEX `MenuContents.lua:73-83`), comparison bars (UIEX tooltips, Cyberpunk 2.0).
- One list model for inventory, container, barter (OpenMW) and per-device legend.

## Code we may port (GPL-3.0-or-later project)
- **Yes:** Wheeler (BSD-3), QuickLootIE (GPL-3.0-or-later + exception; API header MIT), QuickLootRE fork SVG1 (MIT, older).
  moreHUDInventory (GPL-3.0, "or later" unconfirmed). All are C++/Skyrim-bound: only the algorithms are of use, rewritten in Rust.
- **Check first:** Soulsy (GPL-3.0 text, "or later" unconfirmed), OpenMW (GPL-3.0; already used for item rules).
- **No:** SkyUI and SkyUI-Community (no licence file), UI Expansion (licence unconfirmed).
- Ported code needs its source file and commit in the module doc and a `THIRD_PARTY_NOTICES.md` entry (CONTRIBUTING).

## Open questions
- Untarnished UI, Dear Diary, Edge UI, Nordic UI: only a Nexus search snippet (Untarnished: flat, Elden Ring-styled, adds
  weapon stats on the item card, inventory scroll speed option); no layout detail. Needs screenshots from the owner.
- Wheeler: how many slots per wheel feel right (its 220/360 px radii hold 6-12 slots by design?) unconfirmed; pick ours from a look.
- Slow-time value 0.1 vs 0.25 is a feel call: owner look in `level-sparring`.
