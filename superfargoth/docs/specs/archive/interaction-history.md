# Interaction: as-built history (moved from interaction.md, 2026-12-14)

The slices' as-built notes, oldest first as they stood in [interaction.md](../interaction.md). Current design: that
spec; what was tried and measured: `docs/ledger/interaction.md`.

## As built (IN0a, 2026-11-25)

`superfargoth/crates/sf_interaction` (`def.rs`, `claims.rs`, `params.rs`, `tests_claims.rs`; 26 exact tests). Departures
from the text above, all kept: exclusion groups are **bit masks** (a plain id could not express a bench whose ends
both exclude the middle but not each other); `TagId` is local with `sf_action`'s FNV-1a hash (values match),
`TagFilter { all, any, none }`, `Tick` a local `u64`. **Invalidation by scope**: owner/slot reasons (`OwnerDestroyed`,
`OwnerMoved`, `OwnerUnloaded`, `SlotDisabled`) also end that slot's tickets and promote nobody; user reasons and lease
expiry promote the queue head the same tick. Queue edges: a preempted user facing a full queue gets
`Invalidated(Preempted)`; `enqueue` = claim else ticket (so it can preempt); a claim on a free slot whose queue head
ranks equal or higher is `Taken`. Extra refusals `NoQueue` (also for players), `NotHolder`, `NotOccupied`,
`OutOfReach`, `HandsFull`, `NoHold`. Hand claims emit no events; `Exited` is the shell's. `SlotTerms::of(def, params)`
fills default queue capacities; the shell (IN31) binds `InteractParams` from `interact.*` and `tick_hz` from the
fixed step.

## As built (IN0b, 2026-11-26)

`index.rs`, `verbs.rs`, `entrance.rs`, `cook.rs`, `tests_queries.rs` (13 exact tests; crate total 39). Departures, kept:
**one `PointIndex<O>` for all loaded cells** (border queries need no merge; the shell removes a cell's placements on
unload), owner handle `O` and focus key `T` generic (Bevy-free); `find_slots` falloff is a caller function of metres,
scores ≤ 0 dropped, an unadvertised need scores 0, no need scores 1; `rank_verbs(def, placement, state_tags,
would_claim)` (the closure carries user, tags and priority; built from the new `Claims::would_claim`, same checks as
`claim`); `pick_entrance`/`pick_exit` take the user position in the object frame (`to_local`). `FocusStabilizer`: hold
freezes only an existing target; with none (or it vanished) the best is taken at once; a challenger must beat
current × (1 + `focus_switch_margin`) for `focus_switch_s`. `cook` is identity for now.

## As built (IN31a, 2026-11-26)

`superfargoth/crates/sf_interaction_bevy` (`lib.rs`, `tests.rs`; 6 headless tests). `InteractionPlugin`; resources
`InteractionSettings`, `InteractionClaims`, `InteractionIndex` (`PointIndex<Entity>`), `InteractionTick`; messages in
`ClaimRequest(Request)`, `InvalidateClaims`, `IndexChange::{Insert, Move, Remove}`; out `ClaimChanged(InteractionEvent)`
and `ClaimAnswered` (callers need refusals back: the AI picks another slot on `QueueFull`). One `FixedUpdate` run in
`InteractionSystems::Apply`: tick + 1, index changes (sorted by placement), invalidations (sorted), one `apply_batch`,
lease `tick`, answers and events out; send order never matters. `tick_hz` from `Time<Fixed>`; 13 `interact.*`
tunables live. A claim on a slot not in the index is refused `Disabled` in the shell. **IN31a-fix (2026-11-26):** `InteractionFrames`
keeps each object's current frame and, while any slot is held, its **anchor** (the frame when first held); `Move`
measures from the anchor (small drifts add up) and calls `Claims::owner_moved`; a re-insert first ends holds on slots
it disables or no longer has (`SlotDisabled`), then treats a new frame as a move. Anchors reconcile once per tick from
the core's events (`Claims::held_slots`). Hosts write requests `.before(Apply)`, read
events `.after(Apply)`.

## As built (IN31b1, 2026-11-26)

`sf_interaction_bevy/src/activate.rs` (+ `tests_activate.rs`, 6 headless tests): the activation contract above.
`ActivateCommand { user, actor, target, verb, slot, priority, tags }` (tags: the user's, for slot `users` filters)
validated in `InteractionSystems::Activate` (after `Apply`): a target with a def (`InteractionDefs`, kept from
`Insert`) needs an offered verb (`rank_verbs` over `would_claim`; a slot the user already holds counts as offered,
so `UseSlot` can claim, approach, then activate); `verb: None` there takes the best offered verb; a def-less target
passes only with `verb: None, slot: None`. Refused commands write nothing. `Activated` (`sf_script_bevy`) gained
`verb: Option<u32>` (script payload `verb`, nil = primary use). In `Update` after the script slot,
`ActivationSystems::{Collect, Gates, Default}`: unhandled `ActivationOutcome`s from any writer plus `ScriptActivate`
(step 7, never reaches scripts) fill `PendingUses`; gates mark refusals (first wins); `Default` writes `UseApproved`
or `UseRefused { reason }`. A refusal never substitutes another verb (ai.md "No escalation ladder").
`InteractionStateTags` holds per-placement state tags (empty until IN19/IN33). Open: `UseApproved` carries no slot
yet (pose/door defaults need it: IN2/IN33); reach is the host's check.

## As built (IN31b2, 2026-11-26)

`sf_interaction_bevy/src/focus.rs` (+ `tests_focus.rs`, 6 headless tests): per-player focus. The host's ray/cone query
writes `FocusCandidates { player, candidates: (PlacementId, score), held, priority, tags }` each fixed tick;
`InteractionSystems::Focus` (fixed order `Apply` → `Focus` → `Activate`, so a host input system between the last two
is validated the same tick) keeps `PlayerFocus` (`BTreeMap<UserKey, FocusState>`, one `FocusStabilizer` each).
`FocusState { target, verbs, list_open }`: verbs come from `offered_verbs` (shared with activation validation, so
the prompt offers exactly what is accepted); while held on an unchanged target the verb list is frozen too; a player
with no message keeps its state, an empty list clears focus. `FocusState::command(player, actor, choice)` builds the
`ActivateCommand` (best verb + slot, a hold-list choice, or a def-less primary use). Game wiring: IN32.

## As built (IN2a, 2026-11-26)

Sit and stand in `sf_action` (`tests_seat.rs`, 7 exact tests via `step`). `Sense::seat: Option<SeatSense { target,
slot, enter, exit }>` (poses from the feet, world axes; the shell fills it only while this user holds the claim, and
on the same tick as the Interact press). `WarpTarget::Slot` lands on `enter` (no seat: `Refused::Slot`; over
`refuse_ratio`: `MaxCorrection`); `Owner::Seated` + `ExitOn::Stand` hold the body (root pinned via the warp output,
mover off) until the stick passes `deadzone`, Jump or Interact, or the seat sense is gone or changed (forced
stand-up); `WarpTarget::SlotExit` lands on the sensed exit, else the pose recorded at entry, and is never refused (a
seated body can't get stuck). `EventKind::SeatEntered(slot)` / `SeatExited(slot)` once each (target in the event):
IN2b turns them into `occupy` / `release`. Rules are data in `seat_rules.ron` (`SEAT_RULES`: `interact.sit.enter`,
`.loop`, `.exit`; not in `BASE_RULES`). `ActionState::seat` is `serde(skip)`: a save made while seated loads standing
(the spec's `seated: Option<SlotRef>` in `CharacterSave` is still to do, with IN2b).
**IN2b1:** the activation press is gone by the time the claim lands, so the claimed seat itself is the request: rule
entry flag `offered: true` (no request classes) starts `interact.sit.enter` on the tick `Sense::seat` turns up new
(none last tick, or another target/slot; `ActionState::seat_sensed`); if no offered rule starts that tick,
`EventKind::SeatRefused(slot)` once (not grounded, `MaxCorrection`, wrong previous move), no retry until a new
offer: the shell releases the claim. `sf_action_bevy::SeatAim(Option<SeatSense>)` is the shell's write (before
`ActionSystems::Step`).

## As built (IN2b2, 2026-11-26)

`sf_interaction_bevy/src/seat.rs` (+ `tests_seat.rs`, 5 headless tests with `SfActionPlugin`): the default for
`SlotKind::Pose`. Host component `InteractionUser { user, actor, priority, tags }` (requires `SeatAim`). `UseApproved`
(and `PendingUse`) carry `slot: Option<u8>` from validation; a slotless approval (script `Activate`) takes the best
offered pose slot. Phases `SeatUses`: Asked → Granted (claim) → Offered (`SeatAim` = slot frame and `pick_exit` exit,
from the feet; seat `TargetId` = placement id's low 64 bits) → Seated (`SeatEntered` → `Occupy`) → Leaving
(`SeatExited`/`SeatRefused` → `Release`, aim cleared). A lost claim (invalidation, lease, preemption) is read from the
claim table each tick and clears the aim at once (no Release after it, so hand claims aren't touched). Exit faces the
slot; no entrance or none free → where the feet were at the grant (entrances all blocked → claim released).
`EndPoseFree` is the host's capsule seam (accepts all by default). Latency at one fixed tick per frame: command N →
enter N+1; entered M → Occupied M+1; exited K → released K+1. Open: `interact.sit.exit` has no `stand`, so the
stand-up carries ~7 cm past the exit pose (action-layer rule data).

**IN32c0 (2026-11-26):** from the offer to the end of the use the seat default puts `SeatClips { family, band_cm, enter, exit }` on the user (no entrance or no free exit: `Front`; `exit` follows `pick_exit`; kept through a lost-claim stand-up until `SeatExited`), inserted and removed rather than a required component, for the animation side to resolve its clip set.

## As built (IN2c1, 2026-11-26): the seat use reports every step and exit

Why: owner check ANIM-11 failed (E on "Sit" did nothing on any seat) and nothing said where the use stopped: the seat
default had no signal on its exits, for the log, the prompt or an AI operator. `sf_interaction_bevy/src/seat.rs` now
writes one `SeatReport { user, entity, slot, step }` per transition, never per tick (module docs "Reports"):
`Asked` / `Held` (claim requested / already the user's), `Busy(phase)` (an approval ignored: the user is already in a
seat use; names the running use), `ClaimRefused(refusal)`, `UserGone`, `Lost(SeatLoss::{Claim, Def, Frame, IndexRow})`
(which part went missing, checked in that order; once when the use is dropped or when a seated user turns `Leaving`),
`NoEntrance`, `Offered { entry, feet_to_seat_m, yaw_off }` (on the `Granted -> Offered` tick: horizontal metres from the
feet to the slot, slot yaw minus the body's yaw), `Entered`, `Exited`, `EnterRefused(refusals)` (the action layer's
`SeatRefused` with that tick's `ActionOutput::refusals`: rule + reason). An approval that is not a seat use (no def,
no pose slot for the verb, no `InteractionUser` for the actor) reports nothing; the busy check now runs after that
lookup. The framework crate has no log dependency: the game logs the reports (IN2c3). Tests: the six existing seat
tests assert their exact step sequences, plus `Busy`, `Held`, `Lost(Frame | IndexRow | Def)` and "not a seat use
reports nothing" (shell 59). Not tested: `UserGone`, `NoEntrance`. Known, not fixed: a use dropped for a missing def,
frame or index row while its claim is still held writes no `Release` (today `IndexChange::Remove` also invalidates the
claim, so `Lost(Claim)` comes first and hides it).

## As built (IN46b, 2026-11-27)

`sf_interaction::spot` (`spot.rs`): `SpotAnchor`, `SpotBlockers`, `SpotQuery`, `Spot`, `spot_candidates`, `pick_spot`,
and `spiral_point` (public so callers and tests share the spiral). Unanchored searches reuse `find_slots` (falloff 1,
need `None`); an anchored one walks `placement_slots` (now `pub(crate)`). "Within clearance" is strictly closer than
`place_clearance_m`, for slot frames and floor points alike. `InteractParams::{place_clearance_m, place_spread_m,
place_floor_tries}` bound from `interact.place.*` in `sf_interaction_bevy`. Tests: `tests_spot.rs` (6).

## As built (IN46a, 2026-11-27)

`SlotKind::Surface { family }` (`def.rs`) and `KindTag::Surface { family }` (`index.rs`): the family is pushed into
`IndexedSlot::tags` after the verb, like a pose family, so `find_slots` finds a surface by `place` or `place.shelf`.
`rank_verbs` skips Surface slots (`verbs.rs`), so the prompt and activation never see them. Test:
`surface_slot_is_indexed_with_its_family_and_never_offered` (`tests_queries.rs`). `spot.rs` is IN46b.

## As built (IN3a, 2026-11-27)

`sf_interaction::VERB_SLEEP` (`rest.rs`); `sf_interaction_bevy::rest`: `RestRequested { tick, user, actor, placement,
slot }`, `rest_default` in `RestSystems` (`Update`, after `ActivationSystems::Default`), matching `verb == Some(VERB_SLEEP)`
and the approval's `InteractionUser` by actor. Adapter: the bed `sleep` row is Offered and first in the bed's focus order
(Classic `RestMenu`, `Switch::Sit`); `mw_interaction::bed_verb(kind, class)` pushed by the bake on static beds
(`InteractDefsStep::VERSION` 3, so the next bake rebuilds `mw.interact.defs`); the game logs `interact: rest requested
<placement> by <user>`, and a static bed's prompt is "Sleep" through the existing furniture-prompt path. Tests:
`tests_rest.rs` (whole pipeline: one press -> one request, handled / gated / `lie` / no user -> none),
`static_beds_get_sleep_above_their_pose_verbs`, `static_beds_sleep_and_scripted_beds_keep_use`, `tests_activation` rows.

## As built (IN33a, 2026-11-26)

`sf_interaction/src/door.rs` (+ `tests_door.rs`, 8 exact tests): the design of "Slot kinds" Door as pure functions.
`DoorState::{resting, toggle, stepped, step, is_moving, angle_rad, leaf, released, poll}`, `swing_sign`, `DoorChanged`,
`DOOR_OPEN` (`door.open`), `InteractableDef::door()` (first `Door` slot), `InteractParams::{door_swing_s,
door_close_behind_s, door_close_behind_ticks}` (the two tunables are bound by the shell in IN33b2a). `t` lands exactly
on 0 / 1 (a step that leaves under 0.1 % of itself arrives). The opener is recorded only at a flip from fully closed:
a user that reopens a closing door mid-swing gets no close-behind. A zero or non-finite axis leaves the leaf at the
object frame. Door saves must not go through ron (`UserKey`, `PlacementId` are u128).

## As built (IN33b2a, 2026-11-26)

`sf_interaction_bevy/src/door.rs` (+ `tests_door.rs`, 10 headless tests). `Doors` (resource: per resident door its def,
world frame, doorway and `DoorState`) follows `IndexChange` in `InteractionSystems::Apply`, after the claim step: an
`Insert` of a def with a `Door` slot registers it closed (a re-insert keeps its state), a `Move` refreshes its frame, a
`Remove` or a re-insert without a door slot drops it and its `door.open` tag. The default (`DoorSystems::Default`, `Update`,
after `ActivationSystems::Default`) toggles a registered door on a `UseApproved`: `open` (`VERB_OPEN`) only when its
target is closed, `close` (`VERB_CLOSE`) only when open, no verb always, any other verb never; the user is the
`InteractionUser` of the activation's actor, its feet in the object's frame (no body: the doorway; no such user, a script:
no user). Each toggle writes one `DoorChanged` message and sets or clears `door.open` in `InteractionStateTags` (its first
writer). The game inserts only swing doors, so the default needs no class test. `interact.door.swing_s` and
`interact.door.close_behind_s` are bound live. Nothing moves yet (IN33b2b).

## As built (IN33b2b, 2026-11-26)

The swing, in `FixedUpdate`, `(DoorSystems::Plan, DoorSystems::Commit)` chained after `InteractionSystems::Apply` (the host
orders both against its physics step and puts its blocked test between them). **Plan:** a `ClaimChanged` `Released` or
`Invalidated` on a registered door's door slot arms close-behind for that user (`DoorState::released`; the core ignores
anyone but the opener); the per-tick `poll` fires a due close (one `DoorChanged { open: false, user: None }`, tag cleared);
then `DoorSweeps` is rebuilt: for each moving door, the leaf's world frame after one step, `blocked: false`. **Commit:**
each unblocked sweep steps its door and writes `DoorMoved { placement, leaf }` (one per door per moving tick, the arriving
tick included; none at rest, none while blocked: a blocked door keeps `t` and its target). `dt` is one fixed tick
(`1 / tick_hz`), the swing takes `interact.door.swing_s`. The shell does not depend on physics and never sends
`IndexChange::Move` for a leaf. The player never claims the doorway, so close-behind is for NPC users (AI12 / AI14).

## As built (IN33b2c, 2026-11-26)

**Persistence (decided here, replaces the planned `sf/interaction` save section):** a door's state is a per-placement
state blob in the placement overlay (`sf_world::PlacementOverlay::set_state(id, DOOR_STATE_OWNER, bytes)`, owner
`door`), the path per-placement state already takes (save.md "One path for unload and save"; physics item state). So a
door keeps its state across a cell unload without a save, the `sf/overlay` section saves it with no new section and no
`sf_save_bevy` dependency in this crate (framework sections take the game's accessors), and the reset rules (IN15)
can expire it like any overlay entry. Core: `DoorState::rest_bytes() -> [u8; 3]` = `[DOOR_REST_VERSION (1), open, sign
(1 or 0xFF)]` (the target: a swinging door saves where it is going) and `from_rest_bytes` (anything else: `None`).
Shell: the host sends `DoorRest { placement, open, sign }` when a door with a blob streams in; `register` applies it
after the tick's index changes (either send order): the door is at rest in that state, `door.open` follows, one
`DoorMoved { snap: true }` (the host sets the pose without a sweep; a swing step has `snap: false`), no `DoorChanged`.
`Door::leaf()` gives the leaf's world frame for a body that appears after its door registered. The host writes the blob
at each `DoorChanged` (the only time the rest state changes), so nothing is flushed at save or unload (IN33c2). The
opener and the close-behind schedule are not saved.

