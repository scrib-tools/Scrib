# After particles: rain, smoke and fire on the GPU system

State (2026-12-24): **row 1 built, off** (`mw.particles.gpu`). **Row 2 half**: soft edges and lamp light in the engine, one smoke file; **words for fire, no file uses them**.
**Row 3 built, off** (`weather.precip.landing` and `fx.enabled`): splashes, drops on water, drips, a storm's mist. **Row 4**: rain on `level-fire`.
**Nobody has seen any of it, CI never ran on this branch, no milliseconds.** Everything is proven by headless tests alone (llvmpipe); for rain on the real level they end
at the request, that a real roof reaches the births is another test's.

## Try
`bevyrrowind scene level-fire`, Insert, section "Rain": Weather (Clear, Drizzle, Rain, Thunderstorm), "Splashes, drips and mist where the rain lands"
(off at the start), "New effects at all" (on). Camera `roof`: a roof to walk under, a pool behind it.
In the game, while it rains: console `fx.enabled true`, then `weather.precip.landing true`. Fire and smoke: `mw.particles.gpu true|false`.
Values, all Guesses: `base/records/fx/rain_*.ron`; from which intensity on: `effects` in `base/weather/extra-presets.ron`.

## How (wiki particles.md "Where rain lands")
`sf_weather_bevy/src/landing.rs` asks, `Shape::Landing` finds the place. Budget, shared by all: `fx.max_instances` 64, `fx.max_particles` 20000. Rain takes
6 instances and room for 1120 particles (320 + 256 + 160 + 192 + 128 + 64); for a moment more when the eye moves far.
A level gets rain by a kit row with `action: "weather"` (`level/weather_pick.rs`, shared with the street).

## Fire (wiki "Richer cards", "Upright cards"; spec "File")
Words `erode`, `core`, `cover`; `facing: Upright`, `tall`, `lean`. Tests: `rich_tests.rs`. **Next: the files `torch_flame` and `campfire`**, on
`fire-lab`; their starting numbers and traps: spec "Slices and tests", 8.

## Decided here
- `PrecipKind.splash` is gone. A `define` that says it loads; a mod's *patch* of it is refused with its record file.
- One instance per effect, the kinds' intensities added up. `CUE_STEP` (0.02) is what counts as a change.
- `mw_weather/drizzle` is new, for the scene; no region has it. The cloud lab lists it too.
- The pool: the level's water lies 0.1 m below the floor, a hole shows it. Nothing that burns is under it.
- The stands of scene `level-particles` leave out what lands: it never rains there, and the budget test would not hold.

## Look at first
- Does rain reach the ground effects at all in the real renderer (map picture, matrix, two still frames)?
- Splashes under a roof or in the air where somebody stood; mist cut at walls; water drops only in the pool.
- How many real emitters are refused: `RUST_LOG=mw_assets=debug`, lines "stays on the CPU".

## Not done, limits
- Rain cut by the budget stays away until it is asked again. No flat rings on water. Drip splashes do not wait for their drop.
- `cargo deny` was not there. `sf_fx` and `sf_fx_bevy` ran in full after the words (12, 29). No other suite did, only tests by name in `sf_weather`, `sf_weather_bevy`, `mw_mods`, `mw_fx_bevy`, `mw_weather`,
  `mw_environment_bevy`, `mw_exterior_bevy` (street tests need an install); none in `sf_surface`, `mw_saves_bevy`, `mw_devtools_bevy`.

## Next
1. The owner's look at `level-fire`, then `ab weather.precip.landing false,true` in a storm.
2. The fire files, then a record that says which model emitter gets which effect.

## Lines to add
- ROADMAP: `[~]` Morrowind's emitters on the GPU particles, and rain that lands: built, headless, off; awaiting the owner's look.
- visual-checks: FX-2 (scene `level-fire`) awaits the owner; rain on it needs an entry of its own.
- CHANGELOG: Effect files can say flames: noise that eats a card, a hot core, tongues that stand and lean. Rain can splash, drip from roofs and raise mist (`weather.precip.landing`, off). Smoke fades before walls and is lit by lamps (off).
- DECISIONS: Rain's splashes and drips are born on the GPU from the rain's own shelter map, copied into a plain picture.
- DECISIONS: Equal standing emitters share a hanabi instance by seats.
