# `claude/after-env-clouds`: clouds in the light and reflections from the sky (lane solid, 2026-12-25)

**For the owner to try:** scene `level-env-clouds`, switch "Clouds in light and reflections" on its panel (Insert): the metal block, the pillar and the water
mirror the clouds overhead; with it off they mirror a clear blue sky. Slider "Extra light under clouds": how bright the land is under a closed sky.
**One question, with a page:** `docs/reviews/sheet-overcast-light-2026-12-25.html`.

**Researched (COMMON 12 d), spec `superfargoth/docs/specs/clouds-in-sky-light.md`.** Read in this run: the code of Unity HDRP, Wicked Engine and Godot. The
documentation of Epic, Unity and EA was blocked here, so nothing is claimed from it. What it changed:
- The clouds lit the land twice: by the sky's map and by the flat light that had stood in for them. Now surfaces keep only
  `sky.clouds.env.flat_share` of that (0); fog, the water's inside, spray and particles, which have no map, keep all of it.
- 64 pixels a face was a guess; it is what HDRP does by default. Its source is named now. 24 samples a ray is still a guess.
- Left as it is: no blending over time (Wicked does), no height fog in the reflected sky (Wicked has it), no cirrus.

**State:** off in the game (`sky.clouds.env.enabled`). Tested on Linux: `sf_atmos_bevy` 65 and `sf_sky_bevy` 185 tests; on a software card both drawn tests (`--ignored`): the deck greys the sky's
light, switch off or no cover gives the clear sky back; in a drawn frame the deck lights surfaces once, fog keeps its light; the light by sun height is a table in the spec. Clippy clean. CI never ran.
**Watch:** with share 0 a closed sky gives 1.4 to 1.7 stops less light than before; "no weather darker than the night by day" is not checked with it.

**Nobody has seen it** on a real card; no milliseconds (`ab sky.clouds.env.enabled false,true`, spans `clouds_env`, `clouds_env_apply`).
Not with ray tracing (Solari reads the cube before the clouds are in). After a jump in time or place the reflected clouds need up to 14 frames.

**For lane `tools`, the design gate:** `design-census.mjs` misses a correct `// spec:` when a blank line stands above a comment: `code()` empties comment lines with
`/^\s*\/\/.*$/gm`, and `\s` eats the line break, so its line numbers shift. `[ \t]*` instead of `\s*` (lines 63 and 92) cures it; with that, tried on a copy,
the self-test is 37 of 37 and nothing of `env-clouds` is listed.

**Next:** 1. The owner's look and the answer. 2. Milliseconds. 3. Height fog and cirrus in the reflected sky.

**Line for the CHANGELOG:** Clouds are part of the light and the reflections from the sky (`sky.clouds.env.enabled`, off; scene `level-env-clouds`).
**ROADMAP:** clouds in the environment map `[~]`, ENV-CLOUDS-1 awaiting owner.
