No scene yet: `level-cover-yard` is not built. Switch `ai.cover.enabled` (off); on, it does nothing in the game until somebody has a style (below).
SHEET FOR THE OWNER: docs/reviews/sheet-ranged-cover-2026-12-25.html

**What works, by tests (made-up yard, no game data)**
- A shooter beside a wall runs behind it, waits, steps out with its face to the foe, shoots, steps back. It never shoots from behind the wall.
- It leaves when the foe comes round the wall or stands close; nobody takes that place for 10 s; after so many times it stays in the open.
- Two never share a place. Ten who search at once keep to 8 rays a tick.
- Switch off, no style, or no wall: exactly the steps of before, tick for tick.
- Out of arrows, asleep, fight over, switch off: its place is free and nothing is left on it.
- In the yard a stand-in shoots, not the real fight brain. The real brain is tested only for holding its fire and for naming the tick its shot left.

**What nobody has seen:** any of it on screen, and any of it with the real brain moving a body.

**Left of slice 2, in this order**
1. Styles in the game: `bevyrrowind/base/records/cover.ron` (`sf.ai.cover`: a glad one for guards, archers, casters; a seldom one for townsfolk;
   `sf.ai.cover_of` with the keys of `mw_ai::temperament_keys`; no creature).
2. `mw_walkers_bevy/src/relations.rs`: beside `record_ties` put `AiUsesCover(styles.pick(keys))` on the actor, with a `GivenCover(name)` as
   `GivenTemperament`, from a level actor's new field `cover:` next to `temperament:`.
3. `bevyrrowind/base/levels/cover-yard.ron` + its entry in `scenes.ron` (`spec:`), the check that it is reachable, `visual-checks`.
4. To check there: does a fighter that hides 3 s still count as fighting (`Engage`), or does it start to search and walk out?

**Then:** slice 3 (low cover, crouch), slice 4 (casters).

**CHANGELOG:** Fighters that shoot can use cover: engine part, off (`ai.cover.enabled`); no scene yet.
**ROADMAP:** `ranged-cover` [~]: slice 1 done, slice 2 engine half done; game rows, level actor field and scene open.
