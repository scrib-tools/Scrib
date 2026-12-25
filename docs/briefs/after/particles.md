# After particles: rain, smoke and fire on the GPU system

**To test, new (25th): fire in the engine's own sample, without Morrowind.** `cargo run -p sf_sample fire`: a fire and two torches at dusk. Look for: flames that stand on the logs and on the posts, smoke, light round them; E puts one out
and lights it again. Built: `sf_sample/src/flames.rs`; which kind of lamp burns with which effect is a record (`sample.flame`, `records/effects.ron`), so one more needs a file. No switch: it is the sample's own level.
NOT in `claude/after` (finished after the last cut of 20:12): on `claude/after-particles`, merges without conflicts (tried 20:25). Clippy of `sf_sample` clean.
Tested 25th, 20:25 (Bangkok), green: in `sf_sample` the tests of flames, lamps, usable objects and developer tools (19; the other 180 not run), and the program itself opened on `fire` in a window without a graphics card (llvmpipe) for
75 s: no error, no missing picture. Nobody looked at it; no milliseconds, no CI, no hakari (the tool is not in the cloud), no `cargo deny`. Seen there, older than this: about 15 tunables of light, sun glare and gait are missing in `sf_sample/src/dev.rs` `TUNABLES`.
Next there: legs that splash in its pool (`WadingFeet`), sparks of blows; the two effects are copies of the game's `fx/torch_flame.ron` and `campfire.ron`: the originals belong in `superfargoth/base/framework/records/`, for both.
For `level-hosts-home` (`direction.md`, 25th 17:50): `mw_exterior_bevy/src/level/burning.rs` needs of the game only the lamp (`mw_world::LightInfo`), `mw_assets::gpu_particles` for the old arm, and `SharedVfs`.

**MERGED: claude/after-particles** (25th, BG-577). To test: `scene level-fire`, Weather to Rain, midday and 19:00. Smoke, splashes and mist should be lit like the ground beside them, not brown. No switch, it is a repair. Colour not judged by anyone: the told sky is rather blue (noon, clear: 5200, 10900, 23000 lx in red, green, blue).

**MERGED: claude/after-particles into claude/after at 223b9c328** (realistic fire and smoke, first version).
Tested 25th, green: `sf_fx`, `sf_fx_bevy` with all 25 drawn tests (llvmpipe), `mw_assets` particles, `mw_mods`, in `mw_exterior_bevy` the fire level, the effect stands, the weather pick;
not run: the rest of `mw_exterior_bevy` (all of `level::` at once passed 110 s without an end), CI, `cargo deny`, hakari (no manifest changed). The running game was never started: no look, no milliseconds.

**MERGED: claude/after-particles** (25th, 17:10): the candle's own flame, smaller copies for far flames, hot air on `level-fire`. Green: `sf_fx_bevy` whole on the merge (its 29 drawn
tests and clippy just before the last merges), the fire level's five tests. Not run: the rest of `mw_exterior_bevy`, CI, `cargo deny`. No look, no milliseconds.
25th, 18:25 (Bangkok), on `claude/after` 0a89c66e3: green are `mw_fx_bevy`, `sf_fx`, `sf_fx_bevy` with its 31 drawn tests (llvmpipe), and all of `mw_exterior_bevy` `level::` but two: the
spellmaker's room (its test did not know the switch for typing with the pad: repaired here) and `level::human` `all_walk...` (needs the Git LFS clips, which the cloud has not).
(The sample's list of tunables, red on `ci/after15` and `ci/b20c`, was repaired by others at the same time.)
Wading, slice 2: built, see `wading.md`.

**To test: realistic fire and smoke** (25th; owner's order of 11:55). `scene level-fire`, Insert, "New flames and smoke in place of the old" (old / new, live). Torch, fire, brazier, candle,
chimney smoke: do they look like fire and smoke? Panel "Hot air over the new flames": does the air shimmer above them, and is it too much? From far (camera `hundred`): do they stay calm, no crawling? Walk round them: does the picture stay believable from the side? At noon, smoke is brighter on the sun's side; at night a fire lights it from below.

**To test (scene `level-fire`, then Insert):**
- Rain that lands: section "Rain", Weather to Rain, "Splashes, drips and mist where the rain lands" on. Look for splashes on ground and roof, drips from the roof's edge, none under it.
- New flames and smoke: "New flames and smoke in place of the old". Look whether torch, fire and chimney look better than the old ones.
- The old flames on the graphics card: the `mw.particles.gpu` switch. Look for no difference.

**In `claude/after` at 3c1ccbb7a** (25th, 10:27): `cargo check --workspace --all-targets` clean there. Next for this lane: `claude/after-splashes`, whose handoff holds a draft of the wading legs.

State (2026-12-25): **row 1 built, off** (`mw.particles.gpu`). **Row 2 half**: soft edges and lamp light in the engine, smoke, **a torch and a campfire as files**,
and **a record that puts them in place of the models' own** (`mw.particles.stand_ins`, off).
**Row 3 built, off** (`weather.precip.landing`): splashes, drops on water, drips, a storm's mist. **Row 4**: rain on `level-fire`.
**Nobody has seen any of it, CI never ran on this branch, no milliseconds.** Headless tests alone (llvmpipe); that a real roof
reaches the rain's births is not proven.

## Try
`bevyrrowind scene level-fire`, Insert, section "Rain": Weather (Clear, Drizzle, Rain, Thunderstorm), "Splashes, drips and mist where the rain lands"
(off at the start), "New effects at all" (on). Camera `roof`: a roof to walk under, a pool behind it.
In the game, while it rains: console `weather.precip.landing true` (`fx.enabled` is on by itself since the blows' bursts). Fire and smoke: `mw.particles.gpu true|false`; the new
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
- 25th, 10:20, on `claude/after` 5c374c4b1, green: `sf_fx`, `sf_fx_bevy` (all 23 that draw too, llvmpipe), `sf_weather_bevy`, the effect tests of `mw_player_bevy`; `mw_assets` particles, the fire level, the effect stands, the weather pick and the shelter in `mw_exterior_bevy`. Not run on the merge: `mw_fx_bevy` (8 tests; the test gate: a fourth whole crate in the hour).
  `cargo deny` never. The cloud needs `apt-get install mesa-vulkan-drivers libwayland-dev libasound2-dev libudev-dev`.
- 25th: `claude/after-hosts` (with the interface pass) is merged in; six conflicts cleared. The two halves of the effect system rest while nothing is asked for, standing
  flames have their own check for it.

## Next
1. **Realistic fire and smoke**: first version built 2026-12-25, researched (code of Unity, Valve, Mantaflow; makers' talks are blocked in the cloud). Spec "Flames and smoke from a sheet",
   wiki "A sheet of frames". Nobody has seen it move in the game; agents saw only the sheets themselves. Better next:
   - One signal for a flame and its lamp's flicker.
   - Sizes of torch and campfire against the real models: `height_m` in `fx_stand_ins.ron` was tried by the relay with the old cards, 0.55 and 2.2 m.
   - The haze follows places in the level's file, not the effect: a flame put elsewhere has none until a `heat` row names it.
   - Cost: `ab` of the switch before many torches; two more texture reads a pixel, four more where `lit`; the smaller copies should make far ones cheaper, not measured.
2. The owner's look at `level-fire`, then `ab weather.precip.landing false,true` in a storm.
3. One signal for a flame and its lamp's flicker. Two emitters with one picture at one place get two effects.

## Lines to add
- bugs.md BG-577: fixed 2026-12-25 in code, headless only: lit particles and the water's and shore's spray take the sky's light (`SkyIrradiance`, written by `sf_sky_bevy`) instead of a share of the low sun. It is the CPU estimate the lamps' shadows are weighed by (single scattering, errs low), not the picture surfaces read. The look at `scene level-fire`, Rain, 19:00 is open.
- ROADMAP: `[~]` Morrowind's emitters on the GPU particles, and rain that lands: built, headless, off; awaiting the owner's look.
- visual-checks: FX-2 (scene `level-fire`) awaits the owner; rain on it needs an entry of its own.
- CHANGELOG: The candle has a flame of its own that sways; far flames are read from smaller copies made as the sheet arrives; hot air on `level-fire`.
- CHANGELOG: Fire and smoke are pictures of a simulated fire that flow from frame to frame, and smoke is lit from where the sun or a lamp stands (`flipbook`; tool `superfargoth/tools/fluid_sheet`).
- CHANGELOG: One text file says which new flame or smoke replaces a model's old one, by its picture and height (`mw.particles.stand_ins`, off). Effect files can say flames: noise that eats a card, a hot core, tongues that stand and lean. Rain can splash, drip from roofs and raise mist (`weather.precip.landing`, off). Smoke fades before walls and is lit by lamps (off).
- DECISIONS: Rain's splashes and drips are born on the GPU from the rain's own shelter map, copied into a plain picture.
