# After particles: rain, smoke and fire on the GPU system

**MERGED: claude/after-particles** (25th, BG-577). To test: `scene level-fire`, Weather to Rain, midday and 19:00. Smoke, splashes and mist should be lit like the ground beside them, not brown. No switch, it is a repair. Colour not judged by anyone: the told sky is rather blue (noon, clear: 5200, 10900, 23000 lx in red, green, blue).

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
1. **Realistic fire and smoke** (`touch.md`, "Second"; owner 25th: today's "looks like shit"): NOT STARTED, only looked into. First version wanted by 16:30, better ones until 19:00. Spec first (`COMMON.md` 12).
   The relay's flames are in: `candle_flame.ron` and the records `flames`, `fires`, `fire_company`, `chimneys` in `fx_stand_ins.ron`, sizes tried on real models. Change what the effects look like, keep the records.
   - Proposal, not yet backed by opened sources: pictures from a small offline fluid simulation of ours (no licence question). Heat, density and motion vectors a frame; a word `flipbook` in `EmitterDef` (columns, rows, frames a second,
     start frame by chance); two frames blended along their vectors; heat to colour in the shader; smoke with light from several sides in its channels.
   - Where it goes in: `Variant` and `Look` in `effects.rs` (slot "card" is 1, soft depth 2 then), `fragment_rich.wgsl`; `core`, `cover`, `soft_m`, `Upright`, `lean` stay useful. Test like `rich_tests.rs`.
   - Search found leads, none opened: unity.com, godotshaders.com and loronsodev.github.io do not resolve in this session. Try GitHub sources. CC0 fire sheets exist (OpenGameArt, itch.io); none was seen with motion vectors.
   - `level-fire` lacks a candle and a brazier beside torch, fire and chimney; its switch old / new is there.
2. The owner's look at `level-fire`, then `ab weather.precip.landing false,true` in a storm.
3. One signal for a flame and its lamp's flicker. Two emitters with one picture at one place get two effects.

## Lines to add
- bugs.md BG-577: fixed 2026-12-25 in code, headless only: lit particles and the water's and shore's spray take the sky's light (`SkyIrradiance`, written by `sf_sky_bevy`) instead of a share of the low sun. It is the CPU estimate the lamps' shadows are weighed by (single scattering, errs low), not the picture surfaces read. The look at `scene level-fire`, Rain, 19:00 is open.
- ROADMAP: `[~]` Morrowind's emitters on the GPU particles, and rain that lands: built, headless, off; awaiting the owner's look.
- visual-checks: FX-2 (scene `level-fire`) awaits the owner; rain on it needs an entry of its own.
- CHANGELOG: One text file says which new flame or smoke replaces a model's old one, by its picture and height (`mw.particles.stand_ins`, off). Effect files can say flames: noise that eats a card, a hot core, tongues that stand and lean. Rain can splash, drip from roofs and raise mist (`weather.precip.landing`, off). Smoke fades before walls and is lit by lamps (off).
- DECISIONS: Rain's splashes and drips are born on the GPU from the rain's own shelter map, copied into a plain picture.
