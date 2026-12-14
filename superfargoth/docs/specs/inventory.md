# Inventory: the character screen, item verbs, quick belts

Design spec, 2026-12-14 (docs-only research pass, CONTRIBUTING "How we decide" rules 0-3). Status: **not built**; it
replaces the sketch in [ui.md](ui.md) "Full-screen inventory (design, 2026-12-09)" and builds on ui.md "Inventory
logic (U5)". Game side: [ui-adapter.md](../../../bevyrrowind/docs/specs/ui-adapter.md) "Inventory (Morrowind)".
Ledger: `docs/ledger/ui.md`. Wiki: `docs/wiki/engine/ui-and-menus.md`.

## Goal

Owner intent: the inventory is the next player-facing system to finish so the real game becomes playable (2026-12-10,
order confirmed 2026-12-14). Layout: full screen or in the world (Firewatch, Metro), never movable windows (2026-12-09).
Combat aims at an Elden Ring feel; modern references (Cyberpunk, KCD2, RDR2, TLOU2). Designed for thousands of
items, mods and other games, never sized by one game.

**Done when** a player, with a pad or with mouse and keyboard, can: open and close it; see every item with a readable
name, icon and key numbers; equip and take off into any slot; drop to the ground; drink, eat, read; see what an item
would change before equipping it; carry up to a weight limit that matters in play; put items on quick belts and use
them in a fight; loot containers and barter on the same screen.

## What the game does today (2026-12-14, read from the code)

| The player can | Where | State |
|---|---|---|
| Open/close with I or pad North; Esc/B closes | `mw_rpg_bevy/src/inventory_ui.rs:245` `toggle_inventory` | works; a centred fixed window (`:315`), not full screen |
| World pauses while open | `inventory_ui.rs:55-65` screen records, `pause = "WhileOpen"` | works (U-P4) |
| Browse a virtual icon grid, tabs, tooltips | `sf_ui_screens/src/inventory.rs:1-16`; tabs `inventory_ui.rs:193` | works; tabs and categories are lists in Rust (content-as-data breach) |
| Drink a potion | `mw_rpg_bevy/src/item_use.rs:111` request, `:131` host | works |
| Equip / take off (toggle on Use); held weapon follows | `item_use.rs:1-11`, `:224` `hold_equipped`; `mw_rpg/src/equip.rs:41` slot names, `:89` kind to slot | works (UI-2 awaiting owner); slot names and the kind-to-slot table are Rust |
| Compare with what is worn | `sf_ui_inventory/src/compare.rs:57` | built, not called by the game; the catalog gives no stats (`inventory_ui.rs:144`) |
| Split / merge stacks | `sf_ui_screens/src/inventory.rs:68-84` intents | screen sends them, the game ignores them (`inventory_ui.rs:21-25`) |
| Weight | `sf_ui_inventory/src/view.rs:20` `Encumbrance`, `:153` `set_capacity` | carried total only; the game never sets a capacity |
| Drop, eat, read, sort control, search box | - | missing (BG-45) |
| Quick slots | `mw_player_bevy/src/combat.rs:702` `QuickItem` | combat seam only; fed by the test scaffold `mw_exterior_bevy/src/level/sparring_drinks.rs` |
| Container (two panes, move, take all) and trade | `sf_ui_screens` `container.rs`, `trade.rs`; `inventory_ui.rs:334` | work as centred windows |

Free pad inputs on foot: d-pad Up toggles the view, d-pad Right is the secondary use (`mw_controls_bevy/src/lib.rs:190-192`).

## Industry comparison

Sources read 2026-12-14 (two research passes; many hosts refused fetches: RDR2's weapon wheel, TLOU2's quick select,
KCD2's paper doll, Witcher 3 and SkyUI could not be sourced and are left out).

| Game | What it does | Source |
|---|---|---|
| Dead Space (2008, remake) | Inventory, map and logs are holograms in front of the player; menus never pause; the camera stays put, so pressure stays on. Health on the suit's spine, ammo when a weapon is raised | [Wikipedia](https://en.wikipedia.org/wiki/Dead_Space_(2008_video_game)), [stuff.co.za](https://stuff.co.za/?p=159781) |
| Metro Exodus | Backpack opened to craft filters, medkits, air-gun ammo; a wristwatch shows the filter timer; minimal HUD, information on physical objects | [Wikipedia](https://en.wikipedia.org/wiki/Metro_Exodus) |
| Metro 2033 | The watch shows time and radiation, cracked glass and flicker | [Wayline](https://www.wayline.io/blog/diegetic-interfaces-game-design) |
| Firewatch | A paper map and compass taken out in the hands, annotated; opening is near instant, no menu; the cost is harder navigation | [Game Developer](https://gamedeveloper.com/design/how-firewatch-s-ui-enhances-player-immersion), [indieklem](https://indieklem.substack.com/p/19-the-diegetic-dilemma-benefits) |
| Elden Ring | Equipment and inventory are separate screens, and acting on an item means leaving one for the other; sort hidden on a stick click not in the controls list; the pouch is a pain mid-fight. Quick items: d-pad Down cycles a belt assigned on the equipment screen's bottom row; hold Y + a d-pad direction uses one of four pouch items directly | [Gaming Bible](https://www.gamingbible.com/features/elden-ring-is-amazing-but-fromsoftware-is-still-making-mistakes-20220318), [Kotaku](https://kotaku.com/elden-ring-ui-ux-user-experience-interface-fromsoftware-1848637410), [PowerPyx](https://www.powerpyx.com/elden-ring-how-to-use-quick-slots-item-wheel/) |
| Cyberpunk 2077 2.0 | Key stats as bars "to make comparison easier"; clothes and weapons previewed in the inventory; better d-pad menu navigation; carry capacity as progression | [CD Projekt](https://cyberpunk.net/en/news/49060/update-2-0) |
| KCD2 | Carry capacity in the bottom bar, each item's weight in a column; over the limit "Overloaded": no sprint, much slower, no horse, no fast travel, attacks and dodges cost more stamina, slower the further over. Stolen items carry a red hand | [GamePressure](https://www.gamepressure.com/kingdom-come-deliverance-2/how-to-increase-carrying-limit/z0117b5), [Wikipedia](https://en.wikipedia.org/wiki/Kingdom_Come:_Deliverance_II) |
| RDR2 | Hold d-pad Right: the satchel; an items wheel beside the weapons; a second weapon of a kind taken from the horse's saddle | [Kotaku](https://kotaku.com/tips-for-playing-red-dead-redemption-2-1830016535) |
| TLOU2 | Weapons swapped in the backpack (hold Square, release to leave), crafting hold X; both can be set to toggle; HUD scale, background and colour options | [PlayStation](https://playstation.com/en-us/games/the-last-of-us-part-ii/accessibility/) |
| OpenMW | One list for inventory, container, trade; sort: equipped, type order, name, enchantment, condition, value, weight; 10 quick keys on 1-0; over capacity = no movement | `apps/openmw/mwgui/sortfilteritemmodel.cpp:75-171`, `quickkeysmenu.cpp:41`, `mwclass/npc.cpp:873-880` @ 4fd7f014 |

What makes them fast, and what we take:
1. **Nothing hidden.** Sort, compare and every verb are on screen with their button (ER's hidden sort is the criticised
   case). A one-line legend for the device in use.
2. **One screen for browsing and equipping.** ER's split equipment / inventory is the criticised case; KCD2 and
   Cyberpunk show items beside the body. We put the slots around the live body and the list beside it.
3. **Comparison is graphic and immediate:** bars with deltas (Cyberpunk 2.0), for the focused item against what it
   would displace.
4. **Fights use quick belts, never the screen.** ER's cycling belt plus direct pouch, RDR2's wheels, TLOU2's holsters
   all keep the fight live; per-slot direct input on both devices (ER's pouch criticised mid-fight).
5. **Weight is visible and graded** (KCD2): a column per item, the bar at the bottom, penalties that grow with the
   overload rather than a hard stop (the hard stop stays as the classic arm).
6. **In-world UI shows little and stays instant** (Firewatch, Dead Space, Metro): it suits a map, a watch, a few
   status readouts, not a list of a thousand items. So: the full list is a full-screen screen; in-world pieces come later as their own lanes.
7. **Provenance on the item:** stolen marker (KCD2).

Gaps to log in `industry-audit.md` when built: none beyond the open items of ui.md (subtitles, safe area).

## Reuse check

- **Bevy 0.20.1** (tag commit a0577b5c): `Overflow::scroll` + `ScrollPosition` (`bevy_ui/src/ui_node.rs:411,
  1619-1635`), `bevy_ui_widgets` `ScrollArea`, scrollbar, `ListBox`/`ListItem` with `ScrollIntoView`
  (`bevy_ui_widgets/src/{scrollarea,list}.rs`), drag events `PointerDragStart`/`DragDrop`
  (`bevy_picking/src/events.rs:396,521`), directional navigation with manual edge overrides
  (`bevy_input_focus/src/directional_navigation.rs`, `bevy_ui/src/auto_directional_navigation.rs:107`). No virtualised
  list in Bevy: ours stays. Render-to-texture for later in-world UI (ui.md "World-space UI").
- **Crates** (crates.io, 2026-12-14): no inventory UI crate on 0.20. `bevy_hui` 0.8 (0.20), `bevy_lunex` 0.7 (0.19),
  `haalka` 0.7 (0.18) are other toolkits over or beside bevy_ui (ui.md Stack decision 4); `bevy_ui_navigation`,
  `sickle_ui`, `bevy_cobweb_ui`, `quill` are dead. Kept: `bevy_flair` (CSS), `bevy_enhanced_input` (actions).
- **Close projects:** `bevy-slotted` (MIT/Apache, Bevy 0.19.1, c6e81155, 127k lines): a whole UI framework on
  Minecraft's slot model (seven click modes, `crates/slotted-model/src/click.rs`), its own screen defs, theme and Lua;
  adopting it means replacing our UI stack, and its cursor-carry model is mouse-first. Taken as reference only: screens
  drivable headless by semantic role (we already test through intents). Daggerfall Unity (MIT): trade window extends
  the inventory window (ui.md 2026-12-09 reuse check). OpenMW (GPL-3.0): item rules for the Morrowind adapter.
- **Ours, kept:** `sf_ui_inventory` (keyed list model, tabs, search, sort chains, 1,000 stacks re-sort in 0.30 ms,
  virtual grid, split/merge commands, `Encumbrance` with `after`, `Comparison`), `sf_rpg` `Loadout` and `EquipRules`
  (rpg.md "Equipment"), the screen stack, router, pause policy and keymap (ui.md), `sf_ui_screens` grid, tooltip and
  count dialog, the container and trade screens, `sf_rpg_ui` `seen.rs` (per-player "new" markers, journal), the combat
  `ItemUse` seam (combat.md "Consumables mid-fight"). New: the character screen layout, the verb request, the slot
  ring, the camera framing, belts, data kinds below.

## Design

### The character screen

One full-screen Menu screen (`ui.screen` "inventory"), opened by the `inventory` action, closed by it or Back.

- **Left: the player's own body, live, in the world.** The game camera blends (`ui.inventory.camera_blend_s`) to a
  framing of the player where they stand; no separate preview scene. Framings are data (`inv.framing`), tried in
  order with a sphere cast of radius `ui.inventory.framing_clearance_m`; the first that fits wins, the last is a close
  shot that always fits. What the body holds and wears shows as in play (the worn look is the character system's: see
  Open questions).
- **Around the body: the equipment slots** (`inv.slot_layout`): each shows its item's icon or the slot's empty icon,
  grouped (hands, armour, clothing, jewellery, belts). Focusing a slot filters the list to what fits it (the rules'
  `placement`), as an equip picker; confirm equips there, the take-off verb empties it. Mouse: drag an item onto a
  slot.
- **Right: the list.** Tabs across the top (`inv.tab`, LB/RB, click), a visible sort control showing the current
  order (cycle with a button, click a column header), a search field (typed on PC; on pad a button opens text entry).
  Rows come from the same `ListModel`: a grid of icons in the controller preset, a list with columns (`ui.column`,
  weight always one of them) in the PC preset (ui.md "Presets"); the player can switch. Markers on a row: equipped,
  new (until focused, `seen` per player), stolen, on a belt.
- **Detail panel** for the focused item: name, category, key stats as bars with the delta against what it would
  displace (green better, red worse, from `inv.stat` `better`), condition and charge bars, weight, value, owner line,
  description; the load bar shows the weight after the action.
- **Footer:** load bar (carried / capacity, marks at the heavy and over ratios), money, the legend: the focused
  item's verbs with the glyphs of the device last used. No other text.

### Verbs

Verbs are Rust: `Equip { slot }`, `TakeOff { slot }`, `Use` (drink, eat: the game's consume rule), `Read`, `Drop
{ count }`, `Assign { belt, index }`, `Split { count }`, `Merge { into }`, `Move { to, count }` (container), `Offer`
(barter). Which verbs a category offers, which is primary, and their order in the legend are data (`inv.category`).
The host may refuse with a Fluent reason key (reading in a fight, a shield with a two-handed weapon).

- **Pad:** A primary, X drop (count dialog when > 1), Y assign to a belt, RB/LB tabs, RS click sort, LS click detail
  toggle, d-pad/stick move focus. **Mouse and keys:** click primary, right click a verb menu, drag to a slot (equip),
  drag out onto the body or the world (drop), Shift = whole stack, Ctrl = one (count shortcuts, OpenMW
  `inventorywindow.cpp:302,339`). All rebindable in the `inventory` context.
- **Net-ready:** the screen sends `InventoryRequest { player, holder, stack, verb }`; the host checks against its
  state, applies `RpgCommand`s and answers `InventoryOutcome { request, result }`. The screen never changes state; it
  re-syncs (the pattern of `item_use.rs`). `UseItemRequest` becomes the `Use` arm. Stable ids only (net rule 7).
- **Drop** puts a loose placement at the player's feet through the world's own path for spilled items (the game's
  overlay placement, saved, taken back with the normal take).

### Quick belts (in play)

A belt is data (`inv.belt`): an id, a size, which categories it accepts, a cycle action, a use action, optional
direct actions per index, and whether the HUD shows it. Assign from the screen (Y, or drag); in play, cycle and use
without opening anything; the HUD shows each belt's current item and the next. The default set: a
belt per hand, a quick-items belt (cycle and use, as ER's d-pad Down belt) and a four-item pouch used directly (hold +
direction, as ER's pouch). Keyboard: number
keys use belt items directly. The quick-items belt feeds combat's `ItemUse` (the `QuickItem` seam), replacing the
sparring scaffold. A classic arm is just another belt file (a game's numbered quick keys).

### Weight

Capacity and load come from the stats roles `CarryCapacity` and `Encumbrance` (stats-as-built.md); the view gets
`set_capacity` each sync. The UI shows the bar, the per-row weight column and the after-action load. The effect in
play is graded (KCD2): above `inventory.load.heavy_ratio` running costs more; above 1 no sprint and a speed scale that
falls with the overload, through the locomotion gait cap combat already uses for its overburden tier. The game's
rule is the adapter's; the classic arm is the adapter's hard stop.

### Container and barter

Same screen family, no camera framing: the other holder's list on the left, the player's on the right, one detail
panel (comparison still against the player's worn items), the load bar after the move. Take all, stolen markers, the
owner line. Barter adds the price column and the balance line from the existing trade view. One list model, three
sources (OpenMW's `ItemModel`, Daggerfall Unity's trade-extends-inventory).

### Later, in the world (own lanes, not here)

A held map (Firewatch), a held journal, a wrist readout (Metro): each its own lane on the owner's go, rendered to a
texture (ui.md "World-space UI").

### Data (content as files)

| Kind | Fields | Framework default | Game file |
|---|---|---|---|
| `inv.category` | id, label key, icon, verbs, primary verb, type rank, stat ids shown, belt eligible | none | the game's categories |
| `inv.tab` | id, label key, order, filter (`all`, `categories [...]`, `equipped`, `new`, `stolen`: filter words are Rust), sort chain (column ids) | All, Equipped | game tabs |
| `inv.stat` | id, label key, format, unit, `better` (higher/lower/neither), bar max source | none | weapon, armour, condition, charge... |
| `inv.slot_layout` | slot id, label key, empty icon, group, side and order (or a body bone to anchor to) | none | one per slot |
| `inv.belt` | id, label key, size, accepts, actions, HUD | none | game belts |
| `inv.framing` | offset in body space, look-at bone, field of view, order | 3 framings | optional patch |
| `ui.column` | (exists) | name, weight, value | stat columns |

Framework defaults live in `superfargoth/base/framework/records/inventory.ron`; a game's in its base mod's
`records/inventory.ron`; strings in `l10n/<locale>/*.ftl`; look in the theme's CSS (tokens only). One more tab,
category, stat, slot or belt needs a file.

### Tunables

| Id | Unit | Range | Default | Source |
|---|---|---|---|---|
| `ui.inventory.camera_blend_s` | s | 0-1 | 0.3 | Guess |
| `ui.inventory.framing_clearance_m` | m | 0.05-0.5 | 0.2 | Guess |
| `inventory.load.heavy_ratio` | ratio | 0.5-1 | 0.75 | Guess |
| `inventory.load.over_speed_floor` | ratio | 0-1 | 0.3 | Guess (KCD2 grades it, no number sourced) |
| `ui.inventory.belt_hud_s` | s | 0-5 | 2 | Guess: how long a cycled belt shows its next item |

## Build plan

Each slice: one visible deliverable plus its tests, then the owner's look. Test scene **`level-inventory`**: a
greybox room, the player standing in the middle, an item kit file (one item per category, two daggers to compare, a
two-handed weapon and a shield, three rings, potions, a book, ingredients, a heavy anvil-like item) and a few items on
the floor; kit rows Alt+1 adds 1,000 items, Alt+2 moves the player into a tight corner, Alt+3 fills past capacity.

| Slice | Deliverable | Test scene check |
|---|---|---|
| **INV1** | Rough full-screen character screen: the body framed on the left (first framing only), tabs + grid + detail panel + footer legend on the right, reusing today's grid and tooltip | open it in `level-inventory`; does the layout read, is the body where you expect? |
| INV2 | Categories, tabs, sorts, verbs per category as files (framework + game); the Rust lists removed | add a tab by saving a file while the scene runs |
| INV3 | Detail panel stats from `inv.stat` data and the compare bars | focus the second dagger: are better and worse clear? |
| INV4 | Drop (count dialog, Shift/Ctrl) to the feet; take it back | drop the potions, pick them up |
| INV5 | Eat and read from the inventory (book screen opens; refused in a fight) | eat, read |
| INV6 | Equipment slots around the body: slot picker, equip into a chosen slot, take off from the slot, refusals | put rings on both hands, try the shield with the two-hander |
| INV6b | Worn armour and clothes on the player's body, live on equip and take-off (owner 2026-12-14: in this pass) | equip the cuirass, then take it off: does the body on screen change? |
| INV7 | Weight limit: capacity, load bar marks, the after-action load, graded penalty in play | Alt+3, walk and try to sprint |
| INV8 | Quick wheel (owner: RDR2 hold-open): assign, hold to open, pick, use in play, combat's quick item fed (scaffold removed) | assign potions, drink in `level-sparring` |
| INV9 | Tight-room framings with the sphere cast | Alt+2, open the inventory |
| INV10 | Container on the shared screen | loot the crate in the scene |
| INV10b | Crosshair loot (QuickLootIE, owner go 2026-12-14): a short list beside the crosshair when looking at a container or body, take / take all / open the full screen, without pausing; built as the prompt rework's PR4 after its PR1 (interaction.md "Prompt rework": E take, R take all, the inventory key opens the full screen, owned rows red) | look at the crate, take one item, take all |
| INV11 | Barter on the shared screen | a trader added to the scene |
| INV12 | Big inventories: new markers, pad search, list/grid switch | Alt+1, find one item with each device |

Each slice is proven reachable first (the kit gives the items, the verb is offered with its binding, the system runs
in the scene) and registered in `bevyrrowind/docs/visual-checks/player-ui.md`. INV2 before any slice that adds
content.

## From the UI mods (2026-12-14, `docs/research/inventory-ui-mods-2026-12-14.md`; sources and licences there)

Taken into the slices (each builder reads the research file's block for its mod):
- **INV2 sorts:** a sort is a player-editable chain kept per tab and never reset by an action (SkyUI states,
  QuickLootIE rules; SkyUI Community #197). Sort keys add recently acquired, armour slot, value per weight. Columns per
  category (weapons damage, armour rating, potions magnitude).
- **INV2/INV12 search and filters:** live search that also matches enchantment effect names; filters are multi-select
  toggles; context filters only where they apply (tradable in barter).
- **INV8 wheel:** Wheeler's timing as tunable defaults: hold to open, release uses the hovered entry; a tap under
  0.25 s latches it open; time 0.1x, movement live, stick deadzone 0.1; powers and special items trigger, not only
  equip (Wheeler #12, #18). Edit the wheel from the inventory: focus an item, press assign, pick a sector.
- **INV12 markers:** computed lookups (known enchantment = a check against the player's known set, moreHUD), never
  stored flags; item counter by the header, wrap-around focus, the count dialog only for stacks over a tunable (6).
- Already matched: OpenMW's pad map (A use, X drop, B close, X take all in a container), Ctrl one / Shift stack, one
  list model for inventory, container and barter, the capacity bar.
- Looting from a crosshair list without opening a screen (QuickLootIE): slice INV10b (owner go 2026-12-14).

## Owner decisions (2026-12-14)

1. The world stops while the full inventory is open (as today).
2. Quick access in a fight is a **hold-to-open wheel (RDR2)**, not Elden Ring belts: hold a button, the wheel opens
   (time slows, a tunable), pick with the stick or mouse, release to equip or use. The belt data model stays (a wheel
   is a belt shown radially: its sectors are belt entries); "Quick belts (in play)" above is rewritten by INV8's
   builder. Number keys on keyboard still use entries directly.
3. Armour and clothes the player wears **show on their body in this pass**: slice INV6b. NPCs are already dressed from
   their armour and clothing body parts at spawn (`mw_actors` `source.rs`, `slots.rs`); INV6b re-dresses the player
   live on equip and take-off, through the same path, so the framed body on the screen shows the change.
