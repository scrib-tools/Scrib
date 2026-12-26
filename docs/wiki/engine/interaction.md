# Interaction (smart objects)

## What it does

Furniture, doors, beds and the census classes are smart objects: each carries a def (slots, verbs, entrances),
its slots go in a point index while resident, users claim slots through one host table, and every use (player
input, NPC, script) takes one activation path. Built today: seats (approach then sit), swing doors, focus and
prompts, the rest hook, snuff / relight of fire lights (core, shell and the game's light hook), the destruction
core's maths (no shell yet), carry with object use in third person (IN35). World rules are spec only.

## How it works

Three layers: the Bevy-free core `sf_interaction`, the shell `sf_interaction_bevy` (resources, messages,
systems), the Morrowind adapter `mw_interaction` (defs from records and meshes) plus the game wiring
`mw_interaction_bevy`.

- **Defs.** `InteractableDef` (`superfargoth/crates/sf_interaction/src/def.rs:69`) holds `SlotDef`s
  (`def.rs:97`, kind `SlotKind` `def.rs:142`: pose, door, lever, ..., and `Surface`, a put-down point for carried
  props that is claimed, never used) and `VerbDef`s (`def.rs:133`).
  The bake builds them once: `mw_bake::interact::interact_defs` (`bevyrrowind/crates/mw_bake/src/interact.rs:131`,
  product `mw.interact.defs`, `VERSION` 3 at `interact.rs:188`) classifies census furniture by id and model
  (`mw_interaction/src/furniture.rs:54`), measures its mesh (`measure.rs:79`) and calls `def_for`
  (`defs.rs:229`); census containers and activators get a slotless class verb (`class_verb`, `defs.rs:264`),
  static beds a slotless `sleep` (`bed_verb`, `defs.rs:279`). Swing doors get `door_def` at spawn
  (`defs.rs:296`). The game reads the product once at startup (`mw_interaction_bevy/src/lib.rs:93`).
- **Index.** A placement-spawner hook (`mw_interaction_bevy/src/index.rs:110`) writes `IndexChange::Insert` when
  a placement with a def enters R0 and `Remove` when it leaves. The shell keeps `InteractionIndex`, a
  `PointIndex<Entity>` (`sf_interaction_bevy/src/lib.rs:218`; core `sf_interaction/src/index.rs:122`, grid
  buckets); `find_slots` (`index.rs:233`) returns slots in radius by `advert x falloff`, ties by `SlotRef`.
- **Defs from data (IN48).** Mod record files (`sf.interact.def` / `.bind` / `.verb`) overlay the code defs:
  `sf_interaction::data` compiles and overlays, the shell's `InteractionData` (`sf_interaction_bevy/src/data.rs`)
  resolves per record (cached) or per placement (`resolve_fresh`). The game's furniture, door and light hooks pick
  through it (`mw_interaction_bevy/src/data.rs:68`; furniture `index.rs:143`: the breakables table still wins on
  material and destructible); sit off disables a data def's `Pose` slots, snuff off its `Light` slots and `relight`.
  Every R0 placement of the furniture classes is resident, so a dev reload reaches loaded cells: on
  `InteractionDataChanged` each hook re-resolves (`data.rs:179`), sends nothing for an unchanged def, a plain
  `Insert` when the old slot keys are a prefix of the new, else `Remove { SlotDisabled }` + `Insert` + the saved
  rest (`data.rs:139`). The host rebuilds at load and on `LiveRecords` change (`mw_exterior_bevy/src/exterior.rs`).
  The vocabulary is the pack's (`mw_interaction/src/data.rs`: offered rows' verbs and prompts, code tags, materials,
  families) plus `sf.interact.verb` records (builtin `bevyrrowind/base/records/interaction.ron`: `search`, `pickpocket`,
  `browse`, `pass`); prompt words come from `input.rs` `verb_label` (a data label, else the row's prompt).
  Example mod: `mw_mods/data/examples/interact_example.ron` (not loaded). Over the real install (`tests_reach.rs`,
  IN48e/f): the example validates with zero issues, and a temp mod file gives a Tradehouse static "Read" through a
  dev rebuild, deleted -> gone.
- **What a use does, from data (IN49a).** An `sf.interact.outcome` record (`sf_interaction/src/outcome.rs`) answers a verb on
  the objects it matches: `needs` refuse the use in the gates (text key: `InteractionData::reason_text`), else its states
  go through `InteractionObjectStates` and the tag mirror (so `requires` and the save blob see them), its noise through
  `NoiseInbox`, and one `OutcomeRequested` hands the names (text, sound, clip, items, stats, screen) to the host. A verb's
  own default still runs. A use without a verb (a script's `Activate`) counts as what its default runs (`meant_verb`). A bad
  need, price or change of state drops the whole record. The game (IN49b, first part) does items, pools and text for the player, the sound at the object for anyone (`mw_rpg_bevy/src/use_outcome.rs`), and saves the states (`mw_interaction_bevy/src/object_states.rs`); the effect at the object; the player's own use shows its clip or a reach of the free hand (`mw_player_bevy/src/use_gesture.rs`, `mw.use_gesture.*`); `opens` names a screen: for the player's own hand it is one `UseScreenAsked`, read in the screen's own file (`rest.rs` "rest", `alchemy.rs` "alchemy"; one more: `use_outcome::add_screen` there), an unknown name is logged once. Test level `touch-lab` (`base/records/touch.ron`; `mw_exterior_bevy` `level/touch_lab_tests.rs`). Spec: `interaction-outcomes.md`.
- **A use that goes on (`held`).** An outcome with `held: (until: [Move, Jump, Hit])` stays in `HeldUses` (`sf_interaction_bevy/src/held.rs`, ids `HoldId`) until a state it added is
  gone ("Stop" is a verb that removes it), the object or user is gone, the user is down, or `until`; its states go with it and are never saved (`ObjectStates::add_unsaved`). A stick still pushed at
  the start counts only after it was at rest. The sound is a loop (`mw_rpg_bevy/src/use_loop.rs`), the clip or hand stays (`use_gesture.rs`); both read `HeldUses`, not `HeldUseEnded`. Shown in `touch-lab`: the drumble.
- **Ladders (IN43).** A `Ladder` slot's use claims it and puts the body on its chain (`sf_interaction_bevy/src/ladder.rs`, core `sf_interaction/src/ladder.rs`): the stick
  along the view climbs, a push past an end steps off, a jump or a hit lets go. The body is `Carried` (`sf_action_bevy/src/lib.rs`); a save stands it at `Carried::rest`. The player's
  refusals: `mw_interaction_bevy/src/ladder.rs`. The body climbs by the metres (`mw_player_bevy/src/ladder_climb.rs`, clip family from the slot's `clips`), the weapon goes away (`combat.rs` `PutAway`), a dead climber lets go (`LetGoOfLadder`). No hands on rungs, no characters yet. Shown in `touch-lab`. Spec: `interaction-ladders.md`.
- **Levers, buttons, switches (IN34).** An `sf.interact.link` record (`sf_interaction/src/link.rs`: `from`, `to`, `runs: { "pull": "open" }`) runs a verb on other
  objects when a use of its source counted (`sf_interaction_bevy/src/link.rs`, after the outcomes): a `ScriptActivate` by the same actor, so the target's gates run and its scripts
  do not; a verb the target does not offer now is silent. The lever's position is a state of its own outcome. Names are the host's (`LinkNames`). Loops and chains over
  `interact.link.max_steps` end with one report; an absent target owes each link's last verb (`PendingLinks`); a loaded one without a def or the verb is reported once and owes nothing.
  The game (`mw_interaction_bevy/src/links.rs`) keeps those in the overlay (owner `link`) and names references `ref:<content file>#<index>` (one no loaded cell has is reported, not named); a level names its objects `level:<level>/<name>` (`mw_exterior_bevy/src/level/link_names.rs`).
  A level object whose def has a door slot swings: kinematic body in `DoorBodies` and a `DoorPivot` from `sf_level_bevy::place`, its rest saved by `door::save_rest`, restored in `object_states.rs`. Shown in `touch-lab`: lever and gate, button and bell, a stuck lever.
- **A used object moves.** `motions` of an `sf.interact.def` (`sf_interaction/src/motion.rs`: `while` tags, `move`, `turn`, `swing`) pose
  what is drawn, then its body (`sf_interaction_bevy/src/motion.rs`, `Movers` filled by the host): level objects (`sf_level_bevy/src/place.rs`) and
  streamed statics, activators and containers (`mw_interaction_bevy/src/index.rs` `by_motions`: visuals under a `MotionPivot`,
  `Mover::streamed` while in R0; posed from the saved states outside it). Baked meshes leave them out (`mw_bake/src/far.rs`
  `moving_objects`, also `scene.rs`). No real object has `motions` yet. Spec `interaction-outcomes.md` "As built (motion)".
- **Errand spots.** `pick_spot` (`sf_interaction/src/spot.rs`, IN46b) answers "where does this carried prop go"
  for both AI tiers: the nearest slot in radius passing the errand's filter (`spot_candidates`: distance, then
  `SlotRef`), skipping moving or hand-held props, other users' claims and slots a resting prop covers
  (`interact.place.clearance_m`); none: the first clear point of a golden-angle floor spiral the caller projects
  (`interact.place.spread_m`, `floor_tries`), else the anchor. Pure and order-independent; the AI claims the result.
- **Destruction core.** `apply_damage` (`sf_interaction/src/destroy.rs`, IN1a): health floors at 0; each stage whose
  `at` the health fraction reaches is crossed once, in def order, several per hit; `overkill` (damage past zero over
  full health) feeds the adapter's spill curve. `debris_lod` (`interact.debris.lod_m`), `BreakQueue` (at most
  `interact.debris.breaks_per_tick` per tick, the rest next tick) and the `destruct` rest state (stage + health).
- **At rest.** Groups with nothing to do do not start: the readers of `UseApproved` (`UseReaders`), seats (`SeatedRun`), held uses
  (`HoldsRun`), rules (`any_cause`), impacts (`any_impact`), furniture (`any_ask`, `any_moved`). A new reader of `UseApproved` whose only
  work is that message joins `UseReaders`; one that also clears something each frame (`outcome::apply`) does not. `fire::step` runs but
  leaves before its walk over the flammable objects while no object has a state, `Fire::is_cold` and nothing gets wet.
- **Destruction shell.** `Destructibles` (`sf_interaction_bevy/src/destroy.rs`, IN1b) registers defs with a
  `destructible` from `IndexChange`; `DestroySystems::Damage` (after Apply) sorts the tick's `PropDamage` by a total
  key, scales by `DestructionRules` (kind x material), applies health at once (one `DestructChanged` per object per
  tick) and queues each crossed stage; `Release` sends at most `breaks_per_tick` `Destroyed` (hit tick, `break_seed`)
  and `Remove { OwnerDestroyed }` for a removing stage of a resident object (claims end next tick). `DestructRest`
  restores clamped, no event. Drops: gone, factor <= 0, non-script kinds on `ignore_external`.
- **What breaks** is records (`mw_interaction/src/break_class.rs`, `base/records/breakables.ron`): classes with material, health, pieces
  (a box's planks, or `round`: staves, ends and hoops, `mw_interaction/src/round.rs`) and name rules, single objects, what stays whole; the bake asks the same ones. A dev reload indexes what stands again (`breakable.rs` `rebuild`).
- **Game breakables.** `mw_interaction_bevy/src/breakable.rs` (IN38b1): `BreakablesTable` (CONT + MISC + STAT records,
  `classify`: a `CONT` by its model's file stem (`contain_crate*`, ...; BG-42), script facts: own script with an
  `OnActivate`-like block, or named by any script/dialogue token other than as a `->Disable` target, refuses; STAT urns and pots listed since IN38c2, their ids made live by the host as `mw_scripts_bevy::LiveStatics`:
  they join `ActivePlacements` and an entity-drawn one spawns under a `LiveRoot`; a removing break runs `remove_live`
  then `Streaming::hide_covered`, `mw_rpg_bevy` `breakable.rs`); the index hook (`index.rs`, now also on `Dynamic`) attaches
  `destructible_def` + material to the furniture def or a slotless def (kept indexed with sitting off), then sends
  `DestructRest` from overlay owner `destruct`; `DestructionRules` = `damage_rules(BreakSettings)` live; standing
  `DestructChanged` saved to the overlay (a removing state writes none). Dev build: `Delete` breaks the focus.
- **Blows (C14).** `sf_combat_bevy/src/swing_path.rs` tells every open blade row's way (`BladeSwept`); `mw_rpg_bevy/src/prop_blows.rs`
  makes it a `Blow` (weapon record's damage, else fists, each by Strength and the skill; culprit = `InteractionUser`, else the `CombatSheet`'s owner);
  `sf_interaction_bevy/src/blow.rs` casts it, also down to what stands low before the fighter (`interact.blow.low_m`), and writes one
  `PropDamage` per blow and object plus `BlowLanded`. It goes through the registered objects once per blow, for those near it. An arrow or a throw is one `Flight` blow along its way
  (`prop_blows.rs` `flights`: kind `arrow`, the shot's own damage; it breaks a light pot and flies on). End to end: `mw_rpg_bevy/src/prop_attack_tests.rs`. In the touch lab (IN-BREAK): `mw_exterior_bevy/src/level/touch_lab_tests/breaks.rs`; only a level's `placed` records break, its greybox objects are no placements.
- **What a blow looks and sounds like (C14).** Two readers of `BlowLanded`, each the record named by the object's material tag, else `default`:
  `mw_player_bevy/src/surface_fx.rs` (`sf.fx.surface`, `fx.hits.enabled`) and `mw_audio_bevy/src/impacts.rs` `blows` (`sf.audio.impact` as a hit of
  `audio.impact.blow_ns`, `audio.impact.enabled`, off by default). The same whether it breaks or stands. A fixed crate is a wall to the swing too: a
  `SwingMetWorld` on the body of an object struck in the last 30 ticks shows nothing. One more material: a record in each file.
- **Whose the loot is (C14).** `breakable.rs` tells every spilled piece (`CameOut`; not what a player put in, by item as `PutIn` knows it) and what stays
  of a broken stack; `mw_crime_bevy` `pass_on` gives each the container's ownership as its own `ObjectLaw` (`ObjectLaws::pass_on`), saved in `sf/crime`,
  so taking it is a theft. `LooseItem::owned` still has no reader.
- **Breaking out.** `mw_rpg_bevy/src/breakable.rs` (IN38b2) on each removing `Destroyed` after `Release`:
  `remove_broken` -> `ActivePlacements::remove_live` (`mw_scripts_bevy/src/lib.rs`: hooks, overlay removal, the
  container's `LiveRoot` visuals; containers are live there since IN38b2) plus an item's `ItemPivot`, or overlay
  only for an unloaded cell. **Spill** (IN38b3c): a `SpillContents` stage lands the container's store (seeded if
  never opened, taken out of `RpgState::inventories`) as one spawned overlay placement per kept stack: loss and
  weapon/armour wear from the overkill (`mw_interaction` `breakable.rs` `spill_draw`/`kept_count`/`health_loss`,
  `break_spill_*` tunables, gold whole), scattered in the footprint, `physics` blob awake (falls, settles), `mw.loose`
  blob (count, owned, condition, charge, the stack's other properties such as a gem's soul: `LooseItem`, v1-v3) the take reads; live via `Streaming::spawn_when_ready`, unloaded via the overlay.
  **Kept** (`missed`): what players put in (`RpgState::put_in`, noted by `move_stack`, saved as `mw/put_in`), what scripts, a dialogue
  line's item condition or its own script name (`mw_interaction_bevy` `is_named`), records made in play and stacks with a property of
  their own lose no piece and get no reset stamp; only condition wears. Money found in there stays ordinary loot.
  **Told**: `Broke` (culprit, what is gone for good) once per break somebody did; `mw_crime_bevy` `forward_breaks` values it,
  `sf_crime_bevy` `file_broken` files one vandalism if a player broke what was someone's. Not while somebody fights that player (decided by the agents, owner to confirm).
  An unmoved container whose cell left R0 before the release keeps its store (no transform known). No loot yet; debris
  bodies are framework-only (IN1c, below), the game fills no `DebrisSets` yet.
- **Reset (IN15a/b).** Overlay changes carry a `ResetClass` + `born_ms` stamp (`sf_world/src/overlay.rs`); the world's
  `OverlayReset` (`sf_world_bevy/src/reset.rs`: game ms, `ResetRules` from `world.reset.<class>.{settled,wild}_h`
  (`sf_world/src/reset.rs`, 0 = never), `PlaceKindOf` hook, unset = wild) makes every cell's `Unloaded` -> first load
  `reconcile` before `apply` in the fetch task (`stream.rs` `start_fetch`), so a save load (`reload_resident`) or a
  return undoes expired changes out of view. `mw_interaction_bevy/src/reset.rs` keeps it on `GameClock` and binds the
  tunables; stamps: break removal `Broken`, spilled stacks `Ephemeral` unless kept (`mw_rpg_bevy` `breakable.rs`), damage stage
  `Broken`, door and light state `State`, physics moves `Broken` (or the class already there) born at the first move
  the 4 Hz coverage scan saw (`sf_physics_bevy/src/stream.rs` `write_moved`, IN15c2). Unstamped changes (takes, carry)
  never reset. Then `trim` (IN15c1) resets the cell's excess over `world.reset.cell_cap` (256) resettable deltas, junk
  first, then the oldest. Saves are at rest (`persist_moved_items`): a moving item is saved on what is below it
  (`PhysicsWorld::rest_below`), every awake `physics` blob loses its velocities; a stream-out keeps them. A moved
  item whose body is in another loaded cell than the one listing it (carried, thrown, rolled) is re-homed there at
  4 Hz (`stream.rs` `rehome_items` -> `Streaming::rehome`, IN15c3), so its old cell's unload never takes it from
  the holder's hands; a save puts a held prop on the ground under the hand (the grip is not saved).
- **Claims.** `Claims` (`sf_interaction/src/claims.rs:225`): priority with preemption of Reserved claims only,
  queue tickets, leases, exclusion groups, one body hold per user plus hand claims, typed `Refusal`
  (`claims.rs:114`), invalidation reasons. Requests are applied as one sorted batch per tick
  (`apply_batch`, `claims.rs:601`) in `InteractionSystems::Apply` (`FixedUpdate`, `lib.rs:412`); results go out
  as `ClaimAnswered` / `ClaimChanged`.
- **Focus and verbs.** What a player aims at is the engine's (`sf_interaction_bevy/src/aim.rs`, BG-418): `by_eye`, the first
  hit on the camera's line, for a crosshair; `by_facing`, a score from where the body stands, without one (the sample). The
  game turns `by_eye`'s hit (from the camera's line, past the player's own depth:
  who stands behind them is skipped, BG-405) into one `FocusCandidates` per fixed tick
  (`mw_interaction_bevy/src/input.rs:106`). `InteractionSystems::Focus` (`sf_interaction_bevy/src/focus.rs:212`)
  keeps each player's `FocusState` with a `FocusStabilizer` (`sf_interaction/src/verbs.rs:65`: switch margin +
  dwell, frozen while interact is held or the list is open). Offered verbs come from `offered_verbs`
  (`sf_interaction_bevy/src/activate.rs:216`, `rank_verbs` in `verbs.rs:32`, which skips `Surface` slots), the same check validation uses,
  so the prompt never offers a refused use. Contextual actions (IN47a-b, `interaction-actions.md`): `prompt_slots`
  (`sf_interaction/src/prompt.rs`) puts the primary on interact, the secondary (a commit verb first, per-verb
  `CommitRules`, owned via `FocusState::owned`; else the next other verb, never the primary's again, IN47f) on its own key; the focus holds one choice per verb
  (`distinct_verbs`, IN47g: a bench's seats are one Sit row, its first free seat); the host's `InteractInput` runs a `GestureMachine`
  (`gesture.rs`: tap on release, hold list, commit hold, toggle modes) into `FocusState::gesture_command`. Game keys
  (IN47c, `mw_controls_bevy`): Use `E`/West, Use Secondary `Q`/DPadRight (lock-on left `Q`), the list's own
  `interact_list` context (wheel, arrows, DPadDown/Up, Escape/East; mouse motion and the right stick move a cursor
  over the rows, IN47h, `interact.focus.point_*`) live only while `InteractListOpen`, published per
  frame as `sf_player_bevy::InteractButtons` (`superfargoth/crates/sf_player_bevy/src/interact.rs`, shared with the sample). The game's input (IN47c2, `mw_interaction_bevy/src/input.rs`)
  latches them before the fixed loop and sends one `InteractInput` per tick (paused: idle keys + Back); the gesture's
  command replaces the old E press latch (`--activate` still uses `UsePresses`); Take is held on owned targets
  (`commit_rules`: every verb whose class row takes; a book's Read takes nothing, so it is a tap).
  **Owned** = taking it would be an offence for this player: `TakeOffences`, which a crime system writes in `FocusOwnedSystems`
  (inside `Focus`, before the focus step, so the first tick already knows; `sf_crime_bevy` `judge_focus`); without that resource,
  a bare owner in `ChangeOwners`. The prompt says it only of things that can be taken and of containers (`ContainerRecords`), as
  `hud-use-<verb>-owned` ("Steal", "Open owned") in the theme's `--mw-owned`. The HUD prompt (IN47d) shows `E <primary> <name>  Q <secondary>` with a fill ring while the secondary commits,
  the open hold list's rows (highlight none at first) and `lit` / `owned` state classes; `input.rs` `prompt` fills
  `FocusTarget::extras` from `FocusState`, an owned target's primary is its first verb needing no commit (owned candle:
  E Snuff, Q hold Take; owned def-less item: E Carry, Q hold Take). The prompt text comes from the adapter's rows
  (`mw_interaction/src/activation.rs:218` `ROWS`; `input.rs:75`).
  **Dead bodies (2026-12-20):** a dead NPC or creature offers Search: the container window on its store, seeded from its
  record as its look (`mw_actors::body`, `mw_rpg_bevy/src/body_loot.rs`), takes free of crime, worn gear leaves the body
  and a weapon or shield taken leaves its hand, a creature's too (`EquippedHeld`, `MwActors::held_equipped` by kind).
  One that died with another weapon than its record's (an archer out of arrows) has that one in its store's hand and shows it, also
  after a reload (`settle_dead`).
  Deaths are saved: [saves](saves.md) "Dead actors".
- **Down, no verbs** (BG-344). A player whose body is down (`sf_action_bevy::ActionRules::down`: its current move
  is an `Owner::Physics` one, a knockdown or death) is offered nothing: `focus.rs` treats its candidates as empty, and
  the game's focus ray (`mw_player_bevy` `update_focus`) shows no prompt.
- **Carry keys** (IN-CARRY-KEYS, `mw_interaction_bevy/src/carry.rs`): a loose item (def-less or with a def that only says how it breaks, `input.rs` `has_uses`; class verb take or read)
  gets Carry as its second class verb (`InteractInput::class_second`, shell `focus.rs` `class_slots`): `E Take  Q Carry`.
  Its command is not an activation: `input.rs` `commands` turns it into `CarryInput::GrabAt` the prompt's target (`Grab`, the holder's own ray, only when that has no body). While the body's
  `Holder` holds something, `hide_focus` clears the focus (`Focus::carrying`; HUD `<attack> Throw  <interact> Put down`),
  `put_down` turns an interact press into `CarryInput::PutDown` (lowered at 1.5 m/s at most, so pottery stays whole; `Drop` lets it fall), and `mw_walkers_bevy` `carry_commands` turns the tick
  command's attack press into a throw and its guard press into a drop, stripping attack, heavy and guard (no swing).
  The free camera keeps the dev keys (hold left mouse, `V`). The developer's plain letters rest in the game: they work in a
  test scene or with `mw.dev.letter_keys` on (`mw_game_core/src/dev_keys.rs`).
- **Held prop (IN35)**: a grab links the item to the body (`mw_interaction_bevy/src/held.rs` `link`:
  `sf_interaction_bevy::HeldProp { prop, class, gates }`, the class from the data layers' bindings on the pivot's
  `ItemBase`). The class's `<class>.carry` use names a `sf.interact.carry_class` (speed, sprint, roll; base mod
  `one_hand`/`pole`/`two_hand`) that `carry_commands` applies in both views. Third person + a carried prop with a carry
  use: the use runs; the shared host (`sf_people_bevy/src/held_host.rs`; the player body's `HeldDrawn` from
  `mw_player_bevy/src/held.rs`) feeds bones and the clip clock, plays the use clip on the upper (or full) montage slot, and after Evaluate puts the prop on the hand bone (`HeldAttach` → `Carrier::set_attached`: the
  body is kinematic on that pose, no spring), blended over `interact.carry.present_blend_s`; finger poses go through
  `sf_anim_bevy::PoseOverride`; `grip.rs` takes the use's hand IK (ledge > use > brace). First person, a drag or no
  carry use: the spring. A camera switch `StopUse`s / restarts the use; the grab and `HeldProp` stay. A use ending
  on its own releases the prop (`CarryInput::Release`).
- **NPC held props (IN9a)**: `sf_people_bevy/src/npc_hold.rs` `HoldProp { holder, prop }` gives a walker a
  `Holder` with a `TickView` (the carrier's view: the mover's tick position at eye height, along its facing,
  `walker_view`, rewritten each fixed tick; a walker has no `CellCoord` of its own, so without it every grab came
  back `Nothing`, BG-216) and grabs the item's body (`CarryInput::GrabBody`; a grab the carrier refuses warns and
  leaves a `HoldRefused`); the same link starts its carry use at once (NPCs are
  always third person, never the spring) and the shared host (`held_host.rs` `HeldHostPlugin`; it samples bones and binds the clip's clock only while a use runs, on the run's first sample, `ActiveUse::awaits_host`, BG-219; each host writes
  `HeldDrawn`) draws it in the hand; `held_host::walker_hands` feeds the use's hand targets into the walker's graph
  (below, "Object use": reach and place). `LetGo` puts it down (`at`: a spot, AI31's errands: the class's `put_down`
  use carries it there when the body has its clip, else it is set there; either way `place_released` sets the body
  exactly on the destination, upright, at rest; no spot: where it is). No carry use or
  too heavy: let go at once (`HoldRefused`). **Give (IN45)**: `GiveProp { giver, receiver }` = the giver's
  `CarryInput::Release` and the receiver's `GrabBody` of the same body in one frame (never loose), any two holders
  (walker or player body); refused unless the receiver's hands are free, it can carry it, and their feet are within
  `ai.errand.reach_m`; each link follows its carrier. A walker with no carrier gets one first (one frame later). The
  player's own keys never act on walker carriers (BG-207: `carry_keys` used to drop every NPC's held prop).
  **Held-use sequence (OU5)**: `UseHeld { holder, use_id }` runs another use of the held prop's class: it waits as a
  `PendingHeldUse`, the running use gets `StopUse`, and `held_host::ends` hands a walker's `Stopped` use (still
  holding) back to the link, which starts the pending use instead of the carry. Asked before the grab, it is the first
  use (`cup.pick_up`: the prop rests until the clip's `attach`). A one-shot clip with no `release` ends at its end
  (`Stopped`: the carry takes over); a `release` (`cup.put_down`) carries the cup to its destination (the asked spot,
  else where it was taken from: `TakenFrom`), ends `Placed`, lets go there at rest and marks `Releasing`, so the link
  starts nothing until the carrier lets go. Between two uses `place` keeps the last `HeldAttach` (never a frame on
  the spring). Proof: `held_real_tests::an_npc_picks_up_carries_drinks_and_puts_down_a_cup_on_the_baked_clips`.
- **Activation pipeline** (module docs `sf_interaction_bevy/src/activate.rs:1`): `ActivateCommand` (the game's
  Use press, `input.rs:132`) is validated in `InteractionSystems::Activate` (`activate.rs:269`) and becomes a
  script `Activated`; scripts may answer "handled"; `ActivationSystems::Collect / Handlers / Gates / Default`
  (`Update`, after the script slot) gather the rest, let a game's own handler take the uses it answers itself
  (`PendingUses::take_handled`: no approval, no refusal; Morrowind's: `mw_rpg_bevy/src/dialogue/script_uses.rs`), let gate systems refuse, and
  write one `UseApproved` or `UseRefused` each (`activate.rs` `finish`). A script's own `Activate` enters at the gates, never the scripts.
  Verb defaults read `UseApproved` after `ActivationSystems::Default`.
- **Seats.** `seat_requests` (`seat.rs:388`, `Update`) turns an approved pose use into a claim request;
  `seat_offers` (`seat.rs:426`, `FixedUpdate`) turns the grant into the action body's seat aim (approach rule
  `interact.sit.approach`, then enter; `seat_clips.rs:33`); `seat_events` (`seat.rs:545`) occupies or releases
  from the body's seat events. Every step writes a `SeatReport` (`seat.rs:268`), logged by the game
  (`mw_interaction_bevy/src/report.rs:90`). A chair that leads in (IN9b: a listed movable piece whose class has a
  use with `then: slot:<verb>`) is not offered on the grant: a `SeatLead` goes to the host (`lead_step`), the seat
  is offered once its `done`; after the exit its `on_leave` runs the same way before the release. The player's host
  is `sf_people_bevy::lead_in::seat_leads::<PlayerFeed>` (`mw_player_bevy/src/held.rs`). A use with an `approach`
  (IN9b2: stand point + yaw in the seat frame; the chair's is 0.85 m behind the backrest, facing +Z) starts from
  there: the host first aligns the body onto it (`SeatLeadAlign`, straight move at `interact.use.align_mps`, turn at
  `interact.use.align_turn_dps`), then the seat is offered from the spot.
  **Procedural enter and exit** (2026-12-07): a pose slot with a loop clip but no enter or exit clip is never refused
  for it. `SeatSense::blend_s` (`interact.pose.blend_s`, 0.8 s) reaches the action step, which stands
  `sf_action::PoseBlendPath` in for the missing root track (`sf_action/src/pose.rs`): the approach walks to the stand
  pose (the exit pose seen from the slot frame), the root eases onto the frame over `blend_s` while the loop clip
  blends in, and eases back out on the exit (`WarpOutput::blend`; the avatar keeps foot IK on meanwhile). A baked clip
  still wins. The same rules serve every pose verb: sit, lean and lie only pick the slot and its clip family.
  **Where an NPC stands beside a slot** (`sf_people_bevy/src/footing.rs`, 2026-12-08; spec "Using a slot" 1 and 4, the
  walkers' `EndPoseFree`): an entrance or exit is used only when the mover's capsule fits there over a floor; else the
  nearest free place to it, no farther from the slot, not behind a wall, with a way on to the next spot. The navmesh alone
  cannot say: it is baked with the chairs at home, and a chair drawn out from its table has its Front entrance in the
  table. The walk round a piece takes the side whose every stretch sweeps clear; the last steps to a place off the navmesh
  are walked on checked points from a place on it. No room or no way to the push-in's stand spot: the chair stays out
  (log `leaves the piece out`), the next NPC still sits on it.
  **Names and offers** (2026-12-07): the defs' clip families are the contract and the bake names its slots after them
  (`seat.bed_edge.b52.*`, `counter.bar.*`, `lean.wall.*`); a fallback family serves its own kind only
  (`SeatClipSets::with_fallbacks`: tables lean with `counter.bar`), set per kind by `sf.interact.clip_fallback` records
  (builtin mod `interaction.ron`); a data slot may name a new family of a known kind, and one naming none sits with its
  kind's fallback. The player loads every family the loaded defs name (`mw_player_bevy::pose_clip_families`,
  `is_pose_clip`) and warns once about baked pose clips of no known family (`pose_clips_to_load`). `offered_verbs` drops a pose slot the host cannot play (`SeatClipSets::playable`),
  so Lean shows only with lean clips. Sleep claims the bed's offered `lie` slot and writes `RestRequested` once lying
  (`SeatUse.rest`), else at once. A wall lean spot is data (`mw/lean_wall`, bound by a level or mod): a level object naming a def in its `interact` hook is indexed with it at the object's frame (`sf_level_bevy/src/points.rs`; the player aims at an object with a collider: `mw_exterior_bevy` `level::spawn` lists its body in `mw_player_bevy::FocusBodies`, read by the focus ray before the streamed placements, with a name from the text key `object-<def id>`; a spot without a collider, as the lean wall's mat, stays the NPCs'). Test scene: `level-pose-lab`, proofs `pose_lab::tests` and `mw_walkers_bevy` `slot_use_real_tests` (`--ignored`, own bake via `mw_bake::proof`).
- **Swing doors.** Core `DoorState` (`sf_interaction/src/door.rs:42`: toggle, smoothstep leaf, close-behind poll).
  Shell `Doors` (`sf_interaction_bevy/src/door.rs:85`): `door_default` (`door.rs:263`) toggles on
  `open` / `close`, `plan` and `commit` (`door.rs:324`, `door.rs:369`) step the leaf on the fixed tick and write
  `DoorChanged` / `DoorMoved`. With the `physics` feature `sf_interaction_bevy/src/door_body.rs` moves the
  kinematic body (`move_bodies` `:206`), holds a step that would touch a character (`block_sweeps` `:174`; it sees
  characters through their `CharacterCapsule`) and turns the visuals (`follow_pivots` `:274`). A host lists each resident
  door in `DoorBodies` (`:87`: closed pose, and its own body or the streamed one) and puts a `DoorPivot` on what is
  drawn. The game's `DoorHook` does that and saves the rest state to the placement overlay
  (`mw_interaction_bevy/src/door.rs:314`, owner `door`).
  At rest nothing starts (`DoorsRun`): `Doors` lists the doors that move or wait to close, and `follow_pivots` looks only at
  doors with a cause (a step, a rest, a new body, pivot or listing, an index change) until the body stands at the leaf.
- **Rest screen** (built 2026-12-20): `RestRequested` (a bed) or the pause menu's Rest or wait entry (no key) opens `mw_rpg_bevy/src/rest.rs`'s screen; rules and tunables in `superfargoth/docs/specs/rest.md`. The place's
  rule `RestPlace` follows the player's cell (`mw_rpg_bevy/src/place.rs`): a `RESTING_IS_ILLEGAL` cell offers Wait only, a bed still sleeps.
- **Rest hook.** An approved `VERB_SLEEP` (`sf_interaction/src/rest.rs:10`) use writes one `RestRequested`
  (`sf_interaction_bevy/src/rest.rs:28`, `rest_default` `rest.rs:45`). The game only logs it
  (`report.rs:85`): no rest UI exists yet.
- **Light state.** `LightState` (`sf_interaction/src/light.rs:51`): snuff / relight via `use_verb` (typed refusals),
  rule `set`, `LightChanged`, one rest byte (owner `light`). Shell (`sf_interaction_bevy/src/light.rs`): `Lights`
  (`:77`) registers objects with a `Light` slot from `IndexChange` (`register` `:191`, after the door registry, so
  validation sees `Lit` the same tick), keeps the `Lit` state tag and `GameplayLights` (`:117`, the AI's lights,
  never the GPU's); `light_default` (`:240`) runs an approved snuff / relight (no verb toggles) and writes
  `LightChanged`; `LightRest` (`:149`) restores a saved state with no event. Game (`mw_interaction_bevy/src/light.rs`,
  IN19c): `LightHook` spawns a fire light's visuals under a `LightAnchor` (lit from the overlay byte, else lit),
  indexes `mw_interaction::light_interactable` in R0 (slot disabled when `mw.rules.interaction.snuff` is off),
  `follow_changes` sets the anchor and saves the byte, `apply_anchors` hides the point light and the flame particles
  (`mw_assets` emitters, `MeshMaterial3d<ParticleMaterial>`; hidden they pause, IN19d) and swaps glow
  materials to a shared dark copy; parts that arrive later are looked for under the dark anchors only. Prompts "Snuff" / "Relight" verb-only; a carryable keeps "Take".
- **Object states (IN17a, core only).** `ObjectStates` (`sf_interaction/src/states.rs`): `TagId` states with a TTL
  per placement (`Ttl::Secs` in ticks, refresh keeps the later expiry, `UntilRemoved`), `expire(now)` in (tick,
  placement, tag) order. Materials: `InteractableDef::material`.
- **Rules (IN17b, core only).** `step_rules` (`sf_interaction/src/rules.rs`): expires TTLs, then evaluates up to
  `interact.rules.evals_per_tick` queued `Cause`s oldest first in a canonical order (arrival order never matters);
  the first `InteractionRule` in record order whose `source` passes the cause's tags and `target` the material +
  states applies (remove, add, then damage/stage/effect/change/noise as `RuleEvent`s). Each `RuleEvent` carries the
  cause's `culprit` and sorted `source` (IN39a1, so a deferred cause still maps back); host-owned tags (`step_rules(..,
  host_owned)`, e.g. `LIT`) match from `Cause::host` and are never stored: `Removed(t)` iff the cause's host tags hold
  `t`, `Added(t)` iff not. `force_stage(def, state, index, kind)` (`destroy.rs`) reaches a forced stage exactly (no
  `health - H x at` that can miss by one ulp). Shell (IN39a2, `sf_interaction_bevy/src/rules.rs`): `RuleCause` ->
  `RuleSystems` (after `Apply`, before `FireSystems` and `DestroySystems::Damage`) -> one `RuleApplied` per event; rule
  tags mirror into `InteractionStateTags`, `LIT` goes through the light registry (`LightChanged(change, cause)`),
  damage -> `PropDamage`, stage -> `PropStage` (core `force_stage`), change -> `ChangeInbox` (folded with the tick's
  door/light/break changes), noise -> `NoiseInbox`, effect -> `RuleEffect`. No game system writes `RuleCause` yet.
- **Fire (IN17c1, core only).** `step_fire` (`sf_interaction/src/fire.rs`): rain at `interact.fire.rain_douse` puts a
  burning body out (`Wet`), `fuel_s` after its first `Burning` tick it is `Charred` (`Burnt { stage }`), then flammable
  bodies not burning, `Wet` or `Charred` gain heat from burning spreaders within `interact.fire.spread_radius_m` (linear
  falloff x `wind_factor` x seeded per-second jitter), cool without one, ignite at `ignite_heat`. Budgets (IN17c2):
  at most `interact.fire.burning_max` burning per `interact.fire.region_m` square (more ignitions queue, oldest first),
  at most `interact.fire.spread_checks_per_tick` heat checks per tick round-robin with elapsed time (slower, same
  set); a `structure` material with `FireBody::in_settlement` never catches from spread; a tick with no heat, no queue and nothing sent burning returns at once (IN44c). Shell (IN39b,
  `sf_interaction_bevy/src/fire.rs`, `FireSystems` after `RuleSystems`): `FireCandidates` = indexed placements whose def
  material is flammable (shelter/zone answers cached until the next `Insert`/`Move`); host closures `FireWetness`,
  `FireShelter`, `FireZones` and `FireWeather { wind, indoors }` (unset = dry, open, wild); `Wet` refreshed at
  `interact.rules.wet_threshold` on bodies not burning, then `step_fire` on the rules' `InteractionObjectStates`;
  `Burning`/`Wet`/`Charred` mirrored into `InteractionStateTags`; `FireCulprits` from a rule's `Added(Burning)`, a heat
  ignition inherits the nearest burning spreader's; rule and heat `Ignited` and `Burnt` -> `from_fire` -> `ChangeInbox`.
  Outputs (IN39c, `outputs` after the step): every transition -> `FireChanged` (a rule's `Removed(Burning)` = `Doused`);
  each burning destructible takes `PropDamage` kind `DAMAGE_FIRE` of `interact.fire.damage_per_s / tick_hz` with the
  fire's culprit; a burn-out forces `burnt_stage` (else the last) as `PropStage`, and its fire `Destroyed` on a `Charred`
  placement is no `WorldChange` (the `Burnt` said it); `BurningObjects` (at, since, region, `light`: at most
  `interact.fire.lights_max` per region, lit keep their slot, free ones earliest-started first); a burning non-light
  placement is a `GameplayLights` entry (`interact.fire.light_radius_m`, intensity 1) until it stops burning or unloads.
  Save codec (IN39d1, core): `ObjectStates::rest_bytes(placement, now)` / `from_rest_bytes` (per tag the remaining
  ticks, `u32::MAX` = until removed) and `Fire::rest_bytes` / `restore` (10 bytes: flags, heat bits, elapsed burn
  ticks; restored `since` is that many ticks before the load tick, a burn credit holds what does not fit above tick 0);
  bad version or length loads fresh. Shell (IN39d2, `sf_interaction_bevy/src/states.rs`, `ObjectStateSystems` after
  `FireSystems`): one `ObjectStatesChanged { placement, bytes }` (`[1, fire 10 B, states]`, empty = fresh) when a
  placement's state tags or queued flag change (not on a TTL refresh or heat alone), a last one on its unload, which
  then drops its states, fire and mirrored tags (a destroyed one keeps them); `ObjectStatesRest` restores and mirrors
  the tags with no echo. Culprits are not saved. A save takes the present states of every
  restored resident (`object_states.rs` `persist_object_states`, from `mw_saves_bevy` `snapshot_overlay`): a use not yet written, a TTL's true rest.
- **Leaving a world** ("Main menu", then a load or a new game): nothing unloads object by object. `forget_world`
  (`sf_interaction_bevy/src/forget.rs`, called by `mw_interaction_bevy/src/lib.rs` for `mw_exterior_bevy/src/teardown.rs`) empties the shell's
  tables and unread messages; a new table per placement is added there. Loaded in place: `object_states.rs` `forget_restored`.
- **Impacts (IN4a core, IN4b shell).** `impact_damage(impulse_ns, speed_mps, params)` (`sf_interaction/src/impact.rs`):
  0 under `interact.impact.speed_min_mps` or within the `interact.impact.impulse_min_ns` dead zone, else
  `interact.impact.damage_per_ns x (impulse - dead zone)`; non-finite in -> 0, overflow saturates. Kind `DAMAGE_IMPACT`
  (`destroy.rs`). Shell (`sf_interaction_bevy/src/impact.rs`, `physics` feature, on in the game): `ImpactSystems`
  after `PhysicsSystems::Step`, before `DestroySystems::Damage`, reads this step's `PhysicsEvent::Contact`s
  (`ImpactCursor` into `PhysicsEvents`, reset in `First`), maps bodies to live `Destructibles` through
  `PhysicsStreaming::body`, skips pairs with a `DebrisPiece`, `PROJECTILE` or `HELD` body (loose `DEBRIS`-layer items
  count) and sends the same raw `PropDamage` to each registered side, `dir` into that side; `culprit` the user who threw either body
  (`Thrown`, fed from `CarryOutcome::Thrown { body }` of an `InteractionUser` holder, kept until the body sleeps, is held
  again or leaves; the other body's thrower first), else `None` (IN4c, `impact.rs`).
- **A body that hits a person (IN36).** `interact.impact.hurts_people` (off in the game): `body_damage` (gates `body_speed_min_mps`,
  `body_impulse_min_ns`, slope, `body_damage_max`) of an `ImpactOnCharacter` is one `CharacterStruck { culprit }` per body and
  character until the body rests. `hitters` notes mass and thrower on the step of the hit (a jug breaks on whom it hits), `strikes`
  joins them in `Update`. None from `HELD`, `PROJECTILE`, ragdolls, debris or the thrower's own throw. The game
  (`mw_rpg_bevy/src/struck.rs`): health off the sheet and `AiDamaged`, so the victim answers and witnesses file it.
- **Taken objects keep no stamp:** `PlacementOverlay::remove` drops the reset stamp, a break stamps after it; a link or state change of
  a removed object writes nothing (else the reset brings back what the player has).
- **Noise (IN18a, core only).** `loudness_m(reach, v, params)` (`sf_interaction/src/noise.rs`): the material's
  `impact_reach_m` x `clamp(v / interact.noise.ref_speed_mps, 0, speed_mul_max)`, none under `min_speed_mps`.
  `NoiseMerge::step` thins one tick's `Noise`s: an object's loudest, inside its `interact.noise.merge_s` window only a
  louder one, at most `per_tick_max` loudest first (a cut noise opens no window), any arrival order alike.
- **Noise shell (IN18b, `sf_interaction_bevy/src/noise.rs`).** `NoiseSystems::Collect` (after door commit, break release,
  impacts) gathers `DoorChanged` of registered doors (doorway, `door_reach_m` x material ratio = `impact_reach_m` /
  `material_ref_m` from `InteractionMaterials`, revealed), `Destroyed` of registered destructibles (object, reach x
  `speed_mul_max`, culprit, not revealed) and, with `physics`, this step's contacts (`NoiseCursor`; louder side of indexed
  placements with a known material; `Thrown` body -> `ThrownLanding` + thrower; debris pieces, `PROJECTILE`, `HELD` silent)
  into `NoiseInbox`; `NoiseSystems::Emit` writes the merged `InteractionNoise` (`space: None`). No `Drop` case yet.
- **Noise to NPC hearing (IN18c, `mw_interaction_bevy/src/noise.rs`).** The game copies each `InteractionNoise` into one
  `sf_ai_bevy::NoiseEvent` after `NoiseSystems::Emit` and `AiPerceptionSystems::Hearing` (heard on the next perception
  tick), stamped with `AiPerceptClock::tick`; `maker` -> `source` (same keys), kind from `InteractionNoiseKinds` (ids from
  256: door, break, object; material tags `register`ed). Skipped while either message type is missing.
- **Game materials (IN41a, `mw_interaction(_bevy)/src/material.rs`).** `material::add` (after `mw_interaction_bevy::add`)
  tags every `FurnitureDefs` def with no material by `classify(base id)` (cloth/straw/metal/stone tokens, bone/ebony/
  daedric none, else wood; a breakable's class still wins at attach) and `sync` (`PreUpdate`, on a
  `mw.interact.material.*` change) writes the 8 defs (wood/cloth/straw/grass burn) into `InteractionMaterials` and
  registers `noise.impact.<m>` (kinds 259..266). Doors and lights stay material-less.
- **World changes (IN14a core, IN14b shell).** `sf_interaction/src/world_change.rs`: `WorldChange` (kinds `CHANGE_*` as
  `TagId` rows), pure mappers from `DoorChanged`, `LightChanged`, `Destroyed` (final stage only; cause = `Destroyed::kind`,
  the hit's damage kind) and `FireEvent`; `fold_tick` keeps one event per transition (toggled back in a tick = none).
  `sf_interaction_bevy/src/world_change.rs` writes `WorldChanged` in `FixedUpdate` (`WorldChangeSystems`, after
  `DoorSystems::Commit` + `DestroySystems::Release`) from registered doors (at the object), lights (at the flame) and
  breaks (a left placement only if it removes, at the hit point); owner/home from the host-filled `ChangeOwners`
  (the game fills it whole at load, IN14c2: `mw_interaction_bevy/src/owner.rs` `insert_records` walks the merged CELL
  refs into `mw_interaction::owner::OwnerTable`, NPC owner -> `Actor(its first placement)`, else faction -> `Group`, home
  none; fire changes wait for the fire shell IN39).
- **Bashing (IN37a core).** `sf_interaction/src/bash.rs`: `bash(rules, blow, material)` gives `lock_damage` 0 when
  `force x kind_factor` is under the material's `threshold`, else its floor; bare-handed blows cost `self_per_force`
  health, armed ones `wear_per_force` weapon wear; `contents_risk` from the raw force, capped. Non-finite or negative
  force = zero. `Bashed` + `bash_seed` (splitmix64 over placement, user, tick); `from_bashed` = `CHANGE_BASHED`, cause
  the blow kind, `ChangeDetail::Force(floor(force))`. Shell (IN37b) `sf_interaction_bevy/src/bash.rs`: an approved `bash`
  use (Update, `BashSystems::Press`) queues one blow from the host's `BashBlows` landing `ceil(interact.bash.windup_s x
  tick_hz)` ticks on (one pending per user, none within `interact.bash.recover_s` of the last); a culprit non-impact
  `PropDamage` on a bashable non-destructible is a blow now (`Hits`); `Land` drops blows whose target left, whose
  `requires` fail or whose user is past `interact.bash.reach_m`, else writes `Bashed`, a destructible's `PropDamage`, a
  revealed `NoiseCase::Bash` noise and `from_bashed` into `ChangeInbox`. Game core (IN37c1) `mw_interaction/src/bash.rs`:
  `blow(BlowFacts, BashParams)` = drawn unbroken melee weapon `best_max x condition / max x str_term` (blunt or blade),
  else fists `bash_fist_force x str_term` `hand`; `bash_rules` from 9 `bash_*` tunables + GMST `fWeaponDamageMult`;
  `with_bash` / `bash_def` add `bash` at `BASH_PRIORITY` (last) requiring `locked`; the two `ROWS` bash rows are
  offered. Game inputs (IN37c3) `mw_rpg_bevy/src/bash.rs`: `BashSettings` bound from the tunables, `InteractionBashRules`
  refilled on a change, `BashBlows` refreshed each frame (Update, before `BashSystems::Press`) from the player sheet's
  Strength, the avatar's `CharacterReadiness` and the `CarriedRight` loadout weapon (empty today: live blows are fists).
  Applying (IN37c4) `apply_bashed` (FixedUpdate after `Land`, the host's blows only): `self_damage` off health (the last
  of it kills, cause `Rules` as a fall), `weapon_wear` -> `wear_points` off the weapon's `mw.health` (unequipped at 0), fragile store pieces break by
  `kept_count` with the blow's seed (`fragile_losses`). Defs (IN37c2, `mw_interaction_bevy/src/bash.rs`): `bash` in the code default (before data layers) of every non-organic door and container in R0: swing `door_def`, travel doors' `bash_def` (`DoorHook` non-swing branch, `TravelDoors`), census and breakable containers' defs, else `bash_def`; switch `mw.rules.interaction.bash` read at index time; sitting off keeps a container's `open` + `bash`. Offered only while `locked` (crime LW6 sets it; not built).

- **Object use (OU0-OU3, 2026-12-03)**: an object is held *for a use*; grips, finger poses, keypoints, `keep` rules and
  bindings are records (`sf_interaction/src/object_use.rs`: kinds `sf.interact.prop_class`, `sf.interact.use`
  (`<class>.<use>`), `sf.anim.hand_pose`, `sf.anim.hand_frame`; keypoints as bounds expressions such as
  `"top&min_z+0.03z"`). `ObjectUseData` (`sf_interaction_bevy/src/object_use.rs`) is rebuilt with the interaction
  data by `mw_interaction_bevy::data::rebuild` (load + dev reload); a def layer's `prop_class` names an object's class
  (`InteractionData::prop_class`). Runtime (`ObjectUseSystems::Step`, Update): `StartUse` -> `ActiveUse`; the use
  clip's marks (`attach`, `contact.<hand>`, `release`, windows) arrive as `UseClock` (host-fed); the prop rides the
  carrying hand (`UseProp`), turned by `keep` rules within `interact.use.keep_max_wrist_deg`, or follows a track
  (`slide`), or is held up before the body (`before_body(point, at)`: its centre at `at` from a body point, in the body's
  facing and scale from `HolderBones.1`; `keep` turns the prop itself, both hands reach their grips over `reach_s` when no
  clip leads them, `PropPlacement::OnBody` draws it on the body drawn now; first record `map.read`, started only by the test level `map-hold`, `level/held.rs`);
  `HeldHost` stays on a body after its use: ask `HeldHost::busy`, not whether the component is there;
  other hands and finger poses come out as `UseHands`; `InterruptUse` applies `on_interrupt`; every gap
  (no clip, no mark, no bone, a release with no destination) is a `UseWarning`. The pack's table:
  `bevyrrowind/base/records/object_use.ron`. The player host is IN35 ("Held prop" above); the NPC host is IN9; the clips
  AN27/AN29. **Reach and place (2026-12-07,** spec section of that name): the clip is never trusted to reach. Every
  hand's IK target is its grip on the prop, weight rising over `interact.use.reach_s` to 1 at its grasp (`attach`, a
  track's first contact, its own `contact.<hand>`), flagged `UseHands::fixed` (a world target the host converts with
  the frame drawn now); at `attach` the prop is taken from where it is against the hand and moves onto the grip over
  `grip_blend_s` (never a jump); the carrying hand eases off over `reach_s`. A put-down with `StartUse::place` carries
  the prop to it by `release` and ends `UseOutcome::Placed` exactly there. Walkers' feed: `held_host::walker_hands`
  (`hand_l`/`hand_r`, `hand_ik_*`); a target past `interact.use.body_reach_share` of the arm (rest-pose shoulder)
  raises `hand_body_*`, the humanoid graph's `FullBodyIk` before the two-bone arms (A0 only; measured 9.4 µs per
  character, and it lands a grip up to 0.48 m past a 0.50 m arm, feet pinned). The carrying hand's own `keep` turn
  is not fed to walkers (derived from its drawn bone, it fed back: BG-245). **Stand pose:** before a pick-up or a
  put-down, `npc_hold::link` computes where this body stands (`use_run::stand_for`: shoulder
  `interact.use.stand_share` of its scaled arm from the target, facing it), sweeps its capsule there and aligns the
  walker (`UseAlign`, `align_uses`, `lead_in`'s straight move); out of reach (`stand_share` of the arm plus
  `interact.use.trunk_reach_m`, scaled) or farther than `interact.use.stand_max_m` refuses with numbers
  (`ReachRefused`, removed with the link or by the next ask). Function before fidelity (no crouch): a refused
  put-down sets the prop on its destination with no reach; a refused plain hold's pick-up takes it by the carry's
  attach unless it lies past `ai.errand.reach_m` plus the body's reach; a `UseHeld` pick-up refused leaves it where
  it rested (`HoldRefused`). A plain `HoldProp` of a resting prop runs the class's `pick_up` when the body has the
  clip (`PICK_UP_USE`); errands walk to the stand pose (`npc_hold::stand_feet`: the link's own target, the use's carrying hand on its grip) and wait while the link picks up; a
  given prop (no `TakenFrom`) is put down on the surface below it. Today a body standing at a table's edge reaches a
  0.80 m top at scale 0.9 and 1.0, a 1.00 m top at 0.9-1.25, and refuses a 0.60 m top (no crouch).

- **Furniture promotion (IN6a, 2026-12-03)**: `sf_interaction_bevy/src/furniture.rs` (`physics` feature). The game lists
  each movable R0 piece (a non-item whose record binds a prop class) in `Furniture` (`mw_interaction_bevy/src/index.rs`
  `activated`) and spawns it under a `FurniturePivot` (`FurnitureHook::spawn`). A piece may have no class (only the
  game moves it): no use, no home. `PromoteFurniture` -> body `Fixed` to
  kinematic (`PhysicsWorld::set_fixed_kinematic`) + `PromoteToEntity` for its cell; `MoveFurniture` -> kinematic target
  (`FurnitureSystems::Drive`, before the step); the first tick with no move rests it (`FurnitureSystems::Rest`; a use that ends before the first move leaves it at rest, `unmoved`): body
  fixed, `IndexChange::Move` (slots follow), overlay `move_to` (persists; the next load spawns it there as an entity),
  `FurnitureRested` (the game's resident entry takes the pose). The pivot is drawn at the body while promoted.
  IN6b: `LoosenFurniture` -> the body goes dynamic (hull, class `mass_kg` or density path, `Layer::PROP`), state
  `Loose`; a loose piece not held (`HELD` layer) or carried (kinematic) that sleeps rests as above (`rest_loose`).
  Not at rest when the game is saved (`persist_moved_furniture`, from `mw_saves_bevy` `snapshot_overlay`) or its cell unloads (`leave`):
  a `Moving` piece is written where it stands, a `Loose` one upright on what is below it (`stream::put_down`, as items) with its home there;
  `leave` runs before every placement of the cell leaves and notes where loose pieces land, since the floor may go first.
  A moved piece whose body stands in another Active streaming cell becomes that cell's (`hand_over`, `Streaming::rehome`): carried over
  a border it stays when its old cell unloads. Into a cell that is not Active it stays its old cell's and leaves with it.
  **The player moves furniture** (IN6, `mw_interaction_bevy/src/furniture_carry.rs`; `mw.rules.interaction.move_furniture`, off): the
  `move` verb (priority -1, needs the user tag `moves.furniture`) on the def layers of `base/records/object_use.ron` ->
  `LoosenFurniture` -> `GrabBody`; carried or dragged by the class's `mass_kg`; refused while seated, in use, too heavy or stuck
  (words: `mw_rpg_bevy` `use_outcome.rs` `REASONS`); its slots are off until `FurnitureRested`. A record bound to a prop class
  stays out of the near precombine (`mw_bake/src/far.rs` `movable_furniture`, BG-208).
  An NPC's `HoldProp` on a `FurniturePivot` loosens then grabs it (`sf_people_bevy/src/npc_hold.rs`), the class's
  carry use on its hands; `LetGo { at }` puts it down there.

### Activities (chains of uses as data)

- **Record.** `sf.interact.activity` (`sf_interaction/src/activity.rs`): roles (a slot by tags, a prop by class near it) and steps (`in`,
  `take`, `put_back`, `use`, `wait`, `repeat`). Built with the object uses into `ObjectUseData::activities()`
  (`sf_interaction_bevy/src/object_use.rs:60`), reloaded and its issues logged with them. Shipped: `tavern.drink_and_sit`
  (`bevyrrowind/base/records/activities.ron`).
- **Host.** A walker whose serving directive is `Custom(<activity>)` runs it (`sf_people_bevy/src/activity.rs:1466` `drive_activities`,
  scheduled by `walkers.rs:508` `add_activities` before the slot use, the errands and the wander). Roles are filled at the start
  (`find_roles`, `:876`; a role nobody fills is looked for again every `interact.activity.find_every_s`, for `find_wait_s`, while the
  routine goes on, then the directive is cancelled; still in a slot or with its hands at work, it holds the pose and waits at most
  `step_timeout_s` first), the runner's asks go through the slot use (`sf_people_bevy::slot_use::ActivitySlot`), the held link (`HoldProp`,
  `UseHeld`, `LetGo`) and the errands' stand pose (`npc_hold.rs` `walk_stand`). While it runs, the wander, `GoTo`, lamp rounds and
  errands wait (it has the pose and keeps the hands: next section).
- **In another game:** `activity::add::<W, D>`, `doing::add::<F>`, `body_lost::add::<W>` (`sf_people_bevy`): `W` the person's `Routine`, `D` what the game
  keeps beside a stack (`DirectiveEnds`), `F` its facts for an offer's `when` (`PersonFacts`); `()` where it has none.
- **Ends.** The directive gone: the runner unwinds (cup put back, chair pushed in); on its way to a chair or a cup it just stops. A
  directive above it, a reaction, tier 0 or a despawn: let go and leave at once, chair left out; its directive stays and starts afresh
  later. Nothing held or claimed after any (`activity_tests.rs`). Outcome: `ActivityOver` and a log line.
- **A fight, a death, a knockdown** take the body from the walker's hosts (`Mover` removed, `Held` added): the observers of
  `body_lost.rs:77` end the activity and the slot use (a plain `UseNear` sitter's too) in that tick and empty the hands; a fighter
  starts beside the slot it sat on (`WalkerSlotUse::beside`). An activity's own abort empties the hands the same way (`EmptyHands`).
- **Home poses** (`sf_interaction_bevy/src/home.rs`; spec `interaction-activities.md` "Home poses"; not seen in the game). Where a chair or
  a prop belongs is the `home` state blob of its placement in the overlay, stored by the first use that slides it (`furniture.rs` `drive`)
  or the first walker that takes it (`npc_hold.rs` `hold`, `Homes::keep`). Only the player's hand (a `Holder` without `KeepsHome`, system
  `by_hand`), an errand's finished delivery and a piece carried off change it. `home::travel`: a chair already out is not pulled
  (`LeadPlan::out`, `seat.rs` `FoundLead` for the player), half-way only the rest, and the push-in ends at its home
  (`StartUse::travel`). Roles are near from home to home (`activity.rs` `fill`); `put_back` goes to the prop's home, or where it was taken
  when that is occupied, without a surface, out of reach by foot or out of an arm's reach (`not_home`). Furniture moved in a save from
  before homes were kept gets its authored pose as home when activated (`home::adopt`, from `sf_world_bevy` `AuthoredPoses`).
- **A base settles** (the chair scoot, LF-2 C2b; `sf_people_bevy/src/slot_use.rs` "Settle"; not seen in the game). A base record's
  `settle_in` / `settle_out` name uses of the slot's own object (`seat`: `scoot_in`, `scoot_out` → `chair.scoot_in`/`scoot_out` in
  `object_use.ron`). After the enter the sitter rides its chair back toward the chair's home (at most the slide's distance), and the slot
  reports the body in only then, so the seated reach is measured from the moved seat; before the exit the chair goes out by as much.
  No clip exists: a stand-in plays it (`perform.stand_ins`); off, no settle. An urgent exit stops it where it is.
- **Bases without furniture or clip** (LF-2 C2a; spec `interaction-activities.md` "Bases without furniture, bases without a clip"; not
  seen in the game). A base `at: spot` (`stand` in `interaction.ron`) has the body walk to the activity's `spot` (before a role's
  thing, else where it is), face it and stand there on its own feet, nothing claimed (`activity.rs` `Host::stand_at`, `Host::spot`).
  A slot whose family has a base record but no loop clip on this body is held by a stand-in on the slot's frame, for activities only
  (`slot_use.rs` `Shell::performs`); `perform.stand_ins` off: not offered. A missing enter or exit clip takes the base's `blend_s`, else
  `ai.slots.pose_blend_s`.
- **Clips at a spot** (2026-12-08; spec "Clips at a spot"; not seen in the game). A move `(play: "<clip>")` plays a clip once over a base at
  a spot, the base's own loop plays under it (`activity.rs` `Host::clip`, played by `standing.rs` `play_spot_clips`, the gestures' path).
  Role `landmark(is, within_m)` finds a lit fire by its record; `spot: (away_m: (lo, hi))` goes some steps off, straight over the navmesh (`errand.rs` `straight`: towns have ledges and roofs with floor and no way there).
  A partial path neither arrives nor fails in the corridor; `NavCorridor::falls_short` tells, and the activity's walk fails. Apart from others:
  `interact.activity.apart_m`. No clip: the body stands for `length_s` (`perform.stand_ins`), as it does with a torch in the hand.
- **Not yet:** a prop in the hand while seated (ACT5) and uses of the seat itself (ACT4) are refused with a reason.

### The performer (who has an NPC's body)

- **One component**, `WalkerBody` (`sf_people_bevy/src/performer.rs`) over the Bevy-free `Performer`
  (`sf_interaction/src/performer.rs`): per `Part` an `Ask` of channels (`pose`, `hand_l`, `hand_r`, `mouth`, `gaze`), what it keeps
  from being lent, and a strength (`Borrow`, `Displace`, `Abort`). The table of parts and asks is in the spec
  (`interaction-activities.md` "The performer").
- **Who asks:** each host sets its part when it steps (`reaction.rs`, `greeting.rs`, `directive_drive.rs`, `activity.rs`, `lamp_round.rs`,
  `errand.rs`); `ask_slots` right after the slot uses; `ask_hands` from the running object use and the held prop, before the greeting
  decides and again before the heads are turned; it also sets `Part::Light`: an off-hand light that shows keeps `hand_l`.
- **The hands** (`hands_ask`) keep their hand for a plain carry, and the hand and the pose while a use runs, the body aligns for one, or
  a put-down's clip plays on after its `release`: an errand asked for then is refused, a greeting is voice and head only.
- **Borrowing.** A `Borrow` part gets nothing that any other part keeps, above or below it (`taken(part, channel)` says so), and
  nothing waits for it (`below()` skips it).
- **Order on the tick:** `HostSystems` (`sf_people_bevy/src/performer.rs`; the game orders them in `mw_walkers_bevy/src/performer.rs`): `Activity`, `Slot`, `Lamp`, `Errand`, `Gesture` (the everyday gestures),
  then the wander.
- **Everyday gestures** (`mw_walkers_bevy/src/mannerism.rs`; records `bevyrrowind/base/records/mannerisms.ron`, choice
  `sf_interaction/src/mannerism.rs`): the lowest part, `Borrow`. An NPC that stands near a viewer makes one that fits weather, roof, hour, a
  fire beside it, work just done or the player noticed. `mw.rules.ai.mannerisms` off (Classic), or while a hand is kept
  (a torch, a carried prop): the Idle2-9 rolls play instead (`replace_idles`). Whom it waves to: `head_track::notices`, shared with the head. Spec
  `interaction-activities.md` "Mannerisms". Test scene `level-street-life` (check IN-LIFE). Not seen in the game.
- **Who reads:** the wander (`moved()`), a `GoTo` and the lamp round (`taken(_, Pose)`), slot use, errand, door pass and level paths
  (`aborts()` / `aborted()`), the greeting (`lends(POSE)`: else voice and head only), a new errand (`takes_errand()`: hands lent, a torch aside), the head
  (`driver(Gaze)`).
- **A new thing that moves an NPC** gets a `Part` in its place in the order, a system in `HostSystems`, and sets its ask; it adds no flag and no check of another host.

## Bevy features used

`Message`s for every hand-off, `SystemSet` chains on `FixedUpdate` (claims, focus, activation, doors, seats) and
`Update` (gates, defaults), an `On<Remove>` observer (`mw_interaction_bevy/src/door.rs:154`). See
[schedules, transforms, ECS](../bevy/schedules-transforms-ecs.md).

## Switches and counters

- `mw.rules.interaction.sit` (`mw_interaction/src/tunables.rs:19`, default on; Classic off): off indexes no
  furniture, flipping it live removes or re-inserts the resident furniture (`index.rs:134`).
- Tunables `interact.activity.*`, `interact.use.*`, `interact.claim.*`, `interact.queue.*`, `interact.focus.*`, `interact.door.*`
  (`sf_interaction_bevy/src/lib.rs:188` `TUNABLES`) and `mw.interact.*` (measure, furniture) follow the
  console live.
- Log lines: `interact: indexed N furniture placements in <worldspace> (x, y, z)`, `interact: N swing doors indexed ...`,
  `activity: <npc> <id> starts with ...`, `...: <ask>`, `...: <ask> failed: <why>`, `...: its directive is over | pre-empted (<by>), during <ask>`, `... is over: <outcome>`, `... waits to start: <why>`, `... does not start: <why>`, `... is over: pre-empted (<what took the body>)`, `slot use: <npc> is over (<what took the body>)`, `slot use: <npc> settles in | unsettles: <use> moved its piece <m> m; the seat is at <pos>`, `seat: ...` per `SeatReport`, `interact: rest requested <placement>`.

## Known limits

- No rest UI: `RestRequested` is only logged. Lying down (IN3b) and lean (IN3c) wait for baked bed and lean clips.
- `interact.cook` is a stub (`sf_interaction/src/cook.rs:16`); defs are cooked by the game's bake step only.
- Carry is the spring holder with the keys above (no `HeldProp`, carry class gates or clips: IN35); world rules are
  spec only; breaking removes the object and spills a container's contents; debris is framework-only (`sf_interaction_bevy` `debris.rs`, `physics` feature: seeded pieces within `interact.debris.lod_m` of `PhysicsFocus`, placed on the object's live body pose when it has one (a carried, dropped or thrown object breaks where it is, BG-139), `awake_max` cap fading the oldest, fade on sleep or `fade_s`; a fading piece leaves the simulation (body removed, so debris bodies never pass the cap, BG-142 IN44b) and sinks by its own height where it stopped over `interact.debris.sink_s`, its size kept (BG-155), then despawns; IN1c); the game names one set per breakable base (`mw_debris:<base>`) and cuts it from the bounds' shell (`mw_interaction` `debris.rs` `shell_pieces`, IN1d1), and `mw_interaction_bevy` `debris.rs` fills `DebrisSets` once per base at its first break (the `LiveRoot` subtree's `Aabb`s in model space, else a cube of the index radius) and dresses each piece (box `Cuboid` mesh, the object's first opaque surface or the material's flat `debris_rgb`, `ChildOf` the worldspace root, its content layer; IN1d2; `mw_rpg_bevy` `apply_breaks` runs after `DebrisSystems::Spawn` so the visuals are still there); breakable `STAT` urns stay out of the near precombine (`--off scene` arm, `mw_bake` `far.rs` `precombine_exclude`, IN38c3), so they break there too after a re-bake.
- Lights: off-by-default lights get no def; the loop sound and the AI's light copy don't follow `LightChanged` yet.
- History of each slice: [ledger](../../ledger/interaction.md).

## Specs

[interaction](../../../superfargoth/docs/specs/interaction.md) (core, with carry, destruction, vehicles, world
rules specs), [interaction-activities](../../../superfargoth/docs/specs/interaction-activities.md),
[interaction-adapter](../../../bevyrrowind/docs/specs/interaction-adapter.md),
[world-reactions](../../../superfargoth/docs/specs/world-reactions.md).
