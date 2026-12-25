# Ships: hulls that float, sail and carry people

Status 2026-12-25: spec; slice 1 (`ship-float`) in work, the rest not built. Research of 2026-11-25:
`docs/research/gameplay-2026-11-25/ships.md` (reuse it). Decks and based movement: [interaction-vehicles.md](interaction-vehicles.md).
Floating: [buoyancy.md](buoyancy.md). Dry rooms: [water-volumes.md](water-volumes.md).

## Industry comparison

| Source opened 2026-12-25 | How it does it | Ours |
|---|---|---|
| Crest, [BoatProbes.cs](https://github.com/wave-harmonic/crest/blob/master/crest/Assets/Crest/Crest/Scripts/Interaction/BoatProbes.cs) | Weighted force points, each pushed up by its depth under the wave; drag against the water's own velocity, apart for up, side and forward; turning is a torque that also heels the boat; waves shorter than 12 m are left out | The same points (pontoons). Side drag far above forward drag is the keel. The rudder pushes at the stern, so the heel comes by itself |
| Jolt, [BoatTest.cpp](https://github.com/jrouwe/JoltPhysics/blob/master/Samples/Tests/Water/BoatTest.cpp) | Centre of mass moved down by half the boat's height, so that it rights itself; thrust and steering act at the stern and only while that point is under water | Ballast: the floating volume sits higher than the centre of mass. Rudder and keel work only by their wet share |
| Crest, [clipping](https://github.com/wave-harmonic/crest/blob/master/docs/user/clipping.rst) | A hull cuts a hole in the drawn surface; overlapping shapes cut wrongly; what is under water is not cut | Dry volumes, already in the query; the drawn sea has to follow (V3 of water-volumes.md) |
| [SailingSim](https://github.com/nsmoly/SailingSim) | A rough model is enough for a game; one can tack, get stuck in the wind, be blown backwards | The same three things are our tests of `ship-sail` |

Not opened, their hosts are blocked here: Rare's talk, the Sea of Thieves wiki, Kerner's articles on hull triangles. What the
research of 25 November says of them was not checked again; no claim on the page rests on them.

## Reuse check

- Bevy: no physics. Crates: no ship or buoyancy crate for rapier (buoyancy.md, 2026-11-27); not searched again.
- Ours, used as they are: `sf_buoyancy_bevy` (pontoons, water forces), `sf_water::DryVolumes` (moves), based movement of `sf_controller`,
  `sf_interaction` slots, `sf_wind`.
- Hull triangles (Kerner) are not built: a hull's pontoons are a grid the file states. Swap them if the owner misses slamming.

## Owner

- 2026-11-25: "Ships are walkable moving decks (Sea of Thieves)", never a mount; people put no force on a deck; one may always leave.
- Before (`ship.md` on `claude/orders`): levers set the vehicle's values, real buoyancy on our waves, never water inside the hull.
- 2026-12-25: sail a ship as in Sea of Thieves. Page with options: `docs/reviews/sheet-ships-2026-12-25.html`, no answer yet.

## Design

- **`sf_ship`** (no Bevy): `ShipDef`, a file. `parts` are boxes one can stand on; `float` is the box that displaces water, cut in cells; `mass_kg`;
  `dry` are the rooms without water. One more ship needs a file. Later `sails`, `keel`, `rudder`, `anchor`, as values in the same file.
- **`sf_ship_bevy`**: a dynamic body of the parts, a `Floater` with the cells as pontoons, and after each physics step the ship's dry rooms put where
  the hull is. Later the forces of the controls, before the step, as impulses.
- **Controls are numbers**: sail set 0..1, sail angle, wheel, anchor. A thing one uses only changes its number, so a second person, a test or
  the net can do the same.
- Nothing runs without a ship in the world.

## Slices

1. `ship-float`: a hull of data floats, rolls, comes to rest; its rooms are dry wherever it goes.
2. `ship-sail`: forces from the wind. Tests: no wind, no thrust; dead into the wind it stops; the anchor holds; left mirrors right.
3. `ship-crew`: wheel, ropes, anchor through `sf_interaction`.
4. `ship-aboard`: walk the rolling deck (IN11c3a), fall off, climb back by a ladder on the hull.
5. The drawn sea is cut out of the dry rooms (water-volumes V3).
