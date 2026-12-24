# PERF brief: `mw_player_bevy` (P), `mw_interaction_bevy` (I)

(23 December. Rules: `docs/briefs/lanes/PERF.md` on `claude/orders`. "(G)" = guess, check first. Shares are from the laptop's trace. Read in code, nothing run.)
Paths are relative to `bevyrrowind/crates/<crate>/src`. Lane `gaps` owns both crates. `sf_interaction_bevy` belongs to lane `solid`, only after agreement with `touch`.

## 1. System counts
Counted from every `add_systems` in non-test code. These match the distinct names in the traces, plus the systems held back by a condition.

| Schedule | P | I |
|---|---|---|
| FixedUpdate | 41 (the trace shows 42 names; `surface_fx::drawn` is a condition) | 13 (12 traced + `breakable::sync_rules`) |
| Update | 46 (45 traced + `poise::redress_on_override`) | 26 (23 traced + `sync_snuff`, `sync_sit`, `reinsert_changed`) |
| RunFixedMainLoop | 4: `regrid`, `face_view`, `aiming::decide`, `aim_shots` | 1: `latch` |
| PostUpdate | at least 12, not traced; `use_gesture` and `ladder_climb` not read | 0 |

- `dev` and `debug` features add `dev_break` and `toggle_gizmos`.
- **Headless count** (bevy_ecs-0.20.1 `src/schedule/schedule.rs`):
  - `Schedule::systems()` (:704) yields `(SystemKey, &ScheduleSystem)`. It returns `Err(ScheduleNotInitialized)` until the schedule was initialized or run.
  - `systems_len()` (:745) works before that from the graph. After the first run it counts the executable, which includes the inserted sync points (G).
  - `Schedule::initialize(&mut world)` (:612) builds it without running.
  - So: build the app, then `app.update()` once, or `initialize` for FixedUpdate, which may not tick in the first frame. Filter `system.name()` by the crate prefix (G: the exact name type).

## 2. Systems worth touching, largest first
Share = ms in the trace; use it only as a proportion.

| System | Share | With nothing changed | Smallest correct fix | Risk | Counting test |
|---|---|---|---|---|---|
| P `update_focus` lib.rs:1356 | 0.083 | The `owner` closure walks all of `placements.loaded`. Each entry costs a string compare, a `WorldspaceId` clone and a hash (`PhysicsStreaming::body`, stream.rs:306). It also walks all actors | `Local` map body -> handle for the current worldspace. Verify a hit in O(1): `s.body(ws, id) == Some(body)` and `loaded.contains_key`. Else scan and store. Clear on a worldspace change | BodyIds are per world and may be reused, so the verification is required. A body without a placement still scans each frame; do not cache that "none" without an invalidation. Nobody reads `Focus` change ticks (grep) | `looking_at_one_thing_scans_once`: 5000 made-up placements, 100 frames, scan counter = 1; then the body is removed and its id reused: right answer |
| I `light::apply_anchors` light.rs:506 | 0.061 | `Or<(Added<PointLight>, Added<MeshMaterial3d..>, ..)>` checks every mesh in the world. Hits are then dropped unless their anchor is unlit | If no `LightAnchor` is unlit, skip `p0`. Else walk the descendants of unlit anchors and test each with `p0().get(part)` | Use an early return *inside* the system, not `run_if`. A light going out is `Changed` and walks all its parts anyway. Late parts under an unlit anchor must still go dark | `no_light_out_looks_at_no_part`; `a_part_that_arrives_late_under_a_dark_light_is_dark` |
| P `start_rig_builds` creature_fighters.rs:188 | 0.025 | Walks all walkers; two string compares each, plus a map lookup per creature | Pending list in a `Local`, fed by `Or<(Added<CharacterBody>, Added<Mover>)>`. Drop an entry once its skeleton is known; keep it while the `Animator` is missing | Feed the list *before* the `SheetClips` early return, or arrivals are lost. `demote` and `settle` re-add `Mover`. Check that nobody rewrites `CharacterBody` in place (G); if so use `Changed` | `known_creatures_are_not_looked_at_again`: 500 walkers, 100 frames, 0 looked at; one whose animator comes 5 frames late still builds |
| P `fp_eye::tune` :52, `fp_feel::tune` :44, `player_view::tune` :32, `aiming::tune` :61 | 0.020, 0.019, 0.006, 0.004 | Each reads every value through `id_of(def)`, builds a params struct, then compares | Section 4 | Section 4 | Section 4 |
| P `controls_active` lib.rs:1131 with `guard_fall` lib.rs:1073 | 0.001 + 0.003, plus a command and a sync | `guard_fall` writes `mode.last_ground` every grounded frame, so `PlayerMode` is always changed. `controls_active` then inserts `ContextActivity` each frame, which triggers bevy_enhanced_input's `On<Insert<ContextActivity>>` observer (context.rs:374) | Query `(Entity, &ContextActivity<PlayerControls>)`; insert only when `**activity == mode.paused`. Drop the `is_changed` test | It must stay a comparison. `sf_death_bevy` (:290) sets ACTIVE on revive, and today's constant re-insert is what repairs that while paused. Keep `Without<Dead>` | `a_standing_player_gets_no_new_activity`: observer count 0 in 100 frames; revive while paused: inactive again |
| P `finish_rig_builds` :239 | 0.001, and it caused `moves::refresh` 0.182 (fixed) | `as_deref_mut` marks `ActionRules`, `CombatData`, `TacticsBook` | **Merge e2ff83565** | - | comes with it |
| P `drive_hud` hud.rs:172 | 0.007 | Builds label strings, a `Vec` and the prompt every frame, then `set_if_neq` throws them away | Keep the raw inputs (rounded bars, heading, target + extras, language) in a `Local`; build strings only when they differ | A language change must rebuild | `a_still_hud_formats_nothing`: format counter 0 |
| P `link_bodies::opt_in` :77 | 0.003 (fixed) | With `settings.walkers` on: `stats.view` + `vitals_of` for every walker each tick | Compare the cheap parts first; then spread by tick number | Spreading delays link use by some ticks: behaviour, so behind a switch | 500 walkers, one tick touches 500/N |
| P `vitals::refresh_vitals` vitals.rs:149 | 0.003 (fixed) | Its tail scans *all* `Stats` to clear `inputs.combatant`. `combatant.fighter.vitals = ..` marks `Combatant` each tick | Clear only owners linked last tick and not now (`StatIndex`); write vitals only if different | `link.written` must still be set each tick: `return_differences` takes it. Check no sheet is loaded with `combatant = true` (G) | `500_bystanders_are_not_read`; `Combatant` unchanged over 100 still ticks |

Small ones to take along:
- `apply_mode` lib.rs:858 writes `free.enabled = false` every frame. Write only if true.
- I `furniture_carry::gate` and `ladder::gate` call `pending.uses_mut()` every frame, which marks `PendingUses` changed.

## 3. Sets that can get one condition
Bevy evaluates a set's condition once, just before the set's first system. `run_if` leaves a skipped system's change ticks alone, so `Added`/`Changed` catch up later. A skipped `MessageReader` loses what is older than two updates.

| Set | Condition | Systems | Notes |
|---|---|---|---|
| Fighters (fixed) | `any_with_component::<NpcFighter>` | `bring_out`, `demote`, `settle`, `bury`, `mark_dying` | A lent body carries `NpcFighter` too, so `settle` is safe. Leave `opt_in` and `promote` out. `promote` inserts earlier in the same chain, so a new fighter is seen that tick. `mark_dying` reads `CombatantDied`: deaths before any fighter existed do not concern it. Nothing to clear |
| Armed fighters (fixed) | `NpcFighter` or `Sparring` exists | `feel_crowd`, `arm_fighters` | `roll_packs` instead: `npcs_shoot()`. `write_reach` stays: it serves `AiCombat` |
| Dummies | `any_with_component::<TrainingDummy>` | `engage`, `dummy_sheet` (fixed); `dummy::arm`, `release`, `mark_boss` (Update) | `refill` (reads `HitLanded`, `CombatantDied`) also queries the *player*: read dummy.rs:367-400 before adding it. `prime_knockdown` and `prime_lethal` act on the player and must run once after disarming to put `min_tier` / the lethal flag back. Not in this set |
| A hit landed (fixed) | `on_message::<HitLanded>` | `combat_noise::report_hits`, `hit_tint::request_staggers`, `hit_feel::show_hits` | The condition has its own cursor and runs every tick, so nothing is missed (G: confirm in `condition.rs`). `combat_uses` also needs `HitFeelCue`: use an "or". Today each carries 2-3 `resource_exists` conditions; call `add_message` in `add` and drop those, else `on_message` fails where the message is not registered |
| Index changes (I, fixed) | `on_message::<IndexChange>` | `links::restore`, `object_states::restore` | Keep their order before `InteractionSystems::Apply` |
| Furniture at rest (I, fixed) | `on_message::<FurnitureRested>` | `follow_rested`, `settle` | Keep `settle` after `follow_rested` |
| Pending uses (I, Update) | `PendingUses` not empty | `furniture_carry::gate`, `ladder::gate` | No reader. Needs a read accessor in `sf_interaction_bevy` if there is none (G) |

- A condition for a *single* small system probably only swaps a hand-off for an inline check (G). Do sets first.
- The four `log_indexed` (bash, index, door, light) can become one system: 3 fewer.

## 4. The `tune` systems
**All of them:** Update: `fp_eye::tune`, `fp_feel::tune`, `player_view::tune`, `aiming::tune`. FixedUpdate: `fp_eye::tune_facing` (fp_eye.rs:64, every `ActionCharacter`), `dodge_sprint::tune` (:15). In I: `furniture_carry::allow` (:83) reads one switch per frame. Already guarded: `combat::read_tunables`, by `Tunables::revision()`.

**Existing mechanism** (`superfargoth/crates/sf_tunables_bevy/src/lib.rs`):
- `add_tunable(&DEF).bind_resource(|r, v| ..)` (:489) keeps the generation it last applied and marks the resource only when it applies. It is one `PreUpdate` system per resource *type* (`run_resource_binds`, `TunableSystems::Bind`). `sneak_use.rs` already uses it.
- `bind_component` (:519) also covers newly added components, but makes one system per *tunable*. Wrong here: it would add dozens.
- `tunable_changed(id)` (:217) is a condition for one tunable.

**Fix:** one Update system for the four camera ones and one FixedUpdate system for the other two. Condition: `Tunables::revision()` differs from the last seen, or an `Added<PlayerCamera>` (`Added<ActionCharacter>`, `Added<PlayerInput>`) exists.
- Keep the order before `CameraSystems::Fov` and before `near_plane`, which still runs every frame.
- Without a store the declared defaults must still be written once.
- Grep first for other writers of `cam.params.{eye,feel,aim,zoom}` and `settings.fov_world`: today's constant rewrite hides them.
- `apply_mode` removes the camera component when the player goes off, so the next one counts as `Added`.

**Test:** `a_still_store_is_read_once` (100 frames, body ran once), then a changed value and a camera spawned later each run it once. The existing tests in these files stay.

## 5. Order of commits
1. P: merge e2ff83565 from `night/batch6`. BENCH: walkers' link rules are no longer worked out each tick.
2. **Done.** P: `controls_active` compares, `apply_mode` writes only on a change. BENCH: one command and one input observer less per frame while standing or walking.
3. **Done.** I: `apply_anchors`. BENCH: no scan of all meshes while no light is snuffed.
4. **Done**, with the last body only, no map (a body's id is never reused within one world; "nobody's" is remembered until the placements or bodies are written). P: `update_focus`. BENCH: aiming at a wall, door or item in a full town.
5. **Done**; the fixed one still compares every tick, since `sf_combat_bevy` (npc.rs:502, :709) writes a fighter's `view_turn_limit` and counts on the reset. P: `tune` merged and conditional; Update -3, FixedUpdate -1. BENCH: tunables are no longer looked up every frame.
6. **Done**, fed by `Changed<CharacterBody>`: `sf_character_bevy` (lib.rs:1058) writes a swapped body in place. P: `start_rig_builds` pending list. BENCH: known creatures and people are not walked each frame.
7. **Done**, in two commits. `write_reach`, `refill`, `prime_knockdown`, `prime_lethal` and `land_knockdown` rest too: their conditions name everything they look at, and the two primes run once more after disarming. `opt_in` and `promote` still run. P: fighter, dummy and hit sets. BENCH: fixed step with nobody fighting.
8. **Done**, a condition per system instead of one per set: the two `restore` have no common order after the fixed-tick writers of `IndexChange`. I: index, furniture and pending-use sets; log systems merged. BENCH: fixed step and Update with nothing used.
9. **Done**, in two commits (`drive_hud` without a `Local` copy of the bars: the view holds their numbers; `refresh_vitals` reads all sheets once more when one came or went). P: `drive_hud`, then `refresh_vitals`. BENCH: HUD with nothing changing; stats of bystanders.
10. **Done** without the spread: `opt_in` asks the cheap parts first and then the health alone, one read for a walker that may cross (every `Stats` counts as changed each tick, `sf_stats_bevy` `tick_sheets`).

Each message carries the section 1 counts before and after.

## 6. Ruled out
- `await_ground`: one empty query; a `run_if` would keep a stale `waited` and end the next wait too soon.
- `furniture_carry::grab`: must drain `FurnitureRefused` and `CarryFeedback` each frame, else a new wish may see an old refusal.
- `grab_cursor`, `show_hud`, `show_stance`, `follow_worldspace`, `list_open`, `hide_focus`, `sync_clock`, `follow_tuning`, `near_plane`: already write only on a difference.
- `fit_blades`: walks combatants only.
- `latch`, `candidates`, `commands`, `face_view`, `decide`: must run, they carry input.
- `sneak_uses`: scans actors only while sneaking.
- `link_sheets`, `dress_poise`, `dress_armour`, `tag_crosshair`: `Without`/`Added` queries, normally empty.
- `regrid`, `obstacle`: the player moves; one entity.

**Other crates, one line each**
- `sf_physics_bevy` (laptop): `PhysicsStreaming` has no body -> placement lookup; with one, commit 4's map goes.
- `mw_scripts_bevy`: `track_player` (lib.rs:362) builds two strings and marks `ScriptPlacements` changed every run.
- `mw_walkers_bevy`: `lead_in::seat_leads<PlayerFeed>` is registered from P `held.rs` but belongs to `life`.
- `sf_interaction_bevy`: `fire::step` 0.016, `focus::focus` 0.004 (fixed): lane `solid`, after `touch`.

---
**Not checked:** PostUpdate systems in `use_gesture.rs` and `ladder_climb.rs`; the bodies of `dummy::refill` and `fighter_arms::write_reach`; how costly a `RecordId` clone is.
