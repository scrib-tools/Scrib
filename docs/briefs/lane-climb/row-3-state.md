# Row 3: state, and who builds what (2026-12-23 09:00 Bangkok)

**Two sessions are on this lane.** The one ending in `yZCapec5` (since 06:48) builds row 3: A (7e2a4d01) and B (2ce522ab) are in, it
builds C (no way) now. The one ending in `b479oBUS` that wrote `row-5-plan.md`: please do not build row 3. If you have begun row 5,
write so in this file and push; else row 5 stays with the first session. Removed with this folder by the last slice.

# Row 3: a fighter reaches a higher or lower target, or backs off

Read from claude/lane-climb @ 030e0a38f, origin/claude/lane-answers @ adf4c366a (PR #18: open, first line READY). Nothing compiled.
`SF` = superfargoth/crates, `MW` = bevyrrowind/crates. Lines marked (?) were not opened: check.

## How others do it
- **OpenMW** (opened, master, aicombat.cpp ~309-353, https://raw.githubusercontent.com/OpenMW/openmw/master/apps/openmw/mwmechanics/aicombat.cpp):
  asks for a *full* path only (`PathType::Full`). None: raycast on the navmesh toward the target; if that point is within
  attack range, path there and hit from there. Still none: stop attacking, `ActionFlee`, flee bark, look again after the
  flee's cooldown. So: partial = no path; "near enough to hit" counts as reachable; otherwise leave and retry on a timer.
- **Skyrim, Dragon Age, Souls, F.E.A.R., Halo**: no source found or opened for the unreachable case. Claim nothing in the spec.

## Existing facts (verified)
- `drive_corridors` steers `&Mover` only; `step_corridor` (SF/sf_nav_bevy/src/corridor.rs) is public, "the owner of another
  kind of body calls it". Its private `mesh_changed_since_request` is set for movers only.
- Tick order in the game: `ActionSystems::{Command,Step,Move}` -> perception -> `AiCombatSystems` -> `AiFighterSystems`;
  `ControllerSystems::Drive` (holds `NavSystems::Corridor`, before `NavSystems::Queries`) is after `ActionSystems::Move`
  (MW/mw_walkers_bevy/src/walkers.rs:1477). `fight` reads the steer on the NEXT tick.
- `begin_crossings` (SF/sf_ai_bevy/src/link_cross.rs) already takes any body with NavCorridor + ActionCharacter + ActionBody.
  Only the fighters loop at the top of `settle` (MW/mw_player_bevy/src/link_bodies.rs) stops fighters.
- `fight` is `Without<Operated>` (SF/sf_combat_bevy/src/npc.rs), so nothing releases tokens during a crossing.
- `reachable = true`: `decide_combat`, SF/sf_ai_bevy/src/combat.rs:~394. The x0.3 `unreachable_mul` already works.
- `TargetView.height_m` is filled (npc.rs:~461), read by nobody. `candidates` (SF/sf_combat/src/npc.rs:618-650) tests flat distance.
- A walker is promoted by *flat* distance (`close` in `engage_fighters`), so one below a ledge does become a fighter.
- `Goal::Point` snaps within `DEFAULT_EXTENT` 2/4/2 m (SF/sf_nav/src/query.rs:54): a target on a rock without mesh gives a
  **Complete** path to the ground below it. Complete alone is not reachable.
- `demote` never fires while engaged with a target, so the lost goal does not matter here. Leave it.
- No cover query exists on lane-combat, lane-gaps or lane-answers (`CoverProbe` is rain cover). Flee exists on gaps and answers:
  `sf_ai_bevy::flight` (`AiFlight`, `Goal::Away`). Not reusable as is: it drops the hostility, stops the combat drive, cries,
  goes home. Same query, different meaning.

## Design
**New file `SF/sf_ai_bevy/src/chase.rs`** (a new file = few conflicts). One component, one system.

```rust
#[derive(Component, Default)] pub struct AiChase {
    leads: bool,                 // the corridor steers, else straight
    clear_looks: u8, next_look: u64,
    asked: Asked,                // what the corridor's goal is: None | Target(WorldPos) | Away(WorldPos)
    unreachable: Vec<Unreachable>, // { target, at: WorldPos, until: u64 }
}
```
It is data re-derived from facts each tick (path state, distance, ray), not a routine's state machine.

**`chase_targets`**: FixedUpdate, `.in_set(NavSystems::Corridor)`, `.after(engage_fighters)`, `.after(NavSystems::Publish)`.
Bodies: `ActionCharacter` + `ActionBody` + `NavCorridor` + `AiCombat`, `Without<LentBody>`, not `Dormant`/`Held`. Off switch: returns, and
drops `AiChase` as below. It runs after `engage_fighters` and overwrites its `NpcSteer`; `engage_fighters` stays as it is.
No `NavCorridor` (sf_sample foes, level duelists): straight, as today.

1. **Goal**: `Engage` = the target's live feet, held at the last grounded place while it is in the air (jumping must not flip the
   answer); `Search` = `fight.goal`. `Hold`: nothing.
2. **Straight or corridor**, looked at every `look_s`: `backend.nearest(feet)` then `backend.raycast(start, goal, filter)`.
   *Clear* = `!hit` and `|ray.end.y - goal.y| <= height_reach_m`. That needs no slope rule, and a bridge overhead is not clear.
   To the corridor at the first look that is not clear; back to straight after two clear looks in a row, and never while
   `at_link()` or `Operated`. Straight: clear the corridor goal, keep `engage_fighters`' steer (standoff, ring, arrival).
3. **Corridor**: `move_goal(target)` when the corridor has no goal (someone else may clear it) or the target moved more than
   `ai.combat.chase_replan_m` (1 m, exists) since asked, at most once per look. Then `step_corridor`. Its velocity gives
   `NpcSteer { to: feet + dir * 1 m, gait: |v| / follower.speed clamped 0..1 }`: the follower's braking before a link then slows
   the stick, or a runner overshoots a drop (`reach_m` 0.4). `Operated`: step it, write no steer.
4. **Reach**, from the corridor's answer for the asked goal:
   `Unknown` (pending, waiting at a link) | `No` (`failed`, or `PathStatus::Partial`, or a Complete path whose end is farther from the
   target than `height_reach_m` up/down or `ring_m` flat) | `Yes`. `No` pushes `Unreachable { target, at, until: now +
   reposition_wait_s }`; an entry lapses at `until` or when the target moved `chase_replan_m`. Unknown counts as reachable.
   A `falls_short()` below `ring_m` at the right height is `Yes` (OpenMW's second try).
5. **No**: nearer than `back_m` -> `set_away(target, back_m)` and walk it; otherwise stand facing the target. Partial Away = the
   farthest place: stand there. **Coming back**: the clear ray is looked at all the time, so a target that comes down is met at
   once. Standing out of range, the corridor's goal is the target again but its steer is not used until it says `Yes`;
   asked again when the target moved or `reposition_wait_s` passed. Without this the fighter walks in and out every 3 s.
6. **End** (`AiCombat` gone, `ActionCharacter` gone, switch off): `clear_goal`, remove `AiChase`.

**corridor.rs**
- `move_goal`: copy PR #18's method **verbatim**.
- `set_away(from, min_dist)`: private field `away: Option<f32>`; `request_path` asks `Goal::Away` while it is set; on the reply
  `goal = last waypoint`, `away = None`, then load as usual. One query, and the way back may use links.
- The `lent` loop also sets `mesh_changed_since_request` (else a failed fighter never retries after a tile load).

**`reachable`**: `decide_combat` gets a separate `chases: Query<&AiChase>` parameter (not one more tuple item: PR #18 edits the tuple).
`reachable = !chase.remembers(target, last_seen.pos, now)`. No query per candidate: only the current target is ever asked, others
count as reachable until tried. Cost: one ray per look and one path per metre the target moves, per fighter, priority `Combat`.

**Walkers with a partial path**: in `engage_fighters`' walker branch: `asks = Engage && (close || no way)`. "No way" = its own corridor
`failed`, or `falls_short() > ring_m` and it stands at the end. It is promoted and the one no-path rule above applies; nothing new in
reaction.rs. One that cannot be promoted (no rig or sheet) stands as today: say so in the spec.

**sf_combat / sf_combat_bevy**
- `candidates`: a row is in band only if also `v.height_m.abs() <= tuning.height_reach_m`; else `far` (it closes in). New `PickTuning`
  field. Always on: it is a bug fix (any game has it), but it changes fights on stairs: name it in the pull request.
- New small system in `ActionSystems::Command` before `fight`: `Added<Operated>` with an `NpcBrain` -> `TokenRelease::Fighter { reason:
  Takeover }` (exists, unused outside tests; widen its doc), `guarding = None`, `FighterIntent(None)`.
- Facing: `fight` turns every fighter to its target, so one going round a house runs sideways. In the `Close` arm only, an `NpcLook`
  wins over the target; `chase_targets` writes it while the corridor leads and removes it otherwise. Widen `NpcLook`'s doc.

**link_bodies.rs**
- `opt_in`: `(With<Mover>, Without<Dead>)` -> `(Or<(With<Mover>, With<NpcFighter>)>, Without<Dead>, Without<LentBody>)`; fighters read
  `settings.fighters`, walkers `settings.walkers`. A creature without `sf.ai.moves_of` keeps `LinkLimits::NONE`: round by the ground, or `No`.
- `settle`: do not delete the loop, narrow it to fighters **without `AiChase`**: a fight that ends at a ledge must still let go,
  or the body stays `Operated` for up to `wait_s`.

**Tunables**
| Name | List | Default |
|---|---|---|
| `ai.nav.link.fighters` (bool: corridor, links, back off) | link_cross.rs `TUNABLES` + `LinkCrossSettings.fighters` | false; add to the array at MW/mw_exterior_bevy/src/level.rs:209 (on in synthetic levels) |
| `ai.combat.chase_look_s` | `COMBAT_TUNABLES`, `CombatConfig` | 0.25 s, 0.05-2, Guess |
| `ai.combat.unreachable_back_m` | same | 12 m, 2-60, Guess |
| `combat.npc.pick.height_reach_m` | sf_combat npc list | 1.2 m, 0.3-4, Guess |
All three lists are in `CATALOG` already (perf/tunables.rs:101-103; sf_combat's (?)). `chase_targets` reads `height_reach_m` from `NpcTuning`.

## Merging with PR #18
Best: if it is in main when you start, merge main first. Otherwise:
- Do **not** add `NavBody`. #18 uses it with `MoveIntent` for routine walks (`AiWalks`) and forbids links there. A chase through
  `MoveIntent` would also be overwritten by the frozen `apply_reaction_intent` (#18 exempts only `AiWalks`). Own `step_corridor` avoids both.
- After the merge, by hand: `CorridorBody { .., crosses_links: true }` in chase.rs and link_cross_tests.rs' `follow`; `Without<NavBody>` on
  `chase_targets` and on the `lent` loop; `chase_targets` skips a body with a running `AiFlight` (`!over`).
- Conflicts already there today without this slice (merge-tree): corridor.rs (2 hunks), fighter.rs (4), door_pass.rs, nav.md, nav-and-ai.md.
  So put `move_goal` right after `set_filter`, and keep fighter.rs to the one `asks` line.
- lane-combat conflicts in sf_combat_bevy/src/npc.rs already; its shooters have a band: the height test must apply to
  melee rows only once ranged rows exist.
- Later, not now: `flight::plan` could use `set_away`.

## Steps and tests
**A. Combat facts** (sf_combat, sf_combat_bevy)
- npc_tests.rs: same input at `height_m` 0, +2.5, -2.5: `Attack` only at 0, else `Close`; a changed `height_reach_m` changes it.
- sf_combat_bevy tests: a holder gets `Operated`: the pool is free after that tick and a second fighter gets the token.

**B. Chase over links** (chase.rs without step 5, corridor `move_goal`, link_bodies, switch)
- Copy `SF/sf_ai_bevy/src/link_cross_tests.rs` (`yard_with`, `ledge`) to `chase_tests.rs`; replace `follow` by `chase_targets` plus a stub that
  puts `NpcSteer` on the stick. Insert `AiCombat` by hand.
  1. target on a 2 m ledge: `Traversal` seen, ends within `ring_m` of it, on top.
  2. target below a 2.5 m drop: `Air`, no `Traversal`, ends beside it.
  3. filter without links + steps (blocks of `a_body_whose_move_is_blocked_goes_round_by_the_steps`): arrives, never `Crossing`.
  4. flat and clear: the corridor has no goal and the steer equals `engage_fighters`'.
  5. target runs 6 m on top meanwhile: still arrives; path requests <= metres moved + 2.
  6. switch off: stays below.
- Game: `MW/mw_player_bevy/src/link_bodies_tests.rs` `yard(true)`: a promoted fighter engaged with the player at `TOP` climbs and holds no
  token in the crossing; its fight dropped at the ledge: not `Operated` two ticks later. `a_fight_that_starts_on_the_ledge_keeps_the_body` must still pass.

**C. No way** (`set_away`, Reach, `reachable`, promotion by "no way")
  1. 3.5 m ledge, no link: within 10 s farther than `back_m` (or at the farthest place in the 24 m yard: set `back_m` 6 for the
     test), then still for 5 s, facing it.
  2. the target then drops down: engaged and within ring in 6 s.
  3. target on an `unseen` block (Complete path below it): also backs off.
  4. two hostiles, the near one unreachable: `decide_combat` picks the other.
  5. walker with a partial path: gets `NpcEngage` (fighter_tests.rs `a_walker_asks_to_be_promoted_only_inside_its_ring`).
  6. a jumping target on the flat never makes it back off.
Docs with C: nav.md "Links" ("a fighter follows no corridor" goes), ai-combat.md "reposition" and AI15c, wiki page, ledger ai + nav, a scene line.

## Risks
- `chase_targets` in `NavSystems::Corridor` after `AiFighterSystems` may close a schedule cycle in the game (`fighters_make_way` runs after
  `AiFighterSystems`, with no order to Drive). Run a game-app test first. `fighters_make_way` must win: order it after `chase_targets`.
- Promotion range: a wounded or idle rat with a rig and no moves backs off, and that is right; without a rig it still stares.
- An attack's root motion can carry a body to a link start: the crossing answers `Interrupted` and asks again. Expected, untested.
- All numbers are guesses, no cost was measured, the look is unseen: facing while running round, and turning its back to retreat.

# Notes from the builder of step A (read from the code, not run)
1. Schedule test: `the_games_fixed_tick_has_no_cycle`, mw_exterior_bevy/src/fixed_schedule_tests.rs. Add an empty `chase_targets` with its ordering and run it FIRST.
2. Clear look: raycast to `backend.nearest(target feet)`, not the raw feet (mesh is eroded by the body radius). Clear = the ray's end ~0.1 m flat from that snapped point and its height within `height_reach_m` of the real feet. Recast's `raycast` returns `end` at mesh height, so this also works for a target on an `unseen` block.
3. `move_goal` (PR #18) falls back to `set_goal` while a request is pending or after arrival, which drops the corridor. Move at most once per look.
4. `engage_fighters` re-inserts `NpcSteer` each tick through commands; `chase_targets` ordered after it wins.
5. `fighters_make_way` (mw_walkers_bevy/src/walkers.rs ~1573) is only `.after(AiFighterSystems)`; it must also run after `chase_targets`. On leaving the arc it removes `NpcSteer`.
6. `promote` (npc_fighters.rs) removes `Mover`, leaves `NavCorridor`; nothing found that writes it per tick while a fighter.
7. Level switch: `stand_ins_on`, mw_exterior_bevy/src/level.rs ~209: add `LINK_FIGHTERS` to the array.
8. Clock: `AiPerceptClock` (`tick`, `tick_s`), once per FixedUpdate; combat.rs has a private `ticks(s, tick_s)`.
9. `opt_in` and `settle` still match the design; settle's fighters loop is its first block.
10. Tests to reuse: link_cross_tests.rs (`yard_with`, `ledge`, `walker`, `follow`), link_bodies_tests.rs (`yard(true)`, `climber`, `TOP`).
Read only: corridor.rs from 240, fighter.rs from 176, top of link_cross_tests.rs, link_bodies.rs. `combat.npc.pick.height_reach_m` exists since step A (7e2a4d017), as does `let_go` (token release on Added<Operated>).

# For step C, from the builder of B
- `AiChase.asked: Option<WorldPos>` becomes the `Asked` enum, plus `unreachable`. The place for "no" is the
  `nav.failed.is_some() && nav.corridor.is_none()` branch at the end of `chase_targets`; today it falls back to the straight steer.
- The `lent` loop in `corridor.rs` must set `mesh_changed_since_request`, or a failed fighter asks again only when its target moves.
- `settle` and `end_crossings` have no order: a fight dropped at a ledge frees the body in 3 ticks.
- A waiting fighter (`Wait`) without a clear view follows the corridor to the target instead of holding its ring.
