# Handoff: world-life (lane `menu`)

Row `world-life` of `NEXT.md`, branch `claude/after-world-life`, from `claude/after`.
**Researched** (25th, afternoon): `superfargoth/docs/specs/wildlife.md`; four open games read in code, commercial ones not (their pages are blocked from the cloud).
**Page for the owner:** `docs/reviews/sheet-wild-animals-2026-12-25.html`, three questions, unanswered. B (tempers, warnings, a real catch) is not begun before the answer.
**For the owner:** scene `level-wildlife`, switch "Wild animals" on its panel (off in the game). Three made-up herds of plain blocks live round a pond by themselves: wait two or three minutes, walk up to one.
Look for: do they wander, drink, flee and calm down like animals; does the dark hunter chase the small ones; does one slide, jump or walk into water or rock.

## Built
- `sf_wildlife` (without Bevy): the kinds as a text file (`WildlifeFile`), herds from the world's seed (`herds_in`, 512 m squares), minds by `sf_ai::htn` (`base/framework/wildlife/minds.ron`), the walking herd over a `Land`, the tunables `wildlife.*`.
- `sf_wildlife_bevy`: resource `Wildlife` (file, minds, land, and for a generated world seed + `Habitat`), `Noticed` on whom animals may notice. Herds wake within `wildlife.wake_m`, are dropped past
  `wildlife.sleep_m`, at most `wildlife.max_animals`; a step on the fixed tick, hour and thirst from `GameClock`; a stand-in per animal (`stand_in.rs`). Off: nothing runs or stands. `level.rs`: animals over any level's `land` and `water`.
- The game: `mw_exterior_bevy/src/level/wildlife.rs` reads `levels/<name>.wildlife.toml` and marks the player's body as `person`. No new word in the level format.
- One more herd, kind or level with animals needs: a file.

## Changed on the 25th, after the research
Members of a herd set out one after the other (`wildlife.straggle_s`); stands of up to 60 s, were 20 (0 A.D.). Fright, hunt and water still move all at once. The crates, the level and the switch name the spec.

## What ran
On Linux, 25th afternoon: all tests of `sf_wildlife` (8) and `sf_wildlife_bevy` (5), `mw_exterior_bevy` `level::wildlife` (4), clippy of the two and `mw_devtools_bevy`; the design, tunables, content and wiki checks.
**Not run:** the scene in a window, hakari, `cargo deny`, CI.

## What it does not do
- A hunter runs up to its prey and stops: no bite, no damage, no death. Animals pass through trees, each other and the player (no body in the physics). No swimming, no fliers, no sounds, no models.
- Every number is a guess. The cost is not measured.

## Next, in order (nothing of it built)
1. **Generated worlds** (every option of the page needs it). Read for it on the 25th, nothing written:
   - `sf_worldgen/src/world/wildlife.rs`, `sf_worldgen` depends on `sf_wildlife` (as on `sf_groundcover`). Recipe word `wildlife = "<file>"`, checked and copied into the folder as `cover` is (`world/mod.rs`:200, :383).
   - `Folder` in `world/scatter.rs` has the ground, climate, water, clearings and fields: let it open without a species file, share it, do not copy it. `Habitat`: `None` where wet or `excluded`; class, warmth and slope from
     `fields.sample`; `water_distance_m` with the kinds' largest hat as its cap; woods = crown area per 32 m cell of the canopy in `scatter/`, read only if a kind has `hat_woods`. `Land`: `tiles.height(x, z, 0)`, guide y is -z.
   - Before it: `Herd::decide` searches the way to water anew every `think_s` while thirsty (32 ways, 1 m steps, up to `roam_m`): thousands of heights of a generated ground. It starts at the home, so the answer never changes: keep it in the herd.
   - Host: `WorldgenSetup` (`mw_exterior_bevy/src/worldgen.rs`, filled in `apps/bevyrrowind/src/world.rs`:158). Load only once `wildlife.enabled` is on, off the frame. Then a file for `skerry_sound` with made-up kinds.
2. The game's creatures: a text file from kind to creature record, as `mw_worldgen::scatter_models` does for plants.
3. What a catch is: the host's word (damage through `sf_combat`), then a body one can hit.

## Lines to add
- ROADMAP: `world-life` `[~]`: kinds, placing, behaviour and stand-ins built, scene `level-wildlife` awaits the owner; generated worlds and real creatures next.
- CHANGELOG: Wild animals that live by themselves, as plain blocks in a test scene; off in the game.
