# NPCs use smart objects: `UseNear`, slot picking, the walker's pose (`sf_ai`, AI14 = interaction IN8)

Status: spec (AI14-S, 2026-11-29), reviewed against code (AI14-REV, 2026-11-29: "Review answers" at the end). Lane roadmap `docs/roadmaps/ai.md` row AI14; interaction.md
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
  `would_claim` needs the slot's `SlotTerms` (`SlotTerms::of(def_slot, params)`, `claims.rs` 58; the index entry
  carries no terms) and refuses `UserBusy` while the user holds any claim or ticket (`check_claim` 378).
- **Shell messages** (`sf_interaction_bevy`, NPC-ready): `ClaimRequest(Request)` (`lib.rs` 571; ops `Claim`,
  `Enqueue`, `Occupy`, `Release`, `Renew`) applied in `InteractionSystems::Apply`, answered by `ClaimChanged`; and
  `ActivateCommand { user, actor, target, verb, slot, priority, tags }` (`activate.rs` 158, documented for "an NPC's
  `UseSlot` step"). An `InteractionUser` (`seat.rs` 98) is what the door default reads; walkers carry none yet.
- **Seat clip sets** (`sf_interaction_bevy::SeatClipSets`, `seat_clips.rs` 132, public): indexes slot names by the
  naming contract; `resolve` takes the nearest band of the family, **else the fallback family's** (the game passes
  `SEAT_FALLBACK_FAMILY`, `mw_player_bevy/src/lib.rs` 190).
- **Playing a pose clip** needs no graph state: the player avatar plays action clips on the humanoid graph's
  full-body montage slot (`mw_player_bevy/src/avatar.rs` 408 `start`: `graph.slot_clip(name)`,
  `instance.play_slot(SlotRequest { blend_in, blend_out, .. })`; `stop_slot` 432). `SlotRequest::loops` takes
  `LOOP_FOREVER` (`sf_anim_graph/src/slot.rs` 112).
- **Seat shell** (`sf_interaction_bevy/src/seat.rs`): claim, offer, enter, release for users that are **action
  characters** (`ActionCharacter` + `ActionBody`); the body side is `sf_action_bevy::SeatAim`, the clips
  `SeatClips` bound into `ActionAliases` (`seat_clips.rs`). Only the player is one.
- **NPC walkers** (`mw_walkers_bevy`) are `sf_controller` `Mover`s with an `sf_anim` `Animator` (wander driver sets
  `IDLE_VARIANT` + `FIDGET`, `walkers.rs` ~1000), not action characters. No spec plans to make them so
  (`combat-npc.md` drives an action-character duelist in `level-sparring` only).
- **Morrowind defs** (`mw_interaction/src/defs.rs`): seats, beds (`bed.lie` + bed-edge seats), tables and counters
  (`counter.table`, `counter.bar` station slots), swing doors (`door_def` 297: a `pass` slot, `users` = NPC tag, no
  entrances, queues by default; one-way `both_ways: false`, `close_behind: true`; the player toggles through the
  slotless `open` / `close` verbs). **No adverts** (`adverts: Vec::new()`).
- **Navmesh and swing doors**: the leaf is left out of the bake geometry and each doorway is a door-area volume with
  its own polygons (`mw_bake/src/nav.rs` 24, `sf_nav_bake` `DoorVolume`), so corridors already run through a shut
  doorway. Door-state filtering (closed = cost, locked = filtered, NV10a) is **not built**: a locked swing door is
  still on the corridor. A moving leaf pauses while it overlaps a character capsule
  (`sf_interaction_bevy/src/door_body.rs` `block_sweeps`).
- **Directive matches** that a new `DirectiveKind` must extend: `sf_ai` `directive.rs` `name()`, `logical.rs` 154
  (tier-0 transitions); `mw_ai/src/policy.rs` 86 (`options`), 112 (`is_actual_package`); `mw_walkers_bevy`
  `script_ai.rs` 100 (`GetCurrentAIPackage`), `directive_drive.rs` 606 (`serve_routine`). `WindowAct`
  (`sf_ai/src/schedule.rs` 119) is `Copy`, `Stay { radius_m }` only.
- **Perception**: `Awareness::fall_asleep` / `wake` exist (`sf_ai/src/perception.rs` 568); no host calls them.
- **Clips**: the shared humanoid graph has 48 seat clip slots (`mw_graphs/src/sources.rs` 379); bed lie clips are
  animation row AN30c, not baked.

## Reuse check

- **Bevy 0.20:** nothing for smart objects, claims or NPC furniture use.
- **Crates:** none (interaction.md "Reuse check": no smart-object or slot-claim crate; utility-AI crates stale).
- **Ours:** everything below reuses the built core: `find_slots`, `would_claim`/`claim`, `pick_entrance`/`pick_exit`,
  the claim table and its events (`ClaimRequest` / `ClaimChanged`), `ActivateCommand` and the door shell,
  `SeatClipSets`, the avatar's montage-slot playback pattern, `DoorState::{resting, leaf, is_moving}`, `fall_asleep`.
  New code is the AI's choice of a slot, the use steps, and the walker body's pose.

## Industry comparison

| Engine / game | How an NPC uses furniture | Here |
|---|---|---|
| UE5 Smart Objects | find by tag query, **claim** a slot (handle; nobody else may claim it until released), move to it, mark occupied (`USmartObjectSubsystem::MarkSlotAsOccupied`), run the behaviour, **release** with the handle when done or aborted; a state change releases all Claimed or Occupied slots and notifies through `OnSlotInvalidatedDelegate` ([overview](https://dev.epicgames.com/documentation/en-us/unreal-engine/smart-objects-in-unreal-engine---overview), [MarkSlotAsOccupied](https://dev.epicgames.com/documentation/unreal-engine/API/Plugins/SmartObjectsModule/USmartObjectSubsystem/MarkSlotAsOccupied); U: search summaries, pages not read in full) | the same four steps (`Claim, Approach, Use, Exit`) over our claim table; invalidation already releases |
| Skyrim (Creation Kit) | the **Sandbox** package: within its radius the actor picks furniture and idle markers it may use (unowned, or owned by it or its faction), behaviour flags (eating, sleeping, conversation, idle markers), energy biases sitting vs wandering [U: ck.uesp.net and geck.uesp.net Sandbox pages, search summary] | `UseNear { place, radius, want }`: pick within the radius, ownership through the def's `users` filter and the slot's owner tag (MA8 home bed) |
| Gothic (TA_ routines) | a routine names an activity at a waypoint; the NPC uses the "mobsi" there [U: AI11-R research, search summary] | a schedule window's `Use` act |
| Morrowind / OpenMW | vanilla NPCs never use furniture; mods script specific beds per NPC, ownership decides who may use it [U: Nexus forum summaries] | modern addition behind `ai.schedules` (classic = vanilla, no use) |

## Design

### 1. The directive: `UseNear` (saved)

`DirectiveKind::UseNear { place: Location, radius: f32, want: SlotWant }`, `SlotWant { all: Vec<String> }` (tag names,
saved as strings so a save never depends on tag hashing; resolved with `TagId::of` when used). Appended **last** to
`DirectiveKind` (old encodings unchanged; the row runs `test -p sf_save_bevy`). It behaves as `StayNear { home:
place, radius }` everywhere a slot cannot be used (tier 0 and 1, no slot free, no clips for the body): the fallback is
the routine that exists today, so a missing chair never freezes anyone. Concretely: `logical.rs` maps it to the
`StayNear` transition, `name()` is `"use_near"`, and the Morrowind adapter treats it as `StayNear` everywhere
(`options` and `is_actual_package` in `mw_ai/src/policy.rs`, `GetCurrentAIPackage` = Wander in `script_ai.rs`, the
wander routine of `serve_routine` while no slot is in use).

Sources: a schedule window's new act `WindowAct::Use { radius_m, tags }` (`sf.ai.schedule` data; `reconcile` pushes
`GoTo` + `UseNear` instead of `GoTo` + `StayNear`; `WindowAct` loses `Copy`, its users clone), and the dev verb
(AI14h). Record packages never make one (vanilla `AI_W` uses nothing).

### 2. Picking a slot (`sf_interaction::npc`, the one new module)

`pick_slot(index, claims, terms: impl Fn(SlotRef) -> Option<SlotTerms>, playable: impl Fn(&IndexedSlot<O>) -> bool,
near, radius, want: &TagFilter, user: SlotUser, key: UserKey, priority) -> Option<Pick>`, `Pick { slot, score, op:
Claim | Enqueue }`: `find_slots` in order (falloff linear `1 - d / radius`, maths, not a tunable; a slot at exactly
`radius` scores 0 and is dropped by `find_slots`), skipping slots with no terms, not `playable`, or that `would_claim`
refuses; first left wins (deterministic: score, then `SlotRef`). Only when nothing is free, the best slot refused
`Taken` / `GroupTaken` whose terms have a queue with room (`claims.queue(slot).len() < capacity`) is picked with op
`Enqueue`. `terms` is the shell's lookup (def slot -> `SlotTerms::of`, `enabled` = still indexed, as
`activate.rs` 233 does). The caller holds nothing when it picks (`would_claim` refuses `UserBusy` otherwise): a ticket
holder waits for its promotion instead of re-picking. Needs `None`: Morrowind defs carry no adverts, so the score is
distance only; adverts weigh in when a pack ships them (AI27 passes a need).

Claim priority from the directive's source (`sf_ai_bevy`): `Record` -> ambient, `Schedule` -> schedule, `Script` and
quest -> quest; reactions and fights never use slots.

### 3. The use (`sf_ai::slot_use`, Bevy-free)

`SlotUse<S>` (S = the host's slot handle), phases `Seeking -> Claiming [-> Queued] -> Approaching -> Entering -> Using -> Exiting -> Done`; a failure (`SlotFail`) is reported and the use seeks again.
`step(input) -> SlotOutputs`: inputs are the claim answer, arrival at the entrance's approach point, entered, the
directive still serving, the claim still held, a pre-emption; outputs are at most one claim request (`Claim`,
`Occupy`, `Release`), a move goal, the pose to hold or none. Rules:
- **Claim first, then walk** (UE order). The request goes out as a `ClaimRequest` and its answer comes back as a
  `ClaimChanged` on a later tick (the shell's batch), so `Claiming` waits for it. A refusal re-picks once on the
  answer's tick, then falls back to the `StayNear` routine and retries after `ai.slots.repick_s`. A queued ticket
  waits (the `StayNear` routine) until it is promoted to a claim, or until `repick_s` passes, then releases and re-picks.
- **Approach**: `pick_entrance` from the feet, `valid` = the walker's navmesh snap of the approach point; none: fail
  `NoEntrance`, release. Path progress renews the lease (`renew`).
- **Enter**: at the approach point, turn to the entrance's facing, then the body takes the slot frame (`Occupy`).
- **Use** until the directive stops serving (its `until`, a schedule edge, a push above it) or the claim is lost.
- **Exit**: `pick_exit` preferring the entry side, else the nearest navmesh point; then `Release`. A pre-emption
  (reaction row 1-2, a fight, a script push) exits at once; the directive resumes later by re-picking.

### 4. The walker's body (`mw_walkers_bevy`, the adapter's host)

NPC walkers are not action characters, so the walker host executes the use (ai.md "Executors": operators write intent,
the shell turns it into the body; here the shell is the walker's, not `sf_action`'s). Same claim table, same entrance
and exit picks, same `SeatClipSets`; only the body differs:
- **User**: each walker gets an `InteractionUser { user: UserKey::Actor(key), actor, priority, tags: [npc user tag] }`
  (the `users` filters and the door default read it), the priority set from the serving directive's source.
- **Walk**: the approach point is a `NavCorridor` goal, as `GoTo`'s.
- **Pose** `NpcPose { slot, family, band, entry, exit }` on the walker while `Entering..Exiting`: the mover is held on
  the slot frame (no walk, no avoidance; the capsule stays, the slot's object is a contact exception as for the
  player's seated shape, physics.md). The animator plays the set `SeatClipSets::resolve` gives on the humanoid
  graph's full-body montage slot, as the player avatar does (`avatar.rs` `start` / `stop`): enter (`loops: 0`), then
  the loop (`LOOP_FOREVER`), then exit; a set without enter or exit clips blends straight in or out over
  `ai.slots.pose_blend_s` (named fallback `PoseBlend`, removed per family as enter/exit clips land). No graph state
  is needed (review: the montage slot is enough), so this stays in the AI lane's walker host.
- **Only playable slots are offered** (the `playable` predicate of `pick_slot`): the body's `SeatClipSets` holds a
  loop for the slot's **own** family (`resolve` would fall back to the chair family: a bed must never be "used" with
  chair clips). So `bed.lie` is never offered until AN30c bakes lie clips; until then "home at night" stays
  `StayNear` indoors (ai-adapter "Schedules for vanilla NPCs").
- **Asleep**: while `Using` a `bed.lie` slot the observer `fall_asleep`s; exit `wake`s (ai.md "Asleep").

### 5. Doors (swing doors only)

- **Detect**: each tick a walking walker queries `find_slots(feet, ai.slots.door_probe_m, pass verb)`; a hit whose
  doorway plane the corridor's next segments cross, with `DOOR_OPEN` not set, starts a pass.
- **Claim** the `pass` slot with `Enqueue` (doors queue by default): a ticket waits short of the door.
- **Wait point**: Morrowind doors are one-way, and a leaf sweeping into a character pauses (`block_sweeps`), so an
  NPC standing in the arc would hold the door half open. The walker stops on its corridor before the doorway, out of
  the arc on the swing side: the swing side is where `DoorState::resting(true, sign).leaf(def, object)` puts the open
  leaf; the clearance is the leaf's length (`2 x |doorway - hinge|` in the plane) plus the capsule radius (maths).
- **Open** with `ActivateCommand { verb: open, slot: None, .. }` as its `InteractionUser` (the slotless verb the
  player's `open` takes); wait while `DoorState::is_moving()`; walk through; `Release`, which arms `close_behind`
  (the core closes it for the opener only).
- **Refused doors**: a locked or trapped door (crime `LockState`) or one whose record has a script is never activated
  (a scripted door gets the activation first through `Activated`, so the adapter's predicate gates the command; it
  reuses AI12c's load-door rules, `mw_exterior_bevy` `nav_links::refused_doors`: locked, trap, `onactivate` script). Door
  filtering on the navmesh (NV10a) is not built, so the corridor still runs through it: the walker waits at the
  wait point, releases, and the use fails `DoorRefused`; the drive retries after `ai.slots.repick_s`. A real repath
  waits on NV10a (nav).
- **Swing side** (review): the door default takes the user's position only from an `ActionBody`
  (`sf_interaction_bevy/src/door.rs` 259); a walker has none, so `swing_sign` sees the doorway and returns the
  default side. Harmless for Morrowind (every swing door is one-way); a `both_ways` pack door would always swing one
  way for NPCs (logged in `docs/bugs.md`, Interaction).
- Load doors stay `Traverse` (AI12).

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
| AI14a | `pick_slot` (terms lookup, `playable`, `would_claim`, queue last, deterministic) | `sf_interaction/src/npc.rs` (new) + its `mod` line | free beats queue; full queue skipped; lower Reserved preempted, equal refused, Occupied skipped; group; `users` filter; not playable skipped; no terms skipped; tie by `SlotRef` |
| AI14b | `UseNear`, `SlotWant`, `WindowAct::Use` (reconcile pushes it, `WindowAct` not `Copy`), `slot_use` steps; `UseNear` = `StayNear` in every existing match | `sf_ai` (`directive.rs`, `schedule.rs`, `logical.rs`, `slot_use.rs` new); `mw_ai/src/policy.rs`; `mw_walkers_bevy` (`script_ai.rs`, `directive_drive.rs` match arms only) | exact phase sequences: grant on a later answer, refusal re-pick, queued then promoted, queued past `repick_s` re-picks, `NoEntrance`, until ends -> exit -> release, pre-emption exits, claim lost; tier-0 `UseNear` steps as `StayNear`; `sf_save_bevy` goldens pass |
| AI14c | reachability probe over the real content | `mw_exterior_bevy` tests | prints and asserts: Eight Plates has pose slots by family, at least one family whose loop the NPC body's `SeatClipSets` holds (own family, no fallback); counts `bed.lie` playable (expected 0 until AN30c) |
| AI14d | walker host: `InteractionUser`, walk, claim, montage pose, hold, release, demote release | `mw_walkers_bevy` (new `slot_use.rs`), `sf_ai_bevy` source -> priority map | headless: two NPCs, two seats: each takes one, held within 5 cm of its frame, its montage slot playing the loop, released at `until`; a taken seat sends the second to the other; demote mid-use leaves no claim |
| AI14e | `fall_asleep` on `bed.lie`, `wake` on exit | `mw_walkers_bevy` | exact: asleep while using, sight refused, awake after exit |
| AI14f | swing-door pass | `mw_walkers_bevy` | headless: closed one-way door on the corridor: ticket or claim, stops out of the arc on the swing side, opened, passed, released, closed behind; locked and scripted: never activated, use fails `DoorRefused` |
| AI14g | tier invariance | `mw_walkers_bevy` tests | demote and promote while using: same stack and serving directive, no claim, re-picked |
| AI14h | dev verb `ai.use <tag> [radius]` (pushes a `Script` `UseNear` at the NPC's spot) + owner check scene | `mw_walkers_bevy`, `visual-checks/ai.md` | console test: pushed, refused without slots; check registered after AI14c proves a playable family in the scene |

## Review answers (AI14-REV, 2026-11-29)

Checked against code at `59728055`; the fixes are in the sections above.

1. **Pose state**: none is needed. The humanoid graph's full-body montage slot plays any bound clip by name, as the
   player avatar does (`avatar.rs` 408); the walker host plays the seat set there (section 4). The NPC body must
   carry the seat clips in its graph: AI14c proves it on the real content.
2. **Door user without an action character**: yes. `ActivateCommand` is built for NPCs, and the door default takes
   any `InteractionUser` (`ActionBody` optional). Without a body the swing side is the default; that is harmless for
   one-way doors, and logged for `both_ways` ones (section 5).
3. **NV10a**: not built. But swing doorways are their own navmesh polygons (the leaf is left out of the bake), so a
   shut door is on the corridor, never a hole. A locked one is still on it: the walker waits, then fails
   `DoorRefused` (section 5).
4. **Fixed in the spec**: `pick_slot` had no way to get `SlotTerms` (the index entry has none) and ignored
   `UserBusy`; the "playable" check would have accepted `resolve`'s chair fallback for beds; claims answer a tick
   later; a walker standing in a one-way door's arc would hold the door half open; AI14b missed the six existing
   `DirectiveKind` matches and `WindowAct`'s `Copy`.

## As built

- **AI14a** (2026-11-29): `sf_interaction::npc::pick_slot(index, claims, &PickQuery { near, radius, want, user, key,
  priority }, terms, playable) -> Option<Pick { slot, score, op: PickOp::{Claim, Enqueue} }>` (not re-exported at the
  crate root: the module is the AI lane's one file there). Radius 0 scores every slot 1. Tests `npc::tests` (7):
  ties, free beats queue, full queue, preemption, group, `users` / playable / no terms, holder and player.
- **AI14b** (2026-11-29): `DirectiveKind::UseNear { place, radius, want: SlotWant { all } }` (last variant,
  `name()` "use_near") + `DirectiveKind::stay_near()` (its fallback), which tier 0 (`logical.rs`), the Morrowind policy
  options / `is_actual_package`, `GetCurrentAIPackage` (Wander), the drive's wander, greeting and fast-forward use.
  `WindowAct::Use { radius_m, tags }` (not `Copy`; `NoUseTags` at load) reconciles to `GoTo` + `UseNear`.
  `sf_ai::slot_use::SlotUse<S>` is generic over the host's slot handle (no `sf_interaction` dependency); `step(input,
  repick_s, pick)` asks the pick lazily, so a refusal re-picks on its answer's step. A lost claim and a queue timeout
  seek again (no terminal failure); `Done` only once the directive stops. Tests: `tests_slot_use` (8),
  `tests_schedule::a_use_window_*`, `tests_logical::use_near_at_tier_zero_is_its_stay_near`.
  Saves: `sf/ai` **v3** (the shape golden refuses an appended variant without a bump, and the bump makes an older
  build refuse a v3 save cleanly); v2's directive types frozen in `sf_ai::save::legacy::v2` (v1 now chains through
  them), typed step 2 -> 3 maps each kind to its own; v2 bytes are v3 bytes for the same stacks (tested).
- **AI14c** (2026-11-29): `mw_exterior_bevy` `npc_slots_reach_tests` (skips without an install or bake). In "Balmora,
  Eight Plates", male, female and beast humanoid graphs each load all 48 seat clips; own-family playable (no fallback):
  `seat.chair` (10), `seat.bench` (21), `seat.stool` (6) = 37 slots per body. Not playable yet: `counter.bar` (26),
  `counter.table` (40), `seat.bed_edge` (4), `bed.lie` (2): lean and bed clips are AN30b-e. AI14h may register its check.
- **AI14d** (2026-11-29; since 2026-12-24 in `sf_people_bevy::slot_use`, the game fills `Routine` and `SlotOrder`): `mw_walkers_bevy::slot_use` (`drive_slot_uses`, after `drive_directives`, before the wander, only
  with `InteractionClaims`): a serving `UseNear` gets a `WalkerSlotUse` + an `InteractionUser` (`npc` tag, priority from
  `sf_ai_bevy::ClaimTier::of(source)`); playability (own family, no fallback) sits in `pick_slot`'s `terms` lookup (the
  `playable` predicate sees no clip family). The body: corridor to the entrance, Renew on progress, feet lerped onto the
  frame over the enter clip (else `ai.slots.pose_blend_s`), pinned there with the pose as `Part::Slot` (wander paused,
  senses on: not `Held`), loop on the `full` montage slot, exit clip then lerp to `pick_exit`. Tier 0 drops the use; a
  `Remove<WalkerSlotUse>` observer releases. Fix in `SlotUse`: a held stop no longer swallowed `Exited`. Tunables
  `ai.slots.repick_s`, `pose_blend_s` (`sf_ai_bevy::slots`). Not built: the seat collider as a contact exception (physics).
- **AI14e** (2026-11-29): a slot whose clip family is `mw_walkers_bevy::slot_use::SLEEP_FAMILY` (`bed.lie`) puts its
  user's `AiAwareness` to sleep once the enter pose settles (`fall_asleep`, flag on `WalkerSlotUse`); the first `Exit`
  tick and the use's removal (tier 0, despawn) `wake` it (groggy). Woken by noise/touch/damage it stays awake in the bed
  until the use ends or a reaction pre-empts it (no re-sleep in one use). Tests `slot_use_tests::a_bed_user_*`,
  `a_demoted_sleeper_wakes`; chairs never sleep. In play it waits on AN30c's lie clips (AI14c: `bed.lie` unplayable).
- **AI14f** (2026-11-29): `mw_walkers_bevy::door_pass` (`drive_door_passes`, after the corridor and `apply_held_intent`):
  door slots (`KindTag::Door`) within `ai.slots.door_probe_m` (new, `sf_ai_bevy::slots`) whose closed leaf's plane the
  corridor crosses within the leaf's span start a `WalkerDoorPass`: `Enqueue` (occupied at once, a ticket renewed each
  tick), stand at leaf + radius (swing side) or radius (other side) from the plane, starting a braking glide early
  (speed x the mover's brake half-life / ln 2), `ActivateCommand { open }`, walk through, release (arms close-behind).
  Refused doors are the adapter's `NpcRefusedDoors` set (never activated, `WalkerDoorRefused`, retry after `repick_s`);
  a door still shut `repick_s` after the ask (a gate) fails the same way. Gaps: a walker holding a chair claim opens
  without a ticket (one hold per user), so that door stays open; a
  walker already inside the arc when it detects the door stands there (no back-off).
- **AI14f2** (2026-11-29): `mw_exterior_bevy::nav_links::refused_swing_doors` fills `NpcRefusedDoors` at load (in
  `nav_links::add`) with the AI12c rule shared, not copied (one `refused` walk; load doors = references with a
  destination, swing doors = `Door` records without one): locked > 0, trapped, or an `OnActivate` door script. Real
  content: 407 swing doors refused (312 locked, 90 trapped, 5 scripted; 55 ms debug); Balmora 13 of 25, Seyda Neen 4 of 5.
- **AI14g** (2026-11-29): `mw_walkers_bevy` `slot_use_tests::demoted_and_promoted_while_seated_keeps_its_stack_and_re_picks`:
  a seated NPC demoted (`Dormant`) for a second and promoted keeps the same directives (id + spec) and serving
  `UseNear` every tick, holds no claim at tier 0, and re-picks and sits (feet within 5 cm) after promotion. No code
  change was needed.
- **AI14h** (2026-11-29): `mw_walkers_bevy::use_verb` (`ai.use <tag> [radius]`, radius default `mw.ai.use_radius_m`
  8 m Guess): a `Script` `UseNear` at the selected (else clicked) NPC's spot through `MorrowindPolicy`, refused with
  nothing pushed when no indexed slot of the tag within the radius is one its body plays (`BodySeats::plays`, the
  pick's own check; taken slots count). Tests `use_verb_tests` (3). Owner check AI-20 (Eight Plates, `ai.use seat`).
