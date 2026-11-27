# Interaction adapter: Morrowind furniture, crates, beds, mounts and travel on `sf_interaction`

Status: design 2026-11-11 (ROADMAP 3.11), revised 2026-11-26 (IN29); IN32a core built 2026-11-26 (`mw_interaction`:
kinds, defs, activation table; not wired yet). Framework:
[interaction.md](../../../superfargoth/docs/specs/interaction.md),
[world rules](../../../superfargoth/docs/specs/interaction-world-rules.md),
[destruction](../../../superfargoth/docs/specs/interaction-destruction.md); lane:
[interaction roadmap](../../../docs/roadmaps/interaction.md); research:
[world-interactivity-2026-11-11](../../../superfargoth/docs/research/world-interactivity-2026-11-11.md). Related:
[motion-generation.md](motion-generation.md) (MG4 census, clips), [ai-adapter.md](ai-adapter.md) (AIWander, anchors),
[physics-adapter.md](physics-adapter.md) (pick vs grab, ownership), [crime-adapter.md](crime-adapter.md) (offences),
[services-adapter.md](services-adapter.md) (travel), [scripting-adapter.md](scripting-adapter.md) (DQ-6),
[groundcover-adapter.md](groundcover-adapter.md). OpenMW citations: commit 4e718b50, `apps/openmw/`.

## Morrowind has none of this

Vanilla Morrowind and OpenMW have no furniture use, no destruction and no mounts: chairs and beds are statics or
activators, crates are containers, silt striders, boats and gondolas are travel services that fade and advance time.
Everything here is **modern** (owner: modern first, classic behind a seam). The **Classic preset** keeps vanilla:
furniture inert, nothing breaks, nothing burns, lamps stay as placed, travel fades. Each feature is an adapter switch
(`mw.rules.interaction.*`: `sit`, `break`, `bash`, `move_furniture`, `mounts`, `ride_travel`, `snuff`, `fire`,
`throw_hurt`); a switched-off kind or verb is not indexed (interaction.md "Definitions"), so Classic sees Morrowind.

## Activation per record class (IN32 registers these as default verbs)

Today `mw_player_bevy::activatable` (`src/lib.rs:798`) gives the focus a name and prompt verb, the key writes
`Activated` (`sf_script_bevy/src/lib.rs:66`), and default actions read the unhandled `ActivationOutcome` (doors
`mw_doors_bevy`, talk `mw_rpg_bevy/src/dialogue.rs`, take/open `mw_rpg_bevy/src/inventory.rs:235`). IN32 moves each
onto the contract (interaction.md "Activation contract"), behaviour unchanged. Crime's lock and trap gate runs first
(crime.md decision 8; a key unlocks and disarms, a trap fires: `door.cpp:143-180`, `container.cpp:152-200`); OpenMW's
werewolf refusal is a later gate. The gate refuses only `open` (Locked, TrapSprung); `pick` and `probe` are crime
verbs that pass it (crime-locks.md): a readied lockpick (probe) + activate on a locked (trapped) `DOOR`/`CONT` maps
to `pick` (`probe`), IN33. Rows in focus order (files in `mwclass/` unless named):

| Record | Verb | Slot | Default action | Vanilla | Classic |
|---|---|---|---|---|---|
| `NPC_` living | talk; pickpocket sneaking; search if knocked out | none | dialogue; crime A4 | `npc.cpp:798-845` | same |
| `NPC_`/`CREA` dead | search | none | loot (`ContainerOpened`) | `npc.cpp:813-821`, `creature.cpp:441-450` | same |
| `CREA` living | talk if it has dialogue | none | dialogue | `creature.cpp:452-458` | same |
| `CONT` | open (organic harvest later) | none | `TakeRequest` → `ContainerOpened` | `container.cpp:140-200` | same |
| `DOOR` with destination | open | none (not a door slot) | fade travel (`mw_doors_bevy`); NPC use AI12 | `door.cpp:118-124, 183-199` | same |
| `DOOR` without | open / close | `Door` (IN33) | swing; "Locked" from crime's `LockState` | `door.cpp:202-229`, `mwworld/worldimp.cpp:1427-1440` | same |
| `BOOK` | read | none | reader (UI lane; until then take) | `book.cpp:55-62` | same |
| `ALCH INGR MISC WEAP ARMO CLOT APPA LOCK PROB REPA` | take | none (NPC: IN16) | `TakeRequest`, theft by owner | `misc.cpp:63-66` | same |
| `LIGH` carryable | take; snuff / relight | `Light` | take; `Lit` | `light.cpp:93-103` | take |
| `LIGH` fixed flame | snuff / relight (verb-only prompt) | `Light` | `Lit` (IN19) | none, no tooltip (`light.cpp:150`) | inert |
| `ACTI` with `OnActivate` | use | none | the script (DQ-6) | scripting-adapter.md | same |
| `ACTI` without | use (as today) | none | none | `activator.cpp:116-123` | same |
| Census furniture | sit / lie / lean | `Pose` | "Using a slot" | none | off |
| Beds | lie; sit on the edge; sleep (static beds; scripted beds: the script) | `Pose` + slotless `sleep` | `RestRequested` -> rest UI (IN3a), lie first (IN3b) | `guiextensions.cpp:50-59`, crime-adapter.md A3, "Beds and resting" | scripted: rest menu; static: inert |
| Locked `DOOR`/`CONT` | bash (hold list, after pick) | none | IN37 blow → crime `LockRequest::Force` | none | off |

- **Scripts win.** A script containing `OnActivate` suppresses the default and calls `Activate` to run it
  (scripting-adapter.md "Activation"), so a scripted seat sits only when its script allows it; `Activate` re-enters at
  the gates (contract step 7).
- **Prompts.** Statics have no name and no tooltip in vanilla (`hasToolTip`); the adapter gives seat slots a
  verb-only prompt ("Sit", owner Q5), off in Classic. Several uses of one object are verbs in the hold list.

## Defs from the census (IN32)

**Furniture** (from the MG4 census, `mw_bake::census`, archive/motion-generation-as-built-2026-10-28.md "As built (MG4)"): `STAT`/`ACTI`/`CONT`
whose `furn_*`/`active_*` id or model names a bed/bedroll/hammock/bunk, counter/bar, table/desk, chair/stool/bench/
throne or shelf. Vanilla + expansions: 32 seat, 28 table, 12 counter, 46 bed, 28 shelf base records, ~10.3k
placements, 97 % at scale 1.00. Measured bands: seat 0.14 / 0.48 / 0.54 / 0.64 m, table 0.84 / 0.98, counter 0.94, bed
0.22 / 0.52 / 0.64 / 0.74 (Morrowind furniture runs 15-30 % above real-world heights; plan clips against these).

- `InteractionContent::def_for(base, model)` maps the census kind to an `InteractableDef`: seat → `Pose { seat }`
  (benches: one per `mw.interact.bench_seat_m`, `Guess` 0.55 m, exclusive `group` for overlaps), bed → `Pose { bed }`
  + `seat` on its edge, table/counter → `counter` slots along usable edges (stand and lean) whose `reach` covers the
  top, for hand claims on cups and plates (interaction.md "Claims"); shelf → none (later `browse`). Workstations
  (IN42: anvils, alchemy benches, cooking pots; the player gets Morrowind's repair or alchemy menu) join the table.
- Slot frames, bands and entrance sides come from `interact.cook` on the baked collision (the census top-surface code
  promoted to a cook step); a side blocked by a wall in a placement is dropped at runtime by `EndPoseFree`.
- **Door hinge from the placement, not the bounds.** OpenMW turns a door about its reference's vertical axis, from
  the placed angle to +90° at 90°/s (`worldimp.cpp:1427-1440`): vanilla door meshes pivot at their origin. `DoorDef` =
  hinge at the origin, axis up, 90°, one way, `close_behind` for NPCs; the bounds fallback only for mod doors whose
  origin is off the bounds' edge (the cook lists them).
- Each def carries its material (world rules "Rules layer"), from the table below.
- Mods add or patch `sf.interact.def` records keyed by base id (a mod chair with a better seat frame wins over the
  cook), so content stays a mod (rule 3).
- **Sitting needs no promotion**: slots are derived from the placement, the character attaches; the static stays in
  the static scene. Only moving or breaking a static promotes it (static-scene.md §1).
- IN32's test: exact defs on synthetic records; def counts per kind printed on the install.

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

## World rules mapping (IN41, IN38, IN19)

**Material rows** (`sf.interact.material` + a pattern table in `mw_interaction`, checked against the install at cook,
unknown models default to inert stone and are listed; `impact_reach_m` are `Guess` tunables until IN18 measures):

| Source | Patterns (examples) | Material | Burns | Noise kind |
|---|---|---|---|---|
| Objects | `contain_crate*`, `barrel*`, wooden `furn_*`, docks, carts | wood | yes | `impact.wood` |
| Objects | rugs, banners, tapestries, sacks, bedrolls | cloth | fast | `impact.cloth` |
| Objects | hay, straw, baskets | straw | fastest | `impact.straw` |
| Objects | redware, urns, pots, plates / bottles | clay / glass | no | `impact.clay` / `.glass` |
| Objects | dwemer, silverware, iron | metal | no | `impact.metal` |
| Objects | `ex_*`, `in_*` architecture, rocks | stone, `structure` | no | `impact.stone` |
| `LTEX` | `tx_*grass*` and grass mixes / dirt, sand, rock, ash | grass (fuel) / inert | yes / no | step kinds |
| Groundcover | `flora_grass_*`, `flora_bc_*`, `flora_bm_grass_*` | grass, fuel by density | yes | none |
| Static flora | `flora_tree_*`, shrubs | ground-cell fuel, charred variant if any | via cell | none |

Bitter Coast swamp and Solstheim snow are often `Wet` through surface wetness (SU1): no special case.

**Ignition sources** (rule rows; Classic ignites nothing):

- Fire magic: any `FireDamage` effect (MGEF 14) on hit, touch, target or area (spells, enchantments, creatures);
  `FrostDamage` (MGEF 16) and water remove `Burning` and add `Wet`.
- Torches: an equipped `LIGH` with `FIRE` and `CAN_CARRY` that hits or is held against a flammable target.
- Placed fires (`LIGH` with `FIRE`: candles, braziers, fire pits) and lava (`*lava*` models, lava `LTEX` if any)
  ignite **by contact only** (a rug pushed into a brazier), never as radius heat, so a lamp beside a tapestry never
  burns a town at load.

**Settlements** (owner 2026-11-25: towns burn only through authored stages): zones are every interior cell and every
named exterior cell (`CELL` name set; later worldgen settlements give theirs, Magna Urbis data). Architecture (`ex_*`,
`in_*`, mod kits by the same table) is `structure`, never caught by spread in a zone. Furniture, crates, banners, hay and grass in towns burn.

**Lights** (`Light` slot, IN19):

- `LightDef` from `LIGH`: `radius_m` as `light_record` converts it (`mw_walkers_bevy/src/light_inputs.rs:164`;
  `NEGATIVE` and radius 0 give none), `intensity` = 1 (a relative weight: the AI copy scales it by its own
  `mw.ai.light.lamp_intensity`). An `OFF_BY_DEFAULT` light gets **no def** for now: OpenMW inserts its model unlit and
  without its loop sound (`light.cpp:45, 56`) and our spawner gives it no render light (`mw_world::light_info`), so a
  relight would light nothing; it joins once the host can spawn its render light. Every def'd light starts lit.
- Snuff and relight only for `FIRE` lights; glow and magic lights get no verb. `LightChanged` also toggles the loop
  sound (`mw_audio_bevy`).
- **AI light (MA16):** `write_light_inputs` (`light_inputs.rs:307`) today copies `PlacedLights` (`LightHook`, `on` =
  the record flag); after IN19 it copies the active space's `GameplayLights`, so a snuffed lamp darkens stealth sight.
  Equipped torches stay the host's; a dropped lit torch is a light-bearing placement.

**As built (IN19c, 2026-11-27).** `mw_interaction/src/light.rs`: `LightFacts` (radius, `FIRE`, `CAN_CARRY`, `NEGATIVE`,
`OFF_BY_DEFAULT`), `light_def`, `light_interactable` (slot 0 at the model bounds' centre, verb snuff `all: [Lit]`;
slotless relight `none: [Lit]`; a carryable's slotless `take` above them; switch off: no relight), rows Offered,
`mw.rules.interaction.snuff`. `mw_interaction_bevy/src/light.rs`: `LightHook` on the Light class (visuals under a
`LightAnchor` holding the saved state; R0 index, slot disabled with the switch off, `LightRest`), `follow_changes`
(anchor + overlay byte, owner `light`), `apply_anchors` (point lights `Visibility::Hidden`; glow surfaces = emissive or
additive/premultiplied materials swap to one shared dark copy, a flame fully transparent), verb-only prompts.
Host: `light::insert_records` (`mw_exterior_bevy`). Not yet: loop sound off (`mw_audio_bevy`), the AI copy
(`mw_walkers_bevy`, NPC AI lane), moves of a knocked carryable (no `IndexChange::Move`). Tests: 3 core + 7 shell.

**Noise** (IN18): the host emitter (`mw_walkers_bevy/src/noise_emitters.rs`) maps `InteractionNoise` one to one onto
`NoiseEvent` (`maker` → `PerceptTarget`) and owns the `TagId` → `NoiseKindId` table, beside `KIND_NAMES` /
`PlayerNoiseKinds`: `impact.<material>`, `drop`, `throw`, `break.<material>`, `door`, `bash`, `fire` (pick, trap and forced-lock
noise: crime emits it, `sf_crime_bevy`, crime-locks.md).

## Breakables (IN38; bash IN37)

- **Set** (owner: everything breakable breaks, pottery too): `CONT` crates, barrels, clay urns and sacks
  (`contain_crate_*`, `contain_barrel_*`, `contain_urn_*`, `contain_sack_*`), `MISC` pottery and glass (redware, pots,
  plates, bottles: baked shard sets), decorative `STAT` urns and pots (promoted on the break). A data table in
  `mw_interaction`, checked at cook (IN38 prints counts). Organic containers, chests, closets, desks, corpses, metal
  and stone do not break.
- **Damage** (`DestructionRules`): blunt weapons full, blades ×0.5, arrows ×0.25 (a barrel takes a few arrows), hand to
  hand ×0.25, fire on wood ×1.5; thrown and falling impacts by the physics threshold. `Guess` tunables.
- **On break**: the contents (resolved levelled lists, owner kept on each item) spill as placed items, damaged by the
  overkill (owner: a vaporised crate leaves little). A locked breakable breaks like any other, lock included.
- **Crime**: taking a spilled owned item is theft as today (items keep their owner). Breaking an owned object in view
  is the new **vandalism** offence (owner 2026-11-11): crime's row (MWR1), `arg` = the value destroyed (object and
  lost contents), bounty like theft.
- **Doors and locks are bashed open, never destroyed** (IN37): the adapter turns Strength and weapon (or fists) into
  the blow force; crime settles `hp`, `Broken` and the offence.
- **Scripts**: anything with an `OnActivate` or `OnDeath`-like script, or named by any script (`mw_script` index), is
  unbreakable by default (quest containers must not vanish); the eligibility table reports them.
- Debris: generic wood planks, clay shards and cloth scraps (pack meshes, cosmetic).

**As built (IN38a, 2026-11-27).** `mw_interaction/src/breakable.rs`: `classify(BreakFacts)` -> `Not` /
`Refused(class, Organic | ActivateScript | NamedByScript)` / `Breakable { class, spills }`; `CONT` by id prefix, `MISC`
and `STAT` by `_` tokens (a metal, wood, bone or stone token rules out first; `STAT` never `ex_*`/`in_*`); classes
Crate, Barrel (wood), Urn, Pottery (clay), Glass, Sack (cloth). `destructible_def`: one removing stage at 0, the
material's debris record (`mw_debris_*`), `SpillContents` for containers only; `damage_rules` -> 17 `(kind, material,
factor)` rows for the shell. Tunables `mw.rules.interaction.break` + `break_*_hp` / factor `Guess` rows
(`BreakParams`). The cook's counts and the script facts from the `mw_script` index are the shell's (IN38b1). 6 tests.

## Host fills (INHF: IN41a, IN14c, IN1d)

Three shell resources wait for the game (empty today: impacts use the reference reach, fire has no candidates,
every change is unowned, a break spawns no debris). Each fill is a pure table in `mw_interaction` plus a thin shell
step in `mw_interaction_bevy`; none is saved (rebuilt from records and tunables at load).

**1. Materials (IN41a).** `mw_interaction::material`: tags `wood`, `cloth`, `straw`, `clay`, `glass`, `metal`,
`stone`, `grass` (the four breakable ones stay `breakable::material`'s constants, re-exported). `material_defs(&MaterialParams)
-> Vec<MaterialDef>`, one per tag: `noise = noise.impact.<m>` (the `noise.` prefix of the shell's kinds; the
"Material rows" column's short names mean these), `impact_reach_m`, and `flammable` for wood, cloth, straw and grass
(`spread: true`, `structure: false`, `burnt_stage: None`: the fire core's "last destruction stage"); clay, glass,
metal and stone have none. Tunables `mw.interact.material.<m>.impact_reach_m`, `.ignite_heat`, `.fuel_s` (`Guess`,
against `interact.fire.heat_per_s` 0.5/s at contact and `interact.noise.material_ref_m` 10 m):

| m | reach m | ignite | fuel s | m | reach m |
|---|---|---|---|---|---|
| wood | 10 | 3.0 | 120 | clay | 12 |
| cloth | 4 | 1.0 | 40 | glass | 14 |
| straw | 3 | 0.5 | 20 | metal | 16 |
| grass | 0 (silent) | 0.75 | 15 | stone | 10 |

`classify(id) -> Option<TagId>` for a furniture def's base id (IN32 defs are `STAT`/`ACTI`/`CONT` `furn_*` /
`active_*` beds, seats, tables, counters, shelves), `breakable::class_of`'s token style (split on `_`, lowercase):
tokens `rug`, `carpet`, `tapestry`, `banner`, `curtain`, `bedroll`, `hammock`, `pillow`, `sack` -> cloth; `hay`,
`straw`, `basket` -> straw; `metal`, `iron`, `steel`, `silver`, `gold`, `brass`, `dwrv`, `dwemer` -> metal; `stone`,
`rock` -> stone; `bone`, `ebony`, `daedric` -> `None` (no row: the reference reach, never fuel); any other id -> wood
(every IN32 kind is joinery). A breakable's class material (`breakable::attach`, `mw_interaction_bevy/src/
breakable.rs:207`) still overrides it, as today. **Defs carry it, set once at load**: `FurnitureDefs` is the baked
`mw.interact.defs` product (`lib.rs:111`, inserted by `add` before the records), so `material::insert_records(app,
db)` (beside `light::` / `breakable::insert_records`, `mw_exterior_bevy/src/exterior.rs:800`) tags every def whose
`material` is `None` with `Arc::make_mut`, before any activation; no re-bake, the index hook is unchanged. Doors
(`door.rs:209`) and lights (`light.rs:135`) build their own defs and stay `None` here: a wooden door must not become
fuel (`structure` doors and their bash materials are IN37c's), lamps are not fuel. Promoting static flammables
(rugs, banners, hay `STAT`s, grass) to slotless defs is IN41's (it has the per-cell count question), not this fill.
Shell: `material::sync` writes every def into `InteractionMaterials` at startup and on a material tunable change
(the fire candidates rebuild on `is_changed`, `sf_interaction_bevy/src/fire.rs:253`), and `register`s each `noise`
tag in `InteractionNoiseKinds` (`mw_interaction_bevy/src/noise.rs:72`; the three built-in kinds take `KIND_BASE ..
KIND_BASE + 2`, so the materials get `KIND_BASE + 3 ..` in tag order, stable per run). The heat model is linear
(`sf_interaction/src/fire.rs` "Heat": `heat_per_s x (1 - d / r)`, no cap), so wood's 3.0 is 6 s touching a fire,
12 s at half the spread radius.

**2. Ownership (IN14c).** CELL refs carry owner `ANAM` (NPC id), faction `CNAM`, rank `INDX`, global `BNAM`
(crime-adapter.md "Ownership (A1)"; the `RefOwners` doc at `mw_rpg_bevy/src/inventory.rs:162` swaps the two letters,
the code reads the parsed `owner` / `owner_faction` fields and is right). `mw_interaction::owner`:

- `change_owner(owner, faction, npc_placement) -> Option<ChangeOwner>`: owner (trimmed, `\0` stripped,
  case-insensitive) empty or `player` -> look at the faction; an NPC id whose base has a placement ->
  `Actor(ActorKey(placement.0))`, the game's NPC key (`mw_rpg_bevy` `dialogue::key`, `stats.rs:15`); an NPC never
  placed -> the faction if any, else `None` (OpenMW finds no victim either, `isOwned` MM 78-106; crime's own
  `Ownership` still sees the record owner). Faction -> `Group(TagId::of(lowercase id))`. Both set: the NPC wins
  (the change has one owner; crime keeps both).
- `OwnerTable::build(refs)` over plain rows `OwnerRef { placement, base, is_npc, owner, faction }` (the core reads
  no records: the shell walks the merged CELL refs as `RefOwners::from_records` does, last plugin wins, placement =
  `mw_world::ids::placement_id(file, refr_index)`, `is_npc` = the base is an `NPC_` record): NPC base id (lowercase)
  -> its first placement in `(source, refr_index)` order (a non-unique NPC base: the first; counted in the log line),
  then placement -> `ChangeOwner` for every owned ref. Rank and the lifting global are not mapped: `ChangeOwner`
  has neither by design (`sf_interaction/src/world_change.rs:116`, they stay crime's, which reads them when it
  judges the change). Manifest: `mw_interaction` gains `sf_world` (`PlacementId`) and `sf_ids` (`ActorKey`), both
  Bevy-free and already in its closure through `sf_interaction` (`cargo deny`, `hakari generate --diff`).
- `home`: `None` in Morrowind. A vanilla interior has no building placement (an exterior door links to it, the
  shell is a separate `STAT`), and the concern board keys its rooms by cell (world-reactions.md "Pipeline" 3);
  worldgen buildings (Magna Urbis data) fill it when they exist.

Shell: `owner::insert_records(app, db)` builds the table once and inserts **every** owned ref into `ChangeOwners`
at load (log `interact: owners: N refs (A actor, F faction, U unplaced owner, D duplicate NPC bases)`); no
activation sync. Bethesda keeps the owner on the REFR for its whole life, and a resident-only fill would drop it
for a break the queue releases after its cell left R0 (`mw_rpg_bevy/src/breakable.rs` "Unloaded") or a door, light
or crate indexed by another module (`door.rs`, `light.rs`, `index.rs` each write their own `IndexChange`). Cost: one
`BTreeMap` entry (16 B key, a `ChangeOwnership` of two options) per owned ref, under 100 B with the node overhead,
about 2 MB at 20k refs, built once (IN14c2's log line prints the real count). Host only (world changes
are host's, net-ready rule).

**3. Debris (IN1d).** Vanilla ships no debris models, so the game's sets are cut from the broken object itself, the
Source engine's way (generic per-material gibs when a model has none of its own, `propdata.txt` `breakable_model`),
sized to the object instead of one generic set per material:

- **Record per base**: `destructible_def(base, b, p)` (today `(b, p)`, `breakable.rs:217`) names
  `mw_debris:<base id lowercase>` (was the per-class `BreakClass::debris()` `mw_debris_*`), so each model gets
  pieces of its own size; a pack's authored chunk set (a later `sf.interact.debris` record) would win.
- **Cut** (`mw_interaction::debris::shell_pieces(half, class, &DebrisParams) -> Vec<ShellPiece { half, local,
  mass }>`, pure; the class gives the material and the lid): breakables are hollow, so pieces come from the bounds'
  shell, not its volume: faces in fixed order (-x, +x, -z, +z, -y, then +y for `Crate` and `Barrel`), each cut
  into strips along its longer side, `k = max(1, round(long / piece_m))`; past `pieces_max` the face with most
  strips loses one (ties: face order). Walls are `wall_m` thick (at most half the face's depth) and tile the
  shell without overlap, box-joint style: x walls span the full y and z extents, z walls span between the x walls
  (x extent minus `2 wall_m`), y walls between both; each strip is then inset by `gap_m` on its cut sides, so no two
  boxes touch at spawn (rapier pushes overlapping bodies apart violently). `mass = density x volume` (the shell
  clamps it by the physics params). Cloth keeps whole faces (scraps).
  Tunables `mw.interact.debris.piece_m` 0.25, `.pieces_max` 8, `.gap_m` 0.005 (`Guess`); per breakable material
  `mw.interact.material.<m>.wall_m` (wood 0.03, clay 0.012, glass 0.005, cloth 0.004, `Guess`) and
  `.density_kg_m3` (wood 500, clay 2000, glass 2500: Engineering ToolBox solid densities, `Source`; cloth 300,
  `Guess`: woven fabric with its air, not the fibre's ~1500). Each piece is a `ShapeRef::Box(half)` body
  (`sf_physics/src/shape.rs:158`) at `local` in the object frame, a `DebrisPieceDef`.
- **Set key**: the destructible's stage names `mw_debris:<base>`, so the shell's debris spawn (which looks the set up
  from the registered def's crossed stage, `sf_interaction_bevy/src/debris.rs` "Pieces") finds it with no base id in
  `Destroyed`. Sets are in **model space** (the placement's scale divided out), so every client builds the same set
  for a base whatever instance broke first; a reference at scale != 1 reuses it (97 % of IN32 placements are at
  scale 1.00; IN1d2 logs the scaled breaks it sees).
- **Capture** (`mw_interaction_bevy::debris`, `physics` feature): on `Destroyed`, `.after(DestroySystems::Release)
  .before(DebrisSystems::Spawn)`: if `DebrisSets` lacks the set, it builds it from the merged Bevy `Aabb`s
  (`bevy_camera::primitives::Aabb`, the entity's local mesh bounds) of the placement's `LiveRoot` subtree, each
  through its transform relative to the `LiveRoot` (which carries the pose, not the scale) and divided by the
  placement scale; it remembers the subtree's first opaque `MeshMaterial3d<StandardMaterial>` per base (the NIF meshes'
  material, `mw_assets/src/lib.rs:492`). The `mw_rpg_bevy` stage hook that despawns the `LiveRoot` (`apply_breaks`,
  `breakable.rs:82`, today only `.after(Release)` and in no set) gains `.after(DebrisSystems::Spawn)`, so capture <
  Spawn < despawn with no new set (neither game crate depends on the other); it moves no gameplay (the collider it
  removes goes before the next physics step either way, and new debris bodies first move in that step).
  `mw_interaction_bevy` gains `mw_scripts_bevy` (`LiveRoot`; no cycle: `mw_scripts_bevy`'s dependents are
  `mw_exterior_bevy` and `mw_rpg_bevy`). No `LiveRoot` (a `STAT` drawn by the static scene, a headless host) or no
  `Aabb` yet: a cube whose half diagonal is the placement's index `radius` (`sf_world` `IndexedPlacement::radius`,
  the scaled half diagonal, kept on `Resident` at activation and divided by the scale), on the placement origin,
  and the material's flat colour (`mw.interact.material.<m>.debris_rgb`, `Guess`).
- **Mesh hook** on `Added<DebrisPiece>`: `Mesh3d` of a `Cuboid` of the piece's box (handles cached per
  `(set, piece)`) and the captured material, else the flat one, and `ChildOf` the `WorldspaceRoot` whose id is the
  piece's `PhysicsBody::worldspace` (the shell gives it a `CellCoord` + `Transform`; big_space draws it only under
  its `Grid`), with that worldspace's dynamic content layers (`WorldspaceLayers::content`,
  `sf_world_bevy/src/worldspace.rs:62`; a moving piece is dynamic, as items are). The `Transform` stays the shell's (it scales it to zero when fading). Cosmetic, every client, never
  saved, as the shell.

**Reuse check.** Bevy 0.20: no material, ownership or debris concept; it gives `Aabb` (computed per mesh entity), the
`Cuboid` primitive mesh and `MeshMaterial3d` handles, all used as-is. Crates: no Bevy crate fills physical materials
or ownership from data; runtime fracture crates stay rejected (interaction-destruction.md, tier 1 needs none).
**Industry comparison.** Materials = UE Physical Materials / Source `surfaceproperties` (impact sound per surface)
plus BotW / Far Cry 2 flammable classes; ownership = Bethesda REFR owner (NPC or faction + rank + global), OpenMW
`CellRef` owner fields; debris = Bethesda `DEST` stages naming `DEBR` models and Source generic gibs. Gap kept: our
cut boxes are cruder than authored chunks; the owner judges the look (IN1d2 visual check), packs may add chunk sets.

**Reviewed (INHF-REV, 2026-11-27)** against the code: materials are tagged once on `FurnitureDefs` at load (the
index hook builds no furniture def, and doors and lights index from their own modules); ownership is filled whole at
load (a resident-only sync lost queued breaks after unload); `classify` covers `active_*` and leaves bone, ebony,
daedric unmapped; debris sets are model space, walls tile without overlap, the capture's order against
`apply_breaks` is named and pieces get the worldspace parent and layers. Unverified here (U): OpenMW `isOwned`
line range, Source `propdata.txt` key names (from memory of the SDK, not re-read).

**As built (IN41a1, 2026-11-27).** `mw_interaction/src/material.rs`: `Material` (8 variants, table order: `tag`,
`noise`, `flammable`, `of_tag`), `MaterialParams { reach_m, burn }` with `set(MaterialField, v)` (burn values of a
non-flammable material are ignored), `material_defs`, `classify` (unmapped tokens checked first, then cloth, straw,
metal, stone, else wood). 16 `Live` tunables in `tunables.rs` plus `MATERIAL_FIELDS` (def -> field) for the shell's
bind loop; `MaterialParams::default` reads the declarations through it. 4 exact tests `tests_material.rs`.

**As built (IN41a2, 2026-11-27).** `mw_interaction_bevy/src/material.rs`: one `material::add(app)` (named `add`,
not `insert_records(app, db)`: it reads no records), called after `mw_interaction_bevy::add` in `exterior.rs`, tags
the `FurnitureDefs` (`tag_defs`, `Arc::make_mut`, log `interact: materials: N defs tagged (...), U unmapped`), binds
the 16 tunables into `MaterialSettings` and adds `sync` (`PreUpdate` after `TunableSystems::Bind`, on change: defs
into `InteractionMaterials`, noise tags registered). 3 headless exact tests `tests_material.rs` (pot class clay wins
over its id's wood; chair fuel, pot not; a wood ignite change rewrites wood only).

**As built (IN14c1, 2026-11-27).** `mw_interaction/src/owner.rs`: `change_owner(owner, faction, npc_placement)` (ids
trimmed of whitespace and `\0`, lowercased; `player` = no owner), `OwnerRef<'a>` (borrowed ids), `OwnerTable { owners:
BTreeMap<PlacementId, ChangeOwner>, counts: OwnerCounts { actor, faction, unplaced, duplicate_npc_bases } }`. `build`
merges a repeated placement in place (last row wins, first position kept), so "first placement" = first in load order;
`unplaced` counts refs whose owner NPC has no placement, faction fallback or not. Manifest `+ sf_ids, sf_world`
(deny ok, hakari no diff). 2 exact tests `tests_owner.rs`.

**As built (IN14c2, 2026-11-27).** `mw_interaction_bevy/src/owner.rs`: `table(db)` walks every merged CELL ref into
`OwnerRef` rows sorted by `(source, refr_index)` (placement `placement_id(file, refr_index)`, `is_npc` = an `NPC_`
record), `insert_records(app, db) -> OwnerCounts` logs the line and inserts every owned ref (`home: None`) into
`ChangeOwners`; one call in `exterior.rs` after the breakables. 1 headless exact test `tests_owner.rs` (door opened,
faction crate broken, candle snuffed, a pot's break released with no registered placement; ghost owner owns nothing).

**As built (IN1d1, 2026-11-27).** `mw_interaction/src/debris.rs`: `debris_set(base)` (`mw_debris:<base>`, now the
removing stage's set: `destructible_def(base, b, p)`; the per-class `mw_debris_*` ids and `BreakClass::debris` are
gone), `shell_pieces(half, class, &DebrisParams) -> Vec<ShellPiece>` as above; joint sides are inset too, never the
thickness; long-axis ties go to the first of x, y, z. 11 tunables (`DebrisParams` + `ShellMaterial`, `Respawn`,
`Presentation`; densities `Reference`). 5 exact tests `tests_debris.rs` (crate 8 by face, pot 5, sack 5, masses, names).

**As built (IN1d2, 2026-11-27).** `mw_interaction_bevy/src/debris.rs`, added by `add_with_defs` (no host call):
`DebrisSettings` (the 11 cut tunables + 4 new `mw.interact.material.<m>.debris_rgb` float3, `Guess`), `capture` as
above (Aabb corners folded through each child's composed `Transform` below the `LiveRoot`, so no `GlobalTransform`
propagation is needed; centre offset kept; first `AlphaMode::Opaque` surface), `dress` (`Update`). `ResidentFurniture`
keeps an `Extent { scale, radius_m }` per placement. No feature gate: the root entry always enables `physics`.
`mw_rpg_bevy` `apply_breaks` `.after(DebrisSystems::Spawn)`. 2 headless exact tests `tests_debris.rs`.

Rows (one deliverable + test each, in order):

- **IN41a1** core `material.rs` + tunables: exact table (each tag's def from defaults, a changed tunable reaches its
  def), `classify` rows (`furn_de_rug_01` cloth, `active_de_bedroll` cloth, `furn_hay` straw, `furn_dwrv_chair` metal,
  `furn_de_bench_01` wood, `furn_bone_chair` none). Claims `mw_interaction/src/{material.rs,tunables.rs,lib.rs,
  tests_material.rs}`.
- **IN41a2** shell `material::insert_records` + `material::sync`: headless, 8 defs in `InteractionMaterials`, 8
  distinct ids registered from `KIND_BASE + 3`; a `FurnitureDefs` bench is `wood` after `insert_records` and its
  activation makes it a fire candidate; a breakable crate keeps its class material; a tunable change rewrites the
  def. Claims `mw_interaction_bevy/src/{material.rs,lib.rs,tests_material.rs}`, `mw_exterior_bevy/src/exterior.rs`
  (one call).
- **IN14c1** core `owner.rs`: exact `change_owner` rows (NPC placed, `player`, unplaced + faction, faction case
  folded, both set, `\0`-padded) and `OwnerTable::build` (first placement wins, last plugin wins, counts). Manifest
  `mw_interaction` + `sf_world`, `sf_ids`.
- **IN14c2** shell `owner::insert_records`: headless, an owned door's toggle writes `WorldChanged` with
  `Actor(npc key)`, a faction crate's break `Group`, an unowned light none; a break released after its cell
  unloaded keeps its owner. Claims `mw_interaction_bevy/src/{owner.rs,lib.rs,tests_owner.rs}`, `exterior.rs` (one call).
- **IN1d1** core `debris.rs` + per-base debris record: exact, a crate of half (0.5, 0.5, 0.5) gives 8 pieces
  (`-x +x -z +z` one strip, `-y +y` two), pairwise disjoint and inside the bounds, 0.03 thick; a pot of half
  (0.1, 0.15, 0.1) gives 5 (no lid); masses = density x volume; same input same output; `destructible_def` names
  `mw_debris:<base>`.
- **IN1d2** shell capture + mesh hook (+ `mw_rpg_bevy` `apply_breaks` order, manifest + `mw_scripts_bevy`):
  headless, a break of a `LiveRoot` with a mesh child (with an `Aabb`) fills its set in model space and gives every
  piece a `Mesh3d` + the captured material under the worldspace root; no `LiveRoot` -> radius cube + flat colour;
  then the owner's look check (visual-checks `interaction.md`).

## Switches (IN34)

- Every working vanilla lever, button or pull chain is an `ACTI` whose script does the work (`OnActivate` then
  `Lock`/`Unlock`, `SetAngle`, `PlayGroup`, `Enable`): **scripts win** (DQ-6), no `Lever` def. An unscripted
  lever-like `ACTI` is decoration (nothing to link): none either.
- Plain levers are data: an `sf.interact.def` `Lever` keyed by base id or placement with its links (target, signal:
  open a door, toggle a light), for mods and worldgen. IN32 prints `ACTI` counts (scripted / lever-like unscripted).

## Beds and resting

Framework contract: interaction.md "Beds, lean spots and rest (IN3)". Rules from OpenMW `ca5e2576`
(`mwscript/guiextensions.cpp:50-59`, `mwmechanics/mechanicsmanagerimp.cpp:902, 927-952`, `mwgui/waitdialog.cpp:88-117`).

- **Scripted beds** (`ACTI` whose script calls `ShowRestMenu`, vanilla `BedStandard` / `CharGenBed`; the census
  classifies `active_*` beds as `Kind::Bed`): the class verb `use` stays first and runs the script, which owns the
  sleep (no separate `sleep` verb: one path, no second menu). `ShowRestMenu` is scripting's (`functions.txt` `later`):
  it opens the rest UI with this bed, so OpenMW's bed rules apply there: `sleepInBed` first (werewolf
  `sWerewolfRefusal`, enemies near `sNotifyMessage2`, owned or faction-owned: `commitCrime(SleepingInOwnedBed)`, seen
  -> `sNotifyMessage64` and no sleep, unseen -> sleep; crime-adapter.md A3), then the UI with the bed: in the air and
  the cell's no-sleep flag do not refuse, underwater and enemies do. Classic: the same (vanilla behaviour).
- **Static beds** (`furn_*`, inert in vanilla; modern only): a slotless `sleep` (`VERB_SLEEP`) beside `lie` and the
  edge `sit`s; its approval is a `RestRequested` and the rest UI opens **without** the bed override (the rest key's
  rules: where the cell forbids sleep, Wait only), owner Q (IN3) below. The A3 owned-bed gate runs in
  `ActivationSystems::Gates` on an owned placement (refusal reason = `sNotifyMessage64`) once crime A3 exists.
  Classic: no def (furniture inert); the row's `Classic::RestMenu` only records that vanilla rests by the rest key and
  the scripted beds' `ShowRestMenu`, nothing is offered on a static.
- **Where `sleep` is added (IN3-REV):** `def_for` knows only the census kind, so the bake adds it beside the class
  verb (`mw_bake/src/interact.rs:154-163`): a pure `mw_interaction::bed_verb(kind, class)` gives the slotless `sleep`
  at `CLASS_VERB_PRIORITY` when the kind is `Bed` and `class_verb` is `None` (a `STAT`); an `ACTI` / `CONT` bed keeps
  its class verb only. The defs product changes, so `InteractDefsStep::VERSION` goes 2 -> 3. Known gap: an `ACTI` bed
  with no script gets `use` that does nothing and no `sleep` (none in vanilla; logged, not fixed in IN3a).
- **Lie first** (IN3b): the host chains the bed's `lie` use before the UI when lie clips exist (AN30c).
- **NPCs**: `AIWander` idles become slot activities when slots are near (ai-adapter.md mapping table); the `home` anchor
  is an owned bed (AI14); NPCs sleep in their own or their faction's beds (ownership on the placement); never a
  `RestRequested` (players only).
- **Sleep interruption and level-up** (`waitdialog.cpp:197-217, 279`) belong to the rest UI, not the bed.
- Owner Q (IN3): should a static bed count as a bed (sleep where the cell only allows Wait, like Skyrim / KCD2)?
  Recommended: no, keep vanilla's rest rules for statics; only scripted beds override.

## Moving furniture (IN9, IN6)

- **Pull-out** (IN9; IN5 folded in, owner 2026-11-11): chairs and stools (not benches, thrones, prayer stools) get
  `pre_move: Slide` along their forward axis (`mw.interact.pull_out_m`, `Guess` 0.35 m) when the entrance is behind a
  table edge (table found by the cook's neighbour search).
- **Player grab**: chairs, stools, small tables and barrels are `carry` objects; benches, beds, counters and shelves are
  drag-only or fixed (mass from the physics adapter's weight rule; fixed for anything built into walls). Moving is not
  theft (physics-adapter.md "Pick up vs grab").
- **Static-scene eligibility**: a moved or broken `STAT` placement must load as an entity after a save (the overlay
  names it): `mw`'s eligibility hook reads the overlay (static-scene.md §1, "no record or script names it"); confirm
  the hook sees the overlay with scene-coord before IN6.

## Mounts (IN10)

- **The guar** is the first mount (Morrowind's beast of burden; no horses in Vvardenfell). Mount base: a new pack
  creature record (`mw_guar_mount`) on the vanilla guar mesh and skeleton with its own walk/run/idle clips; saddle
  slot frame measured on the guar skeleton's spine bones at cook; rider clips generated (Kimodo, seated astride,
  bands from the saddle height), legs by IK to the flanks.
- Acquisition: bought from a guar herder (a new service on the travel/merchant path) or a quest; whistle summon within
  a radius; follows when unridden (`sf_ai` `Follow`); can carry cargo (pack-guar inventory) later. Owner questions.
- Mounted combat: not in the first slice.

## Travel vehicles (IN7, IN11)

- **Silt striders, boats, gondolas** stay services (services-adapter.md: `DODT` destinations, prices, time). Modern
  option **ride-along**: the player sits in a seat on the vehicle (strider howdah, deck bench, gondola seat) and the
  vehicle follows a route spline at travel speed through the loaded world, skippable at any time (fade to the classic
  arrival, same time cost). Ride-along is on in the modern preset (owner 2026-11-11) once the moving-deck and seat
  slices land (travel.md Stage 3-4); until then every preset is an instant teleport (fade, game time spent; owner
  2026-11-25); Classic: fade only.
- Routes: authored splines per destination pair (pack data, `mw.travel.route` records), a straight fallback only over
  water; no route = fade. Silt strider placements are animated statics (`a_siltstrider`-style meshes; check NIF
  controllers at IN7); the ride moves a promoted copy, the docked one is hidden for the trip.
- Walking on a boat's deck during a ride needs moving platforms (IN11, with 3.7 buoyancy).

## Saves and co-op

Nothing adapter-specific beyond the framework (`interaction` overlay blob: stage, health, door, lever, `Lit`, route
progress; seats in `CharacterSave`/`sf/ai`). Co-op: a mount belongs to its buyer's `PlayerKey`; ride-along travel is
party-wide (all players in the party board, host decides; net.md "Time, pause and rest" for the time skip).

## Owner questions (adapter)

1. Breakables: only crates, barrels, urns and sacks, or also pottery items (redware, `misc_com_*` plates) and doors?
2. Breaking owned containers: `OT_Trespassing` (like picking an owned lock) or a new vandalism offence?
3. Guar mounts: buy from herders, quest reward, or both? Pack-guar cargo in the first mount slice?
4. Ride-along travel for striders and boats on by default in the modern preset, or opt-in?
5. Show a "Sit" prompt on furniture statics (vanilla has no tooltip for statics)?

Answers (DECISIONS 2026-11-11, 2026-11-25): (1) everything breakable breaks, pottery included; doors are bashed
open, never destroyed. (2) A new vandalism offence. (3) Open.
(4) On in the modern preset, fade in Classic. (5) Yes. Mount first slice: climb on, then drive (IN10).
