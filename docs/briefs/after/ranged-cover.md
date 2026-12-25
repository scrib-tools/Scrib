No scene yet: `level-cover-yard` is not built. Switch `ai.cover.enabled` (off). On, people whose class has a row in `records/cover.ron` may use cover when they shoot; nobody has seen it.
SHEET FOR THE OWNER: docs/reviews/sheet-ranged-cover-2026-12-25.html

**What works, by tests (no game data)**
- In a made-up yard a shooter runs behind a wall, waits, steps out, shoots, steps back; it leaves when the foe comes round. Two never share a place.
  There a stand-in shoots, not the real fight brain.
- Switch off, no style, or no wall: the same steps as before, tick for tick.
- New: who takes cover is a file, `bevyrrowind/base/records/cover.ron` (guards, archers, casters gladly; townsfolk seldom; people who charge, and creatures, never).
  Keys as in `temperaments.ron`. A level actor's `cover: Some("glad")` wins over it; an unknown name is one error line.

**In `claude/after` since 935ce9314** (25th, 18:35 Bangkok), off. Whoever goes on: this branch, start with 1 below; until 1 and 2 stand the switch is not worth trying.

**Not proven:** the real brain moving a body to cover; several archers sharing 2 shooting tokens; any of it on screen.

**Left of slice 2, in this order**
1. A fighter that loses its foe. Read in the code, not run: 6 s without a sight (`ai.awareness.alert_hold_s`) turns `Engage` into `Search`, and
   `take_cover` (`sf_ai_bevy/src/cover.rs`) then takes its cover away and it walks out. Hiding is at most 4 s, but the way there (up to 5 s) counts too.
   Idea: keep the cover in `Search` while it holds a place, with `AiCombat.goal` as the foe's place and an `NpcLook` at it (in `Search` it is engaged
   with nobody, so it faces nobody). `CoverSeen` gets `lost`: hidden and lost, come out at once; out for `out_min_s` and still lost, drop the place unclosed.
2. The real brain in an engine test: the yard of `cover_tests.rs` with `NpcFightPlugin` and `AiSightPlugin` / `AiConcernPlugin`; the bow's moves and table
   are in `sf_combat_bevy/src/tests_npc_shot.rs` (`DRAW`, `TABLE`). Check twice out and back, the token, the draw inside `out_s`, four archers.
3. The scene. A sparring partner does not take cover (it has no `AiCombat`): use `actors:` with `ai: true, hostile: true, cover: Some("glad")`.
   Their bow: the spawn's `carries` reaches only sparring partners today (`level.rs` `spawn_dummies`); give it to level actors too (`EquippedHeld`, `Quiver`).
   An actor with a place shoots out of its store (`mw_rpg_bevy/src/shot.rs` `sync_quivers`, `let_go`), so the arrows must be in the store as well.
   Switches: `combat.ranged.enabled`, `mw.combat.ranged.npc.enabled`, `ai.cover.enabled`. Then the reachable check and the visual-checks entry.

**Then:** slice 3 (low cover, crouch), slice 4 (casters).

**CHANGELOG:** Who takes cover when they shoot is a file (`records/cover.ron`); off (`ai.cover.enabled`), no scene yet.
**ROADMAP:** `ranged-cover` [~]: slice 1 done; slice 2: engine and styles done, scene and test with the real brain open.
