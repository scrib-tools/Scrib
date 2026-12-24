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
- **1a** `sf_rpg/src/meter.rs`: `MeterDef { id, title, unit, max, starts, warn_below, at_zero: Stay|TakeOff|UseUp, gives: [{number, empty, full}] }`, `read`, `change -> MeterChange { before, after, warned, emptied }`.
  Care = a meter that starts at 0 and gives damage 1.0 to 1.15, so never below normal. Growing = a meter that strikes fill.
- **1b** (after M1 step 4) `sf_effects/src/item.rs`, kind `sf.effects.item`, id = the item's: meters, changes per `When`, `worn` source, triggers with a cost. Needs `Worn`, `TakenOff`, `Used` for items.
- **1c** the sample: lamp, blade, boots by file, attrs kept when put down, a fourth item by file only.
- **1d** Morrowind's wear and charge through `meter::change`, tests unchanged; lamps and care behind switches.

## Row 6
- **2a, BG-461:** a levelled creature's body is empty because `body_inventory` (`mw_actors/src/body.rs:55`) knows `NPC_` and `CREA`, not `LEVC`, so `body_loot.rs:186` returns the empty store. Resolve `leveled_pick` there, as `cast/strikes.rs:150` does.
- **2b, BUILT 2026-12-24** (rpg.md "Loot lists"; no host yet) `sf_rpg/src/loot.rs`, kind `sf.rpg.loot`: none-chance, rolls, pick (Weighted, All, HighestLevel), entries (item or list, count, weight, level, when). Pure `roll(tables, list, facts, seed)`; rings named at load.
- **2c** the sample's chest and body name a list; filled at the first opening, saved.
  Read for it on 2026-12-24, so that nobody reads it again:
  - A `sample.container` record (`name`, `interact`, `shape`, `material`, `loot`) placed by a `placed` line like an item (`items::placed` gives the stable id); a
    `loot: Option<String>` on `sample.creature`. A new verb `search` in `objects.ron` with a line `verb-search` in `sample.ftl`.
  - One system like `items::lay`: what can be searched = every container and every dead creature with a list, less what was searched; it registers or
    removes `Usable` and `IndexChange` by the difference, so a load and a new game need nothing of their own. A chest needs `solid()` and its `Usable.body`, or the
    sight ray calls it hidden.
  - On `UseApproved` with `search`: `LootTables::draw` into `Belongings`, a toast with what was found. Facts: share the `Facts` answers of `talk.rs` (`player.item.*`,
    `world.dead.*`, `quest.*`) and refuse at the start, by name, a condition that asks for anything else.
  - Saved: a seed of the game and the searched ids, in `save::State`; it is postcard, so `VERSION` 2 and a `typed_step` from 1. Tests keep a fixed seed; `main.rs` sets a
    random one. `items::check` must know containers; its message is quoted word for word in `docs/starter-guide.md`, tested by `tests/it/guide.rs`.
- **2d** traders skip levelled lists today (`services.rs:255`, no seed). Moving `mw_rpg/src/levelled.rs` onto the engine's roll changes its draws: only with results unchanged, else say so.

Chosen (decided by the agents, owner to confirm): lamps burn in play time only, not while resting; loot is rolled at the first opening; growth stays with the item when it is sold.
