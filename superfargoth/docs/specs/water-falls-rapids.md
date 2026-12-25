# Falls and rapids as words on a course

Row `water-fall` (lane `water`, 25 December 2026). How a level (later: a generated river) says "here it falls, here it runs over
stones". What falling water looks like is built already: `water-river-flow.md` RF-6 "Falls".

**Status.** Slice 1 = the words (`sf_level`), the scene `level-source-sea`. Slice 2 waits for the owner's answer to
`docs/reviews/sheet-rapids-2026-12-25.html`.

## Goal
One line in a file makes a fall or a rapid on a river; the water, its foam, its spray and what swims in it follow from the ground.
Before: a fall was two hand-placed points half a metre apart, a rapid was some twenty hand-placed points and stones.

## Industry comparison (opened in this run, 25 December; code, not hearsay)
| Who | How | What we take |
|---|---|---|
| [Veloren](https://github.com/veloren/veloren/blob/7534cf6/world/src/column.rs) (`world/src/column.rs` `is_waterfall`, `river_water_alt`, 7534cf6) | A stretch of river becomes a fall by a flag: its water level is bent towards its two ends. By chance, 1 in 10, or where a lake follows. Its own note: "Find a better way to produce rapids along the course of a river?" | The flag on the stretch between two points. Not the bent water level: ours is solved. |
| [Waterways for Godot](https://github.com/Arnklit/Waterways/blob/cd2e219/addons/waterways/shaders/river.shader) (`shaders/river.shader` 134-172, cd2e219) | A spline ribbon; steepness speeds up the flow map and adds foam (`foam_steepness`). No steps, no falling sheet. | Nothing: steepness is what our solve already reads from the ground, and foam comes from the energy lost. |
| [Unity HDRP](https://github.com/Unity-Technologies/Graphics/blob/09e812d/Packages/com.unity.render-pipelines.high-definition/Documentation~/water-deform-a-water-surface.md) (`water-deform-a-water-surface.md`, `introduction-to-water-decals.md`, 09e812d) | Deformation, foam and current are painted onto the surface with decals placed by hand; a river with a waterfall is its own example. | The counter-example: one more fall is hand work in three layers. |

Not reachable from this machine and so not claimed: the talks on Uncharted 4's rapids, Unreal's river pages, Montgomery and Buffington
1997 on step-pool streams. Whoever has them open: check the step spacing against the last one.

## Reuse check
- The solve, cut, sheet, foot and spray exist (`sf_water/src/network`, `sf_water_bevy/src/fall.rs`, `sf_water_fx_bevy`). Nothing is added there.
- Bevy and crates: no level format with rivers. The code of the three above is a different model (level by spline, not by solve).
- `Repeat`'s seeded chance (`sf_level/src/repeat.rs`) places the stones.

## Design
A `CoursePoint` gets `down`: how the bed goes down from it to the next point. The heights of both points hold; the word only says how
the way between them is made.
- `Even` (default): as before.
- `Fall(at, drop, face, pool)`: at the share `at` of the way the bed drops by `drop` (none: all of it) over `face` metres; the rest of the
  descent is even. `pool`: how deep the foot is dug out.
- `Rapids(steps, pool, stones)`: a stair of flat reaches and short ramps, a pool behind each ramp. `stones: (share, half, seed)`: that share
  of the bed under stones of these half sizes; reading the file writes them out as `rocks`, so a host knows nothing of it.

Ground only: the solve makes the fast ramps, the jumps behind them and the lost energy that foams (`water.foam.churn`). A rapid's steps
stay under `water.fall.min_drop_m`, or they are falls, by the same rule as any ground.

**One more needs:** a word in a level file.

## Slices
1. Words, checks, test level from spring to sea, scene, solve test. (No look decided: every option of the page needs it.)
2. What the owner picks: standing waves behind the steps, droplets over them, or neither.
3. Generated rivers say the same words (row `water-rivers`).

## Owner
"In a scene a river runs from its spring over a fall into the sea without a seam, you dive in it, and it looks right from below", "falls and
rapids as data on a river" (lane order, 25 December 2026). The look of rapids, the page above, answered 25 December 2026, 18:00: C, standing waves AND spray; a swimmer is only carried. Not built yet.
