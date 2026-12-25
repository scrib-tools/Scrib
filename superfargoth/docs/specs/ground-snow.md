# Deep snow you sink into

Status 2026-12-25: most of it is built and passed; this holds only what is missing. No code yet. Switch `move.snow.enabled` (off in the game), scene `level-ground-snow`.
Part of [surface-weather.md](surface-weather.md) (W5 to W7, S1) and [groundcover.md](groundcover.md) (GC-W1).

## Built already, not to be built again
| | Where | Owner |
|---|---|---|
| Snow on ground, roofs and stones, none under a roof | `layer.wesl` | SW-5 passed 2026-11-17 |
| The ground raised by the snow (Morrowind 0.45 m), so legs stand in it; soft edges | `surface_raise_at` | SW-6 passed 2026-11-17 |
| Prints, lips, filling up again; legs, bodies, held things carve it | `trail.rs`, `deform.rs` | SW-8 passed 2026-11-17; crouching, others and first person not reported |
| Puffs at each step | `kickup.rs` | SW-7, "much better"; its look is to be reworked |
| Prints with the shape of the foot | [foot-shapes.md](foot-shapes.md) | being built |

**Missing:** snow never slows anybody (`Locomotion` knows only `water_drag`); plants stand through it untouched (GC-W1, not built); no snow is pushed along by a wading leg, only thrown up by a planted foot.

## Industry comparison
Code opened on 2026-12-25, at these commits. Blocked: pubmed (a study on the effort of walking in snow), slideshare, 80.lv, github.io; nothing is claimed from them. What big games do was gathered from other sources in `superfargoth/docs/research/deep-snow-2026-11-16.md`.

- **[Veloren](https://github.com/veloren/veloren/blob/7534cf6/common/src/terrain/block.rs)**:712-717 (GPL-3.0), used in `common/src/states/utils.rs`:546: snow gives 0.8 of the grip, which scales the walker's push. The same whatever the depth.
- **[Vintage Story](https://github.com/anegostudios/vssurvivalmod/blob/7870ec0/Block/BlockSnowLayer.cs)** (all rights reserved: ideas only): snow lies in 8 heights and melts from one to the next; `Entities/EntityLocust.cs`:67-73 multiplies the speed by
  a number of the block below and one of the block the body stands in. The numbers for snow are not in that repository.
- **[Snow Deformation](https://github.com/kirbycope/snow-deformation/tree/1fd29fb)** (Godot, MIT) and **[Dynamic Terrain Deformation](https://github.com/1001Bits/dynamic-terrain-deformation/tree/94cbd27)** (Fallout 4, GPL-3.0-only: ideas only): snow maps for the eye. Opened for the foot shapes; read for shape and depth, not for speed.
- **OpenMW** at `6b464b5`: no word of snow in `apps/openmw/mwclass/npc.cpp` (speed) or `mwphysics`: Morrowind has no slowdown, so ours is a new rule.

| | Veloren | Vintage Story | Ours today | Ours after this |
|---|---|---|---|---|
| Slower in snow | one value | per kind of block | no | by depth against the leg |
| Trodden path is easier | no | not seen | no | yes |
| Plants under snow | not read | not read | no | sink into it |

## Reuse check
- Bevy 0.20 and crates: nothing for this; it is a rule over our own mover.
- Ours: `sf_surface::sample` (snow at a place, on the CPU), `trail::cover_raise` (its height), the curve of `sf_water::swim::wade_factor`, the spot in `sf_controller/src/mover.rs`:826 where wading scales the walk, the trail ring's press for plants, `kickup` for the spray.

## Owner
ROADMAP "Weather polish: SW-5..SW-8, deep snow". 2026-11-17: "trail fixed", the soft edge of the snow good, small creatures leave no trace (`bevyrrowind/docs/visual-checks.md` SW-6, SW-8).
Whether and how much snow slows: `docs/reviews/sheet-ground-snow-2026-12-25.html`, no answer yet. Every option needs slice 1.

## Design
**1. Plants under snow (GC-W1, look only).** In the vertex stage of `groundcover.wesl`: the snow's height at the plant's root, from the same `surface_raise_at` as the ground without the trail; what is lower than it is not drawn, what sticks out gets the snow's colour on faces that look up.
A CPU twin gives the visible height. A plant that was pressed stays down as long as the print is there. Blades (`generate.wesl`) by the same rule in a second commit.

**2. Snow under the feet, on the CPU.** `sf_surface/src/footing.rs`: `snow_depth(sample, slope, open_sky, depth_m, trodden)`. Slope as in the shader's ramp. `open_sky`: a ray up, kept per 1 m square for a few seconds. Zero on anything that is not terrain (a bridge, a floor), because only terrain is raised.
Never read from the graphics card: the speed must be the same on every machine in co-op.

**3. Slower by depth.** `Locomotion` gets `ground_drag` beside `water_drag` (not saved, written every fixed tick by the host); the two shares multiply, never under `move.snow.min_factor`. Rule, per body:

    f    = depth / leg length
    keep = 1 - (1 - min_factor) x smoothstep(start, full, f)      start 0.15, full 0.8, min_factor 0.55 (all guesses)

Ankle-deep snow costs nothing, knee-deep a little, thigh-deep almost half. A giant hardly notices, a rat struggles. A record field `snow_footing` (0 to 1) lets a creature or a shoe be at home in snow. Flying, swimming and climbing bodies: none.
The stride follows the speed as in water. People who follow or chase are slowed by the same rule; paths do not avoid snow yet.

**4. Trodden paths.** A grid on the CPU, 0.5 m squares, 64 m around each person, only where snow lies: each planted foot adds, new snow takes away at the ring's own refill rate. `trodden` 1 leaves 0.3 of the depth. It is play, not picture: kept in the fixed tick, sent by the host. Not saved at first.

**5. Snow pushed by the legs.** `kickup` gets a second cause: a leg that moves inside the snow (foot speed over two frames, the rule of `sf_fx/src/wade.rs`) pushes a low spray ahead, by depth and speed. Standing still: none.

**Tunables:** `move.snow.enabled`, `.start`, `.full`, `.min_factor`, `.trodden_keep`; `groundcover.snow.enabled`; `surface.kickup.wade`.

## Slices
1. Plants under snow, meshes. Test: visible height from a known depth. With it the scene `level-ground-snow`: a field that rises from no snow to thigh-deep, plants, a bridge, a roof, a trodden lane; three walkers of different size.
2. `footing.rs`, `ground_drag`, the feed. Tests: the speed falls evenly with depth, a bridge and a roof give none, a tall body is slowed less, off means bit-equal to today. After the page's answer, not for option A.
3. Trodden paths. Test: the second walk along the same line is faster; new snow undoes it.
4. Spray by moving legs; plants as blades; small creatures leave a trace, if the fine ring of the foot shapes has not solved it.
