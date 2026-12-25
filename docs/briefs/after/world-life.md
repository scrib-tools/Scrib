# Handoff: world-life (lane `menu`)

Row `world-life` of `NEXT.md`, branch `claude/after-world-life`, from `claude/after`.
**For the owner:** scene `level-wildlife`, switch "Wild animals" on its panel (off in the game). Three made-up herds of plain blocks live round a pond by themselves: wait two or three minutes, walk up to one.
Look for: do they wander, drink, flee and calm down like animals; does the dark hunter chase the small ones; does one slide, jump or walk into water or rock.

## Built
- `sf_wildlife` (without Bevy): the kinds as a text file (`WildlifeFile`), herds from the world's seed (`herds_in`, 512 m squares), minds by `sf_ai::htn` (`base/framework/wildlife/minds.ron`), the walking herd over a `Land`, the tunables `wildlife.*`.
- `sf_wildlife_bevy`: resource `Wildlife` (file, minds, land, and for a generated world seed + `Habitat`), `Noticed` on whom animals may notice. Herds wake within `wildlife.wake_m`, are dropped past
  `wildlife.sleep_m`, at most `wildlife.max_animals`; a step on the fixed tick, hour and thirst from `GameClock`; a stand-in per animal (`stand_in.rs`). Off: nothing runs or stands. `level.rs`: animals over any level's `land` and `water`.
- The game: `mw_exterior_bevy/src/level/wildlife.rs` reads `levels/<name>.wildlife.toml` and marks the player's body as `person`. No new word in the level format.
- One more herd, kind or level with animals needs: a file.

## What ran
On Linux, on the merge with `claude/after`: all tests of `sf_wildlife` (7) and `sf_wildlife_bevy` (5); `mw_exterior_bevy` `level::wildlife` (4: herds drink, hunt, flee, stay out of the pond; the player drives a herd away; panel and scene bind), `level::tests`, `level::kit`;
clippy of these, `mw_devtools_bevy` and the game's binary; content, tunables, catalog and wiki checks. **Not run:** the scene in a window, hakari, `cargo deny`, CI.

## What it does not do
- A hunter runs up to its prey and stops: no bite, no damage, no death. Animals pass through trees, each other and the player (no body in the physics). No swimming, no fliers, no sounds, no models.
- Every number is a guess. The cost is not measured.

## Next, in order (nothing of it built)
1. **Generated worlds:** `wildlife = "<file>"` in the recipe (as `species`, `sf_worldgen/src/world/recipe.rs`:115). `Habitat` over `GridFields::sample` and `WaterMask` (as `Folder` in `world/scatter.rs`), woods from the baked canopy; `Land` over
   `GuideTiles::height(x, z, 0)` (guide y is -z). Host: `WorldgenSetup` in `mw_exterior_bevy/src/worldgen.rs` puts in a `Wildlife` with `wild: Some((seed, habitat))`; the waking of such herds is built and tested on a made-up world.
2. The game's creatures: a text file from kind to creature record, as `mw_worldgen::scatter_models` does for plants.
3. What a catch is: the host's word (damage through `sf_combat`), then a body one can hit.

## Lines to add
- ROADMAP: `world-life` `[~]`: kinds, placing, behaviour and stand-ins built, scene `level-wildlife` awaits the owner; generated worlds and real creatures next.
- CHANGELOG: Wild animals that live by themselves, as plain blocks in a test scene; off in the game.
