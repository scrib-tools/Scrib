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
| Gaps | Gothic: windows tile 24 h; Skyrim: falls down the stack | record directives serve the gaps | **match** Skyrim; tiling is a lint (an error in Morrowind's patterns) |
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
    pub occasion: Option<String>,        // a tag of content ("work", "meal"); needed by `Do`
    pub act: WindowAct,                  // Stay { radius_m } | Use { radius_m, tags } | Do { radius_m, what } (LF-3)
}
```

- **Minutes of the calendar day, not `GameTime.minute`.** `GameTime` days are 1,440-minute bookkeeping days
  (`sf_rpg/src/quest.rs` 64-67); a calendar day is `hours_per_day` hours. Every edge is computed with `CalendarView`:
  `from`, `to` lie in `0..=hours_per_day * 60`. The `sf_ai` core takes `&CalendarView` (adds the Bevy-free
  `sf_calendar` dependency; both crates in hakari `final-excludes`).
- **Days.** `All` = every day. A weekday list applies only on days whose `Date::weekday` is in it; a day out of the week
  (festival, `weekday: None`) gets only `All` windows. A weekday list on a calendar without weekdays is a load error.
- **A window that crosses midnight belongs to the day it starts on** (research "What this means"): Monday 22:00-02:00
  runs Monday 22:00 to Tuesday 02:00; its Tuesday part counts in the overlap check below.
- **Errors** (exact messages tested): `from == to` at record load; at `ResolvedSchedule` build, since they need the
  calendar: two windows of one schedule that overlap on some day (after-midnight parts included), an unknown weekday
  or a weekday list on a calendar without weeks, `from`/`to` past the day's length. Windows need not tile the day
  (gaps = record directives); a lint reports gaps, and an adapter may make it an error (Morrowind does, "What an
  adapter must provide").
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

`sf_ai::schedule::reconcile(stack, sched: Option<&ResolvedSchedule>, cal, t, policy, events)` makes the stack agree
with the window active at `t`, and is the only thing that pushes or cancels `Schedule` directives:

0. `stack.advance(t)` first, so a pair whose `Until` is `t` ends `Expired`, not `Cancelled` (tier 0 calls the edge
   hook before its own `advance`, `logical.rs` 336-338).
1. The active window at `t` is the one with `start <= t < end` (midnight rule above), or none. Edges are rounded
   down to the minute (`Limit::Until` is a `GameTime`); a calendar whose day is not a whole number of minutes still
   gets minute edges.
2. Cancel every `Schedule` directive of the actor whose origin is not `sched.id` (rules changed; `sched` = `None`
   cancels all of them) or whose `Limit::Until` is not the active window's end.
3. If a window is active and the stack holds no `Schedule` directive with `origin == sched.id` and
   `Limit::Until(end)`, push its pair, both `DirectiveSource::Schedule`, `origin` the schedule id,
   `Limit::Until(end)`: **`StayNear { home: place, radius }`, then `GoTo(place)` above it.** `GoTo` walks there
   (doors, worldspaces; tier 0 the same) and finishes on arrival; the `StayNear` below then serves, its home taken on
   first serve at the arrival point (tier 2, `directive_drive.rs` 309-318) or `place` (tier 0). Without the `GoTo`, a
   tier-2 `StayNear` would wander where it stands (Morrowind's `AI_W` has no home).
4. At the end, the pair expires by its limit (`DirectiveStack::advance`); nothing else retires it.

`reconcile` is idempotent (the same `t` twice changes nothing), so every caller below may call it freely:

| When | Who calls `reconcile` |
|---|---|
| A window edge (`start` or `end` of any window of the actor) | tier 0: `LogicalState::step` through the env hooks; tiers 1-2: the edge system, each edge of `(last, now]` in order |
| The stack is seeded (first load of the actor) | the game's seed (`mw_walkers_bevy` `seed_directives`), at `now`; no `GameClock` = no schedules |
| Demote (body to tier 0) | the edge system, at `now`, for an actor it had cached that is now in the tier-0 store (state woken): catch-up, since the new state's edges start strictly after `now` (AI11d as built; `demote_body` is unchanged) |
| The rules change (setting, mod list) | the edge system, every actor with a stack, at `now`; tier-0 actors are then `AiLogical::wake`d so their `until` is rebuilt |

- **Promote needs no call:** `AiLogicalSystems::Step` runs before `Promote` in the same tick, and edges are in each
  state's `until` (the due index), so a promoted state has every edge `<= now`; the edge system's next span starts
  there, and a repeat of an edge already pushed changes nothing.
- **The clock moving back is not handled.** Only `GameClock::set_hour` does it, a dev tool that "stalls timers set
  later than the new instant" (`sf_ids/src/clock.rs` 166-167); the stack ignores a `now` before its clock
  (`directive.rs` 555-557). The edge system sets `last = now` and pushes nothing; schedules resume when the clock
  passes the old instant, like every other timer.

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
- **Tiers 1-2.** `sf_ai_bevy` `apply_schedule_edges`, run by the game's system through `AiScheduleTick::apply` with its own stack policy and event sink (as Step; AI11d as built) (`FixedUpdate`, set `AiScheduleSystems::Edges`, **after
  `AiLogicalSystems::Promote` and before the game's directive drive**): for every stack in `AiDirectives` not in the
  tier-0 store, if `now >= next_edge[actor]` it calls `reconcile(edge)` for each edge in `(last, now]` in order, then
  caches the next edge. `last` is the previous tick's `now` (one `GameInstant`, not saved); the half-open span pushes
  each edge once. Per tick it costs one compare per scheduled actor (the cache), so no budget tunable. After `Promote`
  so that a skip (rest, wait) needs no special case: MA7b's Enter has demoted every awake body at the span start and
  `Step` has walked the span at tier 0, so the edge system sees only the bodies MA7b keeps loaded (dead, held,
  paralysed) and walks their stack-only edges. A forward `set_hour` (no `AiTimeSkips` record) is walked the same way,
and so is a stack whose body is gone without a tier-0 state. `seed_directives` runs in `Update` on `Added<AiActor>`
only when no stack exists yet (`directives.rs` 378-436), so the seed call happens once per actor.
- **Owner Q3 (sleep at night except night workers)** is data: a pattern's night window sends people home (MA8); a
  guard's or night trader's window runs at night. Sleeping in a bed is the bed slot's activity (AI14, ai.md
  "Perception" Asleep); until AI14 "home at night" is `StayNear` indoors (ai-adapter).
- **Owner Q4 (storms empty the streets, people find cover)** is not a schedule: AI27's free-time picker ([ai-freetime.md](ai-freetime.md)) and its
  weather consideration rank above `Schedule`, and the routine resumes when the storm ends, by the stack.

## What an adapter must provide (review AI11-REV, Morrowind as the case)

- **A stack policy that lets a schedule push keep the record directives.** `MorrowindPolicy::push`
  (`mw_ai/src/policy.rs` 123-139) gives every non-`Record` push OpenMW's `cancelOther`: wander and travel both have
  `should_cancel_previous_ai` and `can_cancel`, so a `Schedule` push would cancel the NPC's record packages (the
  gaps would serve nothing) and the pair's `GoTo` would cancel its own `StayNear`. Schedules are a modern addition
  that vanilla never stacks, so the adapter decides: **a `Schedule` push cancels nothing and is inserted above the
  topmost `Record` or `Schedule` entry, below everything else** (scripts, quests, fights keep OpenMW's rules). A
  script push still cancels the pair (`cancelOther`), and the next edge brings the routine back.
- **No vanilla travel-range rule on schedule walks.** A tier-2 `GoTo` whose target (goal, or its leg's door) is past
  `ai.travel.max_range_m` (Morrowind's file: 102.4 m, OpenMW `isWithinMaxRange`) stands still (`directive_drive.rs` 699-706). A
  shopkeeper's home door across Balmora can be past that, so `Schedule`-source `GoTo`s skip the check; script
  `AiTravel` keeps it (vanilla).
- **Patterns that tile the day.** In a gap the record directives serve again, and a tier-2 `StayNear` keeps the home it
  took on its first serve (`directive_drive.rs` 309-318), possibly in another worldspace, while tier 0 travels to the
  record `home`. So Morrowind's patterns (MA8) tile 24 h (Gothic's rule, research finding 1) and the gap lint is an
  error for them; the framework keeps gaps legal for packs whose record directives are place-free.

## Doing something at a place (LF-3)

A `Do` window says the occasion, the place says what can be done there (`docs/roadmaps/life.md` section 3). Made-up names:

```ron
define(kind: "sf.ai.schedule", id: "netmaker", value: (windows: [
  (from: "06:00", to: "18:00", place: Anchor("loft"), occasion: "toil", act: Do(radius_m: 12.0)),   // what: "mend" narrows it
])),
define(kind: "sf.ai.place", id: "net_loft", value: (offers: {
  "mend": (activity: "mend.net", for: ["toil"], weight: 3.0, hours: [("06:00", "12:00"), ("14:00", "18:00")]),
  "tar":  (activity: "mend.hull", for: ["toil"], when: ["self.rank >= 3"], at_once: 1, stay_min: (20.0, 40.0), group: "regatta"),
})),
define(kind: "sf.ai.offer_group", id: "regatta", value: (on: false)),   // no record: on
```

- **Where the types live.** Places, offers and the choice are the brain's: `sf_ai::place`. Whether a body can play an
  activity and a place can fill its roles is the interaction core's: `sf_interaction::life::can`. Neither crate knows the
  other; activities cross as record ids and the host joins them in one trait, `OfferWorld { fact, can }`.
- **Choosing** (`survey`, `choose`): of every area within the window's radius, each offer is checked for occasion, kind of
  thing, rest after a failure, group, hours, room (`Crowd`), `when`, then playable and fillable; one open offer is picked by
  weight, seeded by actor and minute. First the activity, each with the weight it has in the area where it weighs most, then
  the area it is done in: ten overlapping streets offer what one does (2026-12-08; before, each counted its `about` again).
  `at_once` stays per area.
- **The directive** (`DirectiveKind::Do`, `sf_ai::doing`) is pushed like any window's and carries the choice (`Doing`), so
  `reconcile` is unchanged and a save holds it. `step_do`, on the host's decide tick, drops a choice that is done, failed, at
  the end of its stay or closed, and chooses again. A failure rests that activity in that area for `ai.slots.repick_s`; so
  does one done sooner than that after it was chosen. Nothing fits: the stay, looked at again after `repick_s`.
- **A stay runs from the arrival.** The body reports when it is in place (`DoSays::InPlace`), and `stay_min` counts from that
  moment. Until then the choice lasts for the longest way (`OfferWorld::way_ms`; in the game
  `interact.activity.way_max_s`, after which the activity fails) and the stay after it, never past its hours or the window.
  The length is rolled from the actor and the minute of its choice, so nothing more is saved; after a load it is
  counted from the new arrival.
- **Out of view** it is its stay and keeps its choice (LF-12 gives it progress: `LogicalTransitions::transition`, `Do` arm).
- **As built in a game** (pass B1, `sf_people_bevy/src/doing.rs`). `decide` runs on the fixed tick after the schedule edges and
  before the directives serve, only for drawn bodies in view whose `Do` has something to decide. The crowd is read off the
  stacks, the offer table is built once per animation asset (again on a records reload or a change of `perform.stand_ins`),
  an area's slots and things are counted when somebody asks. The activity host (`activity.rs`) performs the choice as it does a
  `Custom` directive, with two differences: its roles are looked for in the chosen area, and what it cannot bind does not start
  at once, so the brain picks again. `ActivityOver::choice` carries the report back. Facts an offer may read: `self.class`,
  `self.faction`, `self.rank`, `world.hour`. A thing that already meets the goal (an empty tankard) is not counted.
  A `Do` ranks as its window does: free time (shelter, lamp rounds), reactions, scripts and quests come first, then the same
  choice starts afresh. The group switches are not saved yet.
- **An activity with no base and no role** wants nothing of the body: while it is the choice, the window's stay and its gestures
  go on (the host starts nothing), so a place can offer "nothing in particular" with a weight and a length like the rest.
- **Which areas there are** is the game's: it fills `LifePlaces.areas` from its own rules and keeps those a level named
  (the showcase: `mw.ai.place_rule`, `bevyrrowind/crates/mw_ai/src/places.rs`, rules and offers in its `places.ron`).

## Saves, net, debug

- **No new saved state.** The pair lives in the saved stack (ai.md "Saves"); pushes happened in the tick they were
  due, so a save at `t` holds every edge `<= t`. On load the edge system starts with `last = now` and the caches are
  rebuilt; `reconcile` on seed covers actors first loaded after the save. ai.md's "schedule cursor" is therefore not
  stored (the next-edge cache is derived).
- **Net:** host only (directives are host state); clients see bodies.
- **Debug:** the AI overlay's stack line already prints `schedule` and `until` (`directive.rs` 683-702); nothing new.

## Tunables

A window's times and radius are content (`sf.ai.schedule`), not engine tunables; the edge check has no budget,
distance or threshold. One tunable, the stagger below: `ai.schedule.offset_max_s` (1200 s = 20 game min, range
0-3600, Guess, Live; `sf_ai_bevy::schedule::SCHEDULE_TUNABLES`, in the game's catalog).

## Stagger (AIX-1, owner 2026-12-01 "staggered business hours")

Everyone on a pattern switches on the same minute: at 20:00 every shop in a town empties at once. Each actor's
resolved windows move by its own offset, `sf_ai::stagger_minutes(actor, max)`: whole minutes in `-max..=max` from
`actor_hash` alone, so the same on every load and in every save (nothing stored). `ResolvedSchedule::shifted` moves
every window by it, wrapping round the calendar day (`to` stays in `1..=day`; a start pushed past midnight takes the
next weekday, before it the previous one); a whole-day window stays. All windows move together, so a valid schedule
stays valid. The adapter applies it when it builds its rules (rules change on a new value: reconcile all). Per-business
hours are content, not an offset: a rule picking one NPC or one cell gives it its own pattern (Morrowind: `Who::Npc`,
`Who::Cell`, ai-adapter.md). Industry ("Industry comparison" above): Gothic's windows are per NPC to the minute,
Skyrim's per actor, so authored content spreads by hand; a seeded offset spreads patterns shared by many NPCs. The
size is a Guess, tuned by play.

## Build plan

| Row | Deliverable | Files | Test (exact) |
|---|---|---|---|
| AI11a | `sf.ai.schedule` kind, `ScheduleDef` load + errors, `ResolvedSchedule`, `active_window(cal, t)`, `next_edge(cal, after)` | `sf_ai/src/schedule.rs`, `lib.rs`, `Cargo.toml` (+`sf_calendar`) | edge table: plain window, midnight crossing (Mon 22-02 on Tue), weekday list vs out-of-week day, 26 h calendar day, `24:00`; each load error message |
| AI11b | `ScheduleRules`, `NoSchedules`, `reconcile` (pair push, stale cancel, idempotent) | `sf_ai/src/schedule.rs` | exact stacks: push at start, nothing twice, expiry at end, a quest above serves first and the routine serves after it, the old pair ends `Expired` (not `Cancelled`) at an edge it shares with the next window, a pair of another schedule id cancelled, `None` cancels every `Schedule` directive and nothing else |
| AI11c | `ScheduledEnv` (tier-0 hooks), `StoreEnv` wraps it, `AiSchedules` resource (rules + `CalendarView`) | `sf_ai/src/schedule.rs`, `sf_ai_bevy/src/logical.rs`, `sf_ai_bevy/src/lib.rs` | `sf_ai`: 3 h `fast_forward` = 180 one-minute `step`s (same `DirectiveDone` sequence, same stack, same position) across two edges and a door route |
| AI11d | `apply_schedule_edges` (tiers 1-2, after `AiLogicalSystems::Promote`), next-edge cache, reconcile on demote, rules change (+ wake tier 0), `last = now` on a backward clock | `sf_ai_bevy/src/schedule.rs` (new), `lib.rs`, `logical.rs` | headless `App`: ticks across 08:00 push once; a forward jump over two edges gives both pushes and ends in order; a body demoted at 08:00 holds the 08:00 pair; a tier-0 actor is not reconciled by this system; `set_hour` back pushes nothing; a rules swap to `NoSchedules` empties the `Schedule` entries |
| AI11f | Morrowind policy for `Schedule` pushes (no `cancelOther`, inserted above the top `Record`/`Schedule` entry) + `Schedule`-source `GoTo` skips the travel range | `mw_ai/src/policy.rs`, `mw_walkers_bevy/src/directive_drive.rs` | exact stacks: a pair over two record wanders keeps both, `GoTo` on top, `StayNear` next; a script `AiTravel` on top cancels the pair (vanilla); a `Fight` stays above a later pair; tier 2: a `Schedule` `GoTo` 150 m away walks, a `Script` one stands |
| AI11e | game wiring: walker drive after `AiScheduleSystems::Edges`, `seed_directives` reconciles | `mw_walkers_bevy/src/directive_drive.rs`, `directives.rs`, `lib.rs` | headless over the real record db (skip without data): a Balmora NPC given a test schedule (work 08-20 at a Balmora interior) at 07:59 gets the `GoTo` pair at 08:00, its first leg a Balmora door, its record wander still below; first loaded at 10:00 it gets it on seed |

Adapter rows (MA8: patterns, anchors, validator report, `ai.schedules` setting) follow in ai-adapter.md after these.

## Review (AI11-REV, 2026-11-29)

Checked against `sf_ai` `logical.rs` / `directive.rs`, `sf_ai_bevy` `logical.rs`, `mw_ai` `policy.rs`,
`mw_walkers_bevy` `directive_drive.rs` / `directives.rs`, `sf_ids` `clock.rs`, `.config/hakari.toml`. Fixed: (1) the
pair could not exist under `MorrowindPolicy` and a push wiped the record packages (adapter rule + AI11f); (2) the
102.4 m travel range would stall schedule walks at tier 2 (AI11f); (3) "reconcile when the clock moves back"
cannot work, since the stack ignores a past `now` (dropped, dev-only); (4) the old pair ended `Cancelled` at a shared
edge (`advance` first); (5) a body demoted in the tick of an edge missed it (reconcile on demote; edge system after
`Promote`, which also makes skips need no special case; promote needs no call); (6) overlap vs midnight rule
contradicted each other; calendar-dependent errors move to resolve time; (7) tier-2 gaps keep a first-serve home
(Morrowind patterns tile the day). Confirmed: tier-0 edge hooks exist and feed `until`; `Step` before `Promote`;
`sf_ai` and `sf_calendar` both in hakari `final-excludes`; `CalendarView` is `Clone`; seed runs once per actor.
Sources: research is search summaries only (U); no claim here rests on more than its row says.

## As built

- **AI11a** (`sf_ai/src/schedule.rs`, tests `tests_schedule.rs`): `ScheduleDef` / `WindowDef` (serde `try_from`:
  `from == to`, an empty `days` list, a bad radius refused at load; unknown fields refused), `DayMinute` as `"HH:MM"`,
  `resolve(id, def, &CalendarView, place)` (weekday names matched ignoring ASCII case; "no weeks" = no weekdays or no
  epoch weekday; overlap conservative across festival days), `active_window` (checks yesterday, today and tomorrow:
  a rounded start may precede its day) and `next_edge` (scans up to a year and a week). `sf_ai` now depends on
  `sf_calendar`.
- **AI11b** (`sf_ai/src/schedule.rs`): `ScheduleRules::schedule_of`, `NoSchedules`, `reconcile(stack, sched, cal, t,
  policy, events) -> Reconciled { cancelled, pushed }` as specced (advance, cancel foreign or stale `Schedule`
  entries, push `StayNear` then `GoTo` so the `GoTo` serves first under `ModernPolicy`). The "ours" test is origin +
  `Until(end)`, so a pair already finished in part (the `GoTo` arrived) is not pushed again.
- **AI11c** (`sf_ai/src/schedule.rs`, `sf_ai_bevy/src/logical.rs`): `ScheduledEnv { inner, rules, cal }` delegates the
  host env and answers the edge hooks (`next_edge`, `reconcile`; `inner`'s own hooks shadowed). `AiSchedules` (rules +
  the `CalendarView` they were resolved against, `env(inner)`) is inserted by the game; `AiTierZero::step` and
  `fast_forward` wrap `ctx.env` through it, so `StoreEnv` wraps `ScheduledEnv`. `sf_ai_bevy` now depends on `sf_calendar`.
- **AI11d** (`sf_ai_bevy/src/schedule.rs`): `apply_schedule_edges` + `AiScheduleTick::apply(now, policy, events)`, run by
  the game's system in `AiScheduleSystems::Edges` (after `Promote`, before `ControllerSystems::Drive`) with its own policy,
  so record renewals keep their extras. `AiScheduleEdges` caches each tier 1-2 stack's next edge (first seen:
  `next_edge(now)`); edges before the stack's clock are skipped. Demote catch-up is there (a cached key now in the store:
  reconcile at `now`, wake), not in `demote_body`. A backward clock clears the cache and pushes nothing; rules inserted,
  replaced or removed reconcile every stack and wake tier 0. `AiDirectives::iter_mut` added.
- **AI11f** (`mw_ai/src/policy.rs`, `mw_walkers_bevy/src/directive_drive.rs`): `MorrowindPolicy::push` inserts a
  `Schedule` push at the topmost `Record`/`Schedule` entry (else the bottom), cancelling nothing (no combat stop, no
  `cancelOther`); `on_end` is unchanged (an `Until` limit never repeats). The tier-2 `GoTo` walk records at its start
  whether the travel range applies (`ranged`: false for a `Schedule` source) and skips `isWithinMaxRange` when not.
- **AI11e** (`mw_walkers_bevy/src/schedule_edges.rs`, `directives.rs`, `logical.rs`): `apply_edges` in
  `AiScheduleSystems::Edges` (in `logical::add`, before `apply_script_pushes` and `drive_directives`, so the drive walks
  an 08:00 `GoTo` in that tick) runs `AiScheduleTick::apply` through `Renewing`; renewed repeats move their extras and
  homes (`follow_renewed`, shared with tier 0), the edges' ends feed `AiRuns`. `seed_schedule` gives a fresh stack the
  window `now` falls in; `ai_load` clears `AiScheduleEdges`. Nothing pushes until the game inserts `AiSchedules` (MA8).
- **AIX-1** (`sf_ai/src/schedule.rs`, `sf_ai_bevy/src/schedule.rs`, `mw_ai/src/schedules.rs`,
  `mw_exterior_bevy/src/ai_schedules.rs`): `stagger_minutes` + `ResolvedSchedule::shifted` ("Stagger");
  `MorrowindSchedules::staggered(index, max, cal)` keeps the index on the patterns' minutes and answers the shifted
  copies; `ai_schedules::add` registers `ai.schedule.offset_max_s` and builds staggered, `sync_stagger` rebuilds on a new
  value (before the switch's sync) and replaces `AiSchedules`. Mw rules gain `Who::Npc(id)` and `Who::Cell(name)`.
- **LF-3 pass A** (`sf_ai/src/place.rs`, `doing.rs`, `schedule.rs`, `directive.rs`; `sf_interaction/src/life/can.rs`): "Doing
  something at a place" as written above. `register_schedule_kinds` registers the two new kinds too. `sf/ai` is v7 (`Do`
  appended; v6 frozen). Offers name activities only: scenes come with LF-9. Nobody switches or saves `GroupSwitches`,
  names areas, keeps `Stock` or calls `step_do` in the game yet (pass B): there a `Do` wanders as its stay.
