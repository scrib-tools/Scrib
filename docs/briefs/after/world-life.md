# Handoff: world-life (lane `menu`)

Row `world-life` of `NEXT.md`, branch `claude/after-world-life`, from `claude/after`.
**Researched** (25th, afternoon): `superfargoth/docs/specs/wildlife.md`; four open games read in code, commercial ones not (their pages are blocked from the cloud).
**The owner's answer** (25th, after 18:00): B; big animals warn; herds grow back after three days; a herd every few minutes. B is built, on plain blocks, in the test scene.
**For the owner:** scene `level-wildlife`, switch "Wild animals" on its panel (off in the game). Three made-up herds round a pond.
Look for: walk up to a large brown one: it rears, and charges only if you stay; strike one; the dark hunter catches a small one and eats it.

## Built
- `sf_wildlife` (without Bevy): the kinds as a text file (`WildlifeFile`), herds from the world's seed (`herds_in`, 512 m squares), minds by `sf_ai::htn` (`base/framework/wildlife/minds.ron`), the walking herd over a `Land`, the tunables `wildlife.*`.
- `sf_wildlife_bevy`: resource `Wildlife` (file, minds, land, and for a generated world seed + `Habitat`), `Noticed` on whom animals may notice. Herds wake within `wildlife.wake_m`, are dropped past
  `wildlife.sleep_m`, at most `wildlife.max_animals`; a step on the fixed tick, hour and thirst from `GameClock`; a stand-in per animal (`stand_in.rs`). Off: nothing runs or stands. `level.rs`: animals over any level's `land` and `water`.
- The game: `mw_exterior_bevy/src/level/wildlife.rs` reads `levels/<name>.wildlife.toml` and marks the player's body as `person`. No new word in the level format.
- One more herd, kind or level with animals needs: a file.

## Option B (25th, evening)
- A kind's temper is three lists of tags: `fears`, `hunts`, `guards` (with `guard_m`), and its `health`, `bite`, `hunger_h`. Minds: `charge`, `warn`, `eat` in `minds.ron`.
- `sf_wildlife_bevy::fight`: bites on animals and on any `Combatant` (new `sf_combat_bevy::harm::lose_health`, the sample's drowning uses it too); every `Blow` (swing, arrow) strikes animals.
- `sf_wildlife::losses`: who is missing, three days (`wildlife.regrow_days`), saved as `sf/wildlife` (`mw_saves_bevy` registers it).
- The way to water is searched once per herd now.

## Changed on the 25th, after the research
Members of a herd set out one after the other (`wildlife.straggle_s`); stands of up to 60 s, were 20 (0 A.D.). Fright, hunt and water still move all at once. The crates, the level and the switch name the spec.

## What ran
On Linux, 25th evening: all tests of `sf_wildlife` (13), `sf_wildlife_bevy` (9), `mw_saves_bevy` (107), the sample's `pool` (11), `mw_exterior_bevy` `level::wildlife` (5; not the crate's other tests); clippy with all targets of these crates and `sf_combat_bevy`; the game compiles; the design, tunables, content and wiki checks.
**Not run:** the scene in a window, hakari, `cargo deny`, CI. No test saves and loads `sf/wildlife` through a real save file.

## What it does not do
- The warning is only seen: no sound, no sign for one behind your back. The first thing to add before it goes near the game.
- A bite asks no armour, no guard and no difficulty; a dodge avoids it. Killing gives nothing to take.
- Animals pass through trees, each other and the player (no body in the physics). No swimming, no fliers, no models.
- An arrow strikes an animal and flies on. Every number is a guess. The cost is not measured.

## Next, in order (nothing of it built)
1. **Generated worlds.** "A herd every few minutes" is `herds_per_km2` of the world's file. Read for it on the 25th, nothing written:
   - `sf_worldgen/src/world/wildlife.rs`, `sf_worldgen` depends on `sf_wildlife` (as on `sf_groundcover`). Recipe word `wildlife = "<file>"`, checked and copied into the folder as `cover` is (`world/mod.rs`:200, :383).
   - `Folder` in `world/scatter.rs` has the ground, climate, water, clearings and fields: let it open without a species file, share it, do not copy it. `Habitat`: `None` where wet or `excluded`; class, warmth and slope from
     `fields.sample`; `water_distance_m` with the kinds' largest hat as its cap; woods = crown area per 32 m cell of the canopy in `scatter/`, read only if a kind has `hat_woods`. `Land`: `tiles.height(x, z, 0)`, guide y is -z.
   - Host: `WorldgenSetup` (`mw_exterior_bevy/src/worldgen.rs`, filled in `apps/bevyrrowind/src/world.rs`:158). Load only once `wildlife.enabled` is on, off the frame. Then a file for `skerry_sound` with made-up kinds.
2. The game's creatures: a text file from kind to creature record, as `mw_worldgen::scatter_models` does for plants.
3. The warning's sound, by a record per kind; a body one bumps into; armour against a bite.

## Lines to add
- ROADMAP: `world-life` `[~]`: kinds, placing, behaviour, tempers, hunting and stand-ins built, scene `level-wildlife` awaits the owner; generated worlds and real creatures next.
- CHANGELOG: Wild animals that live by themselves, warn, charge, hunt and can be hunted, as plain blocks in a test scene; off in the game.
