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

**Seen in the test's trace, not repaired:** while it hides and draws, an archer's feet sway up to about 2 m to and fro around its place (x 5.4 to 7.8 in the
one-archer test) instead of coming to rest. Cause not looked for: the sideways steer near the place (`STRAFE_M`, `arrive`) is the first suspect. Before the scene.

**Direction review, 17:50, finding 2:** archers' cover has no level host yet. `level/cover.rs` is another thing, lying snow and ash; it names no `mw_*` type
at all, so it can move beside the weather or level plugin as it is.

**Left of slice 2**
1. The swaying above.
2. The scene. A sparring partner does not take cover (it has no `AiCombat`): use `actors:` with `ai: true, hostile: true, cover: Some("glad")`.
   Their bow: the spawn's `carries` reaches only sparring partners today (`level.rs` `spawn_dummies`); give it to level actors too (`EquippedHeld`, `Quiver`).
   An actor with a place shoots out of its store (`mw_rpg_bevy/src/shot.rs` `sync_quivers`, `let_go`), so the arrows must be in the store as well.
   Switches: `combat.ranged.enabled`, `mw.combat.ranged.npc.enabled`, `ai.cover.enabled`. Then the reachable check and the visual-checks entry.

**Then:** slice 3 (low cover, crouch), slice 4 (casters).

**CHANGELOG:** Who takes cover when they shoot is a file (`records/cover.ron`); off (`ai.cover.enabled`), no scene yet.
**ROADMAP:** `ranged-cover` [~]: slice 1 done; slice 2: engine and styles done, scene and test with the real brain open.
