# Inventory: Wear and Carry, item verbs, quick wheel

Design spec, 2026-12-14, **redesigned 2026-12-15** after an image research pass and the owner's answers (two views, quiet
style; "Owner decisions" at the end). Status: INV1 (one screen with body, grid, detail and footer together) was built and
**rejected at the owner's look** (BG-283, BG-284, BG-285); its list model, camera framing and records are kept, its layout
is replaced by the plan below. **C1 (Carry) is built** (2026-12-15, awaiting the owner; as built: the wiki page): not in it are the blur
and desaturation of the world (it is only dimmed), search, *More* and large pictures. Not built: C2 and after.
Research: `docs/research/inventory-ui-games-2026-12-15.md`, `inventory-ui-skyrim-mods-2026-12-15.md`,
`skyrim-mods-second-pass-2026-12-15.md`, `inventory-ui-mods-2026-12-14.md`. Builds on [ui.md](ui.md) "Inventory logic (U5)".
Game side: [ui-adapter.md](../../../bevyrrowind/docs/specs/ui-adapter.md) "Inventory (Morrowind)". Ledger: `docs/ledger/ui.md`.
Wiki: `docs/wiki/engine/ui-and-menus.md`.

## Goal

Owner intent: the inventory is the next player-facing system to finish so the real game becomes playable (2026-12-10,
order confirmed 2026-12-14). Layout: full screen or in the world (Firewatch, Metro), never movable windows (2026-12-09).
Owner 2026-12-15 on today's UI: "not intuitive, too much text, no juice". Combat aims at an Elden Ring feel; modern references (Cyberpunk, KCD2, RDR2, TLOU2). Designed for thousands of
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
KCD2's paper doll, Witcher 3 and SkyUI could not be sourced and are left out). **Corrected by the image pass of 2026-12-15,
next section.**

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
2. **Two views, one key apart** (replaces "one screen for browsing and equipping", 2026-12-15): see the next section.
3. **Comparison is graphic and immediate:** bars with deltas (Cyberpunk 2.0), for the focused item against what it
   would displace.
4. **Fights use quick belts, never the screen.** ER's cycling belt plus direct pouch, RDR2's wheels, TLOU2's holsters
   all keep the fight live; per-slot direct input on both devices (ER's pouch criticised mid-fight).
5. **Weight is visible and graded** (KCD2): a column per item, the bar at the bottom, penalties that grow with the
   overload rather than a hard stop (the hard stop stays as the classic arm).
6. **In-world UI shows little and stays instant** (Firewatch, Dead Space, Metro): it suits a map, a watch, a few
   status readouts, not a list of a thousand items. So: the full list is a full-screen screen; in-world pieces come later as their own lanes.
7. **Provenance on the item:** stolen marker (KCD2).

### What the pictures showed (2026-12-15)

- **Body and long list are split** where the list gets long: Cyberpunk's equipment screen (body, slots) has a button to a Backpack
  with no body; RDR2's satchel has no body, and its wardrobe has no preview window: the world camera drops to the part being
  changed. KCD2 keeps body, nine-column table, slots and stats on one screen and is criticised as cluttered and slow (Habr
  925516). Players still want to see their character (Skyrim's Show Player In Menus).
- **Words only for the focused item:** RDR2, Zelda Echoes: the grid is icon and count; one name, one sentence.
- **One big number with a coloured arrow** (Cyberpunk) or bars (RDR2) carries the comparison, not a table.
- **The world stays, dimmed** behind wheels and panels (RDR2, Cyberpunk). Wheels hold about 8 entries, pages for more.
- **Slow is the complaint** about animated looting, eating and reading mods (search snippets): nothing waits for an animation.
- No source gave timings or sound design for an inventory: ours are `Guess` tunables, chosen by the owner by feel.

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

### Two views: Wear and Carry

One full-screen Menu screen (`ui.screen` "inventory"), opened by the `inventory` action, closed by it or Back. It holds two
views and one action switches them (`inventory.switch_view`, shown in the legend); it reopens on the view last used. Both
share one model, one focus rule, one footer. A view is never a window; nothing overlaps anything.

**Carry: go through the bag.**
- The world is dimmed, desaturated and blurred behind; no body. The grid takes about 60 % of the width, the focused item the rest.
- A cell is an **icon, a count when above 1, and at most one marker** (new, worn or stolen, in that priority). Never a name, never
  a number other than the count. The count has its own corner, kept clear of the icon.
- Category icons across the top (`inv.tab`), the sort control beside them with its current order, search (typed on PC; a button
  on pad). Cells keep one size whatever the count of items: 1,000 items only make it scroll.
- The focused item: a large picture, its name, **one** headline number with the difference to what it would displace (arrow and
  colour, and the arrow alone carries it for colour-blind players), one line of text, then a small facts line: weight, value,
  the owner when there is one, and the stats whose row asks for it. No key opens more (owner 2026-12-20: the arrow already
  compares; a held *More* key was built and removed the same day).
  As built (INV3, 2026-12-20): `inv.stat` rows carry `facts: Never | Always | Below(n)` (default never; `sf_ui_inventory::Facts`);
  `carry::facts_line` writes the shown stats in `order`, then weight, value and `ItemInfo::owner` (`sf-carry-facts`, Carry and Wear
  share it). Morrowind: condition is a stat fed by the adapter (`CarryCatalog::describe`, percent of the record's health) with
  `facts: Below(100)`, so it shows only on worn-down items; damage and armour stay the headline only.
- The sortable table (SkyUI, StarUI) is a list arm of the same model, an option for later (INV12), not the default.

**Wear: dress the character.**
- The player's live body where they stand, in the world, on the left third; slots as one column of icons beside it
  (`inv.slot_layout`), the items that fit the focused slot in a row, then the same name, headline number and line as Carry.
- Focusing a slot moves the camera to that part (RDR2's wardrobe): a slot names its framing (`inv.framing`: head, chest, hands,
  legs, feet, weapon, whole). Framings aim at a body bone, are tried with the sphere cast of
  `ui.inventory.framing_clearance_m` **against the world, the player's own body ignored**, and fall back to the next one; with none
  clear the view shows the item picture instead of a blocked camera (BG-284).
- Equip and take off happen here and by the primary verb in Carry.

As built (W1, 2026-12-16): the switch is T or LT; slots top to bottom, up and down; the items that fit left and right; the mouse rests
`ui.inventory.slot_hover_s` on a slot before it is chosen. A shot with a `bone` is measured from where that bone is on the live body;
its cast starts at least 1.5 clearances above the ground. Empty slots show the `icon` of their `inv.slot_layout` row (framework
silhouettes `ui/icons/slot-*.png`). The world stays paused and the camera still glides.

**Both views:** the verbs of the focused item stand in the shared line of keys (`legend.rs`); the load bar with its number and the money in the head.

**Style (owner: quiet).** Near-black plates or none, one accent colour for focus and only for focus, item colours from
`inv.category` / rules, one family of type in three sizes. All in `ui.theme` tokens. No frames, no ornament; the strength
goes to motion and sound.

**Item pictures.** Game icons can be tiny (the first content pack's are made for a 32 px cell), so a picture comes from the first
of: an icon the content declares at the needed size, else a render of the item's own model (as Diablo IV's icons, made from
its 3D models), drawn once off screen at the cell's and the focus size and cached to disk. Icon, colour and marker are chosen by
rules in a file (`inv.icon_rule`: match category, keywords or model, give picture and colour; the shape of Skyrim's I4, MIT).
As built (P1b, 2026-12-16): every `inv.icon_rule` that matches applies, lowest `order` first, a later one overriding what it names:
`min_px` (the content's icon wins from this size up), `yaw`/`pitch`/`roll`/`margin`, `lights` (an `inv.light_set`; the rest is
`picture.light.*`). The screens put an `ItemPicture` on each picture node of the Carry and Wear views; `sf_item_pictures_bevy` asks for
it after the layout, focused item first, keeps the icon until it is there, drops what left the screen. The host fills `ItemPictureRules`
and `ModelStamp` (a fingerprint of the textures: one replaced texture draws every picture again, on demand).
The studio (P1a): `sf_picture_bevy`. `Pictures::ask(picture, priority)` gives
`Waiting`, `Ready(image)` or `Failed` (one log line; the caller keeps its icon). A picture = model (path or scene), stamp, view
(yaw, pitch, roll, margin, lights; what is unset comes from `picture.*`) and size. The studio (one camera, key, fill and rim light on
`sf_view_bevy::OFFSCREEN_LAYER`, far below the world) exists only while there is work and draws one model at a time, on real time.
It copies only the shown meshes of the nearest level out of the scene asset, so lights, emitters and animation never exist; scales
the model to radius 1 and frames its parts' bounds exactly; waits for meshes, textures and pipelines; draws 3x larger, averages in
linear light. Files: `<folder>/<digest of model bytes, path, stamp, view, lights, size, format version>.png`. Not drawn: models with
morph targets. The folder is held to `picture.folder_mb`, the files used longest ago first; `picture.kept` finished ones stay in memory.

**As built (W2a, W2b, 2026-12-16).** The Wear view draws the body on a stage of its own (`sf_stage_bevy`: own camera, three lamps,
a dimmed place behind; the game's camera never moves, so a tight corner does not matter). Clothes change at once: the stage draws
live, and other parts go into a second image that replaces the first on the frame it is whole (known pipelines: 1 drawn frame, 3-6
ms; a first piece with vertex colours: 120-380 ms, its outfit's pipelines, the old picture staying). Not built: the blur of the
place, backdrops as rows, the stage's view in the pipeline warm-up. The two views are one place with two
tabs: a header (`sf_ui_screens/src/slide.rs` `ViewHeader`: Character | Bag, with the key's glyph) that stays still while the pages
under it slide (`ViewSlide`; the old page is disarmed and leaves in the `inventory.switch_view` row's time, the new one glides in
with no overshoot; turning round mid-slide brings the returning page back from where it was; reduced motion fades). The switch plays
two cues in turn (`FeelDef.sounds`: "book page", "book page2" in Morrowind's rows). The Wear view opens on the whole body and goes
to a slot only when the mouse rests on it (`ui.inventory.slot_hover_s`) or keys/pad chose one; a slot the mouse rested on stays chosen when the mouse goes on to its items, and "All" brings the whole body back (owner 2026-12-16). A list item dropped anywhere on the character's side is worn; a worn piece comes off when it is let go away from the body. The bag's scrollbar glides between thin and
wide (`ui.inventory.scroll_glide_s`, 0.1 s). **See all:** R (pad Y) on a slot of the Wear view opens the bag cut to what fits the slot
(`InventoryView::set_fit`, row field `fits.<slot>`); a chip "Only what fits: Head - Show all" (click) and R take the cut off; the
Character tab returns to that slot, aimed. **"All" (C):** the Character view's first entry, an `inv.slot_layout` row with `all: true`: whole body, and a scrolling grid of every wearable of bag and body (wiki: ui-and-menus). Drops of one pause lie beside each other (`items.drop.spacing_m`).
**As built (W3-A, 2026-12-16).** One dim for the whole screen: `sf-inventory-dim`, a child of the root behind both pages 
(`ViewSlide::dim`); it never moves, and `StageBackdrop` (`sf_stage_bevy` `backdrop.rs`) blends it between its `rest` colour (the bag's scrim) and
the row's colour at `stage.backdrop.dim` x the row's `dim`, never through clear, so a slide or a turn-round never shows the place undimmed.
The leaving page is placed one width from the arriving page after the motions (`slide::advance_leaving`) and goes when that motion ends;
the body (`StageView`) stays until its page is gone. **Background = `inv.backdrop` rows** (`BackdropDef`: `label`, `colour`, `image`, `dim` factor,
`glow_colour`, `glow_strength`/`glow_reach` factors; first by `order` is the default, `place` = the old look); the game picks by
`BackdropChoice` (the lab's Stage > Background row, live); one more is one more row in any records file. **Slot mark:** one node
`sf-wear-mark` that glides to the focused slot (`ui.feel` row `inventory.mark`); its look is theme only: `--quiet-mark-color`,
`--quiet-mark-width` and the rule `.sf-wear-mark` (`border-left-width` = bar; `border-width` = box; `border-bottom-width` = underline;
`var()` works in per-side widths, tested in `sf_ui_css`). **Click on a slot** only selects it; right click or X (pad left stick click,
`Context3`, hint only when something is worn there) takes off what the slot wears; Enter and a click on an item of the row still wear it.

### Feel

Every action answers the same frame it is pressed: focus moves, the count changes, the sound starts. Motion follows, is cut
short by the next input and never delays a result. Reduced motion (option) turns movement into short fades.

| Action | Motion | Sound cue | Tunable, default |
|---|---|---|---|
| Open / close | camera swings, world dims; input is live at once | cloth, pack | `ui.inventory.camera_blend_s` 0.45 |
| Switch view | views slide past each other a little | soft cloth | `ui.inventory.view_switch_s` 0.2 |
| Focus | one frame slides to the next cell with a slight overshoot; the picture pops in | tick by material | `ui.inventory.focus_s` 0.09 |
| Equip | the picture flies to the slot or cell, the part lights up | by material: leather, mail, plate | `ui.inventory.equip_fly_s` 0.22 |
| Use | the cell pops, the count drops | drink, eat | `ui.inventory.use_pop_s` 0.15 |
| Drop | the item falls out of the grid, the rest closes up | thud by weight | `ui.inventory.drop_s` 0.22 |
| Refused | the cell shakes, the reason shows on the item's line | dull knock | `ui.inventory.refuse_s` 0.15 |

Motion is a small set of verbs in the framework (slide focus, pop, fly between two nodes, fall, shake) that any screen uses;
which action plays which verb and cue is data (`ui.feel` rows, patchable). Sound cues are ids resolved by the game's audio.

As built (C2, 2026-12-16): all on Carry but "Switch view" (W1) and "Drop" (verb and row only, INV4). A row names its motion, the
tunable with its seconds, its cue and volume; `<action>.<kind of item>` overrides one kind. Extra rows: `inventory.picture` (the
big picture's pop) and `inventory.take_off`. Opening is a fade (`ui.inventory.open_s`) while Carry has no camera; closing has
only its sound. On use and refusal the item's picture moves, not the cell, so the pointer never lands on a neighbour. An item
with no verb answers with a refusal.

### Verbs

Verbs are Rust: `Equip { slot }`, `TakeOff { slot }`, `Use` (drink, eat: the game's consume rule), `Read`, `Drop
{ count }`, `Assign { belt, index }`, `Split { count }`, `Merge { into }`, `Move { to, count }` (container), `Offer`
(barter). Which verbs a category offers, which is primary, and their order in the legend are data (`inv.category`).
The host may refuse with a Fluent reason key (reading in a fight, a shield with a two-handed weapon).

- **Focus and scroll** (owner 2026-12-16): only keys, the pad, the wheel, a new order or a new category move the list; a hover or a
  use never does. A new order starts at its first item. The wheel has a little inertia; the scrollbar drags, jumps on a
  click and widens under the pointer; the cell size is a player option with limits.
- **Hold to repeat** (owner confirmed 2026-12-16, built in C2): holding the primary verb repeats it on the same stack only (potions,
  food), with a pause first, and stops when the stack is empty; never for equip.
- **Pad:** A primary, X drop (count dialog when > 1), Y assign to the wheel, RB/LB tabs (Carry) or slots (Wear), LT or RT switch
  view, RS click sort, hold LS for more detail, d-pad/stick move focus with acceleration while held. **Mouse and keys:** click primary, right click a verb menu, drag to a slot (equip),
  drag out onto the body or the world (drop), Shift = whole stack, Ctrl = one (count shortcuts, OpenMW
  `inventorywindow.cpp:302,339`). All rebindable in the `inventory` context.
- **Net-ready:** the screen sends `InventoryRequest { player, holder, stack, verb }`; the host checks against its
  state, applies `RpgCommand`s and answers `InventoryOutcome { request, result }`. The screen never changes state; it
  re-syncs (the pattern of `item_use.rs`). `UseItemRequest` becomes the `Use` arm. Stable ids only (net rule 7).
- **Drop** puts a loose placement at the player's feet through the world's own path for spilled items (the game's
  overlay placement, saved, taken back with the normal take). As built (INV4): listed under a category's `more`, never its main verb.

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
falls with the overload. The game's rule is the adapter's; the classic arm is the adapter's hard stop.

As built (INV7, 2026-12-20): the framework knob is `sf_action::MoveLimit { speed_scale, sprint, stamina_scale }`, the
shell's `ActionMoveLimit` component into `Sense::limit` (no gait cap existed: combat's overburden tier only filters moves
through `ActionLoad`). The step refuses Sprint like the gate, scales the steered velocity of every gait and hands the limit
on in `ActionOutput::limit`; `sf_combat` multiplies the sprint and jump stamina costs by it (this engine charges no stamina
for running, so "running costs more" is the sprint and the jump). The game's graded rule is `mw_combat::load::LoadParams::
move_limit`: up to the heavy ratio nothing, to the limit the cost rises to `inventory.load.heavy_stamina_scale`, over it no
sprint and speed `2 - ratio` down to the floor. Carried = every piece in the bag, worn included (`mw_rpg_bevy::stats::
feed_carried` -> `Inputs::carried`); the worn-only C27 equip load stays separate. The bar gets the sheet's capacity
(`inventory_ui::feed_capacity`) and updates after every take, drop or use; a before/after preview of an action waits for
the loot card and barter (INV10b, INV11). The classic hard stop is not built: it would be a second rule beside `move_limit`.

### Container and barter

Carry's grid twice: the other holder's on the left, the player's on the right, one focused item between or below
(comparison still against the player's worn items), the load bar after the move. Take all, stolen markers, the
owner line. Barter adds the price column and the balance line from the existing trade view. One list model, three
sources (OpenMW's `ItemModel`, Daggerfall Unity's trade-extends-inventory).

**As built (2026-12-24), the container screen:** on the shared frame (`ui-style.md`): both names in one head, the load under the player's; the container's grid (35 % of the width), the focused
item (picture, name, number with its difference to what is worn, line, facts), the player's grid (35 %); the keys in the shared line. The panel has room for a two-line name and for a number, so nothing moves on hover. An empty side says
"Nothing here". The tooltip stays the trade window's. Not yet: the amount box (still the old one), the load after the move.

**As built (2026-12-22), limits and owners:** its pane shows contents / limit (`InventoryView::set_capacity`; no limit, no line).
The host refuses what does not fit: the whole stack asked for, never a part, with a toast over the paused window; taking out is never
limited. An owned container reads "(owned)" and its button "Steal all", in the theme's owned colour.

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
| `inv.framing` | offset and aim from the body's root or a `bone`, field of view, order, the `slots` it serves | 3 framings, then one per body part | optional patch |
| `inv.icon_rule` | match (`categories`, `keywords`, `models`), `min_px`, `yaw`, `pitch`, `roll`, `margin`, `lights`, `order` | none | the game's views |
| `inv.light_set` | `key`, `fill`, `rim` (`yaw`, `pitch`, `lux`), `ambient_nits`, `ev100` | none (the studio's tunables) | none yet |
| `ui.feel` | action, motion verb, sound cue | the table in "Feel" | cues, optional patch |
| `ui.column` | (exists) | name, weight, value | stat columns |

Framework defaults live in `superfargoth/base/framework/records/inventory.ron`; a game's in its base mod's
`records/inventory.ron`; strings in `l10n/<locale>/*.ftl`; look in the theme's CSS (tokens only). One more tab,
category, stat, slot or belt needs a file.

### Idle on the stage (W3-B, built 2026-12-16)

While the stage is up and the game paused, the stage's copies follow a double of the body (`sf_character_bevy` `StageDouble`:
its own rig, `Animator` and cloth, marked `AnimPreview`), so the body in the world, its shadow and its graph never change and
nothing is restored on closing. **How it stands = `inv.stage_idle` rows** (`StageIdleDef`): the first by `order` whose `when`
(graph parameters, by name or number) fits; `follow` copies parameters of the body every frame (stance, torch), `set`,
`gestures` (parameters and a trigger), `every_s` (shortest and longest wait). A wrong word is a warning at load and the row is
left out; no fitting row, or a graph without the parameters, is the still body and one log line. No gesture starts while a slot
is aimed; a shot on a bone follows only past `shot_slack_m`. **Held things** have a readiness of the stage's own
(`sf_character_bevy` `StageReadiness`; the world's when none is set): the host sets drawn while a main-hand weapon is equipped,
so a weapon put away in the world is in the hand here with its stance, and at ease with empty hands. Which things show, and
where, stays the record's two mounts. Later (not built): a tired or hurt idle is one more condition.

### Tunables

| Id | Unit | Range | Default | Source |
|---|---|---|---|---|
| `ui.inventory.camera_blend_s` | s | 0-1 | 0.45 | Guess (99 % of a damped glide); the other times in "Feel" alike (NN/g: ~0.1 s small feedback, 0.2-0.3 s screen change) |
| `ui.inventory.stage_idle.on` | bool | | on | Owner 2026-12-16 |
| `ui.inventory.stage_idle.pace` | ratio | 0.25-4 | 1 | Guess: factor on the wait between gestures |
| `ui.inventory.stage_idle.shot_slack_m` | m | 0-0.3 | 0.06 | Guess: a bone's stray before its shot follows |
| `ui.inventory.cell_px` | px at 1080p | 48-160 | 84 | Guess |
| `ui.inventory.framing_clearance_m` | m | 0.05-0.5 | 0.2 | Guess |
| `inventory.load.heavy_ratio` | ratio | 0.5-1 | 0.75 | Guess |
| `inventory.load.over_speed_floor` | ratio | 0-1 | 0.3 | Guess (KCD2 grades it, no number sourced) |
| `inventory.load.heavy_stamina_scale` | ratio | 1-4 | 1.5 | Guess: sprint and jump stamina at the limit |
| `ui.inventory.belt_hud_s` | s | 0-5 | 2 | Guess: how long a cycled belt shows its next item |

## Build plan

Each slice: one visible deliverable plus its tests, then the owner's look. Test scene **`level-inventory`**: a
greybox room, the player standing in the middle, an item kit file (one item per category, two daggers to compare, a
two-handed weapon and a shield, three rings, potions, a book, ingredients, a heavy anvil-like item) and a few items on
the floor; kit rows Alt+1 adds 1,000 items, Alt+2 moves the player into a tight corner, Alt+3 fills past capacity.

Order changed 2026-12-15: the two views first, because they decide whether it feels good; INV numbers keep their meaning.
Owner 2026-12-16: C2, W1, P1, then INV4 and INV5 (drop, eat, read) are built before one single look at all of them.

| Slice | Deliverable | Test scene check |
|---|---|---|
| **C1 Carry** | The Carry view as designed (grid of icon and count, category icons, focused item, footer), replacing INV1's layout; opens on it. Fixes BG-283 | add 1,000 items: clean, readable, quick to cross? |
| **C2 Feel** | The motion verbs, `ui.feel`, cues and sliders, on Carry: focus, use, drop, equip, refuse | play with the sliders: which values feel right? |
| **W1 Wear** | The Wear view and its switch: slots, what fits, camera per body part with fallback (INV6 and INV9 in one). Fixes BG-284, BG-285 | change boots, helmet, weapon; then in the tight corner |
| **P1 Pictures** | `inv.icon_rule` and item pictures rendered from models, cached | are items told apart at a glance? |
| INV2 | Categories, tabs, sorts, verbs per category as files (framework + game); the Rust lists removed. The part C1 needs (tabs, category icon) lands with C1 | add a tab by saving a file while the scene runs |
| INV3 | Facts line: weight, value, owner and the stats a row asks for (condition once worn down); no key | focus the second dagger: are better and worse clear? |
| INV4, INV5 | Drop to the feet and take back; eat and read (the book is an object: own lane) | drop the potions, pick them up; eat |
| INV6b | Worn armour and clothes on the player's body, live on equip and take-off | equip the cuirass: does the body change? |
| INV7 | Weight limit: capacity, load bar marks, the after-action load, graded penalty in play | fill past capacity, walk, try to sprint |
| INV8 | Quick wheel (owner: RDR2 hold-open): assign, hold to open, pick, use in play, combat's quick item fed (scaffold removed) | assign potions, drink in `level-sparring` |
| INV10b | Loot card in the world: a short list beside the target, take / take all / open, theft in red, load before and after, closes by itself when you walk away (QuickLootIE, Loothold, Skyrim Souls RE) | look at the crate, take one, take all, walk away |
| INV10, INV11 | Container, then barter, on Carry's grid | loot the crate; a trader added to the scene |
| INV12 | Big inventories: pad search, sortable table arm | find one item among 1,000 with each device |
| INV14 | Batch: mark several items, then move, drop or sell them together (owner 2026-12-16, later; survey shipped games first) | mark ten, drop them in one go |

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

## Owner decisions

2026-12-15, after the illustrated report and its clickable sketch ("very good report"):
- **Wear and Carry are two views** of the inventory: the 3D body for dressing, the full width for the bag.
- **Quiet style**, close to Red Dead 2, with the strength in motion and sound; it sets every other screen too.
- Books and maps are objects in the world, each its own lane.

2026-12-14:

1. The world stops while the full inventory is open (as today).
2. Quick access in a fight is a **hold-to-open wheel (RDR2)**, not Elden Ring belts: hold a button, the wheel opens
   (time slows, a tunable), pick with the stick or mouse, release to equip or use. The belt data model stays (a wheel
   is a belt shown radially: its sectors are belt entries); "Quick belts (in play)" above is rewritten by INV8's
   builder. Number keys on keyboard still use entries directly.
3. Armour and clothes the player wears **show on their body in this pass**: slice INV6b, built 2026-12-16. The game writes the worn
   items to the avatar's `CharacterState::worn` when they differ; the new outfit is built off the frame and swapped on the same rig, so
   the pose and the held items stay, also while the world is paused. The body shows exactly what is worn: the starting clothes are items
   in the bag, given at a new game, and once on load to a save from before (the mark is the version of the game's player blob). NPCs are already dressed from
   their armour and clothing body parts at spawn (`mw_actors` `source.rs`, `slots.rs`); INV6b re-dresses the player
   live on equip and take-off, through the same path, so the framed body on the screen shows the change.
