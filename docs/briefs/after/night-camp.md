# After version 1: visitors at night (row `night-camp`, lane screens; branch `claude/after-night-camp`)

State 2026-12-25: **claimed, nothing built.** The code was read (on `claude/after` 3c1ccbb7a); this is what a builder needs. Any lane may go on.

## Found in the code
- Rule: `sf_rpg/src/rest.rs`. `RestPlan::interrupt_at` cuts `passed_hours()` and `span_ms()`; nothing sets it.
- Host: `mw_rpg_bevy/src/rest.rs`. `host_rest` makes the plan and starts the fade; `apply_pending_rest` (exclusive, at the fade's cut) passes the
  time and heals by `passed_hours()`. The visitor is drawn before the time passes and put into the world after it, in that function.
- Night or day: `GameClock.now`, `sf_ids::clock` `hour_of_day(day_ms)`. The cell: `PlayerCell` (`mw_rpg_bevy/src/place.rs`: `interior`, `region`).
- Somebody new in the world: `PlacementOverlay::spawn(worldspace, Placement)` then `spawn_live(world, ws, vec![placement])`, as `item_drop.rs`
  `drop_stack` and `shot_stick.rs` `place` do for things. Class `Actor` comes from `mw_world::source::resolve_base` (also for a levelled
  list), and `CharacterSpawner` builds the body. Not tried with a person or a creature: check first that one appears, thinks and is saved.
- Morrowind's own data: `Region::sleep_creature` (a levelled list's name, in the `tes3` crate); no `.rs` file of ours reads it. `mw_actors::leveled_pick`
  is a scaffold that always takes the lowest level: a visitor by the player's level needs a real pick.
- Hostile: `AiHostilities.entry(actor).add(PerceptTarget::Player(HOST_KEY), HostileReason::Script, ..)`, as `mw_walkers_bevy/src/script_fights.rs`.
  Creatures that attack by themselves need nothing.
- A place with floor and no wall in between: `sf_player_bevy/src/drop.rs` `drop_place_beside` shows the probes to use.

## Proposed (decided by the agents, owner to confirm)
1. Engine, `sf_rpg/src/visitors.rs`: record `sf.rpg.visitor`, by name: who (record names with weights, or "the place's own list", which the game
   answers), how many, chance per hour, from which to which hour, inside or outside, regions, in a bed or not, how far away. A draw is a pure function of
   records, facts and a seed (as `sf_rpg/src/loot.rs`), so a test repeats it. It gives the hour and who; the hour goes into `interrupt_at`.
2. Game: `base/records/visitors.ron`, one row for the wild that asks for the region's list; the adapter; a switch, off; a line on waking.
3. Test: a made-up visitor added by a file alone breaks off a sleep; none when awake, in the wrong hours or with the switch off.
4. Then lying down first (BG-333, `ask_rest` opens the screen at once).

ROADMAP, CHANGELOG, `docs/bugs.md`: nothing to add yet (BG-332, BG-333 stay open).
