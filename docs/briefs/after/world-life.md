# Handoff: world-life (lane `menu`)

Row `world-life` of `NEXT.md`, branch `claude/after-world-life`, from `claude/after`. **For the owner: nothing to see yet.** The rules of the animals are built and tested; no scene, no picture, nothing in the game.
Not in `claude/after`: nothing uses the crate there yet. CI never ran.

## Built: `superfargoth/crates/sf_wildlife`, without Bevy
- `kinds.rs`: the text file (`WildlifeFile`, TOML, meant to lie beside `<world>.species.toml`): climate classes, slope, height, water, woods, herd size, waking hours, what a kind fears and hunts, speeds, a plain look.
  `[[herd]]` puts one down by hand (a test level). One more kind needs: one more `[[kind]]`.
- `place.rs`: `herds_in(file, seed, habitat, square)`, 512 m squares, a function of its inputs: ask for the squares near the player, keep nothing. One kind more or less moves no other kind's herds.
- `mind.rs` + `superfargoth/base/framework/wildlife/minds.ron`: what a herd does is planned by `sf_ai::htn`; minds `grazer`, `hunter`. A new mind is text; a new operator or condition is Rust.
- `herd.rs`: `Herd::step` over a `Land` (height, wet, nearest bank): wander, drink, rest, flee, chase; round water and steep ground.

**Ran (Linux):** its 7 tests on a made-up world, clippy, the censuses and the catalog check. **Not run:** hakari (`.config/hakari.toml` has the crate in `final-excludes`), `cargo deny`, anything else.

## What it does not do
- A hunter runs up to its prey and stops: no bite, no damage, no death. The host has to say what a catch is.
- Herds walk through trees, rocks and each other. No swimming, no fliers.
- `Manner` (think, drink, graze, turn) is meant to be bound to `wildlife.*` tunables by the host. Every number is a guess.

## Next, in order (read, nothing built)
1. `sf_wildlife_bevy`: tunables (`wildlife.enabled` off, wake and sleep distance, most animals), herds of the squares near the player, a step on the fixed tick (hour from `GameClock`), a stand-in per member (body, head, legs that
   swing) from `Look`. Place entities as `mw_exterior_bevy/src/level/wind.rs` `shelter` does (`to_grid`, `ChildOf(entry.root)`). Asleep herds are dropped: no entity, no step. `Body`: the player as `person`, other herds by tags.
2. A scene to look at: `level-wildlife`, a level with `land` (its `Land::ground` is the height) and a pond (`water`), its animals in `levels/wildlife.wildlife.toml` beside the level, read as `burning.rs` reads
   `<name>.emitters.ron` (`super::file_text`). Then no word of the level format changes, and `water-host` / `level-host` meet no conflict.
3. Generated worlds: `wildlife = "<file>"` in the recipe (as `species`, `sf_worldgen/src/world/recipe.rs`:115; lane `world` edits `world/mod.rs` too). `Habitat` over `GridFields::sample` and `WaterMask` (as `Folder` in
   `world/scatter.rs`), woods from the baked canopy; `Land` over `GuideTiles::height(x, z, 0)` (guide y is -z). Host: `WorldgenSetup` in `mw_exterior_bevy/src/worldgen.rs`, filled in `apps/bevyrrowind/src/world.rs`:155.
4. The game's creatures: a text file from kind to creature record, as `mw_worldgen::scatter_models` does for plants.

## Lines to add
- ROADMAP: `world-life` `[~]`: kinds, placing and behaviour built, nothing drawn. CHANGELOG: none until it is seen.
