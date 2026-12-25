# After particles: rain, smoke and fire on the GPU system

State (2026-12-25): **row 1 built, off** (`mw.particles.gpu`). **Row 2 half**: soft edges and lamp light in the engine, smoke, **a torch and a campfire as files**,
and **a record that puts them in place of the models' own** (`mw.particles.stand_ins`, off).
**Row 3 built, off** (`weather.precip.landing` and `fx.enabled`): splashes, drops on water, drips, a storm's mist. **Row 4**: rain on `level-fire`.
**Nobody has seen any of it, CI never ran on this branch, no milliseconds.** Headless tests alone (llvmpipe); that a real roof
reaches the rain's births is not proven.

## Try
`bevyrrowind scene level-fire`, Insert, section "Rain": Weather (Clear, Drizzle, Rain, Thunderstorm), "Splashes, drips and mist where the rain lands"
(off at the start), "New effects at all" (on). Camera `roof`: a roof to walk under, a pool behind it.
In the game, while it rains: console `fx.enabled true`, then `weather.precip.landing true`. Fire and smoke: `mw.particles.gpu true|false`; the new
torch and fire stand beside the old ones there (`fx.enabled`). Panel "New flames and smoke in place of the old": every old torch, the fire and the chimney at once.
Values, all Guesses: `base/records/fx/rain_*.ron`; from which intensity on: `effects` in `base/weather/extra-presets.ron`.

## How (wiki particles.md "Where rain lands")
`sf_weather_bevy/src/landing.rs` asks, `Shape::Landing` finds the place. Budget, shared by all: `fx.max_instances` 64, `fx.max_particles` 20000. Rain takes
6 instances and room for 1120 particles (320 + 256 + 160 + 192 + 128 + 64); for a moment more when the eye moves far.
A level gets rain by a kit row with `action: "weather"` (`level/weather_pick.rs`, shared with the street).

## Fire (wiki "Richer cards", "Upright cards"; spec "File")
Words `erode`, `core`, `cover`; `facing: Upright`, `tall`, `lean`. Tests: `rich_tests.rs`. Files `torch_flame`, `campfire`;
their numbers: spec "Slices and tests", 8. Any object can carry one: `StandingFx` (`size` is new).
**In place of a model's own**: record `sf.fx.stand_in` (picture, height, effect or `none`), file `base/records/fx_stand_ins.ron`. Only the made-up models of
`level-fire` have one: the pictures of the real models are not known in the cloud.

## Decided here
- `PrecipKind.splash` is gone. A `define` that says it loads; a mod's *patch* of it is refused with its record file.
- One instance per effect, the kinds' intensities added up. `CUE_STEP` (0.02) is what counts as a change.
- `mw_weather/drizzle` is new, for the scene; no region has it.

## Look at first
- Does rain reach the ground effects at all in the real renderer (map picture, matrix, two still frames)?
- Splashes under a roof or in the air where somebody stood; mist cut at walls; water drops only in the pool.
- How many real emitters are refused: `RUST_LOG=mw_assets=debug`, lines "stays on the CPU".

## Not done, limits
- Rain cut by the budget stays away until asked again; drip splashes do not wait for their drop.
- 25th, 09:30, on the merge of `main` 238dcb31e, green: `sf_fx`, `mw_fx_bevy` in full; `standing_tests` (also `--ignored`, llvmpipe), `gpu_particles`, `level::burning`;
  clippy of the five crates touched. Not run: `rich_tests`, the rest. `cargo deny` never. The cloud needs `apt-get install mesa-vulkan-drivers libwayland-dev libasound2-dev libudev-dev`.
- Merges clean with `main`; against `claude/ui` six files: `sf_fx/src/settings.rs`, `sf_fx_bevy/src/{lib,app_tests}.rs`, wiki, ledger and spec of the particles.

## Next
1. On a machine with the install: `cargo test -p mw_assets --test emitters_install every_emitter_of_the_models -- --ignored --nocapture` lists every
   emitter's picture, height and refusal. From it: records for torches, candles, fires, smoke in `fx_stand_ins.ron`; `none` for sparks or smoke the new effect brings along.
2. The owner's look at `level-fire`, then `ab weather.precip.landing false,true` in a storm.
3. One signal for a flame and its lamp's flicker. Two emitters with one picture at one place get two effects: see in 1 whether that happens.

## Lines to add
- ROADMAP: `[~]` Morrowind's emitters on the GPU particles, and rain that lands: built, headless, off; awaiting the owner's look.
- visual-checks: FX-2 (scene `level-fire`) awaits the owner; rain on it needs an entry of its own.
- CHANGELOG: One text file says which new flame or smoke replaces a model's old one, by its picture and height (`mw.particles.stand_ins`, off). Effect files can say flames: noise that eats a card, a hot core, tongues that stand and lean. Rain can splash, drip from roofs and raise mist (`weather.precip.landing`, off). Smoke fades before walls and is lit by lamps (off).
- DECISIONS: Rain's splashes and drips are born on the GPU from the rain's own shelter map, copied into a plain picture.
