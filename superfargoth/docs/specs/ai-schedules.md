# NPC schedules: `sf.ai.schedule`, `ScheduleRules`, window edges (`sf_ai`, AI11)

Part of [ai.md](ai.md) ("Directives"). A schedule says **where an actor should be and what it does there at each hour**:
shops open at dawn and close at night, people walk home and sleep. It does so only by pushing `Schedule` directives
onto the actor's stack at window edges; everything else (walking, doors, tier 0, reactions, quests) is the stack's.
Research: [ai-schedules-2026-11-29.md](../research/ai-schedules-2026-11-29.md) (AI11-R; its sources are cited there,
most read as search summaries, marked U). The Morrowind patterns, anchors and validator are the adapter's
([ai-adapter.md](../../../bevyrrowind/docs/specs/ai-adapter.md) "Schedules for vanilla NPCs", slice MA8).

## Reuse check

- **Bevy 0.20:** no game-time scheduling. Game time is our `sf_sky_bevy::GameClock` (`now: GameInstant`), the calendar
  `sf_calendar::CalendarView` (Bevy-free; `date(instant)` gives weekday, hour, minute; `day_ms()`; days may be out of
  the week, a day need not be 24 h). Bevy's `Time<Fixed>` is wall time, not game time.
- **Crates** (AI11-R search): `bevy_ingame_clock` (its own clock), `bevy_cronjob` (wall-clock cron),
  `saddle-world-day-night` (git only, a `TimeActive` marker by hour). None reads our clock or calendar, none pushes
  onto a directive stack, none can be stepped by tier 0 out of frame time. Built here, on `CalendarView` +
  `DirectiveStack` + the tier-0 window-edge hooks that already exist (`sf_ai/src/logical.rs`, `LogicalEnv::
  next_window_edge` / `on_window_edge`, called by `LogicalState::step`, default `None`).
- **Industry:** a schedule is a list of time windows each naming a place and a behaviour (Skyrim package schedules,
  Gothic `TA_Min(npc, start, stop, state, waypoint)`, Cyberpunk community periods; research finding 1). Interrupts sit
  above and the routine resumes (Gothic, Skyrim's package stack; finding 2). Quest orders outrank the routine (Skyrim's
  alias stack; finding 4).

## Industry comparison

| Aspect | Shipped | Ours | Verdict |
|---|---|---|---|
| Window | Skyrim: day of week or date, start hour, duration; Gothic: start/stop to the minute | day of week + minute of the calendar day, `from..to` | **match** (no dates: Skyrim's midnight bug mixes the two) |
| Gaps | Gothic: windows tile 24 h; Skyrim: falls down the stack | record directives serve the gaps | **match** Skyrim; tiling is a pack lint |
| Edge | Gothic: the state ends gracefully, the next starts | push with `Limit::Until(end)`, the old one expires; slot exit is the executor's | **match** |
| Interrupt | Gothic: damage or talk assigns a state, routine resumes | reactions, scripts, quests rank above `Schedule` | **match** |
| Out of view | Skyrim, Exult: placed where the schedule says, walk skipped | tier 0 walks the route logically; a wait steps every edge in order | **better** (no teleport) |
| Quest safety | Skyrim: quest aliases above the actor's packages; Radiant dialled back | `Quest > Script > … > Schedule` + a veto hook the adapter's validator fills | **match** |
| Place vs act | KCD: smart areas own the behaviour done there | window names a place; its slots say what (AI14, AI27) | **match** |

## Data: `sf.ai.schedule`

```rust
pub struct ScheduleDef {                 // record kind sf.ai.schedule
    pub windows: Vec<WindowDef>,
}
pub struct WindowDef {
    pub days: Days,                      // All | Some(Vec<String>) (weekday names of the calendar)
    pub from: DayMinute,                 // "08:00": minute of the calendar day
    pub to: DayMinute,                   // "20:00"; to < from crosses midnight; "24:00" allowed
    pub place: PlaceRef,                 // Anchor(String) ("home", "work", a slot tag) | At(Location)
    pub act: WindowAct,                  // Stay { radius_m }  (AI14 adds UseSlot { tag })
}
```

- **Minutes of the calendar day, not `GameTime.minute`.** `GameTime` days are 1,440-minute bookkeeping days
  (`sf_rpg/src/quest.rs` 64-67); a calendar day is `hours_per_day` hours. Every edge is computed with `CalendarView`:
  `from`, `to` lie in `0..=hours_per_day * 60`. The `sf_ai` core takes `&CalendarView` (adds the Bevy-free
  `sf_calendar` dependency; both crates in hakari `final-excludes`).
- **Days.** `All` = every day. A weekday list applies only on days whose `Date::weekday` is in it; a day out of the week
  (festival, `weekday: None`) gets only `All` windows. A weekday list on a calendar without weekdays is a load error.
- **A window that crosses midnight belongs to the day it starts on** (research "What this means"): Monday 22:00-02:00
  runs Monday 22:00 to Tuesday 02:00, whatever Tuesday's windows say.
- **Load errors** (record db load, exact messages tested): `from == to`; two windows of one schedule that overlap on
  some day; an unknown weekday; `from`/`to` past the day's length. Windows need not tile the day (gaps = record
  directives). A pack lint (not an error) warns on gaps, for packs that want Gothic's tiling.
- One schedule per actor. Which actor gets which schedule (by class, faction, cell group, id) is the adapter's
  assignment record; the framework only asks `ScheduleRules`.

## The seam: `ScheduleRules`

```rust
pub trait ScheduleRules: Send + Sync {
    /// The actor's schedule with every place resolved, or None: unscheduled (classic rules, not assigned,
    /// vetoed by the quest-safety validator, or an anchor that does not resolve).
    fn schedule_of(&self, actor: ActorKey) -> Option<&ResolvedSchedule>;
}
pub struct NoSchedules;                  // classic: every actor None, exactly the record packages
pub struct ResolvedSchedule { pub id: RecordId, pub windows: Vec<ResolvedWindow> } // place: Location
```

- **Anchors resolve once**, when the adapter builds its rules (load, mod list change); a window whose anchor does not
  resolve makes the whole schedule `None` for that actor (ai-adapter: "a pattern applies only where its anchors
  resolve"), never a half schedule.
- **Quest safety is a veto, not a rank trick.** `schedule_of` returns `None` for every actor the adapter's validator
  excludes (Morrowind: scripted, position-addressed, essential, own-cell-dialogue NPCs, MA8). The framework adds the
  rank: `Quest > Script > Memory > Reaction > Schedule > Record` (ai.md drives row 5).
- Host game setting (`ai.schedules = modern | classic` in Morrowind) installs the rules; changing it is a rules
  change (below).

## Edges: one function, `reconcile`

`sf_ai::schedule::reconcile(stack, sched, cal, t, policy, events)` makes the stack agree with the window active at
`t`, and is the only thing that pushes or cancels `Schedule` directives:

1. The active window at `t` is the one with `start <= t < end` (midnight rule above), or none.
2. Cancel every `Schedule` directive of this schedule (`origin == sched.id`) whose `Limit::Until` is not the active
   window's end (a stale window: rules changed, clock moved back).
3. If a window is active and the stack holds no `Schedule` directive with `origin == sched.id` and
   `Limit::Until(end)`, push its pair, both `DirectiveSource::Schedule`, `origin` the schedule id,
   `Limit::Until(end)`: **`StayNear { home: place, radius }`, then `GoTo(place)` above it.** `GoTo` walks there
   (doors, worldspaces; tier 0 the same) and finishes on arrival; the `StayNear` below then serves, its home taken on
   first serve at the arrival point (tier 2, `directive_drive.rs` 306-318) or `place` (tier 0). Without the `GoTo`, a
   tier-2 `StayNear` would wander where it stands (Morrowind's `AI_W` has no home).
4. At the end, the pair expires by its limit (`DirectiveStack::advance`); nothing else retires it.

`reconcile` is idempotent (the same `t` twice changes nothing), so every caller below may call it freely:

| When | Who calls `reconcile(now)` |
|---|---|
| A window edge (`start` or `end` of any window of the actor) | tier 0: `LogicalState::step` through the env hooks; tiers 1-2: the edge system |
| The stack is seeded (first load of the actor) | the game's seed (`mw_walkers_bevy` `seed_directives`) |
| Promote or demote (tier change) | `sf_ai_bevy` promote/demote |
| The clock moves back (`set_hour`, console) or the rules change | the edge system, every scheduled actor |

- **Never every tick.** Between edges nothing re-pushes, so an order that cancelled the pair stands until the next
  edge. Morrowind's `StackPolicy` cancels lower packages when a script pushes (`mw_ai/src/policy.rs` 5-11,
  `cancelOther`): a scheduled NPC given `AiTravel` by a script loses its pair and resumes at the next edge. Such NPCs
  are vetoed anyway when the validator sees the script (MA8).
- **Graceful edge.** The push happens at the edge, always (tier equivalence needs it). What the body does first is the
  executors': an actor on a slot (seated, in bed) plays the slot's exit before walking (AI14 `UseSlot`); an actor in
  talk or trade is pinned (`sf_ai::alloc::Pin::Dialogue`) and walks once the pin releases. The schedule never waits
  for them.

## Tiers and fast-forward: the same pushes, no teleport

- **Tier 0.** `sf_ai::schedule::ScheduledEnv { inner, rules, cal }` wraps the host `LogicalEnv`: `next_window_edge`
  returns the actor's next `start` or `end` strictly after `after` (from `ResolvedSchedule` + `cal`), `on_window_edge`
  calls `reconcile`. `sf_ai_bevy`'s `StoreEnv` (`logical.rs` 251-303) wraps through it, so a game writes no schedule
  code. `step` already takes the edge as an event among arrivals and deadlines (`logical.rs` 330-338, 420-424).
- **Fast-forward** (rest, wait, travel: `fast_forward`, `logical.rs` 452-462; MA7b demotes every awake body for the
  span) steps every event in order, so **a 3 h wait gives the same pushes, in the same order, and the same final stack
  as 3 h of play.** That is AI11's acceptance test (research "What this means"), at tier 0 and across tiers.
- **Tiers 1-2.** `sf_ai_bevy` system `apply_schedule_edges` (`FixedUpdate`, set `AiScheduleSystems::Edges`, before
  the game's directive drive and `stack.advance`): for every stack in `AiDirectives` not in the tier-0 store, if
  `now >= next_edge[actor]` it calls `reconcile(edge)` for each edge in `(last, now]` in order, then caches the next
  edge. `last` is the previous tick's `now` (one `GameInstant`, not saved); the half-open span pushes each edge once.
  Per tick it costs one compare per scheduled actor (the cache), so no budget tunable.
- **Owner Q3 (sleep at night except night workers)** is data: a pattern's night window sends people home (MA8); a
  guard's or night trader's window runs at night. Sleeping in a bed is the bed slot's activity (AI14, ai.md
  "Perception" Asleep); until AI14 "home at night" is `StayNear` indoors (ai-adapter).
- **Owner Q4 (storms empty the streets, people find cover)** is not a schedule: AI27's free-time picker and its
  weather consideration rank above `Schedule`, and the routine resumes when the storm ends, by the stack.

## Saves, net, debug

- **No new saved state.** The pair lives in the saved stack (ai.md "Saves"); pushes happened in the tick they were
  due, so a save at `t` holds every edge `<= t`. On load the edge system starts with `last = now` and the caches are
  rebuilt; `reconcile` on seed covers actors first loaded after the save. ai.md's "schedule cursor" is therefore not
  stored (the next-edge cache is derived).
- **Net:** host only (directives are host state); clients see bodies.
- **Debug:** the AI overlay's stack line already prints `schedule` and `until` (`directive.rs` 683-702); nothing new.

## Tunables

None new. A window's times and radius are content (`sf.ai.schedule`), not engine tunables; the edge check has no
budget, distance or threshold.

## Build plan

| Row | Deliverable | Files | Test (exact) |
|---|---|---|---|
| AI11a | `sf.ai.schedule` kind, `ScheduleDef` load + errors, `ResolvedSchedule`, `active_window(cal, t)`, `next_edge(cal, after)` | `sf_ai/src/schedule.rs`, `lib.rs`, `Cargo.toml` (+`sf_calendar`) | edge table: plain window, midnight crossing (Mon 22-02 on Tue), weekday list vs out-of-week day, 26 h calendar day, `24:00`; each load error message |
| AI11b | `ScheduleRules`, `NoSchedules`, `reconcile` (pair push, stale cancel, idempotent) | `sf_ai/src/schedule.rs` | exact stacks: push at start, nothing twice, expiry at end, a quest above serves first and the routine serves after it, stale pair cancelled after a backward move, `NoSchedules` leaves the stack untouched |
| AI11c | `ScheduledEnv` (tier-0 hooks), `StoreEnv` wraps it, `AiSchedules` resource (rules + `CalendarView`) | `sf_ai/src/schedule.rs`, `sf_ai_bevy/src/logical.rs`, `sf_ai_bevy/src/lib.rs` | `sf_ai`: 3 h `fast_forward` = 180 one-minute `step`s (same `DirectiveDone` sequence, same stack, same position) across two edges and a door route |
| AI11d | `apply_schedule_edges` (tiers 1-2), next-edge cache, reconcile on promote/demote, clock moved back, rules change | `sf_ai_bevy/src/schedule.rs` (new), `lib.rs`, `logical.rs` | headless `App`: ticks across 08:00 push once; `set_hour` back cancels and re-pushes; a tier-0 actor is not reconciled by this system; tier-2 ticks over 3 h = a 3 h skip (same events) |
| AI11e | game wiring: walker drive after `AiScheduleSystems::Edges`, `seed_directives` reconciles | `mw_walkers_bevy/src/directive_drive.rs`, `directives.rs`, `lib.rs` | headless over the real record db (skip without data): a Balmora NPC given a test schedule (work 08-20 at a Balmora interior) at 07:59 gets the `GoTo` pair at 08:00, its first leg a Balmora door; first loaded at 10:00 it gets it on seed |

Adapter rows (MA8: patterns, anchors, validator report, `ai.schedules` setting) follow in ai-adapter.md after these.

## As built

(none yet)
