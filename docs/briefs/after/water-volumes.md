# water-volumes: state (row of `NEXT.md`, claimed by lane tools)

Branch `claude/after-water-volumes`, from `claude/after` ff42f4c8c. **Nothing is built, only read and designed** (25 December, 11:20 Bangkok). Spec: `superfargoth/docs/specs/water-volumes.md`.
Order of the row: V1, V4, V5; V2 and V3 only after them. A hold is always dry; no wall of water through a hatch.

## What the code has
- `sf_water/src/query.rs`: the hook for dry spaces exists (`DrySpaces`, `WorldspaceWater::set_dry_spaces`, asked first in `sample`); nobody implements it.
- `WaterWorld::sample` gets the whole 3D point, but only dry spaces read its height. The camera (`sf_water/src/medium.rs`), buoyancy and `immersion` (the lowest point of the capsule's axis) pass a real one;
  not checked for every other caller.
- `swim` and `breathe` go through `immersion`, so a volume in the query should reach them without a change of theirs. To be proven by V4's tests.
- `claude/after-water-host` moves a level's water into `sf_water_host_bevy` (`level.rs`, `tunables.rs`): wire V4 and V5 there. Merge `claude/after` once it is in; V1 does not wait for it.

## Design for V1 (not compiled; decided by the agents, owner to confirm)
1. New `sf_water/src/volume.rs`, our own maths, no port. A closed mesh: weld the points, every edge used an even number of times, else an error that says how many are open. An open sheet plus a depth: its copy
   below, turned round, and walls along the edges used once.
2. Keep the points turned into the world's axes about the volume's own origin and renew them when it moves; then every question is a vertical line. Point in triangle seen from above by the even-odd rule, each edge
   worked out with its two points in one fixed order: a line through a shared edge then counts one of the two triangles, and the crossings of a closed mesh stay even. Do not skip upright triangles, it breaks that.
3. One pass, no allocation: how many crossings lie above the point, the nearest above, the two nearest below. Odd above = inside (surface = nearest above, floor = nearest below); else over the volume, if the
   nearest below is within `water.volume.reach`. A few cm of slack at the floor for a point that stands on it. Under a ceiling the ceiling is the surface: accepted.
4. No `WaterShape::Volume`: `add_volume(body, shape, transform)` beside `add_network`, whose body's own shape is not read either. The spec's data section should then say so. Dry spaces: the same shape, behind `DrySpaces`.
5. Who answers: dry space, then the highest surface among the volumes that hold the point; it beats the shore square, a network or the sea if it lies higher or its priority is higher (a pool on a hill inside the shore
   square, a pool on a deck at sea). The spec's order has the square first, which would leave such a pool dry.
6. `cover()` leaves volumes out: it is what is seen from above and drawn, that is V2.
Tests by made-up names: the list in the spec's V1, a line exactly through an edge and a corner, a point under a raised pool (it is not under water).

## Open
- V1, V4 and V5 alone draw nothing: the owner would swim in water one cannot see. V5 needs at least the volume's own top as a mesh with the water material (the spec's exception for a stacked pool, part of V2).
  Look in `sf_water_bevy/src/render.rs` and `rest.rs` how a body's own mesh is drawn today.
- `level-coast` belongs to other lanes too: a small level of its own is safer (a raised pool, a tilted channel, a half-sunk hull with a dry hold, a pipe).
