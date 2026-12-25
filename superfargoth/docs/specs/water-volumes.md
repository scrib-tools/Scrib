# Water volumes and dry spaces (V1-V5)

Design 2026-12-19 (owner: swim "in an altitude body of water", breathe "in a pipe/ship underwater", reference
[MWSE Water Volumes](https://github.com/StormAtronach/MWSE-water-volumes), MIT, clone `D:/Gamedev/MWSE-water-volumes`).
Part of the one-water design (`water-seams.md`): volumes are inputs of the water level map and shapes of the CPU query.
Built 2026-12-25: V1, V4 but its `carry`, V5 as a level of its own; V2's own mesh for every volume. Not built: V2's raster, V3. As
built (decided by the agents, owner to confirm): `sf_water/src/volume.rs` is our own maths, no port. There is no `WaterShape::Volume`:
`WorldspaceWater::add_volume(body, volume, current)` stands beside `add_network`, dry rooms are `DryVolumes` behind `DrySpaces`. The
order: dry, then the highest volume over or round the point against whatever the map's waters answer; the higher surface wins, or
the higher priority. The switch is `water.volume.enabled`; the map and foam (`cover`) leave volumes out.

## What the reference does *[read]*

- **A volume is the inside of a closed mesh, at any tilt.** A mesh with a body shape is taken as is; a surface-only sheet
  (it may slope) is closed with a copy of itself `depth` below; the volume follows its reference when it moves or is
  disabled (`src/WaterVolumes.h:18-25`). Point-in-closed-shape maths is in `src/Geometry.h/.cpp`, tested on a closed box at
  any tilt and a dry space (`tests/geometry_test.cpp:105,325`).
- **The query** (`findVolume`, `src/WaterVolumes.cpp:574-600`): a point in a dry space has no water; else every volume in
  the point's bucket (and the wide list) whose box holds it and whose shape has water at it is a hit; **the highest
  surface wins** (`:587`); it returns surface and floor.
- **Swimming, under water** are the engine's own systems answered per point through hooks (`README.md:118-123`;
  `src/WaterVolumes.cpp:633-648`); the camera's underwater state is replaced (`:906-917`) and the underwater colour is set per
  volume (`:885-901`).
- **Dry space:** a closed shape named `WaterMask` "is the opposite of water: inside it there is none, whatever water the
  place is in"; nobody in it swims or is under water, the camera in it has no underwater view, no water or caustics are
  drawn in it; with `carries` actors standing in it move with the boat (`Water Volumes/GUIDE-construction-set.md:374-389`).
  Limits: no wall of water seen from inside (`:391-393`).
- **Per volume data:** depth, swim, solid, colour, look, flow and `carry` (how much the current moves an actor, or growing
  with depth, guide `:223`).
- Limits we do not inherit: one level surface under water, swimming only in loaded cells, no current by default (README
  "Limits"); those come from Morrowind and MGE XE, not from the idea.

## Industry

Unreal: Custom water bodies are any static mesh with their own surface; Exclusion Volumes make cavities where water
queries fail ([body actors](https://dev.epicgames.com/documentation/unreal-engine/water-body-actors-in-unreal-engine)).
Crest: Clip Surface carves the surface from signed-distance primitives, convex hulls (a vessel hull is its example) or a
texture, carving above 0.5 ([clipping](https://crest.readthedocs.io/en/stable/user/clipping.html)). Taken: closed meshes for
the query (exact), convex hulls for the draw (GPU-cheap), dry wins over all water.

## Design

### Data (content, not Rust)

- `WaterShape::Volume { mesh, closed_by_depth: Option<f32> }` beside `Infinite | Polygon | Ribbon | Bounds`
  (`sf_water/src/records.rs:40-52`); a `WaterBody` keeps its priority, optics, waves, flow, plus `carry: Carry` (`Full`,
  `Share(f32)`, `GrowsWithDepth`).
- `DrySpace { mesh, hull: Vec<ConvexPiece>, carries: bool }`.
- Both are placed with an object (a component a level, a mod or an adapter attaches from data); they follow its transform.
  The Morrowind adapter may later map the reference mod's node names (`WaterBody`, `WaterVolume`, `WaterMask`,
  `Water Volumes/MWSE/mods/waterVolumes/main.lua:47-73,312`) to these: translation layer, not engine.

### Query (`sf_water`, CPU, deterministic)

Order at a 3D point: inside any dry space: no water. Else the window's sim (S3c) where it covers, then volumes and bodies
by priority, a volume's answer taken when its column at that XZ holds the point or lies under it within reach; among
volumes, the highest surface wins (reference `:587`); then the sea. `WaterSample` gets the volume's top-face normal (tilt)
and flow x carry. Volumes are indexed by box beside the bodies' 2D BVH; moving ones update their box each fixed tick.

### Map and draw (`water-seams.md`)

- A volume's upward top faces are a rest input of the water level map at its priority (a sloped top = a sloped level).
- A volume whose top lies over another water's surface in the same column by more than `water.volume.stack_gap` (a pool
  on a deck at sea) is not rastered: it draws its own top mesh with the water material (named exception).
- Dry spaces clip: the convex pieces of the `water.dry.max_near` nearest dry spaces go to a storage buffer; the water
  fragment discards inside any piece; the underwater post treats a camera inside one as in air; caustics and shafts skip
  pixels inside. Inner walls of water seen from a hold are not drawn (the reference's limit, accepted).

### Swim, breath, camera

No new systems: swimming (`Swim { surface }`), breath, the camera medium (U1) and waterline already ask `WaterQuery`; they
gain the 3D point and the dry-space rule. Riding a moving hold is the character mover's moving-ground support (ships lane);
`carries` marks the space for it.

## Tunables

| Key | Unit | Default | Range | Source |
|---|---|---|---|---|
| `water.volume.stack_gap` | m | 0.5 | 0.1..5 | Guess |
| `water.volume.reach` | m | 2 | 0..10 | Guess (how far above a volume a point still gets its surface) |
| `water.dry.max_near` | spaces | 16 | 0..64 | Guess |
| `water.dry.max_planes` | planes | 32 | 8..64 | Guess (per convex piece) |

## Slices

- **V1 [builder] shapes and query, CPU.** `sf_water/src/volume.rs` (closed-mesh validation, point inside by ray parity,
  column floor/surface, sheet closed by depth; port of `src/Geometry.cpp` maths with its MIT notice, or ours if simpler,
  said in the commit), `WaterShape::Volume`, `DrySpace`, query order. Tests (made-up names): a box tilted 30 degrees holds
  and rejects points; a sloped sheet closed by 2 m; dry beats sea and volume; the highest surface wins; a moved transform
  moves the answer; an open mesh is rejected with an error.
- **V2 [engineer] volume tops into the map** + the stacked-volume own mesh. GPU test: a tilted pool's map readback equals
  the CPU column surface within 5 mm; a stacked pool is not rastered and gets a mesh.
- **V3 [engineer] dry spaces clip.** Storage buffer, fragment discard, underwater post and caustics rule. Tests: shader
  link of every variant; CPU twin of the hull test equals the query's mesh test on hull samples.
- **V4 [builder] swim, breath, camera, look.** 3D point in the swim, breath and medium callers; per-volume optics for the
  underwater look; `carry`. Tests: a swimmer entering a channel 30 m up a hill swims; in a hull's hold below sea level
  nobody swims and the medium is air; leaving the hold through its hatch under water starts breath.
- **V5 [builder] content in `level-coast`:** a pool on the headland, a tilted aqueduct channel, a half-sunk hull with a dry
  hold (static), a pipe under the sea with a dry inside; kit rows; reach test that each is in the query.

## Owner decisions (player terms)

1. Can a ship's hold flood when the hull is holed, or are dry spaces always dry? Default: always dry (ships lane decides).
2. Should water you see from inside a hold, through an open hatch, show as a wall of water? Default: no (as the reference).
