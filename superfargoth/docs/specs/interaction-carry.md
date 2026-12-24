# Interaction (a): moving and carrying (`sf_interaction`)

Status: design 2026-11-11, updated 2026-11-25 (IN27; moved out of [interaction.md](interaction.md) for size). Part
(a) of the interaction spec: its shared core (defs, claims, hand claims, events, tick and net rules, the
`interact.carry.*` tunables), "Budgets" and "Build slices" (IN35, IN6, IN9, IN16, IN36) stay there. Lane roadmap:
[interaction](../../../docs/roadmaps/interaction.md) decisions 4 and 9. Research:
[gameplay-2026-11-25/interaction](../../../docs/research/gameplay-2026-11-25/interaction.md) §2, §6.

## (a) Moving and carrying (player and NPC)

**One link, two presentations** (decision 4; RDR2/TLOU attach + clip, Skyrim/HL2 spring; research §2). This
**departs** from the 2026-11-11 spec, where the player used the physics spring only and `HeldProp` was NPC-only: a
spring-held object floating beside a visible third-person body looks wrong, and one link type keeps saves, net and AI
reactions single.

```rust
// Illustrative, not compiled.
pub struct HeldProp { pub holder: CharacterId, pub prop: PlacementId, pub grips: [Option<GripRef>; 2],
                      pub class: RecordId /* CarryClass */ }
pub struct CarryDef { pub grips: SmallVec<[Grip; 2]>, pub class: RecordId, pub relocatable: bool,
                      pub pairs_with: TagFilter /* e.g. a table edge, for Relocate */ }
pub struct CarryClass { pub id: RecordId, pub clips: ClipFamily /* carry.one_hand, carry.two_hand, carry.shoulder, drag.chair */,
                        pub hands: u8, pub drag: bool, pub speed_mul: f32 /* ratio 0.2-1.0 */,
                        pub can_sprint: bool, pub can_roll: bool }   // `sf.interact.carry_class` records, mod data
```

- **One thing held** per holder (owner 2026-11-25): a carry verb while holding is not offered; the hold list shows
  drop and throw. Small items still go to the inventory as today.
- **Third person** (player and every NPC): the prop becomes a kinematic body attached to the holder's hand socket(s)
  (the `Weapon Bone`-style attach of first-person.md "Held" and MG7a), hands on the def's grip points by IK, collision
  against the holder filtered (contact-pair filter, physics.md), the class's carry clip set. Throw: the class's throw
  clip releases the prop at its contact event with the built throw impulse (physics.md "Carry and throw").
- **First person** (player): the built spring stays (`sf_physics` `carry.rs`: soft 6-DOF joint from a kinematic
  hand, force cap, drag when too heavy, throw impulse). Switching camera keeps the link; the prop blends to the socket
  or the spring target over `interact.carry.present_blend_s`.
- **Mass and class gates**: `HolderLimits` (from strength, the adapter's) decide carry vs drag vs refuse for player
  and NPC alike; a dragged prop stays a dynamic body on the built drag joint in both views, the third-person view adds
  the drag clip and hand IK. While holding, the shell feeds the class's `speed_mul`, `can_sprint` and `can_roll` into
  the holder's locomotion and action gates (sprint and roll moves fail validation).
- **Furniture is grabbable** when its def has `carry`: a static in the static scene is **promoted** first (static-scene
  §1: one flag write, an entity spawned with the same placement id), then gets a dynamic body. Heavy pieces drag
  (mass > `carry_mass`), light ones carry; its slots follow the body and refresh on sleep.
- **Moved furniture persists** through `sf/overlay` moved placements (save.md; the physics blob already stores item
  poses). Ownership: moving is not theft (physics-adapter.md), taking is.

**NPC.** A simulated grab (joint + motors) for every NPC is costly and unpredictable; the industry attaches, so NPCs
use the third-person `HeldProp` above (mass gate: the NPC's `HolderLimits`).
- **Chair pull-out** (folded into IN9, owner 2026-11-11): the chair's `pull_out` use (interaction-object-use.md)
  slides it kinematically along its axis (0.3-0.5 m, synced to the use clip's hand contact; the distance is use
  data) before its `then` slot is entered, and its `on_leave` use pushes it back after the exit (as built IN9b;
  was a `pre_move: Slide` on the entrance). The chair body is kinematic during the
  slide, then rests; the new pose is saved only if it stays.
- **Relocate** (the owner's "NPC moves the chair to sit"): an HTN fragment `Relocate(obj, spot)` = `MoveTo(obj)` →
  `Pick` → `MoveTo(spot)` → `Place` (navmesh-validated floor spot, capsule-free, facing from the def's `pairs_with`
  tags, e.g. a table edge) → `UseSlot`. The AI picks it when no free slot scores above a threshold but a movable object
  with that advert is near (Sims-style). Placement drops the object dynamic onto the floor, it sleeps, the index updates.

**Persistence** (decision 9, IN15; detail and classes in [world-reactions.md](world-reactions.md) "Reset and
persistence"): a dynamic body is **saved at rest** (a body still moving at save time is saved on the floor below it,
awake with zero velocity, and settles on load; no save carries a velocity, IN15c2), so no save replays a flight; on stream-out
the **holder link wins** (a held prop travels with its holder across cells; an orphaned prop in flight is placed at
its holder's last position); charred props take the **`burnt`** persistence class.

Dependencies: static-scene promotion (built B5a, B5a-2 running); AI wired into the game (ROADMAP 3.10) and nav (NV
slices) for NPCs; carry clips (3.8 clip factory, MG7b grip table); hand IK (animation.md, the mantle lip IK path).
**Cost**: a held prop is one kinematic transform per tick; a moved furniture body sleeps within ~1 s (physics budget
unchanged). **Nav**: moved furniture is not carved by default (nav.md: ORCA and the mover avoid it); a record may opt
into carving (`carves_nav`, NV10). **Static scene**: a moved or destroyed scene placement must stay an entity on the
next cell load (the overlay must make it ineligible): to confirm with scene-coord (adapter eligibility hook, §1).
**Net**: the host simulates; a held prop replicates as its link (holder, grips, class), not a transform stream, for
both presentations; dynamic furniture replicates like any body. **Save**: moved placements in `sf/overlay`; a held
prop saves as placed at its current pose, the link is not saved (on load it rests where it was; an NPC's plan is
rebuilt). **Risk**:
medium (hand IK quality, carry clips); relocation is ahead of the industry (no verified shipped example), so it comes
last (IN9).


### As built (IN35, 2026-12-03)

- **Link.** `sf_interaction_bevy::HeldProp { prop, class, gates }` on the holder, beside the physics carrier's grab
  (the one link: saves, net, AI and hand-overs read it; the name is the spec's, distinct from
  `sf_character_bevy::HeldProp`, the equipped-item props). The game's `mw_interaction_bevy/src/held.rs` `link` puts it
  on the player body when the carrier grabs: the item is the pivot whose body it holds (`PhysicsStreaming::body`), its
  class comes from the data layers' bindings on the pivot's new `sf_physics_bevy::ItemBase` (base record + model).
- **Class gates** are data: `sf.interact.carry_class` records (`speed_mul` 0.2-1.0, `can_sprint`, `can_roll`; a bad
  `speed_mul` is clamped with one issue) named by a use's `carry_class`; the `<class>.carry` use's gates are the link's.
  Replaces the illustrative `CarryClass` struct's role (its clips and hands are the use's now). Applied in both views by
  `mw_walkers_bevy` `carry_commands`: sprint (held free-run) and dodge drop out of the tick command (the moves never
  start, as attack and guard), every mode profile's speed is scaled (`GatedProfiles` restores it on let-go).
- **Two presentations.** Third person and a carried prop whose class has a `carry` use: `StartUse <class>.carry`; the
  host (`mw_walkers_bevy/src/held_host.rs`, shared with NPCs since IN9a; the player body's drawn frame from
  `mw_player_bevy/src/held.rs`) feeds the runtime the
  drawn skeleton's hand and body-point bones and the use clip's marks and playhead, plays the clip on the graph's
  upper (or full, the use's `layer`) montage slot, and after the graph evaluates puts the prop on this frame's hand bone
  (`HeldAttach`): `sf_physics::Carrier::set_attached` makes the carried body kinematic on that pose (no spring, no
  break check; drop and throw take the pose's velocity), and it is drawn there. First person, a drag or no carry use:
  the spring. A camera switch sends `StopUse` (new: ends a run as `UseOutcome::Stopped`, no rules) or starts the use
  again; the grab and the `HeldProp` stay. The prop moves between the two over `interact.carry.present_blend_s`
  (declared and bound here; the spring side is the joint's own settle). Use frames are `f32` relative to a per-use
  world origin (`UseSpace`); hand IK targets go back to character space with the frame their bones were sampled in, so
  the body's move between frames never drags the hand. A use ending on its own releases through the carrier
  (`CarryInput::Release { velocity }`: dropped with the hand's velocity × `interact.use.drop_velocity_mul`).
- **Fingers.** A post-pose step in the framework: `sf_anim_bevy::PoseOverride` (joint local rotations slerped over the
  graph's pose by weight, after Evaluate, before the bones are written); the host resolves each grip's
  `sf.anim.hand_pose` on the body's skeleton (`sf_interaction_bevy::hand_pose_rotations`: rest × delta, the left hand
  through the family's `mirror` map; a clip pose source is reported, not built). No graph layer and no `mw_graphs`
  change: any host and any skeleton use it the same way.
- **Not built:** drag in third person keeps the spring (the drag clip and hand IK are IN6's furniture); `stow` drops;
  no use clips exist yet (each use warns `NoClip` once and attaches at once).

- **Owner decision 2026-12-03 (grip lab, IN-OU-grip): the player carries on the spring in both views.** The
  player's link (`mw_interaction_bevy/src/held.rs`) keeps the `HeldProp` and its gates and starts no use: the prop
  floats in front of the character in first and third person and is thrown from there. The third-person in-hand
  presentation above is the NPCs' (IN9a) and the player's seat lead-ins'; the player's camera-switch start/stop is
  deleted. Why the attach never took over in game (BG-209, shared with NPCs): the runtime stepped a new use before
  the host's first bone sample (the host writes `HeldDrawn` only once the use's `HeldHost` exists, and the start
  clears the bones of the old use space), so the first step ended it with `NoBone` and the carrier dropped the prop
  (BG-210). Fix: a started use waits for the first sample (`interact.use.bones_wait_s`) and faces its grips from it;
  headless proof on the game's schedule over the last bake (`mw_walkers_bevy` `held_real_tests`).

### As built (IN9a NPC held props, 2026-12-03)

- **The same link.** A walker asked `sf_people_bevy::npc_hold::HoldProp { holder, prop }` gets a physics `Holder`
  on first use (limits from the pack's default Strength: NPC attributes do not reach physics yet) and its carrier
  grabs the item's body directly (new `sf_physics_bevy::CarryInput::GrabBody { holder, body }`, no pick ray). The
  link is the player's (`HeldProp`, class and gates from the data); the carry use starts at once and the shared host
  (`mw_walkers_bevy/src/held_host.rs` `HeldHostPlugin`: sample, clip, place, fingers; each host writes its body's
  `HeldDrawn`) puts the prop on the walker's hand, kinematic, never the spring. `LetGo { holder, at: None }` puts it
  down where it stands; `at: Some(pose)` (AI31's `Place`) releases it at rest and sets it upright on the pose, its
  bottom (body bounds) on the spot (`npc_hold::place_released`); a use's own end releases it (`held_host::ends`,
  shared). A hold let go at once leaves `HoldRefused { prop }` on the walker (AI31: the errand ends `Blocked`).
- **Held for a use.** An item whose class has no carry use, or too heavy to carry (a drag), is let go at once with a
  warning: dragging furniture is IN6's.
- **Not built (IN9b/IN9c):** the chair pull-out through `chair.pull_out` and its `then` → the sit slot needs the
  chair to move (promotion of a furniture placement to a kinematic body, and its slots following it: IN6's
  "promotion, slots follow"); `Relocate` is an HTN fragment over AI31's `Pick`/`Place`. Carry gates on a walker's
  walk (`speed_mul`) are AI31's errand speed.

### As built (IN45 Give, 2026-12-03)

- **One link, handed over.** `sf_people_bevy::npc_hold::GiveProp { giver, receiver }`: the giver's
  `CarryInput::Release` (at rest) then the receiver's `CarryInput::GrabBody` of the same body, the same frame
  (`apply_inputs` reads them in order), so the prop is never loose and never held twice. Any two holders: walkers and
  the player body (its `Holder`); the receiver's link (IN35 player, IN9a walker) starts its own carry use, the giver's
  stops. Refused with a warning, nothing moving, unless the giver holds something, the receiver holds nothing (one
  holder at a time), the receiver's `HolderLimits` carry it (not a drag), and the feet are within `ai.errand.reach_m`.
  A walker with no carrier gets one and the hand-over waits one frame for its first views (`PendingGive`).
- **Waiting is the errand's** (AI31 `ErrandGoal::Give`): a recipient away, busy or unable to carry it is waited for
  up to `ai.errand.give_wait_s` from the first step the giver goes for it, then the prop is put down at the giver's
  feet (`Refused`). Not built: a player-side "Give" input on a focused NPC (the mechanism takes any holder pair; the
  carry state shows no focus today).

### As built (IN6a furniture promotion, 2026-12-03)

- **Only what the pull-out needs** (IN9b): a static furniture placement becomes a kinematic body its owner moves; no
  player carry or drag of furniture (rest of IN6). Framework `sf_interaction_bevy::furniture` (`physics` feature):
  the game lists its movable R0 pieces in `Furniture` (worldspace, streaming cell, placement) and unlists them with
  `furniture::leave` before the physics hook removes the body. `PromoteFurniture { placement }` turns the `Fixed`
  body kinematic (`PhysicsWorld::set_fixed_kinematic`, new) and writes `PromoteToEntity` for its cell (static-scene
  §1: a scene-drawn piece becomes an entity; one already an entity drops the request); `MoveFurniture { placement,
  pose }` is the body's kinematic target for the tick (`FurnitureSystems::Drive`, before the step); a moving piece
  with no move in a tick **rests** (`FurnitureSystems::Rest`, after the step): body fixed where it stands, slots
  follow (`IndexChange::Move`; the claims test their tolerances), the overlay records the pose (`move_to`: the next
  cell load spawns it there as an entity, the scene skips overlay-touched placements, B5b) and one
  `FurnitureRested`. A rested piece's next move makes it kinematic again (push back). Refusals as
  `FurnitureRefused` (`NotListed`, `NoBody`, `NotStatic`, `NotPromoted`). Leaving R0 mid-move rests it there.
- **Which pieces move is data:** a non-item whose record binds a prop class (the base mod's `object_use.ron`
  bindings, `InteractionData::prop_class`). The game's `FurnitureHook` spawns such a piece under a
  `FurniturePivot` (as items' `ItemPivot` and doors' `DoorPivot`) and the framework draws the pivot at the body
  (overstep-interpolated, written on change) while the piece is promoted. A rest updates the game's resident entry,
  so a re-insert (sit switch, data reload) indexes it where it stands.
- **Not built:** sleep-based rest for dynamic furniture (the player's carry/drag); a piece the near precombine merged
  cannot become an entity (its body moves, its visuals do not: BG-208); a data reload that binds or unbinds a prop
  class reaches resident pieces at their next activation.

### As built (IN6 the player moves furniture, 2026-12-22)

A slotless verb on the piece's def layer, below its other uses, asks for the move; the game loosens the piece (`LoosenFurniture`), then
the player's carrier grabs its body (`CarryInput::GrabBody`) and picks Carry or Drag by the class's `mass_kg`. Refused with a reason
before anything moves: the player sits, another user holds one of its slots or moves it, too heavy to drag, not loose in time. Its
slots are off from the grab until `FurnitureRested`. A drag's `Holder::speed_scale` multiplies the holder's carry class on the body's
mode profiles. A record bound to a prop class is kept out of the near precombine (BG-208). The game side: `mw_interaction_bevy`
`furniture_carry.rs`, off by `mw.rules.interaction.move_furniture`. Not built: hands on the piece, a drag clip; an NPC carrying a
piece still leaves its slots on.

**Over a streaming cell border** (2026-12-23; `furniture.rs` `hand_over`, each frame): a moved piece (in use, loose, held or at rest)
whose body stands in another Active cell than the one listing it becomes that cell's, as loose items do (`Streaming::rehome`,
streaming.md "Re-homing a placement"): registry, visuals and overlay (a loose one where it would land) follow, its body, claims and
holder are untouched. A cell that is not Active takes nothing: the piece stays its old cell's and leaves with it, on the floor and saved.

### As built (IN6b loose furniture, 2026-12-03)

- **Only what IN9c needs:** a listed piece becomes a dynamic body a carrier grabs, and rests again on sleep; the
  player's furniture carry and drag input stays open (rest of IN6). `LoosenFurniture { placement }` (framework
  `furniture.rs`, `FurnitureSystems::Drive`): a `Resident` or `Rested` piece's `Fixed` body goes dynamic
  (`PhysicsWorld::set_fixed_dynamic`, sf_physics, additive: a mesh collider becomes its **convex hull**, as every
  shipped engine requires of dynamic bodies, mesh against mesh having no contacts; awake, CCD on) and moves to the
  props' layer (a static layer meets no static); a resident one is promoted to an entity as in IN6a. State
  `PieceState::Loose { body, layer }`. Refused `NotListed`, `NoBody`, `NotStatic` (a use moves it).
- **Mass is data:** the class's new `mass_kg` (`sf.interact.prop_class`, validated positive; OU6's first field,
  mod-patchable); absent, the insert path's own volume × `physics.density`, clamped to the mass range (now one
  function, `world::simulated_mass`, shared by insert and the switch). Pack: chair 7 kg, stool 4 kg (Guess; carried,
  not dragged, at the default Strength). No mass or density literal in code.
- **Rest on sleep** (`FurnitureSystems::Rest`, `rest_loose`): a loose piece that is dynamic, not on the carrier's
  `HELD` layer, and asleep is fixed where it lies (mesh and static layer back), `Rested`; then as IN6a: slots follow
  (`IndexChange::Move`; the claims test their tolerances), overlay `move_to`, one `FurnitureRested`. `leave` fixes a
  loose piece where it stands and writes the overlay.
- **NPC hold** (`sf_people_bevy/src/npc_hold.rs`): `HoldProp`'s prop may be a piece's `FurniturePivot`; the
  pending hold loosens it once and grabs it (`GrabBody`) when it is loose; a refused loosen refuses the hold. The
  link takes the class from the furniture registry (`held_host::class_prop`); the class's `carry` use (pack:
  `chair.carry`, `stool.carry`) puts it on the hands, kinematic. `LetGo { at }` puts it upright on the spot; it
  settles, sleeps and rests there. Too heavy for the holder (a drag) is let go at once (`HoldRefused`), as for items.
- **Not built:** player carry and drag of furniture (input, drag clip, hand IK); `move` rules and drag classes (OU6);
  a loose piece the player's pick ray finds is carried on the spring with no use (no item link).

### As built (IN9b chair pull-out, NPC side, 2026-12-03)

- **The pull-out is a use, chained to the seat by data.** The slot's object is a listed movable piece (IN6a); its
  class's use whose `then` is `slot:<the slot's verb>` leads in (`sf_interaction_bevy::furniture::lead_in`: the
  pack's `chair.pull_out`), and that use's new `on_leave` field names the use that undoes it after the exit
  (`chair.push_in`, slide `+z` 0.4 m; `sf.interact.use` `on_leave`, validated like `then`). This replaces the
  2026-11-11 `pre_move: Slide` on the entrance: the slide is the use's prop track (OU2), so it follows the clip's
  contact-to-release playhead.
- **Framework bridge** (`furniture.rs`): a stand-in prop entity with `FurnitureProp { placement, start,
  start_at, keep_claims }`; while the runtime gives it a `UseProp` the piece is promoted and moved each fixed tick
  by the same rigid move as the use's prop frame (`FurnitureProp::pose`), so the body keeps its own rotation when
  the use's frame is the seat's facing; when the use ends the moves stop and the piece rests. `keep_claims`: the
  rest re-anchors the claims (`InteractionFrames::reanchor`) instead of ending them (`OwnerMoved`, 0.25 m default):
  the user's own claim on the seat survives its own pull.
- **Walker host** (`sf_people_bevy/src/lead_in.rs`, called from `slot_use.rs`): on arrival (claim occupied) the
  walker runs the lead-in through the shared held host (use space at the chair's body, prop frame = the seat
  slot's facing, bounds = the body's box seen from that frame, `bounds_in`), stands facing the chair, and starts the
  sit pose once the use ended and the chair rested where the index has it (the slot frame moved with it). After the
  exit it runs `on_leave` from where it stands and reports the exit (releasing the claim) once the chair rested. A
  lead-in cut short (pre-empted) is stopped where it is. **No clip on the body's graph: the walker warns and sits on
  the unmoved chair** (an untimed slide would jump and never release).
- **Player side** (2026-12-03): the framework's pose-slot default (`sf_interaction_bevy/src/seat.rs`, module docs
  "Lead-in"; `physics` feature) looks the lead-in up once on the grant (`lead_of`: listed piece, class use whose
  `then` is the slot's verb) and, instead of the aim, puts a `SeatLead { slot, use_id, seat, leave, done }` on the
  user (phase `LeadIn`, report `LeadIn`); the seat is offered (entry side picked on the moved chair) once the host
  wrote `done`. A lead-in that ran leaves its `on_leave` for the exit: `SeatExited` puts the undo in a new
  `SeatLead` (phase `LeadOut`, report `LeadOut`) and the `Release` and `Exited` wait for its `done`. A use dropped
  while a lead runs removes it. The host is the walkers' (`sf_people_bevy::lead_in::seat_leads::<B: LeadBody>`, the
  same `LeadIns` start/poll/stop): the player registers it over its avatar feed (`mw_player_bevy/src/held.rs`), so
  the same no-clip rule holds (warns naming the family, sits on the unmoved chair; `done: Some(false)`, no undo).
  The player's input is not locked while the pull-out plays (the body can walk off; the seat is then offered from
  where it stands).
- **Not built:** a navmesh check of the pulled chair's space; carving.

### As built (IN9b2 pull-out from behind the backrest, 2026-12-03)

- **Stand spot as data.** `sf.interact.use` `approach: (at: (x, y, z), yaw: deg)` in the seat frame (front +Z),
  validated finite (else one `BadValue` issue, ignored); `Approach::in_frame` places it in a seat's world frame. Pack:
  `chair.pull_out` and `chair.push_in` at `(0, 0, -0.85)`, yaw 0, grips swapped for a user behind the backrest
  (`left` at `back_top` +0.18 x, `right` -0.18 x, palm rotations with them), all Guess (clip session 2026-12-03).
  Clips are authored in place: walkers take no clip root motion.
- **Walkers** (`mw_walkers_bevy/src/slot_use.rs`, `sf_people_bevy/src/lead_in.rs` `LeadIns::plan`): the lead-in is planned when the
  entrance is picked (no clip of its family: no plan, warned, the walker goes straight to the entrance); with a
  spot on the navmesh the approach corridor goes to the spot, the use runs there facing the spot's yaw, then the
  walker walks to the entrance picked again on the moved chair's frame and sits. After the exit it walks to the same
  spot of the moved seat and runs the push-in; the exit is reported once the chair rested. Spot off the navmesh or no
  path: the use runs where the walker stands.
- **Seat users** (`seat_leads`): the body is aligned onto the spot first (`SeatLeadAlign`; a straight kinematic move
  of the `ActionBody` / mover at `interact.use.align_mps`, turning at `interact.use.align_turn_dps`, both Guess, wired
  and catalogued with `sf_interaction_bevy::TUNABLES`): UE's motion-warp alignment to an interaction's start pose.
  The seat is then offered from the spot, so the action layer's sit approach walks to the moved entrance.
- **Not built:** the alignment is straight, not pathed (a user in front of the chair glides around it, through its
  collider); the player's input is not locked while aligning.

- **BG-213 (2026-12-03, agent 7).** The in-game stuck pull-out was a bake whose use clips had lost their marks
  (BG-214): no `release`, so the use never ended. The held host now stops a one-shot clip (no loop section) with no
  `release` at its end, warned once; the chain is proven on the baked clips (`lead_in_tests`). Player side: the
  walk from the stand spot to the moved entrance is the action layer's approach rule (unproven headless).

### Keys (IN-CARRY-KEYS, owner 2026-12-01)

Pick up with interact, throw with attack, put down with interact or guard; all through the controls' actions, never
raw keys. A loose item (a def-less target whose class verb is the pack's take or read) gets a **second class verb,
Carry** (`InteractInput::class_second`): `E Take  Q Carry`; on an owned item, whose Take is held on Q to commit,
Carry moves to E (moving is not theft, taking is). Carry is not an activation: the host turns its command into a grab
of the holder's view (no script, no activation row). While the holder carries, the focus is hidden (nothing to take
or open through the carried object), the prompt reads `<attack> Throw  <interact> Put down`, the attack press throws
and the guard press puts down from the tick command (so a remote player carries the same way), and attack, heavy and
guard never reach the chooser (no swing, no guard). Industry comparison: Dragon's Dogma 2 on PC holds E to grab,
"Release" with E drops at your feet, a mouse button throws (allthings.how, "How to grab and carry ... on PC", read
2026-12-01); Half-Life 2's gravity gun drops gently on Secondary Fire and throws hard on Primary Fire
(uhs-hints.com/uhsweb/hints/halflife2/633, read 2026-12-01). The first-person spring and the third-person `HeldProp`
both take these keys. **As built (2026-12-01):** shell `sf_interaction_bevy/src/focus.rs` (`class_second`,
`class_slots`); game `mw_interaction_bevy/src/carry.rs` (hide focus, put down, grab) + `input.rs`
(`def_less_words`); `mw_walkers_bevy/src/physics.rs` `carry_commands`; HUD `mw_player_bevy/src/hud.rs`
`carry_prompt`. The free camera keeps the dev keys (hold left mouse, `V`). Grab uses the carrier's own view ray, as the
old mouse grab did, so in third person it may pick another body than the prompt's on a crowded shelf (IN35 attaches).
