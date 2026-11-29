# interaction-adapter history

Text moved verbatim from [interaction-adapter.md](../interaction-adapter.md) (2026-11-27, INHF-DOC): the "As built"
notes of slices IN32a-IN32c2 and IN33c1-IN33d, which sat under "Defs from the census (IN32)". The current design is in
the spec; these notes record how each slice landed.

### As built (IN32a, 2026-11-26)

Bevy-free crate `bevyrrowind/crates/mw_interaction` (21 exact tests), nothing wired yet:
- `furniture.rs`: `Kind`, `classify` (the one definition; `mw_bake::census` re-exports them since IN32b2).
- `defs.rs`: `def_for(base, kind, &Measured { center, footprint, top, front: Facing }, &FurnitureParams)`. Slot frame =
  root on the floor, +Z the way the user faces; `band` = `top`. Seat: places of `bench_seat_m` across the front, plus
  the places between them for 2-5 places (slot `k` has mask bits `k - 1`, `k`), Front entrance (`seat.chair` /
  `seat.bench`). Bed (frame fixed in IN32b1, anim contract AN25): `lie` (`bed.lie`) with +Z to the head
  (`Measured::head`), body along +Z, entrances Left and Right (the lier's own sides, right = `Y x head`), plus one edge
  `sit` (`seat.bed_edge`) per long side facing out (Front entrance); all three share bit 0. Table (4
  edges) / counter (front, back): `lean` stations per `counter_spacing_m`, facing the top, entered from Back, `reach` to
  the centre line (`counter.table` / `counter.bar`). Shelf, degenerate shapes, `sit` off: `None`.
- `activation.rs`: `ROWS` (record class, condition, verb tag, prompt, default action, Classic, switch, availability);
  `primary`/`offered` give today's `activatable` prompts exactly (tested), plus furniture sit/lie/lean; unbuilt actions
  (search, pickpocket, creature talk, swing, bash, snuff/relight, sleep, browse) are `NotYet(<slice>)`, never offered.
- `tunables.rs`: `mw.rules.interaction.sit` (bool) and `mw.interact.{bench_seat_m, approach_m, edge_seat_inset_m,
  counter_spacing_m, counter_stand_m}` (`Guess`), read through `FurnitureParams`.
- Left: IN32b (split: IN32b1 measuring as pure code, below; IN32b2 the bake calls it and prints def counts per kind
  on the install); IN32c, the shell registers `TUNABLES`, indexes defs and registers the offered rows as default
  verbs (replacing `activatable`'s verb strings). Hand IK targets and adverts are not set yet.

### As built (IN32b1, 2026-11-26)

`mw_interaction::measure(kind, &[[Vec3; 3]], top, &MeasureParams) -> Option<Measured>` (`measure.rs`, 30 crate tests).
IN32b2's bake calls it once per base record with the census triangles (collision first, render fallback, the same soup
`census::shape` reads) and `Shape::top_below(kind.cap())`, then `def_for`. Model frame, engine axes, Y up, floor = the
lowest point; `center`/`footprint` = the x/z bounds of all triangles. Triangles are clipped exactly against the
measuring planes (area-weighted, so density and long panels don't bias). Rules (thresholds `mw.interact.measure.*`,
`Guess`, lifetime `Bake`):
- **Seat front** = away from the backrest: the area above `top + backrest_above_m` (0.2 m), if at least
  `upright_min_area` (0.1) of the footprint area, whose centroid is at least `backrest_offset` (0.3) of the half
  footprint off-centre (larger of x, z); symmetric arms cancel. **Fallback** (stools, backless benches, a centred
  post): aspect >= `bench_aspect` (1.5) faces the + side of the short axis, else +Z.
- **Bed head** = the end zone (outer `bed_end_share`, 0.25, of the long axis) holding at least `head_share` (0.6) of
  the area above `top + headboard_above_m` (0.15 m) in both zones, that area >= `upright_min_area` of the footprint.
  **Fallback** (bedrolls, hammocks, equal posts): + end of the long axis. `front` = `head` for beds.
- **Table, counter, shelf front** = + side of the short axis (def stations use both long sides / all edges, so the
  sign is not measured). `head` = `front` for every non-bed kind. Square footprints count as long along x.
- `None`: no triangles, any non-finite point, zero extent in x or z, top not positive finite.
- Floor offset: closed in IN32b2 (below).

### As built (IN32b2, 2026-11-26)

Bake step `mw.interact.defs` (`bevyrrowind/crates/mw_bake/src/interact.rs`, version 1, one product, subject
`furniture`), run by `bevyrrowind bake` after the navmeshes; nothing registered at runtime (IN32c reads it with
`decode_interact_defs`). The census now `pub use`s `mw_interaction::furniture::{Kind, classify}` and shares two
helpers: `furniture_records(db)` (the census record scan) and `model_soups(nif)` (collision + render triangles).
- Per census base record: census top (`Shape::top_below(kind.cap())`) on the collision soup, else the render soup;
  that soup and top to `measure()`, then `def_for` with the `FurnitureParams` defaults. Shelves, records without
  a usable top or a loadable model: no def (counted). Product = `InteractDefs { defs (sorted by base RecordId),
  counts per kind, failed models }`, postcard.
- Plan parameters: the record list (`id kind model` lines) and both parameter sets (`Debug`); every model is a
  tracked file read, so a mod editing a furniture record or its mesh re-bakes the defs.
- **Floor offset rule:** `Measured::floor` = the measured soup's lowest y (model frame); `def_for` stands every slot
  root and approach point at that y (`band` stays the height above it). Vanilla furniture is authored centred, not
  floor-rooted: 133 of 143 measured records (every table, counter and bed, 30 of 31 seats) sit 0.18-1.34 m above
  their floor (beds ~0.45, `pr` beds 0.65, bunks 1.0, bars 0.47); without the offset every slot would float.
- `Measured::basis` records which rule set the facing (`Upright` = backrest/headboard found, `LongSide`, `PlusZ`,
  `LongEnd`); the bake report counts it.
- **On the install** (vanilla + expansions, `tests/interact_real_install.rs`, measurement): seat 32 records, 31 defs,
  83 slots (backrest 10, long-side fallback 12, +Z fallback 9, 1 unmeasured, 6 on render geometry); table 28 / 28 /
  266 slots; counter 12 / 12 / 24; bed 46 / 46 / 138 (headboard 12, long-end fallback 34, 6 render); shelf 28 records,
  no defs; 0 models failed. Open: 34 of 46 beds take the head fallback (a head at the foot is possible; the owner
  check in IN32c shows it); 266 table stations (~9.5 per table) may want a coarser `counter_spacing_m`.

### As built (IN32c1 + IN32c0, 2026-11-26)

New thin crate `bevyrrowind/crates/mw_interaction_bevy` (`add(app, store, manifest)`, called by `mw_exterior_bevy`
after the player; registers `mw_interaction::TUNABLES` and `sf_interaction_bevy::InteractionPlugin`).
- **Defs:** `mw.interact.defs` decoded once at startup into `FurnitureDefs` (base `RecordId` -> `Arc<InteractableDef>`);
  missing or undecodable: one warning, no defs, the game runs as before. Log `interact: N furniture defs loaded (S slots)`.
- **Index:** `FurnitureHook` wraps the STAT/ACTI/CONT spawners: R0 activation of a def'd base writes
  `IndexChange::Insert` (placement world frame, scale ignored; owner = cell entity) while `mw.rules.interaction.sit` is
  on, deactivation or discard `IndexChange::unload`; `ResidentFurniture` makes the switch live (off removes, on
  re-inserts). Log once per cell: `interact: indexed M furniture placements in <ws> (x, y, z)`. The index has no
  worldspace key (one worldspace resident at a time).
- **Player:** `InteractionUser` (live `priority_player`, no tags) on `PlayerBody`; `sf_action::SEAT_RULES` in the
  player's rules. `mw_player_bevy::Focus::hit` (the ray's first hit in reach, activatable or not) is the single
  `FocusCandidates` entry per fixed tick (score `1/(1+d)`, `held: false`: no hold list yet). Each Use press (or
  `--activate`) is latched in `UsePresses` (`mw_scripts_bevy::activate`) and becomes exactly one
  `FocusState::command` between `InteractionSystems::Focus` and `::Activate` (none lost on a zero-tick frame, none
  doubled on two). Def-less targets: `verb: None` as before. Prompt: a pose verb shows verb-only from the rows
  (Sit / Lie down / Lean), anything else keeps `activatable`'s name + verb.
- **Class verb (IN32c0):** a def'd census `CONT`/`ACTI` keeps its class's primary use (`class_verb`: open / use) as a
  slotless verb at `CLASS_VERB_PRIORITY` 1, above every pose verb (0), so its best verb and prompt are unchanged; its
  pose verbs follow (hold list later). Install: ACTI 55 defs (use kept), CONT 0.
- **Seat families (IN32c0, anim contract `<family>[.<style>].b<band cm>.{enter.<side>, loop, loop.fidget,
  exit.<side>}`, provisional until ANIM-9):** top under `mw.interact.floor_seat_band_m` (0.3 m, Guess, strict) ->
  `seat.floor` (wins); else one place with a backrest (`Basis::Upright`) `seat.chair`, one without `seat.stool`, more
  `seat.bench`. Bake `mw.interact.defs` v2 (report counts CONT/ACTI defs).
- Still default handlers on `ActivationOutcome` (IN32c2 moves them to `UseApproved`). The player's sit is refused
  (`NoRootPath`) until the slot table has the `interact.sit.*` clips (anim AN26c reads `SeatClips`).
- Open: ACTI placements are not in `ScriptPlacements` (`mw_scripts_bevy` hook skips ACTIVATOR), so an activator is
  never focused (pre-existing; its 55 furniture defs are indexed but unreachable by the player).

### As built (IN32c2, 2026-11-26)

The pack's defaults run on `UseApproved` (contract step 6), so a gate in `ActivationSystems::Gates` can refuse them:
travel doors (`mw_doors_bevy::activate`), talk (`mw_rpg_bevy::dialogue::talk_on_activate` via pure `talk_target`),
take and open (`mw_rpg_bevy::inventory::request_takes`), each `.after(ActivationSystems::Default)` the same frame,
other ordering kept. One verb rule, `mw_interaction::runs_default(DefaultAction, verb)`: the primary use
(`verb: None`) or the tag of an offered row with that action (door/container `open`, `talk`, `take`/`read`); a pose
verb on a def'd chest or activator never opens it. `mw_player_bevy::activatable` takes its prompts from the rows
(`primary(class, ..).prompt`; a light's `Carryable` is the only condition known there), names and tooltip rules
unchanged. A script's `Activate` (`ScriptActivate`) now runs these defaults too (the contract; nothing writes it
yet). **IN32c2b:** `mw_audio_bevy`'s `door_sounds` and `swing_door_sounds` play on `UseApproved` with `runs_default(TravelDoor, verb)`, `.after(ActivationSystems::Default)`. Only `mw_scripts_bevy`'s dev `report` still reads `ActivationOutcome`.

### As built (IN33c1, 2026-11-26)

`mw_interaction::door_def(base, doorway)` is the def of a swing door (a `DOOR` reference without a destination), built
per placement, not baked: `doorway` is the closed leaf's centre in the object's frame (the model bounds' centre, from
the hook). One `Door` slot at the doorway: hinge at the origin, axis +Y, 90 degrees, one way, `close_behind` (OpenMW
`apps/openmw/mwworld/worldimp.cpp:1427-1440` is the behaviour source); its verb `pass` takes users tagged `npc`
(`USER_NPC`; AI14 gives NPC users the tag), so the player, whose user has no tags, never claims a doorway. The player
toggles through two slotless verbs at `CLASS_VERB_PRIORITY`: `open` (not `door.open`) and `close` (`door.open`). The
angle is a content convention (`// tunables: const`), not a tunable. The two `SwingDoor` rows of the activation table
are Offered; without conditions the door's primary row is still the travel row, so `class_verb(Door)` and the def-less
prompt stay "Open". `runs_default(_, open)` is true for both door actions: `mw_doors_bevy` acts only on a door in
`DoorLinks`, the framework's door default only on one registered in `Doors`.

### As built (IN33c2a, 2026-11-26)

`mw_interaction_bevy::DoorHook` wraps the Door class's placement spawner (with the script and physics hooks; every
hook forwards the spawn context, so their order is free). A **swing door** is a Door placement that is not the exit
of a travel door in `DoorLinks` (a door whose destination names no interior is not in `DoorLinks` and swings).
At spawn its visuals go under a pivot entity, `DoorPivot { worldspace, id, origin, doorway }` (the item pivot
pattern of `sf_physics_bevy`: the pivot holds the placement's translation and rotation, the scale stays on the
visuals, respawned LOD levels stay under it); `DoorPivots` maps placement to pivot. In R0 the hook writes
`IndexChange::Insert` with `door_def(base, doorway)` (`doorway` = the cooked model's bounds centre times the scale;
not gated by the sit switch), lists the placement in `KinematicPlacements` (its collider drains in as a Kinematic
body), sends `DoorRest` when the placement overlay holds a decodable `door` state blob, and keeps the door in
`SwingDoors` (worldspace and the closed `WorldTransform` at full precision). Leaving R0 removes the index entry and
the kinematic listing; nothing is written to the overlay there. Log line per activated cell: `interact: N swing doors
indexed in <worldspace> cell (x, y, z)`.

### As built (IN33c2b1, 2026-11-26)

`mw_interaction_bevy/src/door_body.rs` moves a resident swing door. On the fixed tick, after `DoorSystems::Commit` and
before the physics step, each `DoorMoved` becomes the kinematic body's target (`set_kinematic_target`: the body sweeps
there and pushes characters); a `snap` (a restored rest state) teleports it (`set_pose`, which holds without a
target). The body's pose is `leaf_pose`: the placement's own `WorldTransform` with the leaf's rotation and the hinge
offset, so the f64 world position is kept. A body that drains in after its door registered (`SwingDoor::posed`
tracks the body last seen) is teleported to `Door::leaf()` when the door is not closed. Each frame the `DoorPivot`
follows the body's pose interpolated by the fixed step's overstep (the item pivot rule; a write only when it
changed), or the shell's leaf when physics is off. Only doors in `SwingDoors` (R0) are visited.

### As built (IN33c2b2, 2026-11-26)

`door_body::block_sweeps` runs on the fixed tick between `DoorSystems::Plan` and `Commit`: for each planned step of a
resident swing door whose body is in, it asks `PhysicsWorld::body_overlaps_at(body, leaf_pose(next), Layer::CHARACTER)`
(after `refresh_queries`, a no-op unless a body was inserted since the last step) and holds the step with
`DoorSweeps::block` on a hit. A door therefore pauses while a character's capsule is in its leaf's path and resumes
from the same point when the path is free; its kinematic body is never driven into a character (the core's "blocked =
pause"; OpenMW undoes the rotation step when a door hits an actor, `apps/openmw/mwworld/worldimp.cpp`, the same visible
result). Only `Layer::CHARACTER` blocks: walls and frames overlap vanilla leaves all the time, props and bodies are
pushed by the sweep. A capsule shows where its character was one tick earlier (capsules are targeted after the
movers, which run after the step). Without physics nothing blocks.

### As built (IN33c2b3, 2026-11-26)

`door::save_rest` (`Update`, after `DoorSystems::Default`) reads the shell's `DoorChanged` (an approved `open` /
`close`, or a close-behind from the fixed tick) and, for a door in `SwingDoors` that the shell has registered, writes
`DoorState::rest_bytes` (three bytes; a swinging door's bytes are its target) into the live `WorldOverlay` with
`set_state(id, "door", ..)`. The overlay is locked once per frame and only when a toggle has to be written. A flip is
the only write: nothing at save time, nothing at deactivation, no blob for a door that never toggled; a door that was
toggled back closed keeps a closed blob (the overlay has no state removal). With `DoorHook::activate`'s `DoorRest`
(IN33c2a) the loop is closed: a door left open is open at rest when its cell is resident again, and in a save
(the overlay is what saves and cell fetches read). `DoorState.opener` is not saved, so a restored open door does not
close behind anyone.

### As built (IN33c2c, 2026-11-26)

`input::prompt` (`Update`, `FocusUpdate` after `mw_player_bevy::FocusRay`, which wrote `activatable`'s name and
"Open") now corrects a prompt that does not belong to the player's best verb. `class_prompts(verb)` lists the prompts
of the offered non-furniture rows with that verb (`class_verb` = it yields one). When the best verb is a slotless
class verb and `Focus::target`'s verb is not one of its row prompts, the verb becomes the first of them: an open
swing door (best verb `close`, row "Close") shows its name with "Close". Name, record and distance stay, the string
comes from the row, and `Focus` is written only in that case: a closed door's or a container's "Open" is left
untouched and unmarked. No class lookup: any later class whose rows give two verbs different prompts gets the same
correction.

### As built (IN33c2d, 2026-11-26)

Outside R0 a swing door's pivot stands at the door's rest state. `door::rest_pivot(origin, closed, def, rest)` is the
one helper: the object frame of the closed placement, `DoorState::leaf`, then `door_body::leaf_pose` (the single
place of the pose maths), the same pose `follow_pivots` gives a resident door without a body, so activation changes
nothing visible. `DoorHook::spawn`: when the overlay blob decodes open, the pivot spawns at
`DoorState::resting(true, sign)` (the pose comes from the target, never from a `t`); no blob, a closed one or one
that does not decode gives the closed `Transform` as before, not routed through the helper. `DoorHook::deactivate`:
before the door leaves `SwingDoors`, the pivot is put at the rest of the shell's target (`parked_pivot`:
`Doors::get`, `DoorState::resting(state.open, state.sign)`), written only when it differs: a door that leaves R0
mid-swing ends where `save_rest`'s blob says it is. The far proxy's closed pose is unchanged (not in IN33).

### As built (IN33c3, 2026-11-26)

`mw_audio_bevy::swing_door_sounds` (`Update`, after `DoorSystems::Default`, before the audio systems, in every
build) reads the shell's `DoorChanged` and plays the door record's `DoorSounds` cue, `open` or `close` from the
message's `open`, at the door (`SoundAt::Point(camera + (door - player))`, as before). Any toggle sounds: the
player's, later an NPC's, a close-behind (written on the fixed tick, heard on the next frame). A record without that
cue, an unloaded placement or a missing camera plays nothing; without `ScriptPlacements` the reader is cleared. The
dev-only `SwingDoors` scaffold of AU-5 (a set flipped on each player activation, because doors did not move) is
deleted: the shell owns the open state. Travel doors keep `door_sounds`. `sf_interaction_bevy` re-exports its core
(`pub use sf_interaction;`, as `sf_physics_bevy` does) so a crate that reads or writes its messages needs no
dependency of its own on the core.

### As built (IN33d, 2026-11-26)

A container is a door without a leaf: `mw_rpg_bevy::container_door` (registered from `inventory_ui::add`) writes one
`DoorChanged { placement, open: true, user: Some(UserKey::Player(HOST_KEY)), tick }` when a container window opens
and one with `open: false` when it closes. Nothing moves, nothing registers with the door shell, no `door.open` tag.
The source is the window root's `OpenContainer` (observers on its `Add` and `Remove`, a despawn included), not
`ContainerOpened` as first planned: an approved open that shows no window (another menu is open) sends nothing, so
open and close always pair. `tick` is `InteractionTick` when the interaction plugin runs. Every container window
sends it, a searched corpse included: readers (IN14 `Opened` / `Closed`, nav, scripts) filter by the placement's
class; `save_rest` and `swing_door_sounds` already skip a placement that is not a swing door. This is the host
player's window; a co-op host will send the same message from its own record of who has which container open.
