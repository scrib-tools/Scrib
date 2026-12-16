# River flow, rocks in the current, carried foam, wakes (from Sierra Water)

Status: specced 2026-12-16, nothing built. Owner 2026-12-16: "we should take everything relevant". Parent specs:
[water-bodies.md](water-bodies.md) (FL slices), [water.md](water.md) (ripples R2-R4). The waterline part of the same
source is [water-underwater.md](water-underwater.md) "U4e".

**Source:** Sierra Water, repo `https://git.patch.gg/rehan/sierra-water.git` at `f154e61`, code MIT
(© 2026 Rehan and Sierra Water contributors). Its art, textures and sounds are CC BY 4.0: not taken. Three.js / WebGL 2,
one hand-built 460 m valley. Read, not run; none of its costs are measured. A slice that ports code cites file + commit
in its module docs and adds the `superfargoth/THIRD_PARTY_NOTICES.md` entry.

**Precondition:** RF-0 below. On today's guide rivers there is no channel, so a solver fed by depth has nothing to work with.

## RF-0: the carved bed (first slice; prototyped 2026-12-16, nothing built)

**Measured** (x10hs-b2w and x10s-b2w, 18.3 m guide heights, points inside lakes left out; scripts and pictures in the local
folder `shots/rivers-2026-12-16/`): water stands 0.63 m over the ground at the centre line, 98 % of the points have a ribbon edge
more than 0.3 m in the air, 24-25 % more than 1 m, 4-5 % more than 2 m. Both banks hold the water on 1 % of the points. Width is
constant along half of the rivers. Cause: the level is fitted to the centre ground plus a share of a bed depth that nobody
cuts (`scrib-worldgen/crates/water/src/run.rs` `fit_levels`), and a ~12 m river is narrower than one guide cell.

**Design:**
1. *Level* from the banks: 0.2 m under the lowest ground across the section, never rising downstream, lake and sea levels
   as floors, a tributary ends at its receiver's level.
2. *Width and depth* vary along the course: narrower and deeper where steep, pools and shallows about every 6 widths, the two
   banks uneven, deeper on the outside of bends with a steeper bank there.
3. *Carve* as 2 m height stamps written by the world tool. The game already reads stamps (CPU, GPU, bounds), so
   the first look needs no game code. Kept places win over a river. Where the mesh is wider than the water it ends inside the bank.
4. To measure before keeping stamps as the final form: up to 60 river stamps share one lookup bin, and each terrain sample
   tests them all. If tile build time suffers, the channel gets its own index.

**Prototype result** (x10hs-b2w, copy `x10hs-b2w-rf0`, original untouched): mesh edge over 5 cm in the air on 0.46 % of the samples,
no dry centre, depth 0.75 / 1.13 / 1.71 m (p10/p50/p90), width p95/p5 in one river 1.78 (median), +18 MB of stamps, 10 s in Python.
Checked with the prototype's own copy of the height formula, not in the game. RF-1's solver on those beds: 0.66 / 1.55 / 2.77 m/s.
The profile FL-3 specs would gain or lose water along a reach by 32 % (median, std over mean); RF-1 does not.

**Test (exact, synthetic):** both banks stand over the water on every section outside lakes and junctions; the level never rises
downstream; a stamp of a kept place is bit-identical; a straight river on a plane has the width and depth asked for.

## RF-V: real rivers in an authored world (owner 2026-12-16)

Owner: the rivers the original world already has become real rivers with flow, **always on**; extra rivers where the original has
none are nice to have and **optional**. A river here is a *file*: course, water level at its head and mouth, discharge, optics.
The bed is the world's own terrain, so RF-0 is not needed for the first part. Framework: a river body from that file, over the sea plane.
Which rivers and their numbers: the content pack (`bevyrrowind/docs/specs/water-adapter.md`).

## RF-1: flow solved from the bed (replaces FL-1's profile and FL-3's potential flow)

FL-3 as written takes a potential flow and multiplies it by a bank profile; the product no longer conserves the
discharge. Sierra solves a normalised streamfunction instead (`src/hydro.js` `updateConveyance`, `solve`):

- Grid in ribbon space (across × along; theirs is 44 × 460, 1 m rows). `psi` lives on the faces between columns: 0 on one
  bank, 1 on the other, so nothing crosses the banks.
- Conductance of a cell = `depth^(5/3) × bend bias / roughness` (Manning), with a small floor on dry cells. First guess:
  running sum across each row. Then a few alternating Gauss-Seidel sweeps of the resistance-weighted Laplacian, `psi`
  kept increasing across the row. Theirs runs 5 sweeps; ours iterates to `water.flow.solve_tolerance`.
- Speed along = `Q (psi[i+1] - psi[i]) / (cell width × depth)`; speed across from the along-stream difference of `psi`,
  plus the slope of the banks. Slow banks, faster outer bends and flow round bars and islands come from the depth.
- `Q` per river: our Manning / Jarrett speed (kept, owner: speed good after G-W7) × the section's area.

Stays a bake: product `water.flow`, atlas and query reads exactly as FL-3 describes. **Limit:** an increasing `psi` cannot
flow backwards; eddies come from RF-2. **Test (exact, synthetic):** discharge equal across every section; uniform depth
gives a uniform speed; a deep half carries the larger share by the 5/3 law; a dry island carries none and the flow
rejoins behind it.

## RF-2: rocks in the current (was "Later: placed rocks as flow obstacles")

From `hydro.js` `projectRock` and `src/rock-current.js`, per rock that breaks or nearly breaks the surface:

- a bow rise upstream, a wake trail downstream that widens and fades, a pair of counter-rotating eddies, a V of small
  waves; strength from how far the rock stands out of the water;
- the velocity near the waterline is turned along the rock's outline, never sped up beyond its input, so ripples and foam
  do not run through the stone; overlapping rocks blend, the nearest wins.

Inputs are generic: any placed object's footprint ellipsoid below and above the surface. Baked with RF-1. **Test:** the
velocity at the outline has no inward component; speed never above the input; a submerged rock changes nothing.

## RF-3: two-phase ripples without the pulse (additions to FL-2)

From `src/water.js:1126-1215`:

1. **Contrast correction.** Mixing two independent samples lowers the contrast at mid-blend, which reads as a pulse. Gain
   `sqrt(26/35) / sqrt(1 - 2k(1-k))`, eased off where the two samples are close together (slow water).
2. **Background drift.** One constant drift moves the whole pattern and is subtracted from both local offsets, so a reset
   never replays the same ripples.
3. **Quarter-cycle fine layer.** The fine octave runs a quarter phase off the broad one: one layer is always undiluted.

**Test:** CPU twin of the gain: mean variance over a cycle equals one sample's; drift cancels in the mean.

## RF-4: foam carried by the water

From `src/foam.js`. Today speed foam is computed in place; nothing travels. A GPU grid keeps four values per texel: surface
film, air below the surface, small relief, its rate. At a fixed 60 Hz: trace back along the flow, add foam at sources
(steep fast water, rock bows and wakes, plunge pools), let film and air die at different rates (air rises and feeds the
film), correct the blur that repeated resampling adds.

Theirs is laid out along one river and follows the camera along it. Ours is a world-space grid around the camera, like the
ripple grid, and reads the RF-1 flow; beyond it FL-2's speed foam, with a faded border. The sources are an input list, so
shore breakers can feed the same grid later (BG-24, its own slice). **Test:** a patch in a 1 m/s current is 1 m
downstream after 1 s; no sources: film and air only fall; no NaN.

## RF-5: wakes in the ripple grid (additions to R2, R3 and FL-7)

From `src/wake.js`. Same wave-equation grid as our R2, with what R2 does not spec yet:

- **Depth.** Wave speed per face from the finite-depth law, with the harmonic mean of both sides' depth: waves slow in the
  shallows and stop at a shore instead of crossing a sandbank.
- **Current.** The grid drifts with the water and recentres only by whole texels: an old wake keeps its shape.
- **Sources that add no water.** Each push is a pressure shape whose sum is zero: no hump grows under a hull.
- **Edges** absorb outgoing waves over the outer rim; the time step is checked against the grid's stability limit.
- **Wake foam** goes into RF-4.

A boat is a set of such sources placed from its own hull (bow, stern, sides, propeller or oars) as data. Sierra's numbers
fit one small motorboat and one kayak: shapes are taken, constants are not. FL-7's owner rule stands: a wader never changes
the flow. **Test:** still water stays still; total height stays 0 after a push; nothing crosses a dry strip; a wake in a
1 m/s current moves 1 m in 1 s.

## Order

| Slice | Depends | Where it is seen |
|---|---|---|
| RF-0 | none | generated rivers |
| RF-1 | a bed: RF-0, or the world's own terrain | any river |
| RF-V | RF-1, FL-2 | rivers of the authored world |
| RF-3 | FL-2 | any river |
| RF-2 | RF-1 | rocks placed in a river |
| RF-4 | RF-1 (sources from RF-2) | rapids, below falls |
| RF-5 | R2 | wading, later ships |

GPU and CPU costs: unknown until built; each slice gets a switch and one `perf ab` arm against water.md's budget rows.
Tunables are declared per slice when built, with "Sierra Water f154e61" as the source where a default comes from it.

## Not taken

Its caustics (ours are traced from the real wave surface), sediment and erosion, the lake draining, the boat race, the
audio. The live shallow-water solver (`src/finite-volume.js`) is for changing water levels: ours are baked. The whirlpool
(`src/vortex-flow.js`, a closed-form funnel and spiral) is a candidate for the storm sea if the owner wants one.
