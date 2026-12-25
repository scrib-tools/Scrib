# After version 1: sun glare over silhouettes (row `sun-glare`, lane playtest; branch `claude/after-sun-glare`)

**For the owner to try:** scene `level-sun-glare`, switch "Glare over silhouettes" on its panel (Insert): light from the low sun spills over the
dark tree and the roof's ridge; a wall that hides the sun has none.

**Researched** (25 December, second pass): spec `superfargoth/docs/specs/sun-glare.md`, page for the owner `docs/reviews/sheet-sun-glare-2026-12-25.html` (hazy lens as
built, like the eye, like Morrowind; two questions, no answer yet). Changed after it: the sun's disk is measured at 32 places, was 7.

State 2026-12-25: **built, off in the game** (`sky.sun_glare.enabled`). Nobody has looked at it, no milliseconds, CI never ran.

## What works
- Candidate 2 of the Renzora survey, ported (MIT OR Apache-2.0, `THIRD_PARTY_NOTICES.md`): `sf_sky::glare` (settings, maths),
  `sf_sky_bevy/src/sun_glare.rs`, `shaders/sun_glare.wesl`.
- Not drawn twice: our night pass has a glow in the sky already. Over the sky only a wide part is added; over what stands before the sun that and
  the same glow, as far as the disk is seen.
- Any game with `SkyPlugin` has it. The game gives nothing but its weather's `sun_glare` (0 = none), as before.

## Tests (Linux, 25 December, after the 32 places)
- `cargo test -p sf_sky_bevy --lib -- --include-ignored glare` 5 passed, two of them drawn on lavapipe: a dark pole beside the sun is lit, a wall hides all; an
  edge that crosses the disk takes the light away in even steps, half the disk half the light.
- On a merge with `claude/after`: `-p mw_exterior_bevy --lib sun_glare` 2 passed; clippy (all targets) of `sf_sky`, `sf_sky_bevy` clean; design gate (its baseline
  is two shorter), the other censuses, catalog and wiki refs ok. Not run: the rest of these crates' tests, deny, hakari, CI.

## Nobody has seen
The scene, a real card, a real upscaler (the edge of a silhouette has the depth's resolution there), clouds over the sun with the real sky (the
drawn test has a made-up sky and disk). The strength 0.5 is a guess, the reach of 6 degrees is Renzora's.

## Known limits
None with MSAA, in a sub-viewport or an orthographic camera. Deep in leaves, with no sky in sight above the sun, only the narrow part is there.
Its order against the heat haze's pass is not fixed: both are after the upscaler and before bloom.

## Next
The owner's answer to the page and the look (GLARE-1), then its cost: console, camera still, `ab sky.sun_glare.enabled false,true`.

## Lines for the coordinator
ROADMAP: sun glare over silhouettes `[~]`, built, off, GLARE-1 awaiting owner. CHANGELOG: the low sun bleeds over trees, roofs and ridges, off
(`sky.sun_glare.enabled`); level `level-sun-glare`. `docs/bugs.md`: `sf_ui_screens` `tests_hud_layout::an_opacity_multiplies_what_the_writers_say_and_never_adds_up`
is unsteady under load (parts in another order; red once of two whole runs on 25 December, green six times alone).

MERGED: `claude/after-sun-glare` into `claude/after`; `claude/ui-pictures` into `claude/ui` (last picture round, e80c35a4c).
