# D: scripts hide and show references (Disable / Enable / GetDisabled). Read at 272a04a12; nothing compiled. (I) = inferred.
Paths: SW=superfargoth/crates/sf_world/src, SWB=superfargoth/crates/sf_world_bevy/src, MW=bevyrrowind/crates.
**OpenMW 4e718b50 (opened)**: `mwworld/worldimp.cpp:732-805`, `mwscript/miscextensions.cpp:204-253`, `scene.cpp:1059`, `actors.cpp:1279`.
- disable: no-op if already off or not in a cell (carried item); the player throws; flag, then `removeObjectFromScene` only if the cell is active. enable: mirror.
- Scripts keep running (`LocalScripts` untouched). Actor leaves `Actors` (no AI tick), directives kept; combat WITH it ends (`aicombat.cpp:132`), following it waits
  (`aifollow.cpp:104`), no line of sight, `ForceGreeting` on it returns (`dialogueextensions.cpp:168`). A moved hidden one stays hidden (`worldimp.cpp:1048`).
- Open talk/container STAYS open: `referenceinterface.cpp:9` closes on count 0 only. A hidden follower is no longer in `mIndex`, so not taken through doors (I).

**What the brief got wrong**
1. `ActivePlacements::deactivate` + `LiveRoot` cannot be undone: the id stays in the cell's Active list, so `Streaming::spawn_when_ready` refuses it (`holds`, stream.rs:2391).
   Use `Streaming::despawn_from` (stream.rs:851, takes it OFF the list and runs the same class hooks) for EVERY class, not only actors.
2. `LiveRoot` exists for containers and listed statics only (`mw_scripts_bevy/src/lib.rs:238`). Items/lights: `ItemPivot.id`; doors: `DoorPivot.id`; lights: `LightAnchor.id`;
   actors: `CharacterPlacement.0`; activators: NO marker.
3. "Hidden before the cell loaded shows at the next load" is not good enough (quest person hidden at the first visit, shown while you stand there). Fix is small: slice 1.3.
4. `follow_bodiless` is not the only spawner: `spawn_bodiless` (bodiless.rs), `bring_in` (follow_doors.rs:371), `drain_pending`. Guard once in `Streaming` (slice 1.4).
5. The walked-away system closes a talk whose speaker lost its body (`mw_rpg_bevy/src/dialogue/walk_away.rs:39-57`): the player would never read the last reply.
6. Names: `ObjectLocals::resolve` (`local_scripts.rs:427`) knows scripted references, NPCs, creatures, containers only. `"some_door"->Disable` on an UNSCRIPTED door,
   activator, item or static names nothing (slice 3).
7. Binding the three makes more scripts pass `first_unbound` (`mw_script/src/interp.rs`): their `OnActivate` now takes the use over. Wanted; run `script_uses_tests`.
Still true: the three overlay readers, one filter `apply`, scripts of hidden references run on, v1 frozen, sections/mod.rs:57.
## Slice 1, engine (one commit; saves = tests first)
1. `SW/overlay.rs`: field `disabled: BTreeSet<PlacementId>`; `set_disabled(id, bool) -> bool` (changed?), `is_disabled`, `disabled()` iterator. Truth table:
   `apply` (:303) leaves out disabled in BOTH the indexed filter and `added`; `remove` (:110): a spawned id also drops the flag, an authored one keeps it (removed wins);
   `place`/`move_to` undo a removal but NEVER the flag; `reset` (:225; reconcile/trim call it) keeps the flag of an authored id (quest state never expires), drops a spawned one's.
   Add `hidden_in(ws, partition, cell, indexed) -> Vec<IndexedPlacement>`: what `apply` would list but for the flag (not removed; moved ones at their place).
2. Format v3: `SW/codec.rs:26` = 3; `OverlayRepr` gets a LAST field `disabled: Vec<u128>`; copy today's struct to `OverlayReprV2` (Deserialize only, no `disabled`);
   `From<V1> for V2`-style chain or two `From`s into `OverlayRepr`; `from_bytes` accepts `&[1, 2, 3]` and matches. Module doc line "Format: v3 adds hidden ones".
   `sf_save_bevy/src/sections/mod.rs`: `OVERLAY_VERSION` 3 (:57) + doc; `.typed_step(2, |v: OverlaySave| v)` after the step 1 (:271).
   Goldens `sf_save_bevy/tests/golden`: NEVER re-bless `overlay-v2.sfsave`. `tests_formats.rs:322` `CURRENT = "overlay-v3.sfsave"`; bless once with `SF_SAVE_BLESS=1`
   (writes only missing files: also `shapes/sf.overlay.v3.json`; keep v1/v2 json). `overlay_step()` stays `(1 -> VERSION)`; add `overlay_step_from(2)` and a test
   `the_overlay_v2_golden_save_loads...` copied from `the_clock_v2_golden...` (:412). Of the goldens only overlay-v2 holds overlay v2.
   Do NOT change `play()`: every old golden compares its state.
3. `SWB/stream.rs`: resource `HiddenPlacements(Arc<RwLock<HashMap<PlacementId,(WorldspaceId, IndexedPlacement)>>>)` beside `AuthoredPoses` (:212), init + re-export in `lib.rs`
   (:78, :162), filled in the fetch task next to `authored.note` (:1407) from `o.hidden_in(..)`. The key for (3) above.
4. `Streaming`: `spawn_into` returns `None` and `drain_pending` (:1030) drops (debug, release model) when `WorldOverlay` says disabled; `spawn_when_ready` refuses.
   New `pub fn loading(&self, ws, cell) -> bool` = `in_flight` or a request of that cell in `self.fetches`. `in_flight` (:1062) sees only `rt.work`: a fetch that read the overlay
   BEFORE our write would otherwise bring the thing back unseen.
5. The three readers: `valid_members` (stream.rs:2400), `overlay_touched` (`sf_scene_bevy/src/residency.rs:928`), item activate (`sf_physics_bevy/src/stream.rs:439`): `|| is_disabled(id)`.
Tests: `SW/tests/overlay.rs` (copy `overlay_removes_moves_and_spawns` :13): flag + remove, + move_to another cell and back, + spawned, + reset, roundtrip; `a_v2_overlay_loads_with_nothing_hidden`
(copy `a_v1_overlay...` :247 with a local `V2` struct written out by hand: that IS the frozen-bytes test). `SWB/tests.rs` (copy `reload_resident_respawns...` :367): hidden not spawned,
`HiddenPlacements` holds it, `spawn_into` refuses, after `set_disabled(false)` `spawn_when_ready` brings one body. `residency_tests.rs` copy :1408.

## Slice 2, game (one commit): calls and live hide/show
**Script side** (path of `OnDeath`, the closest pattern: a read plus an op)
- `MW/mw_script/src/interp.rs`: `Builtin::{Enable, Disable, GetDisabled}`; `ALL` 34 -> 37; names; dispatch near :816; `Host::set_enabled(&mut self, &Target, bool) -> Option<()>`,
  `Host::disabled(&mut self, &Target) -> Option<bool>`, default `None`. Forward both in `instances.rs` (:594 pattern). `functions.txt:63-65` already `live`.
- `MW/mw_rpg/src/api.rs`: `GameOp::SetEnabled { target, on }` (after :146); `MwWorld::disabled(ctx, target) -> bool` default false; run `Overlay.enabled: HashMap<ActorKey, bool>`;
  `GameRun::disabled(t)`; `set_enabled(t, on)`: key = `env.actor(ctx, t)`, `None` (player, carried stack, nobody) = nothing; no op when the state already is `on` (called every tick).
  Key by `ActorKey`, not `Target`: a script's self (`Ref`) and its own name (`Actor`) must agree. `script_host.rs` (`on_death` pattern, `bind`) and `runner.rs` (:349).
  New variant breaks exhaustive matches: `mw_rpg/tests/fargoth.rs:276`, `tests/main_quest_trace.rs:523`, `dialogue.rs:1148 apply`; add it to the console's target list (:997-1004).
- `MW/mw_rpg_bevy/src/dialogue.rs`: `Rpg.world_overlay: Option<WorldOverlay>` (an `Arc`; set once by a system when the resource is there); `View::disabled` reads it through
  `self.target`. `apply`: `SetEnabled` -> key -> `set_disabled(PlacementId(key.0), !on)` at once (the next tick and a save agree); if it changed, push the id to `rpg.toggled`.
**World side**: core `MW/mw_walkers_bevy/src/hidden.rs` (`Resource Toggled(BTreeSet<PlacementId>)`, takes `(world, id)`); glue `MW/mw_rpg_bevy/src/hidden.rs` beside `breakable::add` gives it
the markers it cannot see (`LiveRoot`, `DoorPivot`, ...) and "in a talk" as a `Resource` of fns. Exclusive `FixedUpdate` system after the script ticks and
`send_ai_pushes` (:1443): move `rpg.toggled` in, then per id read the overlay (the LAST word of the tick wins; hide+show in one tick changes nothing) and keep the id until done:
- Want hidden: actor -> `ScriptFight::Stop { actor }` once (ends both sides, `script_fights.rs`). Wait while `ActiveTalk.talk.speaker` is it (trap 5) or the cell is `loading`.
  Find the root by marker; none and nothing loading -> `hide_covered` (scene-drawn), clean up, done. Found and cell Active -> `despawn_from(world, spawners, ws, cell, id, root)`;
  store the returned placement in `HiddenPlacements`. `None` while not loading = unlisted: despawn by hand (precedent `follow_doors.rs` `take_out`). Cell only Near: wait.
- Want shown: root exists -> done. Placement = `overlay.placed(id)` else `HiddenPlacements`; cell = `streaming.partition(ws).cell_of(pos)`; `loading` -> wait;
  level Near/Active -> `spawn_when_ready` (shape: `breakable.rs` `spawn_live`); Unloaded or unknown placement -> done (the next load has it; debug line).
| class | out | in |
|---|---|---|
| actor | marker `CharacterPlacement` + `BodyCell` (ws, cell); `despawn_from` | `spawn_when_ready` at the overlay pose (`ActorPoseHook::deactivate` wrote it) |
| item, carried light | `ItemPivot`; `despawn_from` (hook writes a moved pose; flag survives `move_to`) | same |
| container, broken-able static | `LiveRoot`; `despawn_from` | same; contents stay keyed by id |
| door | `DoorPivot` | same |
| fixed light | `LightAnchor`, or its `ItemPivot` | same |
| activator | add `ACTIVATOR` to `ROOTED_CLASSES` (`mw_scripts_bevy/src/lib.rs:238`), then `LiveRoot`; its doc comments. (I) nothing reads an activator's direct parent: run its interaction tests | same |
Cell of the non-actors: `ActivePlacements` has only its `LIVE_CLASSES`; else climb `ChildOf` to the `StreamCell`. TRAP: `despawn_from` wants the TOP entity of the placement (child of a batch);
if a marker sits lower, try its parent, but never pass the batch itself: it accepts it and despawns everybody in it. Assert in a test that a neighbour in the same cell survives.
- Tier 0: when an actor's hide is done, `mw_walkers_bevy` `pub fn forget_hidden(world, id)`: `ResidentActors::away_mut().remove`, `AiLogical::remove(ActorKey)`. (`despawn_from` puts it in `away`
  via `deactivate`.) So nobody walks a hidden person; directives stay. A bodiless one keeps its last written cell place, not the exact metre: as today's cell crossing.
- `follow_doors.rs`: `set_out` skips a disabled `id`; `cross_with_leader`'s `coming.retain_mut` drops one hidden on the way AFTER `take_out`. Without it `bring_in` never ends and holds the black screen.
- `talk_requests.rs`: a forced greeting of a hidden actor does nothing.
- A load replaces the overlay inside the lock and `reload_resident` refetches: clear `Toggled`; no migration of entities needed. `mw_saves_bevy/src/lib.rs:502` writes through the resource it only reads, so the `Arc` stays.
**Tests** (made-up records)
- `mw_script/src/interp_tests.rs` (:626 pattern). `mw_rpg/src/tests_script_host.rs` (:274 pattern): `Disable` then `GetDisabled` = 1 in the same run, by self AND by own name; a second `Disable` makes no op;
  `player->Disable` nothing; a rolled-back run leaves no op.
- `mw_rpg_bevy/src/dialogue/script_fights_tests.rs` fixture (`records`, `world`, `scripted`) -> `hidden_tests.rs`: a script hides itself, its next tick still runs and shows it again.
- `mw_walkers_bevy/src/link_cross_tests.rs` `scene_with` + `settle_steady` (real streaming, `pub(crate)`): hide/show one of two bodies, neighbour stays; hide while loading; cell unloaded, hide, load: none,
  enable: one body; hidden before the load then shown in the loaded cell; stored tier-0 actor hidden: no body, no store entry.
- `follow_doors_tests.rs`: a follower hidden during the fade: the screen opens, no body. `tests_breakable.rs` `app()` for a container and an item: hide, show, contents kept; hide then break: `is_removed`, show brings nothing.
- save: hide, `to_bytes`/`from_bytes`, reload (`tests_breakable.rs:333` does this shape), enable: back.
## Slice 3, small, may wait
Index the unscripted doors, activators, items, lights a `Disable`/`Enable`/`GetDisabled` names (`Script::walk_calls` + INFO results -> a name set; `base_targetable` || in it, `local_scripts.rs:221`).
Until then the call logs once "names nothing". Count them on the real data before building.
**Stays for the next load:** a scene-drawn static. `Streaming::hide_covered` (stream.rs:990) is one way, needs no entity, and leaves its collision; there is no way back while the cell lives. So statics do both
at the next load, except the listed breakables, which hide live. They cannot be named before slice 3 and STAT records hold no script, so nobody notices in slices 1-2.
**Docs:** `engine/streaming.md`, `saves.md` (v3), `rpg-and-scripting.md`, `nav-and-ai.md`; `scripting-adapter.md:219`; ledger `dialogue-quests.md`; ROADMAP row DQ-7. One more needs: a script.
**Owner check:** after a skipped character creation, who is missing in Seyda Neen (scripts that hid nobody before now do).
