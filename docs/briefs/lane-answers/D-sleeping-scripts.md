# A script whose inputs did not change sleeps (optimization pass, `tick_global_scripts`)

**Built** (2026-12-24, `script_rest_tests.rs`), the first of the smaller costs too; the other two smaller costs at the end are open.
Design from reading the code at d3821e61d. How often real scripts would sleep is not known: count it.
Wiki: `docs/wiki/engine/rpg-and-scripting.md` ("Global MWScripts", local scripts). Order: `PERF.md` on `claude/orders`.

Whether they do sleep in the whole game: yes, counted over a made-up install (`apps/bevyrrowind/src/quiet_scripts_tests.rs`): 4 waiting scripts, 0 runs
in 100 frames beside a person, in an open talk and after it. The talk marked `Rpg` in each frame before (`Rpg::options_tick`). Not covered there: the
original's content, a fight, voices, a crime, a trip. A bark's line (`bark_said`), a landed hit, a game minute's refill of a drained enchanted item
and a walker's changed package (`sync_ai_runs`) each wake everyone once.

## Idea
A run is a function of its own locals and what it reads. A run that asked for nothing, left its locals bit-equal and read only
things that carry a version gives the same result until the version moves: skip it. No difference for the player, so the
proof is a comparison, not a look. Many scripts only declare a variable or wait for a journal stage.

## Mechanism
- `mw_script/src/instances.rs`, `InstanceHost`: two methods with defaults that never let anything sleep: `version() -> Option<u64>`
  (`None`) and `settled() -> bool` (`false`: the run since `begin_run` / `begin_local_run` read only versioned things and asked for nothing).
- `LocalInstance` and `GlobalInstance`: a private `rests_at: Option<u64>`, not saved, not part of equality. Both `tick`s skip an
  instance with `rests_at == host.version()` (read again before each run: an earlier script of the same tick may have moved it).
  Set after a committed run when `settled()`, no pending start or stop, no `ScriptRunning` read (`Scoped::script` marks the run), locals
  equal by `to_bits`, and the version is the one from before the run. Compare through one reused buffer, no clone per run.
- Cleared by `set_local`, `insert`, `restore`, `set_paused`, `get_mut`, start and stop. Anything new that writes locals must clear it.
- `mw_rpg/src/script_host.rs`: the version lives with the game (`GlobalScripts`), goes in at the tick's start and comes back at its end.
  Mark a run unsettled by default in every `Host` method; allow only what is listed here.

| Read | May the run sleep? |
|---|---|
| journal index, dead count, `OnDeath` that answers 0, `GetItemCount` on the player | yes, it follows `Rpg` |
| a global | yes, but NOT `gamehour`, `dayspassed`, `day`, `month`, `year`: `services::sync_clock` writes them past change detection |
| `MenuMode`, `CellChanged`, `GetPCCell` | yes; `GlobalScripts::tick` moves the version when `Moment::menu` or `cell_changed` differ from the last tick |
| `OnActivate` that answers 0 | yes; `GlobalScripts::press` moves the version |
| a function that is not built yet (constant answer) | yes |
| `GetSecondsPassed`, `GetDistance`, stats, AI, `SayDone`, `GetDisabled`, poses, jail, travelling, other objects' and scripts' variables, items of anyone but the player | no: they change without marking `Rpg`, or a base id names the nearest one |

- **The version moves** with every write of a run that another script could read. Not for a global written with the value it already
  has, nor for messages, sounds, music: one script that says the same thing every tick must not wake all others. After a tick in
  which it moved, move it once more: what `Rpg::apply` made of the ops may differ from the run's own overlay.
- **Between ticks** `tick_global_scripts` knows whether anyone else changed `Rpg` (`rpg.is_changed()`: its own `set_changed` of the last tick
  does not count, the point above covers that). Safe default: `GlobalScripts::tick` wakes everyone unless the system said "unchanged"
  for this one tick, since tests, the console and loads change `Rpg` directly. `travel.rs` writes `travelling` past change detection (not in the "yes" list).
- `publish` then needs only the instances that ran or were written; it copies every one's values today, each tick.
- A live switch `mw.script.rest` (`Def<bool>`, on), in `SCRIPT_TUNABLES` and really read from the `Tunables` store, as the A/B arm. The two
  tunables there now are only read as their defaults (`local_scripts.rs`, `radius`): do not copy that.

## Tests
1. **Comparison** (the important one): made-up scripts over every kind of read and write, a seeded list of events between ticks (journal, global,
   press, death, menu, cell, item, dialogue writing `id.var`, save and load, a global started and stopped), some hundred ticks, once
   with rest on and once off: same ops, same variables, same snapshot after every tick.
2. A hundred ticks of 50 scripts with nothing to do: 0 runs after the first; a changed global: all run once.
3. A timer script runs every tick and wakes nobody.
4. One per line of the "yes" table: what it reads changes, it runs in that same tick.

## Smaller costs seen beside it, each its own commit
- `ScriptHost::stat` builds `format!("{:?}", call.function)` for each call, only needed for the "no self" report.
- `set_actor_places`: `RegionCell::of` makes a new `String` per loaded actor and tick indoors, and the map is filled anew. Update entries in place
  and compare the cell by name first. `track_script_region` and `region.centre.clone()` do the same for the player.
- `sync_ai_runs`, `sync_overlay` and `script_lines::sync` run in both `FixedUpdate` and `Update`; `script_lines::sync` clones the set each time.
