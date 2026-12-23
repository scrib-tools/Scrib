# The effect systems at rest: slices (read against the code 2026-12-23, nothing run)

Gain: the crate's five traced systems share about 0.010 ms per tick. The real scans over everybody are `tick_sets`, `run_casts` and `gone`: 2, 3 and 6 matter most.
`wear` compares only the player (`WornSources` sits on the host alone). `superfargoth/crates/sf_effects_bevy/src/{lib,magic}.rs`.

Bevy 0.20.1, from source: a system's own condition runs after its predecessors; a set's condition runs once, before its first member, so `EffectSystems::Commands` gets none.
Several `.run_if` are all evaluated; `and_then`/`or_else` short-circuit and leave the other side's cursor and `last_run` alone. An empty `write_batch` still marks `Messages` changed.

1. [x] (without `publish_requests` and `end_failed_holds`: the condition costs what their empty loop costs) Output and commands: `publish_requests` when `pending.requests` is not empty; `publish` on `stat_ops` or `events`; `end_failed_holds` on `events`; `run_commands` when `!read.0.is_empty(&messages)` (`EffectCommandsRead`).
2. [x] `tick_sets`: private index `TimedEffects(BTreeSet<(ActorRef, Entity)>)`, today's order. Filled in `index_insert` if `is_timed()`, removed in `index_discard` before its owner check, set or cleared at the
   write-back of `run_commands`, dropped by `tick_sets` when no longer timed (read before any mutable deref). Condition: not empty.
3. [x] `run_casts`: public `ActiveCasts(BTreeMap<ActorRef, Entity>)`; at the start keep only entries with `Effects` and a running clock, after each caster insert or remove by `clock.is_some()`.
   Condition: `let new = commands.read().count() > 0; new || !active.is_empty()`, reading first. `Casts.clock` is public: nobody outside sets it to `Some`; say so there.
4. [x] `run_triggers`: unread `TriggerFactMessage`, or `pending.facts` not empty, or `sources.has_every()`.
5. [x] (one condition that remembers what it owes, for missing tables and a parked wearer) `wear`: both tables exist `.and_then(` a non-empty `Query<(), (With<WornSources>, Or<(Changed<Effects>, Changed<WornSources>)>)>`. As separate `.run_if`s the change would be used up while tables are missing (test that).
   Not `WornStarted`; no `Changed` filter inside `wear`.
6. [x] `mw_rpg_bevy/src/cast/words.rs:47` (needs 3; named by two reviews): `gone` on an unread `TravelArrived` or `ActiveCasts` not empty (reading first: an old arrival must not break a later cast), looping over `ActiveCasts`;
   `aim` on `ActiveCasts`; `report_blows` on `HitLanded`, never on the switch; `let_go` while holding; `tell_broken` on `CastStepMessage`. Tests to add: the switch goes off during a cast; an arrival a tick before the press.

Counting test: after each update walk `get_schedule(FixedUpdate)`'s systems and count changes of `get_last_run()` (precedent `sf_view_picture_bevy/src/tests.rs:191`). 500 characters at rest, 100 ticks: 0 runs.
Started at rest: 8 to 2 in the crate, 3 to 0 and (`Update`) 2 to 0 in `cast/words.rs`. Registered: unchanged.
