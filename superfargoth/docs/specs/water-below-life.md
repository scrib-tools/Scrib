# What floats and rises under water: specks, breath, plunge, plume (row `water-below`)

Status: slices 1 to 4 built 2026-12-25, off in the game (`fx.below.enabled`), on in `level-source-sea`; seen by nobody, no cost measured. The rest of U1-U4 is built (`water-underwater.md`). Closes that spec's "Later: bubbles and particles".

## Owner
- 2026-11-15 (`water-underwater.md` "Reference for the look"): Abyssal Garden, among it "drifting particles and bubbles".
- Page with three amounts: `docs/reviews/sheet-under-water-2026-12-25.html`. Answer (2026-12-25, 18:00): "B (living water); bubbles faster as air runs out: yes; for the
  player and other people, not animals". So: specks enough that every stroke shows, more in murky water; breath in short strings; air off hands and feet in a fast swim;
  real clouds under jumps and falls. No streams from the bed (that was C).

## Industry comparison (code opened 2026-12-25; the first three read again and their lines added the same evening)
| Source | What it does | We take |
|---|---|---|
| Half-Life 2, `source-sdk-2013` 20709ee, `src/game/client/c_baseplayer.cpp:1343` `CreateWaterEffects`, `src/game/client/fx_water.cpp:487` `UpdateAlpha` | only fully under; 32 specks/s in a cube of ±128 units, its middle 128 units ahead; a birth above the surface is moved below it; life 2-4 s, opacity `sin(pi t/T)`; "FIXME: tint by the water's fog" | the rate as a start, births ahead, the surface as a limit; the fog done right. Its licence is not ours: no code |
| Quake III, `ioq3` 2d3151f, `code/cgame/cg_effects.c:36` `CG_BubbleTrail` | one bubble each 32 units of a path, life 1-1.25 s, scale and fade | the format's `PerMetre` says it |
| Tidewater 4811ba4 (MIT), `src/fx/MarineSnow.js:22` (count, box), `:82-101` (wrap, sway, size, fade), `:122` (light) | 12 000 specks in an 8 m box wrapped round the eye, 3-8 mm, sway with the swell, faded at the box's edge and under the surface, light `exp(-sigma_t depth)`; opaque discs, so the post fogs each | light by the speck's own depth, sizes, edge fade |
| Abyssal Garden (MIT, https://github.com/Noniv/abyssal-garden), `vsSnow`/`fsSnow` | 44 m box, 12-57 mm, twinkle, `exp(-sigma d)` to the eye | option C's numbers |

Plume depth: search results (papers not openable here) give a bubble cloud `H ~ V D / U_t` (impact speed, jet width, a bubble's rise speed). Unread: a `Guess` until somebody opens the
Journal of Fluid Mechanics paper "Liquid inertia versus bubble cloud buoyancy in circular plunging jet experiments".

## Reuse check
- **Ours, enough:** effect files (`sf_fx`, `sf_fx_bevy`: GPU, budget, hot reload). Rise = `gravity` below 0 with `drag` (end speed `9.81 g / drag`), zigzag = `sway`. The surface = the plane of
  `PlayFx::ground` with its up pointing DOWN: `loose_update.wgsl` then lays a rising bubble against the underside for `lies_s`, and it is gone. No new word for that; it needs a test.
- **Ours, missing:** under water a particle takes the AIR's fog (`TranslucentFog`) and full daylight; the post fogs only what is opaque (`water-translucents.md`). hanabi cannot bind the medium's texture without a slot.
- Tidewater's wrapped box as a pass of its own: not needed until a count over `fx.max_particles` is wanted.

## Design
1. **Word `in_water: bool`** in `EmitterDef` (built), off by default. `check` refuses it with `Glow` and with the richer cards (`erode`, `core`, `cover`, `flipbook`: their core's
   colour and noise take another way through the shader); standing effects leave such an emitter out, as they do `Landing`. It picks a shader variant; other files keep their shader.
   In the update stage, per particle, from three more properties (`water`, `water_light`, `water_eye`; `shaders/water_update.wgsl`):
   `c = colour * exp(-sigma_t Kd z) * T + L * (1 - T)`, `T = exp(-sigma_t d)`; `d` = its way to the eye, `z` = its depth, `L` = the post's in-scatter. Additive: without `L`.
   Over the level its size is 0. Its fog params are `NO_FOG`. `L` is unexposed, like lit colour. CPU twin: `EyeMedium::seen`.
2. **`EyeMedium`** (built), a main-world resource in `sf_render_order_bevy`: `sigma_t`, `L`, `Kd` scale, the eye's depth. `sf_water_bevy` `medium::tell_eye` writes it with what `extract` tells the
   render world, while the post draws and the eye is under the surface; else the resource is not there. Then an effect all of whose emitters are `in_water` is not started, and what runs is stopped;
   the `in_water` part of a mixed one is hidden. The surface is flat for them, at the height it has over the eye: under waves a bubble can vanish a little under or over the drawn water.
3. **Who asks** (built): `sf_water_fx_bevy/src/below.rs`, fed by the host as `WadingFeet` is: `Divers { rules, bodies: key, mouth, limbs, surface, air, girth }`. Rules: `below` in the record
   `sf.fx.water` (`sf_fx/src/below.rs`): `drift` (by murk, the mean of `sigma_t`), `breath` (strings of puffs, the time between them from full to empty lungs), `plunge` (by the mouth's speed as it
   goes under; it waits `waits_s` for an eye that follows), `trail` (by each limb's way and speed), `plume` (by the landing speed, as many as the fall is wide). Rising ones carry the surface as a
   ground that faces down. Morrowind's feed: `mw_environment_bevy/src/below.rs`; who breathes is whoever has `Drowns` (the player and people).
4. **Switch** `fx.below.enabled`, off in the game, on in `level-source-sea` with a row on its panel.

## Slices
1. **Built.** Word, variant, `EyeMedium`, its writer. Tests: CPU twin exact at three depths and distances (against `sf_water::underwater_colour`); shader text of files without the word unchanged; GPU count: nothing above
   the level, a rising card stops at a plane that faces down.
2. **Built.** `drift`: `water_specks.ron`, `water_specks_murky.ron`, round the followed eye.
3. **Built.** `breath`, `plunge`, `trail`: `breath_bubbles.ron`, `plunge_bubbles.ron`, `swim_bubbles.ron`, from the drawn head, hands and feet.
4. **Built.** `plume`: `fall_bubbles.ron`, one size for every depth; the bed hides what goes through it.
5. After the look: the amounts; things and corpses that fall in (`plunge` is for bodies in the swim rule alone); the cost.

## Tunables
`fx.below.enabled` (bool, off, Guess). Every other number is data in the record and the effect files. No cost is measured.
