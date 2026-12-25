# `claude/after-env-clouds`: clouds in the light and reflections from the sky (lane solid, 2026-12-25)

**For the owner to try:** scene `level-env-clouds`, switch "Clouds in light and reflections" on its panel (Insert): the metal block, the pillar and the water
mirror the clouds overhead; with it off they mirror a clear blue sky.

**State:** built, off in the game (`sky.clouds.env.enabled`). How it works: `superfargoth/docs/specs/sky-lighting.md` "Clouds in the environment map".
New for levels: the material `Metal` (polished, no grid).

**Tested,** Linux: `sf_atmos_bevy` shader tests (25); the drawn test on a software card (`an_overcast_sky_is_in_the_light_of_the_sky`, ignored by
default): the deck greys the sky's light, no cover or the switch off gives the clear sky back. On the merge with `claude/after`: see `moves.md`.

**Nobody has seen it,** nor the scene, on a real card; no milliseconds (`ab sky.clouds.env.enabled false,true`, spans `clouds_env`, `clouds_env_apply`).

**Limits:** no cirrus, no distant rain, no fog in the reflections. Not with ray tracing (Solari reads the cube before the clouds are in). After a jump in time
or place the reflected clouds need up to 14 frames. The very first filtering has no clouds.

**Next:** 1. The owner's look. 2. The flat light under clouds (`sky.cloud.ambient_nits`) was made up for the missing deck; with the switch on it may be too
much: slider on the panel, then a value for both cases. Fog and water read the same flat light, so it is not simply taken away. 3. Cirrus.

**Line for the CHANGELOG:** Clouds are part of the light and the reflections from the sky (`sky.clouds.env.enabled`, off; scene `level-env-clouds`).
**ROADMAP:** clouds in the environment map `[~]`, ENV-CLOUDS-1 awaiting owner.
