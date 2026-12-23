# Interaction: what a use does, as data (`sf.interact.outcome`, IN49)

Part of [interaction.md](interaction.md); extends [interaction-data.md](interaction-data.md) (IN48). IN48 lets a file add a
verb to any object, but such a verb does nothing unless a script answers it. This spec gives a data verb its effect, so
that one more use on one more kind of object is a record and nothing else. (Design decided by the agents, owner to
confirm.)

## Today (code read 2026-12-22)

| Kind of object | What the player can do with it | Missing |
|---|---|---|
| Door, container | open, close, bash, pick, disarm | the reason of a refusal reaches the log only (`mw_interaction_bevy/src/report.rs`) |
| Lamp, candle, fire | snuff, relight, take, saved (IN19) | |
| Seat, bed, counter, lean spot | sit, lie, lean, sleep | |
| Loose item | take, read, carry, throw | |
| Crate, barrel, urn, sack | break, spill (IN1, IN38) | |
| Furniture | only an NPC moves it (IN6b) | the player |
| Activator | its script | everything without a script is inert |
| Lever, ladder, workstation | nothing: slot kinds are data only (`def.rs`) | the behaviour |
| Well, bell, instrument, basin | nothing | the behaviour |
| Any object's states (`ObjectStates`) | blobs written by the shell, read by no game | the game's save |

## Reuse check (CONTRIBUTING rule 0)

| Step | Finding | Verdict |
|---|---|---|
| Our pipeline | `sf_records` record files, the bindings' matching and `Vocabulary` validation (`sf_interaction/src/data.rs`, IN48), states with a time to live and their save blob (`states.rs`, IN17a, IN39d), the noise inbox (`noise.rs`, IN18b), the gates and refusal reasons (`sf_interaction_bevy/src/activate.rs`). | **Used**: an outcome is one more record kind over them; the matching is shared (`MatchIndex`), not copied. |
| World rules (`sf.interact.rule`) | A cause's tags on a material and states give states, damage, noise (`rules.rs`). No verb, no user, no refusal, first match in record order. | Not used: a use needs a user, a refusal with a text and the bindings' "most specific wins". Both write the same state table. |
| Ours | The record, its validation, the gate and the message to the host. | Built here. |

## Industry comparison

| Engine | Their way (source opened 2026-12-22) | Ours |
|---|---|---|
| OpenMW | Lua handlers per object, then per record type; one returning false skips the rest and the standard action (`files/data/scripts/omw/activationhandlers.lua`, master). | Record before group, as there; scripts still go first and can suppress it all; but an outcome is data and **adds** to the engine's own action. |
| Source | An output names a target, its input, a parameter, a delay and how often it fires (`game/server/entityoutput.h`, source-sdk-2013). | The same shape for links (`sf.interact.link`, IN34); "once" and cooldowns are states here, so they are saved and hide the verb. |

## Model

A record kind `sf.interact.outcome`, read by the shell's default step (after scripts and gates, on `UseApproved`):

| Field | Meaning |
|---|---|
| `verb` | the verb it answers |
| `match` | optional, as `sf.interact.bind` (`record`, `model`, `prefix`, `class`); none = every object whose def has the verb; an object without a def has no verbs, so no outcome |
| `def` | instead of `match`: the objects an `sf.interact.def` layer applies to. The most specific wins: record > def > model > longest prefix > class > every |
| `needs` | list of `(tags, say)`: checked in the gate step over the object's state and user tags; the first that fails refuses the use with its reason `say`. `requires` on the verb still hides it instead |
| `adds`, `removes` | object states: a name with a time to live or until removed. States already feed `requires`, so toggles, cooldowns and "is empty now" need no other word |
| `say`, `sound`, `clip`, `effect` | text key, sound, a short gesture, particles: names the host resolves |
| `noise` | `(reach_m, kind, reveals_maker)` others hear, through the existing noise path |
| `gives`, `takes`, `stats` | item and amount, stat and amount: names the host resolves |
| `opens` | a screen of the host's (a station's menu) |
| `held` | the use goes on (an instrument played) until one of its `adds` goes, or the user does what `until` says: `Move`, `Jump`, `Hit`, all three when not given. Needs a state in `adds` |

States and links are the framework's; everything else goes out as one message `OutcomeRequested` that the host carries out.
A name the host does not know is a logged data issue, never a crash. Every outcome must have something to notice: an
outcome with none of `say`, `sound`, `clip`, `effect`, `adds`, `removes`, `opens` is a data issue.

`sf.interact.link`: `from` and `to` objects by name (a level object's name, or a placement), and which verb runs on `to`
when `from` runs which verb. The target's verb passes the same gates as a script's `Activate` and never runs scripts again.
A chain of links ends after a tunable number of steps.

## Slices

| Row | Deliverable |
|---|---|
| IN49a | records, compile and validation, gate, states, `OutcomeRequested`; made-up content in tests |
| IN49b | the game's host: states saved, refusals and `say` shown, sound, gesture, items and stats; a test level `touch-lab` |
| IN34 | links: levers, buttons, switches acting on doors, lights and any verb |
| IN42 (player part) | stations through `opens`, water, bells and instruments as records |

**As built (IN49a, 2026-12-22).** Core `sf_interaction::outcome`, shell `sf_interaction_bevy::outcome`.
- **Adding a state declares it**: `Vocabulary::add_records` makes every `adds` name a known tag, so a verb's `requires`
  can name it and a typo there is an issue. `adds` is a map, `{ "ringing": Secs(4.0), "marked": UntilRemoved }`, so a mod
  patches one state. `lit`, `door.open`, `burning`, `charred` and the host's `Vocabulary::owned` tags can be tested, never set.
- **Bad entries**: skipped with one issue; a bad `verb`, `match`, `def`, need, `takes`, `adds` or `removes` drops the
  whole record, because without what bounds it an outcome gives for nothing or without end.
- **Which object**: a placement's facts are those its hook last gave `InteractionData::resolve` for that base record. An
  object that never went through it matches by record, prefix and "every" only.
- **Order**: gate in `ActivationSystems::Gates`; apply in `Update` before the shell's own defaults, on approval, not on
  their success. `requires` and needs are read again there: a second use in the same frame, or a script's use of a verb
  not offered now, does nothing, silently. Expiry, save blob and unload are the rules' and `states.rs`'s, unchanged; a
  re-insert keeps the states.
- **Refusal text**: `InteractionData::reason_text(reason)`; `None` for another gate's reason.
- **For IN49b**: the host fills `Vocabulary::owned` with its lock tags, orders its lock gate before
  `OutcomeSystems::Gate`, and checks the names in `HostEffects` (the framework cannot).

**As built (IN49b, first part, 2026-12-22).** The game's host, for the player only: `mw_rpg_bevy::use_outcome` and
`mw_interaction_bevy::object_states`.
- **Done**: `takes` refused before the use when the bag lacks them, then `takes`, `gives`, `stats` (pools), `say` as a
  toast, `sound` at the object (anyone's use); each refusal's text; states saved to the overlay and restored once per stay; lock
  and user tags in `Vocabulary::owned`; the lock gate before `OutcomeSystems::Gate`.
- `opens`: "As built (screens)" below. `effect` and `clip`: "As built (gesture)" below.
- **Test level `touch-lab`**: nine objects (four of them IN34's), all of it in `bevyrrowind/base/records/touch.ron`; headless from the key press to the
  exchange (`mw_exterior_bevy` `level::touch_lab_tests`). A price the player cannot pay has no text of its own in the record:
  the game's general one is told.
- A timed state saved and loaded has the time left at its last change, not at the unload: the unload's blob is not
  written, because a discarded world unloads too.
- A script's use passes the gates like a hand's (needs, price); one without a verb counts as the verb its default runs
  (`meant_verb`: a door's toggle, a light's, else the best offered).
- The lock gate refuses only the verbs that open; any other data verb runs on a locked object unless a need names the
  lock's tag.

**As built (gesture, 2026-12-23).** `effect` is an `FxRequest` at the object, whoever used it. For the player,
`mw_rpg_bevy::use_outcome` asks for a gesture and `mw_player_bevy::use_gesture` shows it.
- **Which**: `clip` is a slot of `animation/sources.ron`, played in the graph's `upper` slot below every other move; without one,
  or if the body lacks it (logged once), the free hand reaches: right with the weapon away, left with it drawn, none if that hand
  holds a torch, a shield or a two-hander. Not in a direction the arm cannot go.
- **Where**: the point of the object the eye rests on at the use (`Focus::at`), else its pivot; within the arm.
- **Only what the player's hand used**: `OutcomeRequested::by_hand`; a link's or a script's use shows none. So an object whose
  script answers the press and activates it itself shows none either.
- **Tunables** `mw.use_gesture.*` (times, share of the arm, angles, blends; all guesses) with the switch `enabled`, on.
- Not built: fingers and palm of the reach, a hand that stays on a lever as it moves, characters.

**As built (screens, 2026-12-23).** `opens` names a screen of the host's. (decided by the agents, owner to confirm)
- **Who**: only a use by the player's own hand (`by_hand`): `mw_rpg_bevy::use_outcome` writes one `UseScreenAsked { player, screen, target }`.
  A link's, a script's and anyone else's use opens nothing.
- **Names**: each screen's own file says its name (`use_outcome::add_screen`) and turns the message into its own: `rest` (`rest.rs`, as a
  bed: sleep is offered where the place forbids it) and `alchemy` (`alchemy.rs`). An unknown name is one logged issue per record.
- **The screen's rules stay**: brewing still needs a mortar in the bag, `alchemy.enabled` (off) and no fight; a refusal is a toast. Whether
  a station brings its own tools is open (owner).
- **Shown in `touch-lab`**: a mat and a brewing table; only records.

**As built (held, 2026-12-23).** A use that goes on until stopped. (decided by the agents, owner to confirm)
- **Record**: `verb: "play_on", adds: { "played": UntilRemoved }, held: (until: [Move, Jump, Hit])`. The state says that it goes on:
  "Stop" is an ordinary second verb that `requires` it and `removes` it; a `Secs` state is a longest time. `held` without
  `adds` drops the record.
- **Shell** (`sf_interaction_bevy::held`): `HeldUses`, one per actor and per target (a new one ends the old). Between the choice of
  a tick's move and the move it ends when a state is gone, the object is unloaded, the user is gone or down, or by `until` (a hit:
  any forced move, as for a ladder). Its states always go with it; `HeldUseEnded` says why, once.
- **The stick** counts only once it was at rest since the start (`CharacterParams::deadzone`). Until then the user is held still:
  pressed while walking up, the use would else end at once, or the player would walk away playing.
- **Never saved**: `ObjectStates::add_unsaved`; `rest_bytes`, the blob and its change signature leave such a state out. A plain
  `add` of the same state makes it saved. A state that was there before the use, saved, stays so in a save made meanwhile.
- **Host**: `OutcomeRequested::held` is a `HoldId`; what shows the use asks `HeldUses` for it each frame, so leaving the world ends it
  too (no message then). `sound` is a loop at the object that fades out (`mw_rpg_bevy::use_loop`); the gesture's clip loops, or the
  hand stays (`mw_player_bevy::use_gesture`), and starts again after what had to interrupt it.
- **Shown in `touch-lab`**: a drumble; only records. Stand-in: its sound (an item sound). No clip of an instrument is known.
- Not built: characters who play, others who listen (its `noise` is made once, at the start), a camera or body pose of its own.

**As built (IN34, core and shell, 2026-12-22).** Core `sf_interaction::link`, shell `sf_interaction_bevy::link`.
- **Record**: `define(kind: "sf.interact.link", id: "mill_gate", value: (from: "level:mill/crank", to: ["level:mill/gate"],
  runs: { "pull": "open", "push_back": "close" }))`. The lever is an ordinary object: its position is a state its own outcome
  sets (`adds: { "thrown": UntilRemoved }`; a button `Secs(1.0)`), so `SlotKind::Lever` stays unused.
  (decided by the agents, owner to confirm)
- **Names** are the host's: `LinkNames`. A link whose source is not known here is silent (it belongs to another place), an
  unknown target or a target without the verb is one `LinkReport`.
- **A use that counted** (`outcome`'s apply: offered, no need unmet) is passed on as a `ScriptActivate` by the same actor, so
  gates run and scripts do not; a lock refuses as for a hand and the lever stays thrown. A verb the target does not offer
  now (a gate already open) is silent. `requires` of the target reads its states and the tags of the actor's `InteractionUser`.
- **Chains** end at a link passed already or after `interact.link.max_steps` (8, 1-32, Guess) links, one report per data rebuild.
- **Absent target**: per link the last verb waits. `LinkPended` asks the host to save it (`PendingLinks`, overlay owner `link`,
  on the target), `LinkPendingRest` on the target's insert gives it back, `LinkSettled` clears it.
- **A target that never answers** (2026-12-22): one that is loaded (`ScriptPlacements`) and still has no def 2 ticks later is
  `NoUses`, one that comes back without the verb `NoVerb`: one report each, and its waiting use is settled. A `ref:` name whose
  file is not loaded, or whose number no loaded cell has, is no name (`links::check_refs`, at each data rebuild):
  `UnknownTarget` or `UnknownSource`, nothing waits. Left: a use saved for a target that a changed mod later loads without a
  def stays in the save (nothing reads it).
- **The game's part** (2026-12-22): `mw_interaction_bevy::links` saves the waiting uses (owner `link`, class `State`), hands them
  back on each insert, warns each `LinkReport` and knows `ref:<content file>#<index>`; a level adds `level:<level>/<name>` for its
  hook objects and named `placed` records (`mw_exterior_bevy` `level/link_names.rs`).
- **A level's gate**: `level::spawn` gives an object whose def has a door slot a kinematic body in `DoorBodies` and a
  `DoorPivot`. Its rest is saved as any door's (`door::save_rest`) and restored on its first insert (`object_states`). A def that
  gets its door slot in a live reload swings after the next start.
- **Shown in `touch-lab`**: a lever and its gate, a button and the bell, a stuck lever that says why; only records.
- **Leaving a world** (2026-12-22): "Main menu" unloads nothing object by object, so `forget_world` (shell, then the adapter's own
  tables, called by `teardown.rs`) drops every table and unread message at once; a level's objects are indexed anew with the next
  world. A save loaded in place: `forget_restored` stops saving what still stands, the cells and the level's objects
  (`sf_level_bevy::points::reload`) go out and in again, and the unload's blob says so (`ObjectStatesChanged::unload`).
- Not built: a delay, `WorldChange` `Switched`; no link in the real game's data yet.

**As built (motion, 2026-12-23).** A used object moves with its states. Core `sf_interaction::motion`, shell
`sf_interaction_bevy::motion` (`physics`). (decided by the agents, owner to confirm)
- **Data**: `motions` of an `sf.interact.def`, by name: `"tilt": Some((while: (all: ["thrown"]), turn: Some((axis: (1.0, 0.0, 0.0),
  degrees: 40.0)), about: (0.0, 0.0, 0.0), in_s: Some(0.3)))`; also `move: Some((x, y, z))` and `swing: Some((axis, degrees, hz,
  fade_s))`. A field, not a record kind: bindings, layers and patches of the def apply as they are. One bad motion is one issue.
- **At once** when the object enters the index or its saved state is put back, and after a data rebuild; a swing found so is still.
- **The body** stays while the object moves, then is put where it stands, once no character is in the way. It pushes and carries
  nothing; what must do that is a door slot.
- **Host**: one `Movers` entry per object (drawn entity, its rest, its body). `level::spawn` gives each hook object without a door slot one.
- **Tunables**: `interact.motion.enabled` (on; no record of the real game has motions), `interact.motion.move_s` (0.35 s, Guess).
- **Both ways**: `touch/gate_lever` links the gate back to its lever; the chain ends at a verb no longer offered.
- **Placements of the world** (statics, activators, containers whose record has `motions`; `FurnitureHook`, `mw_interaction_bevy/src/index.rs`):
  visuals under a `MotionPivot`, `Mover::streamed` while resident, the body found once the streaming queue made it; pivot, entry and
  body in any order. Near but not resident it is drawn as its saved object states have it (`motion::stands`), so nothing jumps; a state
  another owner keeps (`lit`, `door.open`) is only known on entry. Metres are the model's: a placement twice the size moves twice as far.
  Not these: items and movable furniture (their body moves them), a def with a door slot, the door and light classes.
- **Bake**: such a static is an entity (`mw_bake` `scene.rs`, reason `Animated`), and it and such an activator stay out of the near
  precombine (`far.rs` `moving_objects`, layers added by `adds: true` included). The set is in both fingerprints only when it is not
  empty, so no `RULES_VERSION` moved and content without motions is not baked again; the first record with motions re-bakes both once.
- **No object of the real game has `motions` yet**: ids and models need an install to check. Seen by tests on made-up records only.
- **Live reload**: motions added to a placement that is already loaded have no pivot, and nothing of it moves, until its cell reloads,
  and until a re-bake where the last one merged it.
- **Compared** (opened 2026-12-23): Source `func_button` moves between two poses at a speed and returns after `m_flWait`, or stays at -1
  (`game/server/buttons.cpp`, source-sdk-2013): the same two poses, the wait is the state's time here. OpenMW plays a clip of the model
  by a script's `PlayGroup` (`mwscript/animationextensions.cpp`): needs a clip per model. Godot moves such bodies with an
  `AnimatableBody3D` that pushes (`doc/classes/AnimatableBody3D.xml`): here only doors do.
