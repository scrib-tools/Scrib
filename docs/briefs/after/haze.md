# After version 1: heat haze (row `haze`, lane screens; branch `claude/after-haze`)

State 2026-12-25, 02:55 (Asia/Bangkok): **HH-1 of four slices is built, off.** Nothing in the game or the sample uses it yet, so a player sees
nothing. CI never ran on this branch; nobody has seen it; no milliseconds. Spec, sources, slices: `superfargoth/docs/specs/heat-haze.md`. As built:
`docs/wiki/engine/heat-haze.md`.

## What works
- `sf_heat` (Bevy-free): records `sf.heat.source` (`Plume` over a fire, `Layer` over lava or hot ground), the choice of what is drawn, six `heat.*` tunables.
- `sf_heat_bevy`: `HeatSource` on an entity, `HotGround` for the land, `HeatLibrary`, one pass `heat_haze` after the upscaler and before bloom.
  Off, or nothing hot in the picture: no pass, no uniform.

## Tests (Linux; run by the builder and again by the session)
- `cargo test -p sf_heat -p sf_heat_bevy --lib`: 9 and 7 passed, 5 ignored (they need an adapter).
- Those five, with `mesa-vulkan-drivers`: `cargo test -p sf_heat_bevy --lib -- --ignored --test-threads=1 app_tests`: 5 passed. Numbers from drawn
  pictures: a plume pushes outward inside its box alone, a wall in front hides it, a post in front is not smeared, a layer bends what is far and low, off is the same picture.
- By the builder: clippy on both crates, both censuses, wiki refs, hakari clean. Not run: `cargo deny`, a real card, a real upscaler (only its depth size rule).

## Try it
Not possible yet; HH-2 brings the scene.

## Next: HH-2, the game
1. Level word `heat: [(source, at, yaw, size, area)]` in `sf_level/src/heat.rs`; the game spawns it from a new `mw_exterior_bevy/src/level/heat.rs`,
   one line in `level.rs` (other branches move that file).
2. `sf_heat::register_kinds` where the game registers its record kinds; `HeatLibrary(Library::of(&db))`, again on `RecordsChanged`, as
   `mw_fx_bevy/src/lib.rs`; values in `base/records/heat.ron`; `("sf_heat", sf_heat::TUNABLES)` in `CATALOG`.
3. Scene `level-heat-haze` with its panel (on/off, strength, speed) and its entry in `visual-checks`.
4. Fires of the world: lights with `LightInfo.fire`; which light is which source is a data file, only names the repo's data prove. A candle and
   a snuffed light have none (a hidden source has no haze already).

Then HH-3 (hot ground from sun, cloud, wetness; `HotGround.height_m` counts in `GlobalTransform` space: write it again when the floating origin moves)
and HH-4 (the sample).

## Known limits
- **More than `heat.max_sources` (8) equally visible fires, a ring round the eye: all fade out**, since each fades against the first one left out.
  Look at it in HH-2 with a street of lamps; the cure is a fade over time instead of over rank.
- From a level eye the near side of a plume covers a few pixels below the flame's tip. No lean in the wind. No haze with MSAA, a sub-viewport or an orthographic camera.

## Decided by the agents, owner to confirm
A plume is worked out along the look in metres and ends softly; one pass over the picture, no buffer of offsets; no sheet, since the owner asked for this look and it changes no play.

## Merge (`git merge-tree`, 2026-12-25)
`origin/main` 01880ee3e: clean. `origin/ci/batch18`: 0 conflicts. Against other `claude/after-*` branches: not tried.

## Lines for the coordinator
- ROADMAP: heat haze `[~]`, HH-1 built, off; HH-2 next. CHANGELOG: nothing yet.
