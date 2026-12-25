# Rows 5 and 6: what the code has, and the slices (read 2026-12-23, nothing was run)

Order: 2a, 1a, 2b (none touches `sf_effects*`), then 1b, 1c, 2c, 2d, 1d.

## Facts that decide the design
- A stack's own values are `Attrs` (`sf_rpg/src/item.rs`), saved already: a meter kept as a `Float` attr changes no save format. Absent = at its start, so pieces stack again.
- `sf_effects` depends on `sf_rpg`: `sf_rpg` can never name `When` or `Trigger`. Numbers go in `sf_rpg::meter`, triggers and costs in `sf_effects::item`.
- Item lines: `ItemCatalog::describe` and `inv.stat` records (`sf_ui_inventory/src/catalog.rs`), drawn by `facts_line` (`sf_ui_screens/src/carry.rs`).
- `sf_sample`: no `sf_effects`, no stat sheet, one slot `HAND`; attrs are lost when an item is put down or taken (`src/items.rs`).
- Any write to `Rpg` re-dresses the body: burn once per game minute or at a threshold, never per tick.
- Morrowind: `mw.health` is an `Int`, `mw.charge` a `Float`. Wear `mw_rpg_bevy/src/wear.rs`, charge `cast/items.rs`, dropped items `item_drop.rs`, light burning does not exist.

## Row 5
- **1a, BUILT 2026-12-24** (rpg.md "Meters") `sf_rpg/src/meter.rs`: `MeterDef { id, title, unit, max, starts, warn_below, at_zero: Stay|TakeOff|UseUp, gives: [{number, empty, full}] }`, `read`, `change -> MeterChange { before, after, warned, emptied }`.
  Care = a meter that starts at 0 and gives damage 1.0 to 1.15, so never below normal. Growing = a meter that strikes fill.
- **1b, HALF BUILT 2026-12-24** (meters and changes; not `worn`, not triggers with a cost) `sf_effects/src/item.rs`, kind `sf.effects.item`, id = the item's: meters, changes per `When`, `worn` source, triggers with a cost. Needs `Worn`, `TakenOff`, `Used` for items.
- **1c, BUILT 2026-12-24 but for the boots** (sample.md) the sample: lamp, blade, boots by file, attrs kept when put down, a fourth item by file only.
  Design for 1a to 1c, read against the code 2026-12-24; the boots and what 1b lacks are left:
  - `sf_rpg::meter`: a meter's value is the `Float` attr of its own name on the stack (read an `Int` too; not finite = at its start; at its
    start the attr goes, so pieces stack). One `change(loadout, stack, name, meter, by)` splits one piece off a larger stack, writes, and does
    `at_zero`; it says `warned` / `emptied` only on the crossing. `number(meters, attrs, name)` multiplies what each gives.
  - `sf_effects::item`: `changes: {name: (on: When, meter, by)}`; `build` takes which `When`s the host answers and refuses the others by
    name (`When::check` is the spells' list). `Every` runs on `ticks_for`, by the tick number, not from the moment it was equipped.
  - Sample: `hold` puts one piece in the hand; `HitLanded.attacker` / `.defender` are `Strikes` / `Struck`; the number `damage` times the
    player's `Fight.attack`, the number `light` a `PointLight` under `Held` (`view.rs`). Mark `Belongings` changed only when a meter moved.
  - Sample: a `Placement` holds no attrs, so what lies in the world needs a map by `PlacementId` in the save's `State`: version 3, and
    `typed_step(1, ..)` must then give version 2's type. Put the new items in the chest (`loot.ron`): tests count what lies in `start.ron`.
  - Boots need a stat sheet and worn effects in the sample: a slice after the lamp and the blade.
- **1d** Morrowind's wear and charge through `meter::change`, tests unchanged; lamps and care behind switches.

## Row 6
- **2a, BG-461:** a levelled creature's body is empty because `body_inventory` (`mw_actors/src/body.rs:55`) knows `NPC_` and `CREA`, not `LEVC`, so `body_loot.rs:186` returns the empty store. Resolve `leveled_pick` there, as `cast/strikes.rs:150` does.
- **2b, BUILT 2026-12-24** (rpg.md "Loot lists") `sf_rpg/src/loot.rs`, kind `sf.rpg.loot`: none-chance, rolls, pick (Weighted, All, HighestLevel), entries (item or list, count, weight, level, when). Pure `roll(tables, list, facts, seed)`; rings named at load.
- **2c, BUILT 2026-12-24** (sample.md "Searching", `sf_sample/src/search.rs`).
- **2d** traders skip levelled lists today (`services.rs:255`, no seed). Moving `mw_rpg/src/levelled.rs` onto the engine's roll changes its draws: only with results unchanged, else say so.

Chosen (decided by the agents, owner to confirm): lamps burn in play time only, not while resting; loot is rolled at the first opening; growth stays with the item when it is sold.
