# Cloud forms (trial, owner go 2026-12-17)

Sculpted large shapes for clouds: a form is a cluster of ellipsoids in a data file, baked to a small volume and placed in the
sky, in place of "coverage x height profile". Eleven forms covering all eight of cloud-lab's kinds, off by default, judged by the owner in the cloud lab. It reopens, for this trial, the 2026-11-26 answer "no envelope SDFs or voxels" (clouds.md "Nubis look").
The owner accepts that it may stay unused if it costs too much. Status: built 2026-12-17, off by default; owner look 1: "much better", too round, entirely black under Thunderstorm (WE-26). Round two, same day, answers that look and adds every shape (below); not looked at yet, and not to be until all of them were in (owner). GPU cost not measured.

## Why

Today's base is a 2-D coverage times one height profile, carved by tiling noise (`sf_atmos/src/density2.rs` `cloud_base_profile`).
Noise gives small overhangs, but nothing designs the large form: an anvil is only a coverage exponent above h 0.7.

## Reuse check and industry

- **Source:** github.com/lovisdotio/cloud-lab, MIT (c) 2026 Lovis Odin, commit `ca81df11147cdfc32b9a65cac83fc8c7dc6e5ba3`. Ported: the
  ellipsoid recipes and the smooth union (`engine/forms.mjs`). MIT entry in `THIRD_PARTY_NOTICES.md` with the first ported line.
- **Not ported:** its march (`engine/trace.glsl` `integrate`: 0.045 km steps, about 400-770 over a box diagonal, no empty-space
  skip, every pixel), its 3-D light cache (one box, one sun), its motion (isolated clouds sway, they do not travel), its lens pass.
- **Industry:** Nubis Evolved's envelope model and Nubis3's voxel clouds, up-rezzed with noise at sample time
  (docs/wiki/industry/clouds-and-weather.md). Ours is the cheap end of it: small shared volumes instanced over the sky.

## Measured before building (Node, the source's own recipes, seeds 1-4)

| | Cumulus | Cumulonimbus |
|---|---|---|
| CPU time of a 112x80x112 form | 13 ms | 18 ms |
| Occupied columns with cloud over clear air | 13-19 % | 74-82 % |
| Sky covered, every cell filled, 1 / 2 / 3 staggered layers | 21 / 42 / 58 % | 23 / 46 / 64 % |

So two layers reach Cloudy's 0.5 nearly, and fall short of Thunderstorm's 0.59; oversizing forms by 1.3 gives 67 / 73 % but cuts some at
their cell's wall. Counted as footprint seen from straight below, before erosion (which lowers it).

## Design

1. **Data.** Record kind `weather.cloud_form` in `base/weather/clouds.ron`: groups of ellipsoids in a unit box (x, z -1..1 of the
   form's radius; y 0..1 of the deck). A group has a count, a place (point, box, disc, shell), radius ranges, a blend width and optional
   child puffs. A genus names its `forms`. One more form or kind of cloud is one more record; no form name in Rust.
   By genus: fair weather (Clear), cumulus (Cloudy, Windy, Rain), towers (cumulus congestus, no weather yet), and for Thunderstorm a
   cumulonimbus, a supercell and storm towers, picked per cloud. The other closed decks (Overcast, Foggy, Snow, the ash and blight
   storms) keep their height profile. A weather can also name forms itself ("All eight shapes").
2. **Bake.** `sf_atmos::forms` (no Bevy): seeded, off-thread at load and on hot reload, like `noise2`. Output is an R8 depth profile: 0 at
   the surface and outside, rising to 1 inside. 96x64x96 (0.6 MB) each, 4 seeds per form, in one atlas three slots wide (11 forms: 27 MB; room for
   15) with an empty border per slot so filtering never bleeds.
3. **Placement.** Two staggered grids; a sample reads only its own cell in each (2 fetches). Hash of the cell: seed, rotation, scale, offset
   inside the cell, and a rank. The cell count per 45 km field tile is a whole number, so cells travel with `field_off` and wrap without a
   seam. A cell fills when the coverage passes its rank and grows from its core, so clouds form and shrink, never pop.
4. **Density.** The form's value takes the place of `coverage x profile` in `v2_base`; our shape noise, mid and fine erosion, curl and
   sharpness then carve it as today. Both grids are joined by the larger value. An empty form returns before the shape fetch. Because the
   noise only removes cloud, empty-space skipping stays safe.
   `v2_base` also feeds the light march and the shadow map, so light and ground shadow follow the same form.
5. **Switch.** `sky.clouds.forms.enabled` (off), `sky.clouds.forms.cell_m` (12 000, owner), `sky.clouds.forms.fill` (2, Guess: how many
   clouds a coverage makes; nothing past 1 / coverage), `sky.clouds.forms.sun` (0.8, Guess). Off: the old density, bit for bit.

## Round two (owner's look 1, 2026-12-17)

- **"Entirely black".** A storm gives its deck a share `deck_sun` (0.2) of the sun so a closed deck is dark from below; a free-standing
  cloud got the same on its sunlit sides, against an open sky. `form_sun` gives `sky.clouds.forms.sun` of the withheld part back; the
  underside is dark by the cloud's own shade. CPU march (`print_how_bright_the_forms_are`; sky taken as 1 200 nits, sun 35 deg): median of the
  cloud 1 000 nits before, 3 300 with all of it back.
- **"Too round and blobby".** (1) `aspect` was 1 while the owner's 12 km place makes it 0.33: every puff was squashed to a third. (2) The bake
  now bends the body (`warp`, Perlin) and cuts creases between cauliflower lumps (`lumps`, `lump_size`: three octaves of cloudscape's
  alligator noise): free at run time. (3) The soft skin `edge` went from 0.12 to 0.04 form radii.
- **The owner's slider values** are a named look of the lab (`base/levels/cloud-lab.looks.toml`), not defaults: they are shared by every cloud.

## All eight shapes (owner, 2026-12-17: "ALL the cloud shapes", new weathers welcome)

- **A weather's own forms** (`clouds.forms`: shapes, size, aligned, carve, detail, stretch; `sf_weather::WeatherForms`). New kinds of cloud
  do not go on the type axis: a genus added there changes the clouds of its neighbours. The share of the weather that has its own forms
  travels in the weather map's layer E, last channel (`own_share`); the slots and the finish are one uniform, so one such weather is drawn at
  a time (the camera's, else the first region's that has any). No fetch while no weather around has any.
- **New mechanisms, all data:** `sheet` (a deck that repeats and closes the sky, laid at two tile sizes so the repeat does not show), `layer`
  (solid between two heights, with a swell), `within: Grid` (nodes, stagger, stray, skipped share), `bow` (hanging ends), `aligned` (along the
  cloud wind), `stretch` (the carving noise drawn out in the form's own coordinates: ice fibres).
- **A new weather is data:** record files take `copy(kind, id, from)` (mods.md), then a patch. No Rust list names these.

| cloud-lab | Form | Weather |
|---|---|---|
| cumulus | fair weather, cumulus, towers | Clear, Cloudy, Windy, Rain |
| cumulonimbus | cumulonimbus, storm towers | Thunderstorm |
| supercell | supercell | Supercell (new), Thunderstorm |
| stratocumulus | stratocumulus (sheet) | Stratocumulus (new) |
| mammatus | mammatus (sheet) | Mammatus (new) |
| lenticular | lenticular | Lenticular (new) |
| cirrus | cirrus | Cirrus (new): the deck itself at 5.5 km |
| sea | cloud sea (sheet) | Cloud sea (new) |

No climate weights the new weathers: they come only when forced (`--weather mw_weather/lenticular`, the lab). cloud-lab's own surface maths
per kind (`engine/volume.glsl`) is not ported: the bake's bends and creases and our erosion stand in for it.

## Known gaps in the trial

- Two regions side by side with different own forms: both get the camera's.
- A sheet's pattern repeats every 45 km (the weather field's tile).

- The mean shadow past the shadow map (`deck.rs` `open_share`) is fitted to the old decks.
- A region border can cut a form where the weather's genus changes; the cloud lab has one weather at a time.
- Repetition over the horizon: only a look can tell.

## Done means

- Tests: the bake is deterministic and empty at its slot borders; a form added under a made-up name reaches the atlas; switch off equals
  today's density exactly; cells do not jump when the origin moves or the field wraps; the shader compiles.
- Cloud lab panel: "Sculpted clouds" on / off and the cell size. The owner looks, rough, before any tuning or review.
- GPU cost: after the look, `perf ab` with the owner's go. Budget for clouds and far fog: 0.9 ms.
