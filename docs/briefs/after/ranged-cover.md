No scene yet: `level-cover-yard` is not built. Switch `ai.cover.enabled` (off). On, people whose class has a row in `records/cover.ron` may use cover when they shoot; nobody has seen it.
SHEET FOR THE OWNER: docs/reviews/sheet-ranged-cover-2026-12-25.html

**What works, by tests (no game data)**
- In a made-up yard a shooter runs behind a wall, waits, steps out, shoots, steps back; it leaves when the foe comes round. Two never share a place.
- Switch off, no style, or no wall: the same steps as before, tick for tick.
- New: who takes cover is a file, `bevyrrowind/base/records/cover.ron` (guards, archers, casters gladly; townsfolk seldom; people who charge, and creatures, never).
  Keys as in `temperaments.ron`. A level actor's `cover: Some("glad")` wins over it; an unknown name is one error line.

- With the real brain (sight, drive, tokens): one archer goes out and back again and again, each time with its shot; four behind two walls take turns at the two
  tokens. An archer that loses its foe comes out, looks, then goes where it last saw it (`sf_ai_bevy/src/cover_brain_tests.rs`).

**In `claude/after`** since 935ce9314 (25th, 18:35 Bangkok), off; the lost foe and the real brain came the same evening.

**Not proven:** any of it on screen; the game's own bows and people.

**The owner's answer (25th, evening): B**, each alone behind something near; easy to flush out; driven out three times: stand and fight. Built so already;
`seldom` had one move, now three.

**The swaying is repaired:** it ran until 0.45 m from its place and coasted past. Now it walks the last steps and brakes (`step_to`, `sf_ai_bevy/src/cover.rs`).
In the test the farthest it strays from a place it had reached went from 0.89 m to 0.20 m (0.20 m is where the test begins to count). The price: one
archer alone goes to and fro a little less often in 30 s; four archers shoot as often as before (9 or 10 each in 45 s).
Same steer elsewhere, not touched: `arrive` (`sf_ai_bevy/src/fighter.rs`) moves every fighter to its ring and searchers to their point, so they may sway too. Not measured.

**Ran for it (25th, 19:55):** all tests of `sf_ai` (353) and `sf_ai_bevy` (269) and clippy of `sf_ai_bevy` on the merge; design and tunables census. Not run: the game
crates (only `records/cover.ron` changed there), CI, hakari, deny. Nobody has seen it.

**Direction review, 17:50, finding 2:** archers' cover has no level host yet. `level/cover.rs` is another thing, lying snow and ash; it names no `mw_*` type
at all, so it can move beside the weather or level plugin as it is.

**Left of slice 2**
1. The scene `level-cover-yard`. A sparring partner does not take cover (it has no `AiCombat`): use `actors:` with `ai: true, hostile: true, cover: Some("glad")`.
   Their bow: the spawn's `carries` reaches only sparring partners today (`level.rs` `spawn_dummies`); give it to level actors too (`EquippedHeld`, `Quiver`).
   An actor with a place shoots out of its store (`mw_rpg_bevy/src/shot.rs` `sync_quivers`, `let_go`), so the arrows must be in the store as well.
   Switches: `combat.ranged.enabled`, `mw.combat.ranged.npc.enabled`, `ai.cover.enabled`. Then the reachable check and the visual-checks entry.

**Then:** slice 3 (low cover, crouch), slice 4 (casters).

**CHANGELOG:** Who takes cover when they shoot is a file (`records/cover.ron`); off (`ai.cover.enabled`), no scene yet.
**ROADMAP:** `ranged-cover` [~]: slice 1 done; slice 2: engine and styles done, scene and test with the real brain open.
