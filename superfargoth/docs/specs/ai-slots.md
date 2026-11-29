# NPCs use smart objects: `UseNear`, slot picking, the walker's pose (`sf_ai`, AI14 = interaction IN8)

Status: spec (AI14-S, 2026-11-29), to review (AI14-REV). Lane roadmap `docs/roadmaps/ai.md` row AI14; interaction.md
row IN8 ("= AI14, AI lane builds"). The interaction core (claims, point index, entrances, pose and door slots) is
interaction.md's and is built (IN0-IN3, IN33); this file is the NPC side only.

## Goal

What the player sees in Seyda Neen and Balmora (lane scope "a day in town"): a publican behind the bar, patrons on the
Eight Plates' chairs, a shopkeeper at the counter during the work window, NPCs who go home at night and, once the lie
clips exist, lie in their own bed asleep (owner Q3), and NPCs who open an interior swing door instead of walking
into it. Not here: carrying props or chair pull-out (IN9), workstation jobs (IN42), loose-item taking (IN16), errands
(AI32), free-time choice (AI27 picks *when* and *what*; this file is *how a slot is used*).

## What exists today (checked 2026-11-29)

- **Interaction core** (`sf_interaction`, Bevy-free): `Claims` (`claims.rs`: `claim`, `would_claim` dry run 351,
  `enqueue`, `occupy`, `release`, `renew`), `PointIndex::find_slots` (`index.rs` 235: tag filter, user filter,
  `advert(need) x falloff`, sorted score then `SlotRef`), `pick_entrance` / `pick_exit` (`entrance.rs` 29, 36), doors
  (`door.rs`). Priorities are tunables `interact.claim.priority_{ambient 10, schedule 20, quest 30, player 30}`.
- **Seat shell** (`sf_interaction_bevy/src/seat.rs`): claim, offer, enter, release for users that are **action
  characters** (`ActionCharacter` + `ActionBody`); the body side is `sf_action_bevy::SeatAim`, the clips
  `SeatClips` bound into `ActionAliases` (`seat_clips.rs`). Only the player is one.
- **NPC walkers** (`mw_walkers_bevy`) are `sf_controller` `Mover`s with an `sf_anim` `Animator` (wander driver sets
  `IDLE_VARIANT` + `FIDGET`, `walkers.rs` ~1000), not action characters. No spec plans to make them so
  (`combat-npc.md` drives an action-character duelist in `level-sparring` only).
- **Morrowind defs** (`mw_interaction/src/defs.rs`): seats, beds (`bed.lie` + bed-edge seats), tables and counters
  (`counter.table`, `counter.bar` station slots), swing doors (a `pass` slot, `users` = NPC tag). **No adverts**
  (`adverts: Vec::new()`).
- **Perception**: `Awareness::fall_asleep` / `wake` exist (`sf_ai/src/perception.rs` ~569); no host calls them.
- **Clips**: the shared humanoid graph has 48 seat clip slots (`mw_graphs/src/sources.rs` 379); bed lie clips are
  animation row AN30c, not baked.

## Reuse check

- **Bevy 0.20:** nothing for smart objects, claims or NPC furniture use.
- **Crates:** none (interaction.md "Reuse check": no smart-object or slot-claim crate; utility-AI crates stale).
- **Ours:** everything below reuses the built core: `find_slots`, `would_claim`/`claim`, `pick_entrance`/`pick_exit`,
  the claim table and its events, the `SeatClips` naming contract, `fall_asleep`. New code is the AI's choice of a
  slot, the use steps, and the walker body's pose.

## Industry comparison

| Engine / game | How an NPC uses furniture | Here |
|---|---|---|
| UE5 Smart Objects | find by tag query, **claim** a slot (handle), move to it, mark occupied, run the behaviour, **release**; a state change releases all claims with a callback; StateTree runs it as a parent state with "reach" and "use" children [U: Epic overview page, search summary] | the same four steps (`Claim, Approach, Use, Exit`) over our claim table; invalidation already releases |
| Skyrim (Creation Kit) | the **Sandbox** package: within its radius the actor picks furniture and idle markers it may use (unowned, or owned by it or its faction), behaviour flags (eating, sleeping, conversation, idle markers), energy biases sitting vs wandering [U: ck.uesp.net and geck.uesp.net Sandbox pages, search summary] | `UseNear { place, radius, want }`: pick within the radius, ownership through the def's `users` filter and the slot's owner tag (MA8 home bed) |
| Gothic (TA_ routines) | a routine names an activity at a waypoint; the NPC uses the "mobsi" there [U: AI11-R research, search summary] | a schedule window's `Use` act |
| Morrowind / OpenMW | vanilla NPCs never use furniture; mods script specific beds per NPC, ownership decides who may use it [U: Nexus forum summaries] | modern addition behind `ai.schedules` (classic = vanilla, no use) |

## Design

### 1. The directive: `UseNear` (saved)

`DirectiveKind::UseNear { place: Location, radius: f32, want: SlotWant }`, `SlotWant { all: Vec<String> }` (tag names,
saved as strings so a save never depends on tag hashing; resolved with `TagId::of` when used). Appended **last** to
`DirectiveKind` (old encodings unchanged; the row runs `test -p sf_save_bevy`). It behaves as `StayNear { home:
place, radius }` everywhere a slot cannot be used (tier 0 and 1, no slot free, no clips for the body): the fallback is
the routine that exists today, so a missing chair never freezes anyone.

Sources: a schedule window's new act `WindowAct::Use { radius_m, tags }` (`sf.ai.schedule` data; `reconcile` pushes
`GoTo` + `UseNear` instead of `GoTo` + `StayNear`), and the dev verb (AI14h). Record packages never make one (vanilla
`AI_W` uses nothing).

### 2. Picking a slot (`sf_interaction::npc`, the one new module)

`pick_slot(index, claims, near, radius, want: &TagFilter, user: SlotUser, key: UserKey, priority, falloff) ->
Option<(SlotRef, f32)>`: `find_slots` in order, skipping slots `would_claim` refuses for this user and priority, first
left wins (deterministic: score, then `SlotRef`). A slot with a queue and a free ticket is taken only when nothing is
free (`enqueue`). Falloff: linear `1 - d / radius` (maths, not a tunable). Needs `None`: Morrowind defs carry no
adverts, so the score is distance only; adverts weigh in when a pack ships them (AI27 passes a need).

Claim priority from the directive's source (`sf_ai_bevy`): `Record` -> ambient, `Schedule` -> schedule, `Script` and
quest -> quest; reactions and fights never use slots.

### 3. The use (`sf_ai::slot_use`, Bevy-free)

`SlotUse { slot, phase, since }`, phases `Claiming -> Approaching -> Entering -> Using -> Exiting -> Done | Failed(why)`.
`step(input) -> SlotOutputs`: inputs are the claim answer, arrival at the entrance's approach point, entered, the
directive still serving, the claim still held, a pre-emption; outputs are at most one claim request (`Claim`,
`Occupy`, `Release`), a move goal, the pose to hold or none. Rules:
- **Claim first, then walk** (UE order); a refused claim re-picks once in the same tick, then falls back to the
  `StayNear` routine and retries after `ai.slots.repick_s`.
- **Approach**: `pick_entrance` from the feet, `valid` = the walker's navmesh snap of the approach point; none: fail
  `NoEntrance`, release. Path progress renews the lease (`renew`).
- **Enter**: at the approach point, turn to the entrance's facing, then the body takes the slot frame (`Occupy`).
- **Use** until the directive stops serving (its `until`, a schedule edge, a push above it) or the claim is lost.
- **Exit**: `pick_exit` preferring the entry side, else the nearest navmesh point; then `Release`. A pre-emption
  (reaction row 1-2, a fight, a script push) exits at once; the directive resumes later by re-picking.

### 4. The walker's body (`mw_walkers_bevy`, the adapter's host)

NPC walkers are not action characters, so the walker host executes the use (ai.md "Executors": operators write intent,
the shell turns it into the body; here the shell is the walker's, not `sf_action`'s). Same claim table, same entrance
and exit picks, same `SeatClips` naming contract; only the body differs:
- **Walk**: the approach point is a `NavCorridor` goal, as `GoTo`'s.
- **Pose** `NpcPose { slot, family, band, entry, exit }` on the walker while `Entering..Exiting`: the mover is held on
  the slot frame (no walk, no avoidance; the capsule stays, the slot's object is a contact exception as for the
  player's seated shape, physics.md), the animator plays the family's loop by the `SeatClips` contract
  (`<family>.b<band cm>.{enter.<side>, loop, exit.<side>}`), enter and exit clips when the set has them, else a
  0.25 s blend (named fallback `PoseBlend`, removed per family as enter/exit clips land).
- **Only playable slots are offered**: the pick's `users` check includes a host predicate "this body's graph has a
  loop clip for the family" (from the graph's slot names). So `bed.lie` is never offered until AN30c bakes lie clips;
  until then "home at night" stays `StayNear` indoors (ai-adapter "Schedules for vanilla NPCs").
- **Asleep**: while `Using` a `bed.lie` slot the observer `fall_asleep`s; exit `wake`s (ai.md "Asleep").
- **Animation dependency**: driving the NPC graph's pose state from `NpcPose` is the animation system's graph work
  (the walker writes the component; the graph reads it). If the NPC graph has no pose state, that row is the
  animation lane's and AI14d's body test checks the pinned pose only.

### 5. Doors (swing doors only)

A walker whose corridor reaches a door's `pass` slot whose leaf is shut (`door.open` not set) claims it (queue ticket
when taken), opens it through the door shell as its user (the activation path a player's `open` takes, `users` = NPC),
walks through, releases; `close_behind` closes it. A locked, trapped or scripted door never opens (crime `LockState`,
AI12c refusals); the walker repaths (nav NV10a cost) or stands. Probe ahead `ai.slots.door_probe_m` along the
corridor. Load doors stay `Traverse` (AI12).

### 6. Tiers, saves, net

- Tier 0 and 1 hold no claims: the logical position is `place` (StayNear rules). Demotion releases the walker's claim
  (the host, before the body leaves); promotion re-picks on the first serve. Tier invariance = same stack, same
  serving directive, no claim left behind (exact test).
- Claims are not saved (interaction.md); the directive is. On load the first serve re-picks.
- Host only (claims and directives are host state); clients see the pose through the body.

## Tunables (`ai.slots.*`, `Gameplay`, scope `Dev`, Guess)

| Key | Unit | Default | Range | Source |
|---|---|---|---|---|
| `ai.slots.repick_s` | game s | 30 | 5-600 | Guess (Skyrim sandbox re-evaluates every few minutes of game time [U]) |
| `ai.slots.door_probe_m` | m | 3 | 1-10 | Guess (two strides ahead) |
| `ai.slots.pose_blend_s` | s | 0.25 | 0.05-1 | Guess (`PoseBlend` fallback only) |

## Build plan

| Row | Deliverable | Files | Test (exact) |
|---|---|---|---|
| AI14a | `pick_slot` (find, `would_claim`, queue last, deterministic) | `sf_interaction/src/npc.rs` (new) + its `mod` line | free beats queue; lower Reserved preempted, equal refused, Occupied skipped; group; `users` filter; tie by `SlotRef` |
| AI14b | `UseNear`, `SlotWant`, `WindowAct::Use` (reconcile pushes it), `slot_use` steps | `sf_ai` (`directive.rs`, `schedule.rs`, `slot_use.rs` new) | exact phase sequences: grant, refusal re-pick, `NoEntrance`, until ends -> exit -> release, pre-emption exits, claim lost; `sf_save_bevy` goldens pass |
| AI14c | reachability probe over the real content | `mw_exterior_bevy` tests | prints and asserts: Eight Plates has pose slots by family, at least one family whose loop clip the NPC graph has; counts `bed.lie` playable (expected 0 until AN30c) |
| AI14d | walker host: walk, claim, pose hold, release, demote release | `mw_walkers_bevy` (new `slot_use.rs`), `sf_ai_bevy` priority map | headless: two NPCs, two seats: each takes one, held within 5 cm of its frame, released at `until`; a taken seat sends the second to the other; demote mid-use leaves no claim |
| AI14e | `fall_asleep` on `bed.lie`, `wake` on exit | `mw_walkers_bevy` | exact: asleep while using, sight refused, awake after exit |
| AI14f | swing-door pass | `mw_walkers_bevy` | headless: closed door on the corridor: claimed, opened, passed, released, closed behind; locked: never opened |
| AI14g | tier invariance | `mw_walkers_bevy` tests | demote and promote while using: same stack and serving directive, no claim, re-picked |
| AI14h | dev verb `ai.use <tag> [radius]` (pushes a `Script` `UseNear` at the NPC's spot) + owner check scene | `mw_walkers_bevy`, `visual-checks/ai.md` | console test: pushed, refused without slots; check registered after AI14c proves a playable family in the scene |

## Open questions (for AI14-REV)

1. Does the NPC humanoid graph expose a pose state the walker can drive (AI14c answers), or is it animation's row?
2. Can a walker be a door shell user without being an action character (`sf_interaction_bevy/src/door.rs` user path)?
3. Is NV10a (door polys) built, so a shut door is pathable at a cost rather than a hole?
